mod convert;
mod edit;
mod metadata;
mod pool;
mod split;
mod structure;
mod tls;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::TryStreamExt;
use tokio_postgres::{Client, Config, SimpleQueryMessage};
use tokio_postgres_rustls::MakeRustlsConnect;

use self::convert::{TEXT_OID, convert_text, result_column};
use self::pool::{Checkout, PoolHandle, describe};
use crate::db::driver::{DatabaseDriver, Session, SessionId, SessionMap, session_ended};
use crate::db::edit::{ApplyResult, ChangeSet, plan_sql, texts};
use crate::db::rowquery::{Flavor, RowQuery, SqlSpec, count_from, count_sql, select_sql};
use crate::db::session_guard::{SessionFlavor, check_session_sql};
use crate::db::types::{
    ColumnInfo, ColumnKind, ConnectionConfig, DatabaseInfo, DbObject, ObjectRef, Page,
    QueryOptions, ResultColumn, ResultSet, ServerInfo, SslMode, TableStructure, TransactionInfo,
};
use crate::db::value::Value;
use crate::error::{AppError, AppResult};

const DEFAULT_DATABASE: &str = "postgres";
const MAX_POOLS: usize = 8;
const CANCEL_TIMEOUT: Duration = Duration::from_secs(2);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const APPLICATION_NAME: &str = "Tabula";

pub struct PostgresDriver {
    base: Config,
    tls: MakeRustlsConnect,
    default_database: String,
    pools: Mutex<HashMap<String, PoolHandle>>,
    sessions: SessionMap<Checkout>,
}

impl PostgresDriver {
    pub fn new(config: &ConnectionConfig) -> AppResult<Self> {
        let default_database = config
            .database
            .clone()
            .filter(|database| !database.is_empty())
            .unwrap_or_else(|| DEFAULT_DATABASE.to_owned());
        let lenient = match config.ssl_mode {
            SslMode::Disabled => false,
            SslMode::Preferred => {
                !tls::has_ca(config.ssl.as_ref()) || config.trust_server_certificate
            }
            SslMode::Required => config.trust_server_certificate,
        };
        let mut base = Config::new();
        base.host(&config.host)
            .port(config.local_port.unwrap_or(config.port))
            .user(&config.username)
            .application_name(APPLICATION_NAME)
            .connect_timeout(CONNECT_TIMEOUT)
            .ssl_mode(match config.ssl_mode {
                SslMode::Disabled => tokio_postgres::config::SslMode::Disable,
                SslMode::Preferred => tokio_postgres::config::SslMode::Prefer,
                SslMode::Required => tokio_postgres::config::SslMode::Require,
            });
        if config.local_port.is_some() {
            base.hostaddr(IpAddr::V4(Ipv4Addr::LOCALHOST));
        }
        if let Some(password) = &config.password {
            base.password(password);
        }
        Ok(Self {
            base,
            tls: tls::connector(lenient, config.ssl.as_ref())?,
            default_database,
            pools: Mutex::new(HashMap::new()),
            sessions: SessionMap::default(),
        })
    }

    fn handle(&self, database: &str) -> PoolHandle {
        let mut pools = self.pools.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(handle) = pools.get(database) {
            return handle.clone();
        }
        if pools.len() >= MAX_POOLS {
            let evicted = pools
                .keys()
                .find(|name| **name != self.default_database)
                .cloned();
            if let Some(name) = evicted {
                pools.remove(&name);
            }
        }
        let mut config = self.base.clone();
        config.dbname(database);
        let handle = PoolHandle::new(config, self.tls.clone());
        pools.insert(database.to_owned(), handle.clone());
        handle
    }

    async fn checkout(&self, database: &str) -> AppResult<Checkout> {
        self.handle(database).checkout().await
    }

    async fn execute_in_session(
        session: &Session<Checkout>,
        sql: &str,
        options: &QueryOptions,
    ) -> AppResult<Vec<ResultSet>> {
        let conn = tokio::select! {
            conn = session.lock_active() => conn?,
            () = options.cancel.cancelled() => return Err(AppError::cancelled()),
        };
        let canceller = conn.canceller();
        let finished = tokio::select! {
            biased;
            result = run_batch(&conn, sql, options.max_rows, true) => Some(result),
            () = options.cancel.cancelled() => None,
        };
        if let Some(result) = finished {
            return result;
        }
        let _ = tokio::time::timeout(CANCEL_TIMEOUT, canceller.cancel()).await;
        Err(AppError::cancelled())
    }

    async fn default_connection(&self) -> AppResult<Checkout> {
        self.checkout(&self.default_database).await
    }
}

#[async_trait]
impl DatabaseDriver for PostgresDriver {
    async fn test_connection(&self) -> AppResult<ServerInfo> {
        let conn = self.default_connection().await?;
        let row = conn
            .query_one("SHOW server_version", &[])
            .await
            .map_err(|error| query_error(&error))?;
        Ok(ServerInfo {
            product: "PostgreSQL".to_owned(),
            version: row.get(0),
        })
    }

    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        let conn = self.default_connection().await?;
        metadata::list_databases(&conn).await
    }

    async fn get_tables(&self, database: &str) -> AppResult<Vec<DbObject>> {
        let conn = self.checkout(database).await?;
        metadata::list_objects(&conn, database).await
    }

    async fn get_columns(&self, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
        let conn = self.checkout(&object.database).await?;
        metadata::list_columns(&conn, object).await
    }

    async fn get_structure(&self, object: &ObjectRef) -> AppResult<TableStructure> {
        let conn = self.checkout(&object.database).await?;
        structure::load_structure(&conn, object).await
    }

    async fn execute_query(&self, sql: &str, options: &QueryOptions) -> AppResult<Vec<ResultSet>> {
        if options.cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        if let Some(id) = &options.transaction_id {
            check_session_sql(sql, self.dialect(), SessionFlavor::Postgres)?;
            let session = self.sessions.get(id)?;
            let result = Self::execute_in_session(&session, sql, options).await;
            session.record(&result, true);
            return result;
        }
        let database = options
            .database
            .as_deref()
            .unwrap_or(&self.default_database);
        let mut conn = tokio::select! {
            biased;
            () = options.cancel.cancelled() => return Err(AppError::cancelled()),
            checked_out = self.checkout(database) => checked_out?,
        };
        let canceller = conn.canceller();
        let finished = {
            let work = conn
                .exclusive(async |client| run_batch(client, sql, options.max_rows, false).await);
            tokio::select! {
                biased;
                result = work => Some(result),
                () = options.cancel.cancelled() => None,
            }
        };
        if let Some(result) = finished {
            return result;
        }
        let _ = tokio::time::timeout(CANCEL_TIMEOUT, canceller.cancel()).await;
        drop(conn);
        Err(AppError::cancelled())
    }

    async fn fetch_rows(
        &self,
        object: &ObjectRef,
        page: Page,
        query: &RowQuery,
    ) -> AppResult<ResultSet> {
        let columns = self.query_columns(object, query).await?;
        let sql = select_sql(&sql_spec(object, &columns), page, query)?;
        let conn = self.checkout(&object.database).await?;
        let limit = usize::try_from(page.limit).unwrap_or(usize::MAX);
        let sets = run_batch(&conn, &sql, limit, false).await?;
        sets.into_iter()
            .next()
            .ok_or_else(|| AppError::query("the query returned no result set"))
    }

    async fn preview_changes(&self, change_set: &ChangeSet) -> AppResult<Vec<String>> {
        let plan = plan_sql(self, Flavor::Postgres, "", change_set).await?;
        Ok(texts(&plan))
    }

    async fn apply_changes(&self, change_set: &ChangeSet) -> AppResult<ApplyResult> {
        let plan = plan_sql(self, Flavor::Postgres, "", change_set).await?;
        edit::apply(self, change_set, plan).await
    }

    async fn count_rows(&self, object: &ObjectRef, query: &RowQuery) -> AppResult<u64> {
        let columns = self.query_columns(object, query).await?;
        let sql = count_sql(&sql_spec(object, &columns), query)?;
        let conn = self.checkout(&object.database).await?;
        let sets = run_batch(&conn, &sql, 1, false).await?;
        count_from(sets.first().and_then(|set| set.rows.first()?.first()))
    }

    async fn search_objects(&self, term: &str, limit: u32) -> AppResult<Vec<DbObject>> {
        let conn = self.default_connection().await?;
        metadata::search_objects(&conn, &self.default_database, term, limit).await
    }

    fn dialect(&self) -> &'static dyn sqlparser::dialect::Dialect {
        &sqlparser::dialect::PostgreSqlDialect {}
    }

    async fn begin_session(&self, database: Option<&str>) -> AppResult<SessionId> {
        let conn = self
            .checkout(database.unwrap_or(&self.default_database))
            .await?;
        conn.simple_query("BEGIN")
            .await
            .map_err(|error| query_error(&error))?;
        Ok(self.sessions.insert(conn))
    }

    async fn end_session(&self, id: &SessionId, commit: bool) -> AppResult<()> {
        let session = self.sessions.remove(id).ok_or_else(session_ended)?;
        let mut conn = session.lock_for_end().await;
        let statement = if commit { "COMMIT" } else { "ROLLBACK" };
        let result = conn.simple_query(statement).await;
        if result.is_err() {
            conn.poison();
        }
        result.map(|_| ()).map_err(|error| query_error(&error))
    }

    fn session_info(&self, id: &SessionId) -> Option<TransactionInfo> {
        self.sessions.info(id)
    }

    async fn close(&self) {
        for session in self.sessions.drain() {
            if let Ok(mut conn) = tokio::time::timeout(CANCEL_TIMEOUT, session.lock_for_end()).await
            {
                let _ = conn.simple_query("ROLLBACK").await;
                conn.poison();
            }
        }
        self.pools
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

pub(super) fn query_error(error: &tokio_postgres::Error) -> AppError {
    match error.as_db_error() {
        Some(db) => AppError::query(format!("ERROR {}: {}", db.code().code(), db.message())),
        None => AppError::query(describe(error)),
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn sql_spec<'a>(object: &'a ObjectRef, columns: &'a [ColumnInfo]) -> SqlSpec<'a> {
    SqlSpec {
        flavor: Flavor::Postgres,
        object,
        columns,
        default_schema: "",
        default_order: &[],
    }
}

struct TypedColumn {
    column: ResultColumn,
    oid: u32,
}

async fn run_batch(
    client: &Client,
    sql: &str,
    max_rows: usize,
    in_transaction: bool,
) -> AppResult<Vec<ResultSet>> {
    let mut sets = Vec::new();
    for statement in split::split_statements(sql) {
        sets.extend(run_statement(client, statement, max_rows, in_transaction).await?);
    }
    Ok(sets)
}

fn is_savepoint_command(sql: &str) -> bool {
    let first = sql
        .trim_start()
        .split(|c: char| !c.is_ascii_alphabetic())
        .next()
        .unwrap_or("");
    ["ROLLBACK", "SAVEPOINT", "RELEASE"]
        .iter()
        .any(|word| first.eq_ignore_ascii_case(word))
}

async fn run_statement(
    client: &Client,
    sql: &str,
    max_rows: usize,
    in_transaction: bool,
) -> AppResult<Vec<ResultSet>> {
    let skip_prepare = in_transaction && is_savepoint_command(sql);
    let prepared = if skip_prepare {
        Err(None)
    } else {
        client.prepare(sql).await.map_err(Some)
    };
    if in_transaction && let Err(Some(error)) = &prepared {
        return Err(query_error(error));
    }
    let typed: Option<Vec<TypedColumn>> = prepared.ok().map(|statement| {
        statement
            .columns()
            .iter()
            .map(|column| TypedColumn {
                column: result_column(column.name(), column.type_()),
                oid: column.type_().oid(),
            })
            .collect()
    });
    let stream = client
        .simple_query_raw(sql)
        .await
        .map_err(|error| query_error(&error))?;
    let mut stream = std::pin::pin!(stream);
    let mut collector = Collector::new(typed.as_deref(), max_rows);
    while let Some(message) = stream
        .try_next()
        .await
        .map_err(|error| query_error(&error))?
    {
        collector.push(message);
    }
    Ok(collector.sets)
}

struct Collector<'a> {
    typed: Option<&'a [TypedColumn]>,
    max_rows: usize,
    sets: Vec<ResultSet>,
    columns: Option<Vec<ResultColumn>>,
    rows: Vec<Vec<Value>>,
}

impl<'a> Collector<'a> {
    fn new(typed: Option<&'a [TypedColumn]>, max_rows: usize) -> Self {
        let columns = typed.filter(|columns| !columns.is_empty()).map(|columns| {
            columns
                .iter()
                .map(|typed| typed.column.clone())
                .collect::<Vec<_>>()
        });
        Self {
            typed,
            max_rows,
            sets: Vec::new(),
            columns,
            rows: Vec::new(),
        }
    }

    fn push(&mut self, message: SimpleQueryMessage) {
        match message {
            SimpleQueryMessage::RowDescription(described) if self.typed.is_none() => {
                self.columns = Some(
                    described
                        .iter()
                        .map(|column| ResultColumn {
                            name: column.name().to_owned(),
                            data_type: "text".to_owned(),
                            kind: ColumnKind::Text,
                        })
                        .collect(),
                );
            }
            SimpleQueryMessage::Row(row) => {
                if self.rows.len() <= self.max_rows {
                    let typed = self.typed;
                    let values = (0..row.len())
                        .map(|index| {
                            let oid = typed
                                .and_then(|columns| columns.get(index))
                                .map_or(TEXT_OID, |column| column.oid);
                            convert_text(oid, row.get(index))
                        })
                        .collect();
                    self.rows.push(values);
                }
            }
            SimpleQueryMessage::CommandComplete(affected) => {
                let set = match self.columns.take() {
                    Some(columns) => {
                        ResultSet::with_rows(columns, std::mem::take(&mut self.rows), self.max_rows)
                    }
                    None => ResultSet::affected(affected),
                };
                self.sets.push(set);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_ident_doubles_quotes() {
        assert_eq!(quote_ident("we\"ird"), "\"we\"\"ird\"");
        assert_eq!(quote_ident("plain"), "\"plain\"");
    }

    #[tokio::test]
    async fn pool_map_stays_bounded() {
        let config: ConnectionConfig = serde_json::from_value(serde_json::json!({
            "id": "1", "name": "pg", "engine": "postgres", "host": "localhost", "port": 5432,
            "username": "postgres", "database": null, "sslMode": "preferred",
            "trustServerCertificate": false
        }))
        .unwrap();
        let driver = PostgresDriver::new(&config).unwrap();
        assert_eq!(driver.default_database, "postgres");
        for index in 0..MAX_POOLS * 2 {
            driver.handle(&format!("db{index}"));
        }
        assert!(driver.pools.lock().unwrap().len() <= MAX_POOLS);
    }
}

mod convert;
mod edit;
mod metadata;
mod pool;
mod query;
mod structure;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bb8::{ManageConnection, Pool, PooledConnection, RunError};

use self::metadata::{
    list_databases, list_objects, load_columns, primary_key_columns, quote_ident, search_objects,
};
use self::pool::{
    Failures, MssqlClient, MssqlConn, TiberiusManager, build_config, build_pool, describe,
};
use self::query::{last_row_count, query_error, run_batch, use_database};
use crate::db::driver::{DatabaseDriver, Session, SessionId, SessionMap, session_ended};
use crate::db::edit::{ApplyResult, ChangeSet, plan_sql, texts};
use crate::db::rowquery::{Flavor, RowQuery, SqlSpec, count_from, count_sql, select_sql};
use crate::db::session_guard::{SessionFlavor, check_session_sql};
use crate::db::types::{
    ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, ObjectRef, Page, QueryOptions, ResultSet,
    ServerInfo, TableStructure, TransactionInfo,
};
use crate::error::{AppError, AppResult};

const KILL_TIMEOUT: Duration = Duration::from_secs(2);
const COMMIT_SQL: &str = "WHILE @@TRANCOUNT > 0 COMMIT TRANSACTION; SET IMPLICIT_TRANSACTIONS OFF";
const ROLLBACK_SQL: &str = "IF @@TRANCOUNT > 0 ROLLBACK TRANSACTION; SET IMPLICIT_TRANSACTIONS OFF";
const VERSION_SQL: &str = "SELECT CAST(SERVERPROPERTY('ProductVersion') AS nvarchar(128))";

pub struct MssqlDriver {
    default_database: Option<String>,
    pool: Pool<TiberiusManager>,
    failures: Arc<Failures>,
    killer: TiberiusManager,
    sessions: SessionMap<PooledConnection<'static, TiberiusManager>>,
}

impl MssqlDriver {
    pub fn new(config: ConnectionConfig) -> AppResult<Self> {
        let tiberius_config = build_config(&config)?;
        let killer = TiberiusManager::new(tiberius_config.clone(), config.local_port);
        let (pool, failures) = build_pool(tiberius_config, config.local_port);
        let default_database = config.database.filter(|name| !name.is_empty());
        Ok(Self {
            default_database,
            pool,
            failures,
            killer,
            sessions: SessionMap::default(),
        })
    }

    async fn kill_session(&self, spid: i16) {
        let kill = async {
            let Ok(mut conn) = self.killer.connect().await else {
                return;
            };
            let _ = conn
                .exclusive(async |client| {
                    client
                        .simple_query(format!("KILL {spid}"))
                        .await?
                        .into_results()
                        .await
                })
                .await;
        };
        let _ = tokio::time::timeout(KILL_TIMEOUT, kill).await;
    }

    async fn execute_in_session(
        &self,
        session: &Session<PooledConnection<'static, TiberiusManager>>,
        sql: &str,
        options: &QueryOptions,
    ) -> (AppResult<Vec<ResultSet>>, bool) {
        let mut conn = tokio::select! {
            biased;
            () = options.cancel.cancelled() => return (Err(AppError::cancelled()), false),
            conn = session.lock_active() => match conn {
                Ok(conn) => conn,
                Err(error) => return (Err(error), false),
            },
        };
        let spid = conn.spid();
        let database = options
            .database
            .as_deref()
            .or(self.default_database.as_deref());
        let finished = {
            let work = conn
                .exclusive(async |client| run_query(client, database, sql, options.max_rows).await);
            tokio::select! {
                biased;
                result = work => Some(result),
                () = options.cancel.cancelled() => None,
            }
        };
        if let Some(result) = finished {
            if result.is_err() && !transaction_active(&mut conn).await {
                session.mark_ended();
                let _ = conn
                    .exclusive(async |client| {
                        client
                            .simple_query(ROLLBACK_SQL)
                            .await?
                            .into_results()
                            .await
                    })
                    .await;
                return (result, true);
            }
            return (result, false);
        }
        session.mark_ended();
        self.kill_session(spid).await;
        (Err(AppError::cancelled()), true)
    }

    async fn checkout_owned(&self) -> AppResult<PooledConnection<'static, TiberiusManager>> {
        let failed = self.failures.notify.notified();
        tokio::select! {
            result = self.pool.get_owned() => result.map_err(|error| match error {
                RunError::User(inner) => AppError::connection(describe(&inner)),
                RunError::TimedOut => AppError::connection("timed out waiting for a connection"),
            }),
            () = failed => Err(AppError::connection(self.failures.last())),
        }
    }

    async fn checkout(&self) -> AppResult<PooledConnection<'_, TiberiusManager>> {
        let failed = self.failures.notify.notified();
        tokio::select! {
            result = self.pool.get() => result.map_err(|error| match error {
                RunError::User(inner) => AppError::connection(describe(&inner)),
                RunError::TimedOut => AppError::connection("timed out waiting for a connection"),
            }),
            () = failed => Err(AppError::connection(self.failures.last())),
        }
    }
}

async fn transaction_active(conn: &mut MssqlConn) -> bool {
    let count = conn
        .exclusive(async |client| {
            client
                .simple_query("SELECT CAST(@@TRANCOUNT AS int)")
                .await?
                .into_row()
                .await
        })
        .await;
    match count {
        Ok(Some(row)) => row.try_get::<i32, _>(0).ok().flatten().unwrap_or(0) > 0,
        _ => false,
    }
}

async fn run_query(
    client: &mut MssqlClient,
    database: Option<&str>,
    sql: &str,
    max_rows: usize,
) -> AppResult<Vec<ResultSet>> {
    if let Some(database) = database {
        use_database(client, format!("USE {}", quote_ident(database)))
            .await
            .map_err(query_error)?;
    }
    let sets = run_batch(client, sql, max_rows)
        .await
        .map_err(query_error)?;
    if !sets.is_empty() {
        return Ok(sets);
    }
    let affected = last_row_count(client).await.map_err(query_error)?;
    Ok(vec![ResultSet::affected(affected)])
}

#[async_trait]
impl DatabaseDriver for MssqlDriver {
    async fn test_connection(&self) -> AppResult<ServerInfo> {
        let mut conn = self.checkout().await?;
        conn.exclusive(async |client| {
            let row = client
                .simple_query(VERSION_SQL)
                .await
                .map_err(query_error)?
                .into_row()
                .await
                .map_err(query_error)?;
            let version = row
                .as_ref()
                .and_then(|row| row.try_get::<&str, _>(0).ok().flatten())
                .unwrap_or_default()
                .to_owned();
            Ok(ServerInfo {
                product: "SQL Server".to_owned(),
                version,
            })
        })
        .await
    }

    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        let mut conn = self.checkout().await?;
        conn.exclusive(async |client| list_databases(client).await)
            .await
    }

    async fn get_tables(&self, database: &str) -> AppResult<Vec<DbObject>> {
        let mut conn = self.checkout().await?;
        conn.exclusive(async |client| list_objects(client, database).await)
            .await
    }

    async fn get_columns(&self, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
        let mut conn = self.checkout().await?;
        let columns = conn
            .exclusive(async |client| load_columns(client, object).await)
            .await?;
        Ok(columns.into_iter().map(|column| column.info).collect())
    }

    async fn get_structure(&self, object: &ObjectRef) -> AppResult<TableStructure> {
        let mut conn = self.checkout().await?;
        conn.exclusive(async |client| structure::load_structure(client, object).await)
            .await
    }

    async fn execute_query(&self, sql: &str, options: &QueryOptions) -> AppResult<Vec<ResultSet>> {
        if options.cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        if let Some(id) = &options.transaction_id {
            check_session_sql(sql, self.dialect(), SessionFlavor::Mssql)?;
            let session = self.sessions.get(id)?;
            let (result, broken) = self.execute_in_session(&session, sql, options).await;
            if broken {
                self.sessions.remove(id);
            } else {
                session.record(&result, false);
            }
            return result;
        }
        let mut conn = tokio::select! {
            biased;
            () = options.cancel.cancelled() => return Err(AppError::cancelled()),
            checked_out = self.checkout() => checked_out?,
        };
        let spid = conn.spid();
        let database = options
            .database
            .as_deref()
            .or(self.default_database.as_deref());
        let finished = {
            let work = conn
                .exclusive(async |client| run_query(client, database, sql, options.max_rows).await);
            tokio::select! {
                biased;
                result = work => Some(result),
                () = options.cancel.cancelled() => None,
            }
        };
        if let Some(result) = finished {
            return result;
        }
        self.kill_session(spid).await;
        drop(conn);
        Err(AppError::cancelled())
    }

    async fn search_objects(&self, term: &str, limit: u32) -> AppResult<Vec<DbObject>> {
        let mut conn = self.checkout().await?;
        conn.exclusive(async |client| search_objects(client, term, limit).await)
            .await
    }

    fn dialect(&self) -> &'static dyn sqlparser::dialect::Dialect {
        &sqlparser::dialect::MsSqlDialect {}
    }

    async fn fetch_rows(
        &self,
        object: &ObjectRef,
        page: Page,
        query: &RowQuery,
    ) -> AppResult<ResultSet> {
        let mut conn = self.checkout().await?;
        conn.exclusive(async |client| {
            let columns = load_columns(client, object).await?;
            let order = primary_key_columns(&columns);
            let infos: Vec<ColumnInfo> = columns.iter().map(|meta| meta.info.clone()).collect();
            let sql = select_sql(&sql_spec(object, &infos, &order), page, query)?;
            let limit = usize::try_from(page.limit).unwrap_or(usize::MAX - 1);
            run_batch(client, &sql, limit)
                .await
                .map_err(query_error)?
                .into_iter()
                .next()
                .ok_or_else(|| AppError::query("the page query returned no result set"))
        })
        .await
    }

    async fn preview_changes(&self, change_set: &ChangeSet) -> AppResult<Vec<String>> {
        let plan = plan_sql(self, Flavor::Mssql, "dbo", change_set).await?;
        Ok(texts(&plan))
    }

    async fn apply_changes(&self, change_set: &ChangeSet) -> AppResult<ApplyResult> {
        let plan = plan_sql(self, Flavor::Mssql, "dbo", change_set).await?;
        edit::apply(self, change_set, plan).await
    }

    async fn count_rows(&self, object: &ObjectRef, query: &RowQuery) -> AppResult<u64> {
        let mut conn = self.checkout().await?;
        conn.exclusive(async |client| {
            let columns = load_columns(client, object).await?;
            let infos: Vec<ColumnInfo> = columns.iter().map(|meta| meta.info.clone()).collect();
            let sql = count_sql(&sql_spec(object, &infos, &[]), query)?;
            let sets = run_batch(client, &sql, 1).await.map_err(query_error)?;
            count_from(sets.first().and_then(|set| set.rows.first()?.first()))
        })
        .await
    }

    async fn begin_session(&self, _database: Option<&str>) -> AppResult<SessionId> {
        let mut conn = self.checkout_owned().await?;
        conn.exclusive(async |client| {
            client
                .simple_query("SET IMPLICIT_TRANSACTIONS ON; BEGIN TRANSACTION")
                .await?
                .into_results()
                .await
        })
        .await
        .map_err(query_error)?;
        Ok(self.sessions.insert(conn))
    }

    async fn end_session(&self, id: &SessionId, commit: bool) -> AppResult<()> {
        let session = self.sessions.remove(id).ok_or_else(session_ended)?;
        let mut conn = session.lock_for_end().await;
        let statement = if commit { COMMIT_SQL } else { ROLLBACK_SQL };
        let result = conn
            .exclusive(async |client| client.simple_query(statement).await?.into_results().await)
            .await;
        if result.is_err() {
            conn.poison();
        }
        result.map(|_| ()).map_err(query_error)
    }

    fn session_info(&self, id: &SessionId) -> Option<TransactionInfo> {
        self.sessions.info(id)
    }

    async fn close(&self) {
        for session in self.sessions.drain() {
            if let Ok(mut conn) = tokio::time::timeout(KILL_TIMEOUT, session.lock_for_end()).await {
                let _ = conn
                    .exclusive(async |client| {
                        client
                            .simple_query(ROLLBACK_SQL)
                            .await?
                            .into_results()
                            .await
                    })
                    .await;
                conn.poison();
            }
        }
    }
}

fn sql_spec<'a>(
    object: &'a ObjectRef,
    columns: &'a [ColumnInfo],
    default_order: &'a [String],
) -> SqlSpec<'a> {
    SqlSpec {
        flavor: Flavor::Mssql,
        object,
        columns,
        default_schema: "dbo",
        default_order,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::types::{Engine, SslMode};

    fn config(host: &str) -> ConnectionConfig {
        ConnectionConfig {
            id: "1".to_owned(),
            name: "local".to_owned(),
            engine: Engine::Mssql,
            host: host.to_owned(),
            port: 1433,
            username: "sa".to_owned(),
            password: Some("secret".to_owned()),
            database: None,
            ssl_mode: SslMode::Preferred,
            trust_server_certificate: true,
            production: false,
            ssh: None,
            ssh_secret: None,
            ssl: None,
            color: None,
            local_port: None,
            file_path: None,
            connection_string: None,
            auth_source: None,
            replica_set: None,
            direct_connection: false,
        }
    }

    #[test]
    fn construction_is_lazy_and_needs_no_runtime() {
        assert!(MssqlDriver::new(config("unreachable.invalid")).is_ok());
        assert!(MssqlDriver::new(config("host\\SQLEXPRESS")).is_ok());
    }

    #[tokio::test]
    async fn pre_cancelled_query_never_touches_the_server() {
        let mut unreachable = config("127.0.0.1");
        unreachable.port = 1;
        let driver = MssqlDriver::new(unreachable).unwrap();
        let options = QueryOptions::default();
        options.cancel.cancel();
        let error = driver
            .execute_query("SELECT 1", &options)
            .await
            .unwrap_err();
        assert!(matches!(error, AppError::Cancelled(_)));
    }

    #[tokio::test]
    async fn unreachable_host_reports_connection_error_without_password() {
        let mut unreachable = config("127.0.0.1");
        unreachable.port = 1;
        let driver = MssqlDriver::new(unreachable).unwrap();
        let error = driver.test_connection().await.unwrap_err();
        assert!(matches!(error, AppError::Connection(_)));
        assert!(!error.to_string().contains("secret"));
    }
}

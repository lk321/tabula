mod convert;
mod metadata;
mod structure;

use async_trait::async_trait;
use mysql_async::prelude::Queryable;
use mysql_async::{Conn, Opts, OptsBuilder, Pool, PoolConstraints, PoolOpts, SslOpts};
use std::time::Duration;

use self::convert::{convert_value, result_column};
use crate::db::driver::DatabaseDriver;
use crate::db::types::{
    ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, ObjectRef, Page, QueryOptions, ResultSet,
    ServerInfo, SslMode, TableStructure,
};
use crate::error::{AppError, AppResult};

pub struct MySqlDriver {
    pool: Pool,
    opts: Opts,
}

impl MySqlDriver {
    pub fn new(config: ConnectionConfig) -> AppResult<Self> {
        let constraints = PoolConstraints::new(0, 5)
            .ok_or_else(|| AppError::connection("invalid pool constraints"))?;
        let ssl_opts = ssl_opts(config.ssl_mode, config.trust_server_certificate);
        let opts: Opts = OptsBuilder::default()
            .ip_or_hostname(config.host)
            .tcp_port(config.port)
            .user(Some(config.username))
            .pass(config.password)
            .db_name(config.database)
            .ssl_opts(ssl_opts)
            .pool_opts(PoolOpts::default().with_constraints(constraints))
            .into();
        Ok(Self {
            pool: Pool::new(opts.clone()),
            opts,
        })
    }

    async fn connection(&self) -> AppResult<Conn> {
        self.pool.get_conn().await.map_err(AppError::connection)
    }
}

#[async_trait]
impl DatabaseDriver for MySqlDriver {
    async fn test_connection(&self) -> AppResult<ServerInfo> {
        let mut conn = self.connection().await?;
        let version: Option<String> = conn
            .query_first("SELECT VERSION()")
            .await
            .map_err(query_error)?;
        let version = version.unwrap_or_default();
        let product = if version.contains("MariaDB") {
            "MariaDB"
        } else {
            "MySQL"
        };
        Ok(ServerInfo {
            product: product.to_owned(),
            version,
        })
    }

    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        let mut conn = self.connection().await?;
        metadata::list_databases(&mut conn).await
    }

    async fn get_tables(&self, database: &str) -> AppResult<Vec<DbObject>> {
        let mut conn = self.connection().await?;
        metadata::list_objects(&mut conn, database).await
    }

    async fn get_columns(&self, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
        let mut conn = self.connection().await?;
        metadata::list_columns(&mut conn, object).await
    }

    async fn get_structure(&self, object: &ObjectRef) -> AppResult<TableStructure> {
        let mut conn = self.connection().await?;
        structure::load_structure(&mut conn, object).await
    }

    async fn execute_query(&self, sql: &str, options: &QueryOptions) -> AppResult<Vec<ResultSet>> {
        if options.cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let mut conn = tokio::select! {
            conn = self.connection() => conn?,
            () = options.cancel.cancelled() => return Err(AppError::cancelled()),
        };
        let connection_id = conn.id();
        let batch = run_batch(&mut conn, sql, options);
        tokio::pin!(batch);
        tokio::select! {
            result = &mut batch => result,
            () = options.cancel.cancelled() => {
                if kill_query(&self.opts, connection_id).await {
                    let _ = tokio::time::timeout(KILL_GRACE, &mut batch).await;
                }
                Err(AppError::cancelled())
            }
        }
    }

    async fn search_objects(&self, term: &str, limit: u32) -> AppResult<Vec<DbObject>> {
        let mut conn = self.connection().await?;
        metadata::search_objects(&mut conn, term, limit).await
    }

    fn dialect(&self) -> &'static dyn sqlparser::dialect::Dialect {
        &sqlparser::dialect::MySqlDialect {}
    }

    async fn fetch_rows(&self, object: &ObjectRef, page: Page) -> AppResult<ResultSet> {
        let mut conn = self.connection().await?;
        let limit = usize::try_from(page.limit).unwrap_or(usize::MAX);
        let sets = run_query(&mut conn, &page_sql(object, page), limit).await?;
        sets.into_iter()
            .next()
            .ok_or_else(|| AppError::query("the query returned no result set"))
    }

    async fn close(&self) {
        let _ = self.pool.clone().disconnect().await;
    }
}

const KILL_GRACE: Duration = Duration::from_secs(5);

async fn run_batch(
    conn: &mut Conn,
    sql: &str,
    options: &QueryOptions,
) -> AppResult<Vec<ResultSet>> {
    if let Some(database) = &options.database {
        conn.query_drop(format!("USE {}", quote_ident(database)))
            .await
            .map_err(query_error)?;
    }
    run_query(conn, sql, options.max_rows).await
}

const KILL_TIMEOUT: Duration = Duration::from_secs(2);

async fn kill_query(opts: &Opts, connection_id: u32) -> bool {
    tokio::time::timeout(KILL_TIMEOUT, kill_query_now(opts, connection_id))
        .await
        .unwrap_or(false)
}

async fn kill_query_now(opts: &Opts, connection_id: u32) -> bool {
    let Ok(mut side) = Conn::new(opts.clone()).await else {
        return false;
    };
    let done = side
        .query_drop(format!("KILL QUERY {connection_id}"))
        .await
        .is_ok();
    let _ = side.disconnect().await;
    done
}

fn ssl_opts(mode: SslMode, trust_server_certificate: bool) -> Option<SslOpts> {
    let lenient = SslOpts::default()
        .with_danger_accept_invalid_certs(true)
        .with_danger_skip_domain_validation(true);
    match mode {
        SslMode::Disabled => None,
        SslMode::Preferred => Some(lenient),
        SslMode::Required if trust_server_certificate => Some(lenient),
        SslMode::Required => Some(SslOpts::default()),
    }
}

fn query_error(err: mysql_async::Error) -> AppError {
    match err {
        mysql_async::Error::Server(server) => {
            AppError::query(format!("ERROR {}: {}", server.code, server.message))
        }
        other => AppError::query(other),
    }
}

fn quote_ident(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn page_sql(object: &ObjectRef, page: Page) -> String {
    format!(
        "SELECT * FROM {}.{} LIMIT {} OFFSET {}",
        quote_ident(&object.database),
        quote_ident(&object.name),
        u64::from(page.limit) + 1,
        page.offset
    )
}

async fn run_query(conn: &mut Conn, sql: &str, max_rows: usize) -> AppResult<Vec<ResultSet>> {
    let mut result = conn.query_iter(sql).await.map_err(query_error)?;
    let mut sets = Vec::new();
    while let Some(columns) = result.columns() {
        if columns.is_empty() {
            let affected = result.affected_rows();
            result.next().await.map_err(query_error)?;
            sets.push(ResultSet::affected(affected));
            continue;
        }
        let mut rows = Vec::new();
        while let Some(row) = result.next().await.map_err(query_error)? {
            if rows.len() <= max_rows {
                let values = row
                    .unwrap()
                    .into_iter()
                    .zip(columns.iter())
                    .map(|(value, column)| convert_value(value, column))
                    .collect();
                rows.push(values);
            }
        }
        let result_columns = columns.iter().map(result_column).collect();
        sets.push(ResultSet::with_rows(result_columns, rows, max_rows));
    }
    result.next().await.map_err(query_error)?;
    Ok(sets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(database: &str, name: &str) -> ObjectRef {
        ObjectRef {
            database: database.to_owned(),
            schema: None,
            name: name.to_owned(),
        }
    }

    #[test]
    fn quote_ident_doubles_backticks() {
        assert_eq!(quote_ident("we`ird"), "`we``ird`");
        assert_eq!(quote_ident("plain"), "`plain`");
    }

    #[test]
    fn page_sql_fetches_one_extra_row() {
        let page = Page {
            offset: 100,
            limit: 50,
        };
        assert_eq!(
            page_sql(&object("shop", "or`ders"), page),
            "SELECT * FROM `shop`.`or``ders` LIMIT 51 OFFSET 100"
        );
    }

    #[test]
    fn ssl_modes_follow_contract() {
        assert!(ssl_opts(SslMode::Disabled, false).is_none());
        assert!(ssl_opts(SslMode::Preferred, false).is_some());
        assert!(ssl_opts(SslMode::Required, false).is_some());
        assert!(ssl_opts(SslMode::Required, true).is_some());
    }
}

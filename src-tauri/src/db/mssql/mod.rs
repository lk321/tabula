mod convert;
mod metadata;
mod pool;
mod query;

use std::sync::Arc;

use async_trait::async_trait;
use bb8::{Pool, PooledConnection, RunError};

use self::metadata::{
    list_databases, list_objects, load_columns, page_sql, primary_key_columns, quote_ident,
};
use self::pool::{Failures, TiberiusManager, build_config, build_pool, describe};
use self::query::{last_row_count, query_error, run_batch, use_database};
use crate::db::driver::DatabaseDriver;
use crate::db::types::{
    ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, ObjectRef, Page, QueryOptions, ResultSet,
    ServerInfo,
};
use crate::error::{AppError, AppResult};

const VERSION_SQL: &str = "SELECT CAST(SERVERPROPERTY('ProductVersion') AS nvarchar(128))";

pub struct MssqlDriver {
    default_database: Option<String>,
    pool: Pool<TiberiusManager>,
    failures: Arc<Failures>,
}

impl MssqlDriver {
    pub fn new(config: ConnectionConfig) -> AppResult<Self> {
        let (pool, failures) = build_pool(build_config(&config));
        let default_database = config.database.filter(|name| !name.is_empty());
        Ok(Self {
            default_database,
            pool,
            failures,
        })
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

#[async_trait]
impl DatabaseDriver for MssqlDriver {
    async fn test_connection(&self) -> AppResult<ServerInfo> {
        let mut conn = self.checkout().await?;
        let row = conn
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
    }

    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        let mut conn = self.checkout().await?;
        list_databases(&mut conn).await
    }

    async fn get_tables(&self, database: &str) -> AppResult<Vec<DbObject>> {
        let mut conn = self.checkout().await?;
        list_objects(&mut conn, database).await
    }

    async fn get_columns(&self, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
        let mut conn = self.checkout().await?;
        let columns = load_columns(&mut conn, object).await?;
        Ok(columns.into_iter().map(|column| column.info).collect())
    }

    async fn execute_query(&self, sql: &str, options: &QueryOptions) -> AppResult<Vec<ResultSet>> {
        let mut conn = self.checkout().await?;
        let database = options
            .database
            .as_deref()
            .or(self.default_database.as_deref());
        if let Some(database) = database {
            use_database(&mut conn, format!("USE {}", quote_ident(database)))
                .await
                .map_err(query_error)?;
        }
        let sets = run_batch(&mut conn, sql, options.max_rows)
            .await
            .map_err(query_error)?;
        if !sets.is_empty() {
            return Ok(sets);
        }
        let affected = last_row_count(&mut conn).await.map_err(query_error)?;
        Ok(vec![ResultSet::affected(affected)])
    }

    async fn fetch_rows(&self, object: &ObjectRef, page: Page) -> AppResult<ResultSet> {
        let mut conn = self.checkout().await?;
        let columns = load_columns(&mut conn, object).await?;
        let sql = page_sql(object, page, &primary_key_columns(&columns));
        let limit = usize::try_from(page.limit).unwrap_or(usize::MAX - 1);
        run_batch(&mut conn, &sql, limit)
            .await
            .map_err(query_error)?
            .into_iter()
            .next()
            .ok_or_else(|| AppError::query("the page query returned no result set"))
    }

    async fn close(&self) {}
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
        }
    }

    #[test]
    fn construction_is_lazy_and_needs_no_runtime() {
        assert!(MssqlDriver::new(config("unreachable.invalid")).is_ok());
        assert!(MssqlDriver::new(config("host\\SQLEXPRESS")).is_ok());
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

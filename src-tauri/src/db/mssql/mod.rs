use async_trait::async_trait;

use crate::db::driver::DatabaseDriver;
use crate::db::types::{
    ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, ObjectRef, Page, QueryOptions, ResultSet,
    ServerInfo,
};
use crate::error::{AppError, AppResult};

pub struct MssqlDriver {
    config: ConnectionConfig,
}

impl MssqlDriver {
    pub fn new(config: ConnectionConfig) -> AppResult<Self> {
        Ok(Self { config })
    }

    fn unimplemented(&self) -> AppError {
        AppError::connection(format!("{} driver not implemented", self.config.name))
    }
}

#[async_trait]
impl DatabaseDriver for MssqlDriver {
    async fn test_connection(&self) -> AppResult<ServerInfo> {
        Err(self.unimplemented())
    }

    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        Err(self.unimplemented())
    }

    async fn get_tables(&self, _database: &str) -> AppResult<Vec<DbObject>> {
        Err(self.unimplemented())
    }

    async fn get_columns(&self, _object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
        Err(self.unimplemented())
    }

    async fn execute_query(
        &self,
        _sql: &str,
        _options: &QueryOptions,
    ) -> AppResult<Vec<ResultSet>> {
        Err(self.unimplemented())
    }

    async fn fetch_rows(&self, _object: &ObjectRef, _page: Page) -> AppResult<ResultSet> {
        Err(self.unimplemented())
    }

    async fn close(&self) {}
}

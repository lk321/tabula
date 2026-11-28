use std::sync::Arc;

use async_trait::async_trait;
use sqlparser::dialect::Dialect;

use super::mssql::MssqlDriver;
use super::mysql::MySqlDriver;
use super::postgres::PostgresDriver;
use super::sqlite::SqliteDriver;
use super::types::{
    ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, Engine, ObjectRef, Page, QueryOptions,
    ResultSet, ServerInfo, TableStructure,
};
use crate::error::AppResult;

#[async_trait]
pub trait DatabaseDriver: Send + Sync {
    async fn test_connection(&self) -> AppResult<ServerInfo>;
    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>>;
    async fn get_tables(&self, database: &str) -> AppResult<Vec<DbObject>>;
    async fn get_columns(&self, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>>;
    async fn get_structure(&self, object: &ObjectRef) -> AppResult<TableStructure>;
    async fn execute_query(&self, sql: &str, options: &QueryOptions) -> AppResult<Vec<ResultSet>>;
    async fn fetch_rows(&self, object: &ObjectRef, page: Page) -> AppResult<ResultSet>;
    async fn search_objects(&self, term: &str, limit: u32) -> AppResult<Vec<DbObject>>;
    fn dialect(&self) -> &'static dyn Dialect;
    async fn close(&self);
}

pub type SharedDriver = Arc<dyn DatabaseDriver>;

pub fn create_driver(config: ConnectionConfig) -> AppResult<SharedDriver> {
    match config.engine {
        Engine::Mysql => Ok(Arc::new(MySqlDriver::new(config)?)),
        Engine::Mssql => Ok(Arc::new(MssqlDriver::new(config)?)),
        Engine::Postgres => Ok(Arc::new(PostgresDriver::new(&config)?)),
        Engine::Sqlite => Ok(Arc::new(SqliteDriver::new(&config)?)),
    }
}

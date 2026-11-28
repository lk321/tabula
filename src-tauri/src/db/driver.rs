use std::sync::Arc;

use async_trait::async_trait;
use sqlparser::dialect::Dialect;

use super::mongo::MongoDriver;
use super::mssql::MssqlDriver;
use super::mysql::MySqlDriver;
use super::postgres::PostgresDriver;
use super::rowquery::RowQuery;
use super::sqlite::SqliteDriver;
use super::types::{
    Capabilities, ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, DocumentQuery, Engine,
    GuardWarning, ObjectRef, Page, QueryLanguage, QueryOptions, ResultSet, ServerInfo,
    TableStructure,
};
use crate::error::{AppError, AppResult};
use crate::guard;

#[async_trait]
pub trait DatabaseDriver: Send + Sync {
    async fn test_connection(&self) -> AppResult<ServerInfo>;
    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>>;
    async fn get_tables(&self, database: &str) -> AppResult<Vec<DbObject>>;
    async fn get_columns(&self, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>>;
    async fn get_structure(&self, object: &ObjectRef) -> AppResult<TableStructure>;
    async fn execute_query(&self, sql: &str, options: &QueryOptions) -> AppResult<Vec<ResultSet>>;
    async fn fetch_rows(
        &self,
        object: &ObjectRef,
        page: Page,
        query: &RowQuery,
    ) -> AppResult<ResultSet>;
    async fn search_objects(&self, term: &str, limit: u32) -> AppResult<Vec<DbObject>>;
    fn dialect(&self) -> &'static dyn Dialect;
    async fn close(&self);

    fn analyze(&self, text: &str, production: bool) -> Vec<GuardWarning> {
        guard::analyze(text, self.dialect(), production)
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            query_language: QueryLanguage::Sql,
            filter_bar: false,
            structure: true,
        }
    }

    async fn query_columns(
        &self,
        object: &ObjectRef,
        query: &RowQuery,
    ) -> AppResult<Vec<ColumnInfo>> {
        if query.is_empty() {
            Ok(Vec::new())
        } else {
            self.get_columns(object).await
        }
    }

    async fn count_rows(&self, _object: &ObjectRef, _query: &RowQuery) -> AppResult<u64> {
        Err(AppError::query("row counts are not supported"))
    }

    async fn fetch_documents(
        &self,
        _object: &ObjectRef,
        _spec: &DocumentQuery,
        _page: Page,
    ) -> AppResult<ResultSet> {
        Err(AppError::query("document queries are not supported"))
    }
}

pub type SharedDriver = Arc<dyn DatabaseDriver>;

pub fn create_driver(config: ConnectionConfig) -> AppResult<SharedDriver> {
    match config.engine {
        Engine::Mysql => Ok(Arc::new(MySqlDriver::new(config)?)),
        Engine::Mssql => Ok(Arc::new(MssqlDriver::new(config)?)),
        Engine::Postgres => Ok(Arc::new(PostgresDriver::new(&config)?)),
        Engine::Sqlite => Ok(Arc::new(SqliteDriver::new(&config)?)),
        Engine::Mongo => Ok(Arc::new(MongoDriver::new(config)?)),
    }
}

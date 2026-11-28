use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex as StdMutex, PoisonError};

use async_trait::async_trait;
use sqlparser::dialect::Dialect;
use tokio::sync::{Mutex, MutexGuard};

use super::edit::{ApplyResult, ChangeSet};
use super::mongo::MongoDriver;
use super::mssql::MssqlDriver;
use super::mysql::MySqlDriver;
use super::postgres::PostgresDriver;
use super::rowquery::RowQuery;
use super::sqlite::SqliteDriver;
use super::types::{
    Capabilities, ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, DocumentQuery, Engine,
    GuardWarning, ObjectRef, Page, QueryLanguage, QueryOptions, ResultSet, ServerInfo,
    TableStructure, TransactionInfo, TransactionState,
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
            transactions: true,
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

    async fn begin_session(&self, _database: Option<&str>) -> AppResult<SessionId> {
        Err(unsupported_transactions())
    }

    async fn end_session(&self, _id: &SessionId, _commit: bool) -> AppResult<()> {
        Err(unsupported_transactions())
    }

    fn session_info(&self, _id: &SessionId) -> Option<TransactionInfo> {
        None
    }

    async fn fetch_documents(
        &self,
        _object: &ObjectRef,
        _spec: &DocumentQuery,
        _page: Page,
    ) -> AppResult<ResultSet> {
        Err(AppError::query("document queries are not supported"))
    }

    async fn preview_changes(&self, _change_set: &ChangeSet) -> AppResult<Vec<String>> {
        Err(AppError::query("editing is not supported"))
    }

    async fn apply_changes(&self, _change_set: &ChangeSet) -> AppResult<ApplyResult> {
        Err(AppError::query("editing is not supported"))
    }

    async fn document_text(&self, _object: &ObjectRef, _id_json: &str) -> AppResult<String> {
        Err(AppError::query("document editing is not supported"))
    }
}

pub type SharedDriver = Arc<dyn DatabaseDriver>;

pub type SessionId = String;

pub fn unsupported_transactions() -> AppError {
    AppError::query("Transactions are not supported for this connection")
}

pub fn session_ended() -> AppError {
    AppError::query("The transaction is no longer active and was rolled back")
}

pub fn session_already_ended() -> AppError {
    AppError::query("The transaction has already ended")
}

pub fn rolled_back_by_server() -> AppError {
    AppError::query("The transaction was rolled back by the server")
}

pub struct Session<C> {
    conn: Mutex<C>,
    statements: AtomicU32,
    aborted: AtomicBool,
    ended: AtomicBool,
}

impl<C> Session<C> {
    pub async fn lock_active(&self) -> AppResult<MutexGuard<'_, C>> {
        let guard = self.conn.lock().await;
        self.ensure_active()?;
        Ok(guard)
    }

    pub async fn lock_for_end(&self) -> MutexGuard<'_, C> {
        let guard = self.conn.lock().await;
        self.mark_ended();
        guard
    }

    pub fn ensure_active(&self) -> AppResult<()> {
        if self.ended.load(Ordering::SeqCst) {
            Err(session_already_ended())
        } else {
            Ok(())
        }
    }

    pub fn mark_ended(&self) {
        self.ended.store(true, Ordering::SeqCst);
    }

    pub fn record(&self, result: &AppResult<Vec<ResultSet>>, aborts_on_error: bool) {
        match result {
            Ok(sets) => {
                if aborts_on_error {
                    self.aborted.store(false, Ordering::Relaxed);
                }
                let count = u32::try_from(sets.len().max(1)).unwrap_or(u32::MAX);
                self.statements.fetch_add(count, Ordering::Relaxed);
            }
            Err(_) if aborts_on_error => self.mark_aborted(),
            Err(_) => {}
        }
    }

    pub fn mark_aborted(&self) {
        self.aborted.store(true, Ordering::Relaxed);
    }

    fn info(&self, id: &str) -> TransactionInfo {
        let state = if self.aborted.load(Ordering::Relaxed) {
            TransactionState::Aborted
        } else {
            TransactionState::Open
        };
        TransactionInfo {
            id: id.to_owned(),
            state,
            statements: self.statements.load(Ordering::Relaxed),
        }
    }
}

pub struct SessionMap<C> {
    inner: StdMutex<HashMap<SessionId, Arc<Session<C>>>>,
}

impl<C> Default for SessionMap<C> {
    fn default() -> Self {
        Self {
            inner: StdMutex::new(HashMap::new()),
        }
    }
}

impl<C> SessionMap<C> {
    fn insert_with(&self, conn: C, exclusive: bool) -> Option<SessionId> {
        let mut map = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if exclusive && !map.is_empty() {
            return None;
        }
        let id = uuid::Uuid::new_v4().to_string();
        let session = Session {
            conn: Mutex::new(conn),
            statements: AtomicU32::new(0),
            aborted: AtomicBool::new(false),
            ended: AtomicBool::new(false),
        };
        map.insert(id.clone(), Arc::new(session));
        Some(id)
    }

    pub fn insert(&self, conn: C) -> SessionId {
        self.insert_with(conn, false).unwrap_or_default()
    }

    pub fn insert_exclusive(&self, conn: C) -> Option<SessionId> {
        self.insert_with(conn, true)
    }

    pub fn get(&self, id: &str) -> AppResult<Arc<Session<C>>> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
            .ok_or_else(session_ended)
    }

    pub fn remove(&self, id: &str) -> Option<Arc<Session<C>>> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id)
    }

    pub fn drain(&self) -> Vec<Arc<Session<C>>> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain()
            .map(|(_, session)| session)
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    }

    pub fn info(&self, id: &str) -> Option<TransactionInfo> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .map(|session| session.info(id))
    }
}

pub fn create_driver(config: ConnectionConfig) -> AppResult<SharedDriver> {
    match config.engine {
        Engine::Mysql => Ok(Arc::new(MySqlDriver::new(config)?)),
        Engine::Mssql => Ok(Arc::new(MssqlDriver::new(config)?)),
        Engine::Postgres => Ok(Arc::new(PostgresDriver::new(&config)?)),
        Engine::Sqlite => Ok(Arc::new(SqliteDriver::new(&config)?)),
        Engine::Mongo => Ok(Arc::new(MongoDriver::new(config)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_track_statements_and_abort() {
        let map: SessionMap<()> = SessionMap::default();
        let id = map.insert(());
        let session = map.get(&id).unwrap();
        session.record(&Ok(vec![]), false);
        session.record(&Err(AppError::query("x")), false);
        assert_eq!(map.info(&id).unwrap().statements, 1);
        assert_eq!(map.info(&id).unwrap().state, TransactionState::Open);
        session.record(&Err(AppError::query("x")), true);
        assert_eq!(map.info(&id).unwrap().state, TransactionState::Aborted);
    }

    #[tokio::test]
    async fn statement_queued_before_commit_does_not_run_after_it() {
        let map: Arc<SessionMap<()>> = Arc::new(SessionMap::default());
        let id = map.insert(());
        let session = map.get(&id).unwrap();
        let holder = session.lock_active().await.unwrap();
        let (got_tx, got_rx) = tokio::sync::oneshot::channel();
        let (go_tx, go_rx) = tokio::sync::oneshot::channel::<()>();
        let racer = {
            let map = Arc::clone(&map);
            let id = id.clone();
            tokio::spawn(async move {
                let session = map.get(&id).unwrap();
                got_tx.send(()).unwrap();
                go_rx.await.unwrap();
                session.lock_active().await.map(|_| ())
            })
        };
        got_rx.await.unwrap();
        let ended = map.remove(&id).unwrap();
        drop(holder);
        drop(ended.lock_for_end().await);
        go_tx.send(()).unwrap();
        assert!(racer.await.unwrap().is_err());
        assert!(session.lock_active().await.is_err());
    }

    #[test]
    fn exclusive_insert_refuses_a_second_session() {
        let map: SessionMap<()> = SessionMap::default();
        let first = map.insert_exclusive(()).unwrap();
        assert!(map.insert_exclusive(()).is_none());
        assert!(map.remove(&first).is_some());
        assert!(map.is_empty());
        assert!(map.insert_exclusive(()).is_some());
    }

    #[test]
    fn unknown_and_drained_sessions_report_ended() {
        let map: SessionMap<()> = SessionMap::default();
        assert!(map.get("nope").is_err());
        let id = map.insert(());
        assert_eq!(map.drain().len(), 1);
        assert!(map.info(&id).is_none());
        assert!(map.get(&id).is_err());
    }
}

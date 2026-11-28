mod convert;
mod edit;
mod metadata;
mod structure;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::{Batch, Connection, ErrorCode, InterruptHandle, OpenFlags};
use tokio_util::sync::CancellationToken;

use self::convert::{convert_value, kind_from_declared_type};
use crate::db::driver::{DatabaseDriver, SessionId, SessionMap, session_ended};
use crate::db::edit::{ApplyResult, ChangeSet, plan_sql, texts};
use crate::db::rowquery::{Flavor, RowQuery, SqlSpec, count_from, count_sql, select_sql};
use crate::db::session_guard::{SessionFlavor, check_session_sql};
use crate::db::types::{
    ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, ObjectRef, Page, QueryOptions,
    ResultColumn, ResultSet, ServerInfo, TableStructure, TransactionInfo,
};
use crate::error::{AppError, AppResult};

pub struct SqliteDriver {
    conn: Arc<Mutex<Connection>>,
    interrupt: Arc<InterruptHandle>,
    sessions: SessionMap<()>,
}

impl SqliteDriver {
    pub fn new(config: &ConnectionConfig) -> AppResult<Self> {
        let path = config
            .file_path
            .as_deref()
            .filter(|path| !path.trim().is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| AppError::connection("choose a SQLite database file"))?;
        let conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_URI,
        )
        .map_err(AppError::connection)?;
        let interrupt = Arc::new(conn.get_interrupt_handle());
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            interrupt,
            sessions: SessionMap::default(),
        })
    }

    async fn with_conn<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Connection) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let guard = conn.lock().unwrap_or_else(PoisonError::into_inner);
            work(&guard)
        })
        .await
        .map_err(AppError::query)?
    }
}

#[async_trait]
impl DatabaseDriver for SqliteDriver {
    async fn test_connection(&self) -> AppResult<ServerInfo> {
        self.with_conn(|conn| {
            let version: String = conn
                .query_row("SELECT sqlite_version()", [], |row| row.get(0))
                .map_err(query_error)?;
            Ok(ServerInfo {
                product: "SQLite".to_owned(),
                version,
            })
        })
        .await
    }

    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        self.with_conn(metadata::list_databases).await
    }

    async fn get_tables(&self, database: &str) -> AppResult<Vec<DbObject>> {
        let database = database.to_owned();
        self.with_conn(move |conn| metadata::list_objects(conn, &database))
            .await
    }

    async fn get_columns(&self, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
        let object = object.clone();
        self.with_conn(move |conn| metadata::list_columns(conn, &object))
            .await
    }

    async fn get_structure(&self, object: &ObjectRef) -> AppResult<TableStructure> {
        let object = object.clone();
        self.with_conn(move |conn| structure::load_structure(conn, &object))
            .await
    }

    async fn execute_query(&self, sql: &str, options: &QueryOptions) -> AppResult<Vec<ResultSet>> {
        if options.cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let session = match &options.transaction_id {
            Some(id) => {
                check_session_sql(sql, self.dialect(), SessionFlavor::Sqlite)?;
                Some(self.sessions.get(id)?)
            }
            None if !self.sessions.is_empty() => return Err(locked_error()),
            None => None,
        };
        let sql = sql.to_owned();
        let max_rows = options.max_rows;
        let cancel = options.cancel.clone();
        let interrupt = Arc::clone(&self.interrupt);
        let watcher = tokio::spawn({
            let cancel = cancel.clone();
            async move {
                cancel.cancelled().await;
                interrupt.interrupt();
            }
        });
        let guard = session.clone();
        let result = self
            .with_conn(move |conn| {
                let Some(session) = guard else {
                    return run_batch(conn, &sql, max_rows, &cancel);
                };
                session.ensure_active()?;
                let result = run_batch(conn, &sql, max_rows, &cancel);
                if conn.is_autocommit() {
                    session.mark_ended();
                }
                result
            })
            .await;
        watcher.abort();
        let result = if options.cancel.is_cancelled() && result.is_err() {
            Err(AppError::cancelled())
        } else {
            result
        };
        if let (Some(session), Some(id)) = (session, &options.transaction_id) {
            if session.ensure_active().is_err() {
                self.sessions.remove(id);
            } else {
                session.record(&result, false);
            }
        }
        result
    }

    async fn fetch_rows(
        &self,
        object: &ObjectRef,
        page: Page,
        query: &RowQuery,
    ) -> AppResult<ResultSet> {
        let columns = self.query_columns(object, query).await?;
        let sql = select_sql(&sql_spec(object, &columns), page, query)?;
        let limit = usize::try_from(page.limit).unwrap_or(usize::MAX);
        let sets = self
            .with_conn(move |conn| run_batch(conn, &sql, limit, &CancellationToken::new()))
            .await?;
        sets.into_iter()
            .next()
            .ok_or_else(|| AppError::query("the query returned no result set"))
    }

    async fn preview_changes(&self, change_set: &ChangeSet) -> AppResult<Vec<String>> {
        let plan = plan_sql(self, Flavor::Sqlite, "", change_set).await?;
        Ok(texts(&plan))
    }

    async fn apply_changes(&self, change_set: &ChangeSet) -> AppResult<ApplyResult> {
        let plan = plan_sql(self, Flavor::Sqlite, "", change_set).await?;
        edit::apply(self, change_set, plan).await
    }

    async fn count_rows(&self, object: &ObjectRef, query: &RowQuery) -> AppResult<u64> {
        let columns = self.query_columns(object, query).await?;
        let sql = count_sql(&sql_spec(object, &columns), query)?;
        let sets = self
            .with_conn(move |conn| run_batch(conn, &sql, 1, &CancellationToken::new()))
            .await?;
        count_from(sets.first().and_then(|set| set.rows.first()?.first()))
    }

    async fn search_objects(&self, term: &str, limit: u32) -> AppResult<Vec<DbObject>> {
        let term = term.to_owned();
        self.with_conn(move |conn| metadata::search_objects(conn, &term, limit))
            .await
    }

    fn dialect(&self) -> &'static dyn sqlparser::dialect::Dialect {
        &sqlparser::dialect::SQLiteDialect {}
    }

    async fn begin_session(&self, _database: Option<&str>) -> AppResult<SessionId> {
        let id = self
            .sessions
            .insert_exclusive(())
            .ok_or_else(locked_error)?;
        let begun = self
            .with_conn(|conn| conn.execute_batch("BEGIN").map_err(query_error))
            .await;
        if let Err(error) = begun {
            self.sessions.remove(&id);
            return Err(error);
        }
        Ok(id)
    }

    async fn end_session(&self, id: &SessionId, commit: bool) -> AppResult<()> {
        let session = self.sessions.remove(id).ok_or_else(session_ended)?;
        self.with_conn(move |conn| {
            session.mark_ended();
            if conn.is_autocommit() {
                return Ok(());
            }
            let statement = if commit { "COMMIT" } else { "ROLLBACK" };
            conn.execute_batch(statement).map_err(query_error)
        })
        .await
    }

    fn session_info(&self, id: &SessionId) -> Option<TransactionInfo> {
        self.sessions.info(id)
    }

    async fn close(&self) {
        let drained = self.sessions.drain();
        if !drained.is_empty() {
            let _ = self
                .with_conn(move |conn| {
                    for session in &drained {
                        session.mark_ended();
                    }
                    if !conn.is_autocommit() {
                        let _ = conn.execute_batch("ROLLBACK");
                    }
                    Ok(())
                })
                .await;
        }
    }
}

fn locked_error() -> AppError {
    AppError::query("The database is locked by an open transaction in another tab")
}

pub(super) fn query_error(error: rusqlite::Error) -> AppError {
    match &error {
        rusqlite::Error::SqliteFailure(failure, Some(message)) => {
            AppError::query(format!("ERROR {}: {message}", failure.extended_code))
        }
        _ => AppError::query(error),
    }
}

fn is_interrupt(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _) if failure.code == ErrorCode::OperationInterrupted
    )
}

fn batch_error(error: rusqlite::Error) -> AppError {
    if is_interrupt(&error) {
        AppError::cancelled()
    } else {
        query_error(error)
    }
}

pub(super) fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn sql_spec<'a>(object: &'a ObjectRef, columns: &'a [ColumnInfo]) -> SqlSpec<'a> {
    SqlSpec {
        flavor: Flavor::Sqlite,
        object,
        columns,
        default_schema: "",
        default_order: &[],
    }
}

fn run_batch(
    conn: &Connection,
    sql: &str,
    max_rows: usize,
    cancel: &CancellationToken,
) -> AppResult<Vec<ResultSet>> {
    let mut sets = Vec::new();
    let mut batch = Batch::new(conn, sql);
    while let Some(mut stmt) = batch.next().map_err(batch_error)? {
        if cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let column_count = stmt.column_count();
        if column_count == 0 {
            let before = conn.total_changes();
            stmt.execute([]).map_err(batch_error)?;
            sets.push(ResultSet::affected(conn.total_changes() - before));
            continue;
        }
        let columns: Vec<ResultColumn> = stmt
            .columns()
            .map(|column| {
                let declared = column.decl_type().unwrap_or_default();
                ResultColumn {
                    name: column.name().to_owned(),
                    data_type: declared.to_owned(),
                    kind: kind_from_declared_type(declared),
                }
            })
            .collect();
        let mut rows = Vec::new();
        let mut cursor = stmt.query([]).map_err(batch_error)?;
        while let Some(row) = cursor.next().map_err(batch_error)? {
            let values = (0..column_count)
                .map(|index| row.get_ref(index).map(convert_value))
                .collect::<Result<Vec<_>, _>>()
                .map_err(batch_error)?;
            rows.push(values);
            if rows.len() > max_rows {
                break;
            }
        }
        sets.push(ResultSet::with_rows(columns, rows, max_rows));
    }
    Ok(sets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_ident_doubles_quotes() {
        assert_eq!(quote_ident("we\"ird"), "\"we\"\"ird\"");
    }

    #[test]
    fn missing_file_path_is_a_connection_error() {
        let config: ConnectionConfig = serde_json::from_value(serde_json::json!({
            "id": "1", "name": "lite", "engine": "sqlite", "host": "", "port": 0,
            "username": "", "database": null, "sslMode": "disabled",
            "trustServerCertificate": false
        }))
        .unwrap();
        assert!(matches!(
            SqliteDriver::new(&config),
            Err(AppError::Connection(_))
        ));
    }
}

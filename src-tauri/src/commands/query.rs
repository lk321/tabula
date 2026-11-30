use std::time::Instant;

use tauri::State;

use crate::db::driver::DatabaseDriver;
use crate::db::rowquery::RowQuery;
use crate::db::select_source::select_source;
use crate::db::types::{
    Capabilities, DocumentQuery, GuardWarning, ObjectRef, Page, QueryOptions, QueryOutcome,
    ResultSet,
};
use crate::error::{AppError, AppResult};
use crate::history::{HistoryEntry, HistoryStatus, HistoryStore};
use crate::state::AppState;

const MAX_ROWS_CAP: usize = 100_000;
const PAGE_LIMIT_CAP: u32 = 10_000;
const COUNT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

pub fn validate_query(sql: &str, mut options: QueryOptions) -> AppResult<QueryOptions> {
    if sql.trim().is_empty() {
        return Err(AppError::query("query is empty"));
    }
    options.max_rows = options.max_rows.clamp(1, MAX_ROWS_CAP);
    Ok(options)
}

pub fn clamp_page(mut page: Page) -> Page {
    page.limit = page.limit.clamp(1, PAGE_LIMIT_CAP);
    page
}

pub async fn execute_guarded(
    driver: &dyn DatabaseDriver,
    sql: &str,
    options: &QueryOptions,
    production: bool,
) -> AppResult<Vec<ResultSet>> {
    let warnings = driver.analyze(sql, production);
    if !warnings.is_empty() && !options.confirmed {
        return Err(AppError::guard(format!(
            "{} statement(s) need confirmation",
            warnings.len()
        )));
    }
    driver.execute_query(sql, options).await
}

pub fn rows_total(results: &[ResultSet]) -> u64 {
    results
        .iter()
        .map(|set| set.rows_affected.unwrap_or(set.rows.len() as u64))
        .sum()
}

pub struct RunRequest<'a> {
    pub connection_id: &'a str,
    pub sql: &'a str,
    pub options: &'a QueryOptions,
    pub production: bool,
}

fn history_entry(
    request: &RunRequest<'_>,
    executed_at: String,
    elapsed_ms: u64,
    result: &AppResult<Vec<ResultSet>>,
) -> Option<HistoryEntry> {
    let (status, rows, error) = match result {
        Ok(results) => (HistoryStatus::Ok, rows_total(results), None),
        Err(AppError::Guard(_)) => return None,
        Err(AppError::Cancelled(_)) => (HistoryStatus::Cancelled, 0, None),
        Err(err) => (HistoryStatus::Error, 0, Some(err.to_string())),
    };
    Some(HistoryEntry {
        id: uuid::Uuid::new_v4().to_string(),
        connection_id: request.connection_id.to_owned(),
        database: request.options.database.clone(),
        sql: request.sql.to_owned(),
        truncated: false,
        executed_at,
        elapsed_ms,
        rows,
        status,
        error,
    })
}

pub async fn run_recorded(
    driver: &dyn DatabaseDriver,
    history: &HistoryStore,
    request: &RunRequest<'_>,
) -> (AppResult<Vec<ResultSet>>, u64) {
    let executed_at = chrono::Utc::now().to_rfc3339();
    let started = Instant::now();
    let result = execute_guarded(driver, request.sql, request.options, request.production).await;
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if let Some(entry) = history_entry(request, executed_at, elapsed_ms, &result) {
        let _ = history.append(entry);
    }
    (result, elapsed_ms)
}

#[tauri::command]
pub async fn execute_query(
    state: State<'_, AppState>,
    connection_id: String,
    sql: String,
    options: QueryOptions,
) -> AppResult<QueryOutcome> {
    let options = validate_query(&sql, options)?;
    let production = state.production(&connection_id).await?;
    let driver = state.driver(&connection_id).await?;
    if let Some(id) = &options.transaction_id {
        state.touch_transaction(id).await;
    }
    let request = RunRequest {
        connection_id: &connection_id,
        sql: &sql,
        options: &options,
        production,
    };
    let (result, elapsed_ms) = {
        let _running = state.track(&options.query_id, &options.cancel);
        run_recorded(driver.as_ref(), &state.history, &request).await
    };
    let transaction = match &options.transaction_id {
        Some(id) => {
            state.touch_transaction(id).await;
            Some(state.transaction_info(id).await)
        }
        None => None,
    };
    let results = result?;
    let source = match results.as_slice() {
        [set] if !set.columns.is_empty() => select_source(&sql, driver.dialect()),
        _ => None,
    };
    Ok(QueryOutcome {
        results,
        elapsed_ms,
        transaction,
        source,
    })
}

#[tauri::command]
pub async fn check_query(
    state: State<'_, AppState>,
    connection_id: String,
    sql: String,
) -> AppResult<Vec<GuardWarning>> {
    let production = state.production(&connection_id).await?;
    let driver = state.driver(&connection_id).await?;
    Ok(driver.analyze(&sql, production))
}

#[tauri::command]
pub async fn cancel_query(state: State<'_, AppState>, query_id: String) -> AppResult<()> {
    state.cancel(&query_id);
    Ok(())
}

#[tauri::command]
pub async fn fetch_rows(
    state: State<'_, AppState>,
    connection_id: String,
    object: ObjectRef,
    page: Page,
    query: Option<RowQuery>,
) -> AppResult<ResultSet> {
    let page = clamp_page(page);
    let query = query.unwrap_or_default();
    state
        .driver(&connection_id)
        .await?
        .fetch_rows(&object, page, &query)
        .await
}

#[tauri::command]
pub async fn count_rows(
    state: State<'_, AppState>,
    connection_id: String,
    object: ObjectRef,
    query: Option<RowQuery>,
) -> AppResult<u64> {
    let query = query.unwrap_or_default();
    let driver = state.driver(&connection_id).await?;
    tokio::time::timeout(COUNT_TIMEOUT, driver.count_rows(&object, &query))
        .await
        .map_err(|_| AppError::query("counting rows timed out"))?
}

#[tauri::command]
pub async fn get_capabilities(
    state: State<'_, AppState>,
    connection_id: String,
) -> AppResult<Capabilities> {
    Ok(state.driver(&connection_id).await?.capabilities())
}

#[tauri::command]
pub async fn fetch_documents(
    state: State<'_, AppState>,
    connection_id: String,
    object: ObjectRef,
    spec: DocumentQuery,
    page: Page,
) -> AppResult<ResultSet> {
    let page = clamp_page(page);
    state
        .driver(&connection_id)
        .await?
        .fetch_documents(&object, &spec, page)
        .await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use sqlparser::dialect::{Dialect, MySqlDialect};

    use super::*;
    use crate::db::types::{ColumnInfo, DatabaseInfo, DbObject, ServerInfo, TableStructure};

    struct CountingDriver {
        calls: AtomicUsize,
        failure: Option<fn() -> AppError>,
    }

    impl CountingDriver {
        fn new() -> Self {
            Self {
                calls: AtomicUsize::new(0),
                failure: None,
            }
        }

        fn failing(failure: fn() -> AppError) -> Self {
            Self {
                calls: AtomicUsize::new(0),
                failure: Some(failure),
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl DatabaseDriver for CountingDriver {
        async fn test_connection(&self) -> AppResult<ServerInfo> {
            Err(AppError::query("unused"))
        }

        async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
            Ok(Vec::new())
        }

        async fn get_tables(&self, _database: &str) -> AppResult<Vec<DbObject>> {
            Ok(Vec::new())
        }

        async fn get_columns(&self, _object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
            Ok(Vec::new())
        }

        async fn get_structure(&self, _object: &ObjectRef) -> AppResult<TableStructure> {
            Err(AppError::query("unused"))
        }

        async fn execute_query(
            &self,
            _sql: &str,
            _options: &QueryOptions,
        ) -> AppResult<Vec<ResultSet>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            match self.failure {
                Some(failure) => Err(failure()),
                None => Ok(vec![ResultSet::affected(7)]),
            }
        }

        async fn fetch_rows(
            &self,
            _object: &ObjectRef,
            _page: Page,
            _query: &RowQuery,
        ) -> AppResult<ResultSet> {
            Ok(ResultSet::affected(0))
        }

        async fn search_objects(&self, _term: &str, _limit: u32) -> AppResult<Vec<DbObject>> {
            Ok(Vec::new())
        }

        fn dialect(&self) -> &'static dyn Dialect {
            &MySqlDialect {}
        }

        async fn close(&self) {}
    }

    fn confirmed(confirmed: bool) -> QueryOptions {
        QueryOptions {
            max_rows: 10,
            confirmed,
            ..QueryOptions::default()
        }
    }

    #[tokio::test]
    async fn dangerous_sql_without_confirmation_never_reaches_the_driver() {
        let driver = CountingDriver::new();
        let result = execute_guarded(&driver, "DELETE FROM t", &confirmed(false), false).await;
        assert!(matches!(result, Err(AppError::Guard(_))));
        assert_eq!(driver.calls(), 0);
    }

    #[tokio::test]
    async fn production_write_without_confirmation_never_reaches_the_driver() {
        let driver = CountingDriver::new();
        let sql = "INSERT INTO t VALUES (1)";
        let result = execute_guarded(&driver, sql, &confirmed(false), true).await;
        assert!(matches!(result, Err(AppError::Guard(_))));
        assert_eq!(driver.calls(), 0);
    }

    #[tokio::test]
    async fn confirmed_dangerous_sql_runs_once() {
        let driver = CountingDriver::new();
        let result = execute_guarded(&driver, "DELETE FROM t", &confirmed(true), false).await;
        assert!(result.is_ok());
        assert_eq!(driver.calls(), 1);
    }

    #[tokio::test]
    async fn safe_sql_runs_without_confirmation() {
        let driver = CountingDriver::new();
        let result = execute_guarded(&driver, "SELECT 1", &confirmed(false), true).await;
        assert!(result.is_ok());
        assert_eq!(driver.calls(), 1);
    }

    fn history_store() -> (tempfile::TempDir, HistoryStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::new(dir.path().join("history"));
        (dir, store)
    }

    async fn run(
        driver: &CountingDriver,
        history: &HistoryStore,
        sql: &str,
        confirmed: bool,
    ) -> AppResult<Vec<ResultSet>> {
        let options = QueryOptions {
            database: Some("shop".to_owned()),
            max_rows: 10,
            confirmed,
            ..QueryOptions::default()
        };
        let request = RunRequest {
            connection_id: "c1",
            sql,
            options: &options,
            production: false,
        };
        run_recorded(driver, history, &request).await.0
    }

    #[tokio::test]
    async fn successful_run_is_recorded_with_rows_and_database() {
        let (_dir, history) = history_store();
        let driver = CountingDriver::new();
        run(&driver, &history, "SELECT 1", false).await.unwrap();
        let entries = history.list("c1", None, None).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].status, HistoryStatus::Ok);
        assert_eq!(entries[0].rows, 7);
        assert_eq!(entries[0].database.as_deref(), Some("shop"));
        assert_eq!(entries[0].sql, "SELECT 1");
        assert!(entries[0].error.is_none());
    }

    #[tokio::test]
    async fn guard_rejected_run_is_not_recorded() {
        let (_dir, history) = history_store();
        let driver = CountingDriver::new();
        let result = run(&driver, &history, "DELETE FROM t", false).await;
        assert!(matches!(result, Err(AppError::Guard(_))));
        assert_eq!(driver.calls(), 0);
        assert_eq!(history.list("c1", None, None).unwrap(), Vec::new());
    }

    #[tokio::test]
    async fn confirmed_dangerous_run_is_recorded() {
        let (_dir, history) = history_store();
        let driver = CountingDriver::new();
        run(&driver, &history, "DELETE FROM t", true).await.unwrap();
        assert_eq!(history.list("c1", None, None).unwrap().len(), 1);
    }

    #[tokio::test]
    async fn cancelled_run_is_recorded_as_cancelled() {
        let (_dir, history) = history_store();
        let driver = CountingDriver::failing(AppError::cancelled);
        let result = run(&driver, &history, "SELECT 1", false).await;
        assert!(matches!(result, Err(AppError::Cancelled(_))));
        let entries = history.list("c1", None, None).unwrap();
        assert_eq!(entries[0].status, HistoryStatus::Cancelled);
        assert!(entries[0].error.is_none());
    }

    #[tokio::test]
    async fn failed_run_is_recorded_as_error_with_message() {
        let (_dir, history) = history_store();
        let driver = CountingDriver::failing(|| AppError::query("syntax error near x"));
        assert!(run(&driver, &history, "SELEC 1", false).await.is_err());
        let entries = history.list("c1", None, None).unwrap();
        assert_eq!(entries[0].status, HistoryStatus::Error);
        assert_eq!(entries[0].error.as_deref(), Some("syntax error near x"));
    }

    #[tokio::test]
    async fn history_write_failure_does_not_fail_the_query() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("blocked");
        std::fs::write(&blocker, "x").unwrap();
        let history = HistoryStore::new(blocker.join("history"));
        let driver = CountingDriver::new();
        let result = run(&driver, &history, "SELECT 1", false).await;
        assert!(result.is_ok());
        assert_eq!(driver.calls(), 1);
    }

    #[test]
    fn rows_total_sums_rows_and_affected() {
        let with_rows =
            ResultSet::with_rows(Vec::new(), vec![vec![crate::db::value::Value::Null]; 3], 10);
        let sets = [with_rows, ResultSet::affected(4)];
        assert_eq!(rows_total(&sets), 7);
        assert_eq!(rows_total(&[]), 0);
    }

    fn options(max_rows: usize) -> QueryOptions {
        QueryOptions {
            database: None,
            max_rows,
            ..QueryOptions::default()
        }
    }

    #[test]
    fn rejects_blank_sql() {
        assert!(validate_query("", options(10)).is_err());
        assert!(validate_query(" \n\t ", options(10)).is_err());
    }

    #[test]
    fn clamps_max_rows() {
        assert_eq!(validate_query("select 1", options(0)).unwrap().max_rows, 1);
        assert_eq!(
            validate_query("select 1", options(5_000_000))
                .unwrap()
                .max_rows,
            100_000
        );
        assert_eq!(
            validate_query("select 1", options(500)).unwrap().max_rows,
            500
        );
    }

    #[test]
    fn clamps_page_limit() {
        assert_eq!(
            clamp_page(Page {
                offset: 0,
                limit: 0
            })
            .limit,
            1
        );
        assert_eq!(
            clamp_page(Page {
                offset: 5,
                limit: 99_999
            })
            .limit,
            10_000
        );
        assert_eq!(
            clamp_page(Page {
                offset: 5,
                limit: 200
            })
            .offset,
            5
        );
    }
}

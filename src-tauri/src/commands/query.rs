use std::time::Instant;

use tauri::State;

use crate::db::driver::DatabaseDriver;
use crate::db::types::{GuardWarning, ObjectRef, Page, QueryOptions, QueryOutcome, ResultSet};
use crate::error::{AppError, AppResult};
use crate::guard;
use crate::state::AppState;

const MAX_ROWS_CAP: usize = 100_000;
const PAGE_LIMIT_CAP: u32 = 10_000;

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
    let warnings = guard::analyze(sql, driver.dialect(), production);
    if !warnings.is_empty() && !options.confirmed {
        return Err(AppError::guard(format!(
            "{} statement(s) need confirmation",
            warnings.len()
        )));
    }
    driver.execute_query(sql, options).await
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
    let started = Instant::now();
    let results = {
        let _running = state.track(&options.query_id, &options.cancel);
        execute_guarded(driver.as_ref(), &sql, &options, production).await?
    };
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(QueryOutcome {
        results,
        elapsed_ms,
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
    Ok(guard::analyze(&sql, driver.dialect(), production))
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
) -> AppResult<ResultSet> {
    let page = clamp_page(page);
    state
        .driver(&connection_id)
        .await?
        .fetch_rows(&object, page)
        .await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use sqlparser::dialect::{Dialect, MySqlDialect};

    use super::*;
    use crate::db::types::{ColumnInfo, DatabaseInfo, DbObject, ServerInfo};

    struct CountingDriver {
        calls: AtomicUsize,
    }

    impl CountingDriver {
        fn new() -> Self {
            Self {
                calls: AtomicUsize::new(0),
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

        async fn execute_query(
            &self,
            _sql: &str,
            _options: &QueryOptions,
        ) -> AppResult<Vec<ResultSet>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        }

        async fn fetch_rows(&self, _object: &ObjectRef, _page: Page) -> AppResult<ResultSet> {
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

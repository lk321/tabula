use std::time::Instant;

use tauri::State;

use crate::db::types::{ObjectRef, Page, QueryOptions, QueryOutcome, ResultSet};
use crate::error::{AppError, AppResult};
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

#[tauri::command]
pub async fn execute_query(
    state: State<'_, AppState>,
    connection_id: String,
    sql: String,
    options: QueryOptions,
) -> AppResult<QueryOutcome> {
    let options = validate_query(&sql, options)?;
    let driver = state.driver(&connection_id).await?;
    let started = Instant::now();
    let results = driver.execute_query(&sql, &options).await?;
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(QueryOutcome {
        results,
        elapsed_ms,
    })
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
    use super::*;

    fn options(max_rows: usize) -> QueryOptions {
        QueryOptions {
            database: None,
            max_rows,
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

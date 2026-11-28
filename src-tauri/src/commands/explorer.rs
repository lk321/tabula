use tauri::State;

use crate::db::types::{ColumnInfo, DatabaseInfo, DbObject, ObjectRef, TableStructure};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

const SEARCH_TERM_MAX_CHARS: usize = 128;
const SEARCH_LIMIT_CAP: u32 = 200;

pub fn validate_search(term: &str, limit: u32) -> AppResult<(String, u32)> {
    let term = term.trim();
    if term.is_empty() {
        return Err(AppError::query("search term is empty"));
    }
    if term.chars().count() > SEARCH_TERM_MAX_CHARS {
        return Err(AppError::query("search term is too long"));
    }
    Ok((term.to_owned(), limit.clamp(1, SEARCH_LIMIT_CAP)))
}

#[tauri::command]
pub async fn search_objects(
    state: State<'_, AppState>,
    connection_id: String,
    term: String,
    limit: u32,
) -> AppResult<Vec<DbObject>> {
    let (term, limit) = validate_search(&term, limit)?;
    state
        .driver(&connection_id)
        .await?
        .search_objects(&term, limit)
        .await
}

#[tauri::command]
pub async fn get_databases(
    state: State<'_, AppState>,
    connection_id: String,
) -> AppResult<Vec<DatabaseInfo>> {
    state.driver(&connection_id).await?.get_databases().await
}

#[tauri::command]
pub async fn get_tables(
    state: State<'_, AppState>,
    connection_id: String,
    database: String,
) -> AppResult<Vec<DbObject>> {
    state
        .driver(&connection_id)
        .await?
        .get_tables(&database)
        .await
}

#[tauri::command]
pub async fn get_structure(
    state: State<'_, AppState>,
    connection_id: String,
    object: ObjectRef,
) -> AppResult<TableStructure> {
    state
        .driver(&connection_id)
        .await?
        .get_structure(&object)
        .await
}

#[tauri::command]
pub async fn get_columns(
    state: State<'_, AppState>,
    connection_id: String,
    object: ObjectRef,
) -> AppResult<Vec<ColumnInfo>> {
    state
        .driver(&connection_id)
        .await?
        .get_columns(&object)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_and_oversized_terms() {
        assert!(validate_search("", 10).is_err());
        assert!(validate_search("   ", 10).is_err());
        assert!(validate_search(&"a".repeat(129), 10).is_err());
        assert!(validate_search(&"a".repeat(128), 10).is_ok());
    }

    #[test]
    fn trims_term_and_clamps_limit() {
        assert_eq!(validate_search("  users ", 0).unwrap(), ("users".into(), 1));
        assert_eq!(validate_search("users", 5000).unwrap().1, 200);
        assert_eq!(validate_search("users", 50).unwrap().1, 50);
    }
}

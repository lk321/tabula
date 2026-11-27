use tauri::State;

use crate::db::types::{ColumnInfo, DatabaseInfo, DbObject, ObjectRef};
use crate::error::AppResult;
use crate::state::AppState;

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

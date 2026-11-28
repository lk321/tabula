use tauri::State;

use crate::db::types::TransactionInfo;
use crate::error::AppResult;
use crate::state::AppState;

#[tauri::command]
pub async fn begin_transaction(
    state: State<'_, AppState>,
    connection_id: String,
    database: Option<String>,
) -> AppResult<TransactionInfo> {
    state
        .begin_transaction(&connection_id, database.as_deref())
        .await
}

#[tauri::command]
pub async fn commit_transaction(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<TransactionInfo> {
    state.end_transaction(&id, true).await
}

#[tauri::command]
pub async fn rollback_transaction(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<TransactionInfo> {
    state.end_transaction(&id, false).await
}

#[tauri::command]
pub async fn transaction_status(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<TransactionInfo> {
    Ok(state.transaction_info(&id).await)
}

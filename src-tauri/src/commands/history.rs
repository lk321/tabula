use tauri::State;

use crate::error::AppResult;
use crate::history::HistoryEntry;
use crate::state::AppState;

#[tauri::command]
pub async fn list_history(
    state: State<'_, AppState>,
    connection_id: String,
    term: Option<String>,
    limit: Option<u32>,
) -> AppResult<Vec<HistoryEntry>> {
    state.history.list(&connection_id, term.as_deref(), limit)
}

#[tauri::command]
pub async fn clear_history(state: State<'_, AppState>, connection_id: String) -> AppResult<()> {
    state.history.clear(&connection_id)
}

use tauri::State;

use crate::error::AppResult;
use crate::saved_queries::{SavedQuery, SavedQueryInput};
use crate::state::AppState;

#[tauri::command]
pub async fn list_saved_queries(state: State<'_, AppState>) -> AppResult<Vec<SavedQuery>> {
    state.saved.lock().await.load()
}

#[tauri::command]
pub async fn save_saved_query(
    state: State<'_, AppState>,
    input: SavedQueryInput,
) -> AppResult<SavedQuery> {
    let connections = state.store.lock().await;
    state.saved.lock().await.upsert(input, &connections)
}

#[tauri::command]
pub async fn delete_saved_query(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.saved.lock().await.delete(&id)
}

use serde_json::Value;
use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;

#[tauri::command]
pub async fn load_session(state: State<'_, AppState>) -> AppResult<Option<Value>> {
    Ok(state.session.load())
}

#[tauri::command]
pub async fn save_session(state: State<'_, AppState>, session: Value) -> AppResult<()> {
    state.session.save(&session)
}

use tauri::State;

use crate::db::driver::create_driver;
use crate::db::types::{ConnectionConfig, ServerInfo};
use crate::error::AppResult;
use crate::state::AppState;
use crate::storage;

#[tauri::command]
pub async fn list_connections(state: State<'_, AppState>) -> AppResult<Vec<ConnectionConfig>> {
    state.store.lock().await.load()
}

#[tauri::command]
pub async fn save_connection(
    state: State<'_, AppState>,
    input: ConnectionConfig,
) -> AppResult<ConnectionConfig> {
    let password = input.password.clone();
    let saved = state.store.lock().await.upsert(input)?;
    match password.as_deref() {
        None => {}
        Some("") => storage::delete_password(&state.keyring_service, &saved.id)?,
        Some(p) => storage::set_password(&state.keyring_service, &saved.id, p)?,
    }
    state.evict(&saved.id).await;
    Ok(ConnectionConfig {
        password: None,
        ..saved
    })
}

#[tauri::command]
pub async fn delete_connection(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.store.lock().await.delete(&id)?;
    state.evict(&id).await;
    storage::delete_password(&state.keyring_service, &id)?;
    state.saved.lock().await.delete_for_connection(&id)?;
    state.history.delete_for_connection(&id)
}

#[tauri::command]
pub async fn test_connection(
    state: State<'_, AppState>,
    mut input: ConnectionConfig,
) -> AppResult<ServerInfo> {
    if input.password.is_none() && !input.id.is_empty() {
        input.password = storage::get_password(&state.keyring_service, &input.id)?;
    }
    let driver = create_driver(input)?;
    let result = driver.test_connection().await;
    driver.close().await;
    result
}

#[tauri::command]
pub async fn disconnect(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.evict(&id).await;
    Ok(())
}

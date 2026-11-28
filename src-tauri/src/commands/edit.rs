use tauri::State;

use crate::db::driver::DatabaseDriver;
use crate::db::edit::{ApplyResult, ChangeSet, check_size, summarize, summary_text};
use crate::db::types::ObjectRef;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub async fn apply_guarded(
    driver: &dyn DatabaseDriver,
    change_set: &ChangeSet,
    production: bool,
    confirmed: bool,
) -> AppResult<ApplyResult> {
    check_size(change_set)?;
    if production && !confirmed {
        return Err(AppError::guard(format!(
            "Production connection: {} need confirmation",
            summary_text(summarize(change_set))
        )));
    }
    driver.apply_changes(change_set).await
}

#[tauri::command]
pub async fn preview_changes(
    state: State<'_, AppState>,
    connection_id: String,
    change_set: ChangeSet,
) -> AppResult<Vec<String>> {
    check_size(&change_set)?;
    state
        .driver(&connection_id)
        .await?
        .preview_changes(&change_set)
        .await
}

#[tauri::command]
pub async fn apply_changes(
    state: State<'_, AppState>,
    connection_id: String,
    change_set: ChangeSet,
    confirmed: bool,
) -> AppResult<ApplyResult> {
    let production = state.production(&connection_id).await?;
    let driver = state.driver(&connection_id).await?;
    apply_guarded(driver.as_ref(), &change_set, production, confirmed).await
}

#[tauri::command]
pub async fn get_document_text(
    state: State<'_, AppState>,
    connection_id: String,
    object: ObjectRef,
    id_json: String,
) -> AppResult<String> {
    state
        .driver(&connection_id)
        .await?
        .document_text(&object, &id_json)
        .await
}

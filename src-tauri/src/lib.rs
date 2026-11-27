pub mod commands;
pub mod db;
pub mod error;
pub mod guard;
pub mod state;
pub mod storage;

use tauri::Manager;

use commands::{connections, explorer, query};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            std::fs::create_dir_all(&dir)?;
            let service = app.config().identifier.clone();
            app.manage(state::AppState::new(
                storage::ConnectionStore::new(dir),
                service,
            ));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            connections::list_connections,
            connections::save_connection,
            connections::delete_connection,
            connections::test_connection,
            connections::disconnect,
            explorer::get_databases,
            explorer::get_tables,
            explorer::get_columns,
            explorer::search_objects,
            query::execute_query,
            query::fetch_rows,
            query::check_query,
            query::cancel_query,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

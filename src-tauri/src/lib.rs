pub mod commands;
pub mod db;
pub mod error;
pub mod guard;
pub mod history;
pub mod saved_queries;
pub mod session;
pub mod ssh;
pub mod state;
pub mod storage;

use tauri::Manager;

use commands::{connections, edit, explorer, export, query, saved, transactions};

pub fn install_crypto_provider() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

fn updater_pubkey_configured(config: &tauri::Config) -> bool {
    config
        .plugins
        .0
        .get("updater")
        .and_then(|value| value.get("pubkey"))
        .and_then(serde_json::Value::as_str)
        .is_some_and(|key| !key.trim().is_empty())
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn updater_configured(app: tauri::AppHandle) -> bool {
    updater_pubkey_configured(app.config())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_crypto_provider();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            if updater_pubkey_configured(app.config()) {
                app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            let dir = app.path().app_config_dir()?;
            std::fs::create_dir_all(&dir)?;
            let service = app.config().identifier.clone();
            app.manage(state::AppState::new(
                storage::ConnectionStore::new(dir.clone()),
                saved_queries::SavedQueryStore::new(dir.clone()),
                history::HistoryStore::new(dir.join("history")),
                session::SessionStore::new(dir.clone()),
                ssh::KnownHosts::new(dir.clone()),
                service,
            ));
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
                loop {
                    tick.tick().await;
                    handle
                        .state::<state::AppState>()
                        .reap_idle(state::SESSION_IDLE_LIMIT)
                        .await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            updater_configured,
            connections::list_connections,
            connections::save_connection,
            connections::delete_connection,
            connections::test_connection,
            connections::disconnect,
            connections::trust_host_key,
            connections::list_known_hosts,
            connections::remove_known_host,
            explorer::get_databases,
            explorer::get_tables,
            explorer::get_columns,
            explorer::get_structure,
            explorer::search_objects,
            query::execute_query,
            query::fetch_rows,
            query::count_rows,
            query::fetch_documents,
            query::get_capabilities,
            query::check_query,
            query::cancel_query,
            edit::preview_changes,
            edit::apply_changes,
            edit::get_document_text,
            saved::list_saved_queries,
            saved::save_saved_query,
            saved::delete_saved_query,
            commands::history::list_history,
            commands::history::clear_history,
            commands::session::load_session,
            commands::session::save_session,
            export::save_export,
            transactions::begin_transaction,
            transactions::commit_transaction,
            transactions::rollback_transaction,
            transactions::transaction_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_provider_is_installed_once_and_tls_configs_build() {
        super::install_crypto_provider();
        super::install_crypto_provider();
        let roots = rustls::RootCertStore::empty();
        let _config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        assert!(rustls::crypto::CryptoProvider::get_default().is_some());
    }
}

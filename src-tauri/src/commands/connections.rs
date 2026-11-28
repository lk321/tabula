use tauri::State;

use crate::db::driver::create_driver;
use crate::db::types::{ConnectionConfig, ServerInfo, SshAuth, SshConfig};
use crate::error::AppResult;
use crate::ssh::KnownHost;
use crate::state::AppState;
use crate::storage;

#[tauri::command]
pub async fn list_connections(state: State<'_, AppState>) -> AppResult<Vec<ConnectionConfig>> {
    state.store.lock().await.load()
}

fn apply_secret(service: &str, account: &str, secret: Option<&str>) -> AppResult<()> {
    match secret {
        None => Ok(()),
        Some("") => storage::delete_password(service, account),
        Some(value) => storage::set_password(service, account, value),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SecretAction {
    Keep,
    Delete,
    Set(String),
}

fn ssh_secret_action(ssh: Option<&SshConfig>, secret: Option<&str>) -> SecretAction {
    match (ssh, secret) {
        (None, _) | (Some(_), Some("")) => SecretAction::Delete,
        (Some(config), _) if config.auth == SshAuth::Agent => SecretAction::Delete,
        (Some(_), None) => SecretAction::Keep,
        (Some(_), Some(value)) => SecretAction::Set(value.to_owned()),
    }
}

#[tauri::command]
pub async fn save_connection(
    state: State<'_, AppState>,
    input: ConnectionConfig,
) -> AppResult<ConnectionConfig> {
    let password = input.password.clone();
    let ssh_secret = input.ssh_secret.clone();
    let saved = state.store.lock().await.upsert(input)?;
    apply_secret(&state.keyring_service, &saved.id, password.as_deref())?;
    let ssh_account = storage::ssh_account(&saved.id);
    match ssh_secret_action(saved.ssh.as_ref(), ssh_secret.as_deref()) {
        SecretAction::Keep => {}
        SecretAction::Delete => storage::delete_password(&state.keyring_service, &ssh_account)?,
        SecretAction::Set(value) => {
            storage::set_password(&state.keyring_service, &ssh_account, &value)?;
        }
    }
    state.evict(&saved.id).await;
    Ok(ConnectionConfig {
        password: None,
        ssh_secret: None,
        ..saved
    })
}

#[tauri::command]
pub async fn delete_connection(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.store.lock().await.delete(&id)?;
    state.evict(&id).await;
    storage::delete_password(&state.keyring_service, &id)?;
    storage::delete_password(&state.keyring_service, &storage::ssh_account(&id))?;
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
    if input.ssh_secret.is_none() && !input.id.is_empty() {
        input.ssh_secret =
            storage::get_password(&state.keyring_service, &storage::ssh_account(&input.id))?;
    }
    let tunnel = state.open_tunnel(&mut input).await?;
    let result = match create_driver(input) {
        Ok(driver) => {
            let result = driver.test_connection().await;
            driver.close().await;
            result
        }
        Err(error) => Err(error),
    };
    if let Some(tunnel) = tunnel {
        tunnel.close().await;
    }
    result
}

#[tauri::command]
pub async fn disconnect(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.evict(&id).await;
    Ok(())
}

#[tauri::command]
pub async fn trust_host_key(
    state: State<'_, AppState>,
    host: String,
    port: u16,
    fingerprint: String,
) -> AppResult<()> {
    state.known_hosts.trust(&host, port, &fingerprint)
}

#[tauri::command]
pub async fn list_known_hosts(state: State<'_, AppState>) -> AppResult<Vec<KnownHost>> {
    state.known_hosts.list()
}

#[tauri::command]
pub async fn remove_known_host(
    state: State<'_, AppState>,
    host: String,
    port: u16,
) -> AppResult<()> {
    state.known_hosts.remove(&host, port)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ssh(auth: SshAuth) -> SshConfig {
        SshConfig {
            host: "h".to_owned(),
            port: 22,
            username: "u".to_owned(),
            auth,
            key_path: None,
        }
    }

    #[test]
    fn disabled_ssh_or_agent_auth_deletes_the_secret() {
        assert_eq!(ssh_secret_action(None, None), SecretAction::Delete);
        assert_eq!(ssh_secret_action(None, Some("x")), SecretAction::Delete);
        let agent = ssh(SshAuth::Agent);
        assert_eq!(ssh_secret_action(Some(&agent), None), SecretAction::Delete);
        assert_eq!(
            ssh_secret_action(Some(&agent), Some("x")),
            SecretAction::Delete
        );
    }

    #[test]
    fn password_and_key_auth_keep_set_or_clear() {
        for auth in [SshAuth::Password, SshAuth::Key] {
            let config = ssh(auth);
            assert_eq!(ssh_secret_action(Some(&config), None), SecretAction::Keep);
            assert_eq!(
                ssh_secret_action(Some(&config), Some("")),
                SecretAction::Delete
            );
            assert_eq!(
                ssh_secret_action(Some(&config), Some("s")),
                SecretAction::Set("s".to_owned())
            );
        }
    }
}

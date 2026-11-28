use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex as StdMutex, MutexGuard, PoisonError};

use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::db::driver::{SharedDriver, create_driver};
use crate::db::types::{ConnectionConfig, Engine};
use crate::error::{AppError, AppResult};
use crate::history::HistoryStore;
use crate::saved_queries::SavedQueryStore;
use crate::session::SessionStore;
use crate::ssh::{KnownHosts, Tunnel};
use crate::storage::{self, ConnectionStore};

type RunningMap = HashMap<String, (u64, CancellationToken)>;

struct LiveConnection {
    driver: SharedDriver,
    tunnel: Option<Tunnel>,
}

impl LiveConnection {
    async fn close(self) {
        self.driver.close().await;
        if let Some(tunnel) = self.tunnel {
            tunnel.close().await;
        }
    }
}

pub struct AppState {
    pub store: Mutex<ConnectionStore>,
    pub saved: Mutex<SavedQueryStore>,
    pub history: HistoryStore,
    pub session: SessionStore,
    drivers: Mutex<HashMap<String, LiveConnection>>,
    pub known_hosts: Arc<KnownHosts>,
    pub running: StdMutex<RunningMap>,
    next_ticket: AtomicU64,
    pub keyring_service: String,
}

impl AppState {
    pub fn new(
        store: ConnectionStore,
        saved: SavedQueryStore,
        history: HistoryStore,
        session: SessionStore,
        known_hosts: KnownHosts,
        keyring_service: String,
    ) -> Self {
        Self {
            store: Mutex::new(store),
            saved: Mutex::new(saved),
            history,
            session,
            drivers: Mutex::new(HashMap::new()),
            known_hosts: Arc::new(known_hosts),
            running: StdMutex::new(HashMap::new()),
            next_ticket: AtomicU64::new(0),
            keyring_service,
        }
    }

    pub async fn driver(&self, id: &str) -> AppResult<SharedDriver> {
        if let Some(live) = self.drivers.lock().await.get(id) {
            return Ok(live.driver.clone());
        }
        let found = self.store.lock().await.get(id)?;
        let mut config = found.ok_or_else(|| AppError::not_found(format!("connection {id}")))?;
        config.password = storage::get_password(&self.keyring_service, id)?;
        config.ssh_secret =
            storage::get_password(&self.keyring_service, &storage::ssh_account(id))?;
        let tunnel = self.open_tunnel(&mut config).await?;
        let driver = create_driver(config)?;
        let mut drivers = self.drivers.lock().await;
        if let Some(existing) = drivers.get(id) {
            let winner = existing.driver.clone();
            drop(drivers);
            LiveConnection { driver, tunnel }.close().await;
            return Ok(winner);
        }
        drivers.insert(
            id.to_string(),
            LiveConnection {
                driver: driver.clone(),
                tunnel,
            },
        );
        Ok(driver)
    }

    pub async fn local_port(&self, id: &str) -> Option<u16> {
        let drivers = self.drivers.lock().await;
        drivers.get(id)?.tunnel.as_ref().map(Tunnel::local_port)
    }

    pub async fn open_tunnel(&self, config: &mut ConnectionConfig) -> AppResult<Option<Tunnel>> {
        config.local_port = None;
        let Some(ssh) = config
            .ssh
            .clone()
            .filter(|_| config.engine != Engine::Sqlite)
        else {
            return Ok(None);
        };
        if config.host.trim().is_empty() {
            return Err(AppError::connection(
                "SSH tunnels need a target host and port; use the Fields mode",
            ));
        }
        if config.host.contains('\\') {
            return Err(AppError::connection(
                "SSH tunnels do not support named SQL Server instances; use host and port",
            ));
        }
        let tunnel = Tunnel::open(
            &ssh,
            config.ssh_secret.as_deref(),
            &config.host,
            config.port,
            Arc::clone(&self.known_hosts),
        )
        .await?;
        config.local_port = Some(tunnel.local_port());
        Ok(Some(tunnel))
    }

    pub async fn production(&self, id: &str) -> AppResult<bool> {
        let found = self.store.lock().await.get(id)?;
        found
            .map(|config| config.production)
            .ok_or_else(|| AppError::not_found(format!("connection {id}")))
    }

    fn running_lock(&self) -> MutexGuard<'_, RunningMap> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn track(&self, query_id: &str, token: &CancellationToken) -> RunningGuard<'_> {
        let ticket = self.next_ticket.fetch_add(1, Ordering::Relaxed);
        if !query_id.is_empty() {
            self.running_lock()
                .insert(query_id.to_owned(), (ticket, token.clone()));
        }
        RunningGuard {
            state: self,
            query_id: query_id.to_owned(),
            ticket,
        }
    }

    pub fn cancel(&self, query_id: &str) -> bool {
        let token = self
            .running_lock()
            .get(query_id)
            .map(|(_, token)| token.clone());
        token.is_some_and(|token| {
            token.cancel();
            true
        })
    }

    pub async fn evict(&self, id: &str) {
        let removed = self.drivers.lock().await.remove(id);
        if let Some(live) = removed {
            live.close().await;
        }
    }
}

pub struct RunningGuard<'a> {
    state: &'a AppState,
    query_id: String,
    ticket: u64,
}

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        let mut running = self.state.running_lock();
        if running
            .get(&self.query_id)
            .is_some_and(|(ticket, _)| *ticket == self.ticket)
        {
            running.remove(&self.query_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> (AppState, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = ConnectionStore::new(dir.path().to_path_buf());
        let saved = SavedQueryStore::new(dir.path().to_path_buf());
        let history = HistoryStore::new(dir.path().join("history"));
        let session = SessionStore::new(dir.path().to_path_buf());
        let hosts = KnownHosts::new(dir.path().to_path_buf());
        (
            AppState::new(store, saved, history, session, hosts, "test".to_owned()),
            dir,
        )
    }

    #[test]
    fn cancel_of_unknown_id_is_harmless() {
        let (state, _dir) = state();
        assert!(!state.cancel("missing"));
    }

    #[test]
    fn cancel_triggers_registered_token() {
        let (state, _dir) = state();
        let token = CancellationToken::new();
        let _guard = state.track("q1", &token);
        assert!(state.cancel("q1"));
        assert!(token.is_cancelled());
    }

    #[test]
    fn guard_removes_entry_on_drop() {
        let (state, _dir) = state();
        let token = CancellationToken::new();
        {
            let _guard = state.track("q1", &token);
            assert_eq!(state.running_lock().len(), 1);
        }
        assert!(state.running_lock().is_empty());
        assert!(!state.cancel("q1"));
    }

    #[test]
    fn guard_removes_entry_after_error_path() {
        let (state, _dir) = state();
        let token = CancellationToken::new();
        let run = || -> Result<(), String> {
            let _guard = state.track("q2", &token);
            Err("boom".to_owned())
        };
        assert!(run().is_err());
        assert!(state.running_lock().is_empty());
    }

    #[test]
    fn older_guard_does_not_remove_a_reused_entry() {
        let (state, _dir) = state();
        let old = CancellationToken::new();
        let new = CancellationToken::new();
        let first = state.track("q1", &old);
        let _second = state.track("q1", &new);
        drop(first);
        assert!(state.cancel("q1"));
        assert!(new.is_cancelled());
        assert!(!old.is_cancelled());
    }

    #[test]
    fn empty_query_id_is_not_registered() {
        let (state, _dir) = state();
        let token = CancellationToken::new();
        let _guard = state.track("", &token);
        assert!(state.running_lock().is_empty());
    }
}

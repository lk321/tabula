use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex as StdMutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::db::driver::{SharedDriver, create_driver};
use crate::db::types::{ConnectionConfig, Engine, TransactionInfo};
use crate::error::{AppError, AppResult};
use crate::history::HistoryStore;
use crate::saved_queries::SavedQueryStore;
use crate::session::SessionStore;
use crate::ssh::{KnownHosts, Tunnel};
use crate::storage::{self, ConnectionStore};

type RunningMap = HashMap<String, (u64, CancellationToken)>;

pub const SESSION_IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);

struct SessionEntry {
    connection_id: String,
    touched: Instant,
}

#[derive(Default)]
pub struct SessionRegistry {
    entries: HashMap<String, SessionEntry>,
}

impl SessionRegistry {
    pub fn register(&mut self, id: &str, connection_id: &str, now: Instant) {
        self.entries.insert(
            id.to_owned(),
            SessionEntry {
                connection_id: connection_id.to_owned(),
                touched: now,
            },
        );
    }

    pub fn touch(&mut self, id: &str, now: Instant) -> Option<String> {
        let entry = self.entries.get_mut(id)?;
        entry.touched = now;
        Some(entry.connection_id.clone())
    }

    pub fn connection_of(&self, id: &str) -> Option<String> {
        self.entries
            .get(id)
            .map(|entry| entry.connection_id.clone())
    }

    pub fn remove(&mut self, id: &str) -> Option<String> {
        self.entries.remove(id).map(|entry| entry.connection_id)
    }

    pub fn take_connection(&mut self, connection_id: &str) -> Vec<String> {
        let ids: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.connection_id == connection_id)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            self.entries.remove(id);
        }
        ids
    }

    pub fn take_expired(&mut self, now: Instant, limit: Duration) -> Vec<(String, String)> {
        let expired: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, entry)| now.duration_since(entry.touched) > limit)
            .map(|(id, _)| id.clone())
            .collect();
        expired
            .into_iter()
            .filter_map(|id| {
                let connection_id = self.entries.remove(&id)?.connection_id;
                Some((id, connection_id))
            })
            .collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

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
    sessions: StdMutex<SessionRegistry>,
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
            sessions: StdMutex::new(SessionRegistry::default()),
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

    fn sessions_lock(&self) -> MutexGuard<'_, SessionRegistry> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn live_driver(&self, id: &str) -> Option<SharedDriver> {
        self.drivers
            .lock()
            .await
            .get(id)
            .map(|live| live.driver.clone())
    }

    pub async fn begin_transaction(
        &self,
        connection_id: &str,
        database: Option<&str>,
    ) -> AppResult<TransactionInfo> {
        let driver = self.driver(connection_id).await?;
        let id = driver.begin_session(database).await?;
        self.sessions_lock()
            .register(&id, connection_id, Instant::now());
        Ok(driver
            .session_info(&id)
            .unwrap_or_else(|| TransactionInfo::closed(&id)))
    }

    pub async fn touch_transaction(&self, id: &str) -> Option<SharedDriver> {
        let connection_id = self.sessions_lock().touch(id, Instant::now())?;
        self.live_driver(&connection_id).await
    }

    pub async fn transaction_info(&self, id: &str) -> TransactionInfo {
        let connection_id = self.sessions_lock().connection_of(id);
        let driver = match connection_id {
            Some(connection_id) => self.live_driver(&connection_id).await,
            None => None,
        };
        match driver {
            Some(driver) => driver
                .session_info(&id.to_owned())
                .unwrap_or_else(|| TransactionInfo::closed(id)),
            None => TransactionInfo::closed(id),
        }
    }

    pub async fn end_transaction(&self, id: &str, commit: bool) -> AppResult<TransactionInfo> {
        let connection_id = self.sessions_lock().remove(id);
        let driver = match connection_id {
            Some(connection_id) => self.live_driver(&connection_id).await,
            None => None,
        };
        let Some(driver) = driver else {
            return Ok(TransactionInfo::closed(id));
        };
        driver.end_session(&id.to_owned(), commit).await?;
        Ok(TransactionInfo::closed(id))
    }

    pub async fn reap_idle(&self, limit: Duration) -> usize {
        let expired = self.sessions_lock().take_expired(Instant::now(), limit);
        let count = expired.len();
        for (id, connection_id) in expired {
            if let Some(driver) = self.live_driver(&connection_id).await {
                let _ = driver.end_session(&id, false).await;
            }
        }
        count
    }

    pub async fn evict(&self, id: &str) {
        let ended = self.sessions_lock().take_connection(id);
        let driver = self.live_driver(id).await;
        if let Some(driver) = driver {
            for session in ended {
                let _ = driver.end_session(&session, false).await;
            }
        }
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
    fn registry_removes_sessions_of_an_evicted_connection() {
        let mut registry = SessionRegistry::default();
        let now = Instant::now();
        registry.register("s1", "c1", now);
        registry.register("s2", "c1", now);
        registry.register("s3", "c2", now);
        let mut ended = registry.take_connection("c1");
        ended.sort();
        assert_eq!(ended, vec!["s1".to_owned(), "s2".to_owned()]);
        assert_eq!(registry.len(), 1);
        assert_eq!(registry.remove("s3").as_deref(), Some("c2"));
        assert!(registry.is_empty());
    }

    #[test]
    fn registry_expires_only_idle_sessions_and_touch_renews() {
        let mut registry = SessionRegistry::default();
        let start = Instant::now();
        registry.register("old", "c1", start);
        registry.register("renewed", "c1", start);
        let later = start + Duration::from_secs(40);
        assert_eq!(registry.touch("renewed", later).as_deref(), Some("c1"));
        assert!(registry.touch("missing", later).is_none());
        let expired = registry.take_expired(later, Duration::from_secs(30));
        assert_eq!(expired, vec![("old".to_owned(), "c1".to_owned())]);
        assert_eq!(registry.len(), 1);
        assert_eq!(
            registry.take_expired(later, Duration::from_secs(30)),
            vec![]
        );
    }

    #[tokio::test]
    async fn ending_an_unknown_transaction_is_idempotent() {
        let (state, _dir) = state();
        let info = state.end_transaction("ghost", false).await.unwrap();
        assert_eq!(info.state, crate::db::types::TransactionState::Closed);
        assert_eq!(state.reap_idle(SESSION_IDLE_LIMIT).await, 0);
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

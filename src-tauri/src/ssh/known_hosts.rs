use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::storage::write_atomic;

pub const FILE_NAME: &str = "known_hosts.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownHost {
    pub host: String,
    pub port: u16,
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCheck {
    Trusted,
    Unknown,
    Changed,
}

#[derive(Default)]
struct PendingMap {
    entries: VecDeque<(String, String)>,
}

impl PendingMap {
    fn insert(&mut self, key: String, fingerprint: String) {
        self.remove(&key);
        if self.entries.len() >= MAX_PENDING {
            self.entries.pop_front();
        }
        self.entries.push_back((key, fingerprint));
    }

    fn get(&self, key: &str) -> Option<&String> {
        self.entries
            .iter()
            .find(|(stored, _)| stored == key)
            .map(|(_, fingerprint)| fingerprint)
    }

    fn remove(&mut self, key: &str) {
        self.entries.retain(|(stored, _)| stored != key);
    }
}

pub struct KnownHosts {
    dir: PathBuf,
    pending: Mutex<PendingMap>,
    io: Mutex<()>,
}

const MAX_PENDING: usize = 32;

fn entry_key(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn split_key(key: &str) -> Option<(String, u16)> {
    let (host, port) = key.rsplit_once(':')?;
    let port = port.parse().ok()?;
    let host = match host.strip_prefix('[') {
        Some(inner) => inner.strip_suffix(']')?,
        None => host,
    };
    Some((host.to_owned(), port))
}

impl KnownHosts {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            pending: Mutex::new(PendingMap::default()),
            io: Mutex::new(()),
        }
    }

    fn read(&self) -> AppResult<BTreeMap<String, String>> {
        let path = self.dir.join(FILE_NAME);
        if !path.exists() {
            return Ok(BTreeMap::new());
        }
        let text = fs::read_to_string(&path).map_err(AppError::storage)?;
        serde_json::from_str(&text).map_err(AppError::storage)
    }

    fn write(&self, entries: &BTreeMap<String, String>) -> AppResult<()> {
        let text = serde_json::to_string_pretty(entries).map_err(AppError::storage)?;
        write_atomic(&self.dir, FILE_NAME, &text)
    }

    fn pending_lock(&self) -> std::sync::MutexGuard<'_, PendingMap> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn check(&self, host: &str, port: u16, fingerprint: &str) -> AppResult<HostCheck> {
        let _guard = self.io.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(match self.read()?.get(&entry_key(host, port)) {
            None => HostCheck::Unknown,
            Some(stored) if stored == fingerprint => HostCheck::Trusted,
            Some(_) => HostCheck::Changed,
        })
    }

    pub fn remember_pending(&self, host: &str, port: u16, fingerprint: &str) {
        self.pending_lock()
            .insert(entry_key(host, port), fingerprint.to_owned());
    }

    pub fn trust(&self, host: &str, port: u16, fingerprint: &str) -> AppResult<()> {
        let _guard = self.io.lock().unwrap_or_else(PoisonError::into_inner);
        let key = entry_key(host, port);
        let mut entries = self.read()?;
        if entries.contains_key(&key) {
            return Err(AppError::guard(format!(
                "{key} already has a trusted key; remove it before trusting a new one"
            )));
        }
        let mut pending = self.pending_lock();
        if pending.get(&key).map(String::as_str) != Some(fingerprint) {
            return Err(AppError::guard(format!(
                "the fingerprint does not match the key last presented by {key}"
            )));
        }
        entries.insert(key.clone(), fingerprint.to_owned());
        self.write(&entries)?;
        pending.remove(&key);
        Ok(())
    }

    pub fn list(&self) -> AppResult<Vec<KnownHost>> {
        let _guard = self.io.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(self
            .read()?
            .into_iter()
            .filter_map(|(key, fingerprint)| {
                let (host, port) = split_key(&key)?;
                Some(KnownHost {
                    host,
                    port,
                    fingerprint,
                })
            })
            .collect())
    }

    pub fn remove(&self, host: &str, port: u16) -> AppResult<()> {
        let _guard = self.io.lock().unwrap_or_else(PoisonError::into_inner);
        let key = entry_key(host, port);
        let mut entries = self.read()?;
        if entries.remove(&key).is_some() {
            self.write(&entries)?;
        }
        self.pending_lock().remove(&key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosts() -> (tempfile::TempDir, KnownHosts) {
        let dir = tempfile::tempdir().unwrap();
        let hosts = KnownHosts::new(dir.path().to_path_buf());
        (dir, hosts)
    }

    #[test]
    fn unknown_until_trusted_with_the_pending_fingerprint() {
        let (_dir, hosts) = hosts();
        assert_eq!(
            hosts.check("h", 22, "SHA256:a").unwrap(),
            HostCheck::Unknown
        );
        hosts.remember_pending("h", 22, "SHA256:a");
        hosts.trust("h", 22, "SHA256:a").unwrap();
        assert_eq!(
            hosts.check("h", 22, "SHA256:a").unwrap(),
            HostCheck::Trusted
        );
        assert_eq!(
            hosts.check("h", 22, "SHA256:b").unwrap(),
            HostCheck::Changed
        );
    }

    #[test]
    fn trust_without_pending_is_rejected() {
        let (_dir, hosts) = hosts();
        assert!(hosts.trust("h", 22, "SHA256:a").is_err());
        assert_eq!(hosts.list().unwrap(), Vec::new());
    }

    #[test]
    fn trust_with_different_fingerprint_is_rejected() {
        let (_dir, hosts) = hosts();
        hosts.remember_pending("h", 22, "SHA256:a");
        assert!(hosts.trust("h", 22, "SHA256:evil").is_err());
        assert_eq!(hosts.list().unwrap(), Vec::new());
        assert!(hosts.trust("other", 22, "SHA256:a").is_err());
        assert!(hosts.trust("h", 23, "SHA256:a").is_err());
    }

    #[test]
    fn trust_never_overwrites_an_existing_entry() {
        let (_dir, hosts) = hosts();
        hosts.remember_pending("h", 22, "SHA256:a");
        hosts.trust("h", 22, "SHA256:a").unwrap();
        hosts.remember_pending("h", 22, "SHA256:b");
        assert!(hosts.trust("h", 22, "SHA256:b").is_err());
        assert_eq!(
            hosts.check("h", 22, "SHA256:a").unwrap(),
            HostCheck::Trusted
        );
    }

    #[test]
    fn pending_is_consumed_by_trust() {
        let (_dir, hosts) = hosts();
        hosts.remember_pending("h", 22, "SHA256:a");
        hosts.trust("h", 22, "SHA256:a").unwrap();
        hosts.remove("h", 22).unwrap();
        assert!(hosts.trust("h", 22, "SHA256:a").is_err());
    }

    #[test]
    fn remove_and_list_round_trip() {
        let (_dir, hosts) = hosts();
        hosts.remember_pending("h", 22, "SHA256:a");
        hosts.trust("h", 22, "SHA256:a").unwrap();
        assert_eq!(
            hosts.list().unwrap(),
            vec![KnownHost {
                host: "h".to_owned(),
                port: 22,
                fingerprint: "SHA256:a".to_owned()
            }]
        );
        hosts.remove("h", 22).unwrap();
        assert_eq!(hosts.list().unwrap(), Vec::new());
        assert_eq!(
            hosts.check("h", 22, "SHA256:a").unwrap(),
            HostCheck::Unknown
        );
    }

    #[test]
    fn writes_are_atomic_and_stored_as_flat_map() {
        let (dir, hosts) = hosts();
        hosts.remember_pending("db.example", 2222, "SHA256:a");
        hosts.trust("db.example", 2222, "SHA256:a").unwrap();
        assert!(!dir.path().join("known_hosts.json.tmp").exists());
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(raw["db.example:2222"], "SHA256:a");
    }

    #[test]
    fn ipv6_hosts_round_trip() {
        let (dir, hosts) = hosts();
        hosts.remember_pending("::1", 22, "SHA256:a");
        hosts.trust("::1", 22, "SHA256:a").unwrap();
        let raw = fs::read_to_string(dir.path().join(FILE_NAME)).unwrap();
        assert!(raw.contains("[::1]:22"));
        let listed = hosts.list().unwrap();
        assert_eq!(listed[0].host, "::1");
        assert_eq!(listed[0].port, 22);
        assert_eq!(
            hosts.check("::1", 22, "SHA256:a").unwrap(),
            HostCheck::Trusted
        );
        assert_eq!(
            hosts.check("::1", 23, "SHA256:a").unwrap(),
            HostCheck::Unknown
        );
    }

    #[test]
    fn pending_is_bounded_and_evicts_oldest() {
        let (_dir, hosts) = hosts();
        for index in 0..=MAX_PENDING {
            hosts.remember_pending(&format!("h{index}"), 22, "SHA256:a");
        }
        assert!(hosts.trust("h0", 22, "SHA256:a").is_err());
        assert!(hosts.trust("h1", 22, "SHA256:a").is_ok());
        assert!(hosts.pending_lock().entries.len() <= MAX_PENDING);
    }

    #[test]
    fn corrupt_file_fails_closed() {
        let (dir, hosts) = hosts();
        fs::write(dir.path().join(FILE_NAME), "not json").unwrap();
        assert!(hosts.check("h", 22, "SHA256:a").is_err());
        hosts.remember_pending("h", 22, "SHA256:a");
        assert!(hosts.trust("h", 22, "SHA256:a").is_err());
    }
}

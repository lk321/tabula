use std::fs;
use std::path::{Path, PathBuf};

use crate::db::types::ConnectionConfig;
use crate::error::{AppError, AppResult};

const FILE_NAME: &str = "connections.json";

pub fn write_atomic(dir: &Path, file: &str, text: &str) -> AppResult<()> {
    fs::create_dir_all(dir).map_err(AppError::storage)?;
    let tmp = dir.join(format!("{file}.tmp"));
    fs::write(&tmp, text).map_err(AppError::storage)?;
    fs::rename(&tmp, dir.join(file)).map_err(AppError::storage)
}

pub struct ConnectionStore {
    dir: PathBuf,
}

impl ConnectionStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn load(&self) -> AppResult<Vec<ConnectionConfig>> {
        let path = self.dir.join(FILE_NAME);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let text = fs::read_to_string(&path).map_err(AppError::storage)?;
        serde_json::from_str(&text).map_err(AppError::storage)
    }

    pub fn get(&self, id: &str) -> AppResult<Option<ConnectionConfig>> {
        Ok(self.load()?.into_iter().find(|c| c.id == id))
    }

    pub fn upsert(&self, mut config: ConnectionConfig) -> AppResult<ConnectionConfig> {
        if config.id.trim().is_empty() {
            config.id = uuid::Uuid::new_v4().to_string();
        }
        let mut all = self.load()?;
        match all.iter_mut().find(|c| c.id == config.id) {
            Some(existing) => *existing = config.clone(),
            None => all.push(config.clone()),
        }
        self.save(&all)?;
        Ok(config)
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        let mut all = self.load()?;
        all.retain(|c| c.id != id);
        self.save(&all)
    }

    fn save(&self, all: &[ConnectionConfig]) -> AppResult<()> {
        let text = serde_json::to_string_pretty(all).map_err(AppError::storage)?;
        write_atomic(&self.dir, FILE_NAME, &text)
    }
}

fn entry(service: &str, id: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(service, id).map_err(AppError::storage)
}

pub fn ssh_account(id: &str) -> String {
    format!("{id}:ssh")
}

pub fn get_password(service: &str, id: &str) -> AppResult<Option<String>> {
    match entry(service, id)?.get_password() {
        Ok(p) => Ok(Some(p)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(AppError::storage(e)),
    }
}

pub fn set_password(service: &str, id: &str, password: &str) -> AppResult<()> {
    entry(service, id)?
        .set_password(password)
        .map_err(AppError::storage)
}

pub fn delete_password(service: &str, id: &str) -> AppResult<()> {
    match entry(service, id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::storage(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::types::{Engine, SslMode};

    fn config(id: &str, name: &str, password: Option<&str>) -> ConnectionConfig {
        ConnectionConfig {
            id: id.to_string(),
            name: name.to_string(),
            engine: Engine::Mysql,
            host: "localhost".to_string(),
            port: 3306,
            username: "root".to_string(),
            password: password.map(str::to_string),
            database: None,
            ssl_mode: SslMode::Preferred,
            trust_server_certificate: false,
            production: false,
            file_path: None,
            connection_string: None,
            auth_source: None,
            replica_set: None,
            direct_connection: false,
            ssh: None,
            ssh_secret: None,
            ssl: None,
            color: None,
            local_port: None,
        }
    }

    fn store() -> (tempfile::TempDir, ConnectionStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = ConnectionStore::new(dir.path().to_path_buf());
        (dir, store)
    }

    #[test]
    fn password_never_reaches_file() {
        let (dir, store) = store();
        store.upsert(config("a", "one", Some("secret"))).unwrap();
        let raw = fs::read_to_string(dir.path().join(FILE_NAME)).unwrap();
        assert!(!raw.contains("password"));
        assert!(!raw.contains("secret"));
    }

    #[test]
    fn ssh_secret_never_reaches_file() {
        let (dir, store) = store();
        let mut input = config("a", "one", None);
        input.ssh_secret = Some("tunnel-secret".to_owned());
        store.upsert(input).unwrap();
        let raw = fs::read_to_string(dir.path().join(FILE_NAME)).unwrap();
        assert!(!raw.contains("tunnel-secret"));
        assert!(!raw.contains("sshSecret"));
    }

    #[test]
    fn ssh_account_is_distinct_from_connection_id() {
        assert_eq!(ssh_account("abc"), "abc:ssh");
    }

    #[test]
    fn upsert_same_id_keeps_single_entry() {
        let (_dir, store) = store();
        store.upsert(config("a", "first", None)).unwrap();
        store.upsert(config("a", "second", None)).unwrap();
        let all = store.load().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "second");
    }

    #[test]
    fn empty_id_gets_uuid() {
        let (_dir, store) = store();
        let saved = store.upsert(config("", "new", None)).unwrap();
        assert!(uuid::Uuid::parse_str(&saved.id).is_ok());
        assert_eq!(store.get(&saved.id).unwrap().unwrap().name, "new");
    }

    #[test]
    fn delete_removes_entry() {
        let (_dir, store) = store();
        store.upsert(config("a", "one", None)).unwrap();
        store.upsert(config("b", "two", None)).unwrap();
        store.delete("a").unwrap();
        let all = store.load().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, "b");
    }

    #[test]
    fn missing_file_loads_empty() {
        let (_dir, store) = store();
        assert!(store.load().unwrap().is_empty());
    }

    #[test]
    fn atomic_save_leaves_no_tmp() {
        let (dir, store) = store();
        store.upsert(config("a", "one", None)).unwrap();
        assert!(!dir.path().join("connections.json.tmp").exists());
        assert!(dir.path().join(FILE_NAME).exists());
    }
}

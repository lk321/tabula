use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::storage::{ConnectionStore, write_atomic};

const FILE_NAME: &str = "saved_queries.json";
const MAX_NAME_CHARS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedQuery {
    pub id: String,
    pub connection_id: String,
    pub database: Option<String>,
    pub name: String,
    pub sql: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedQueryInput {
    pub id: String,
    pub connection_id: String,
    pub database: Option<String>,
    pub name: String,
    pub sql: String,
}

pub struct SavedQueryStore {
    dir: PathBuf,
}

fn validated_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    let length = name.chars().count();
    if length == 0 || length > MAX_NAME_CHARS {
        return Err(AppError::storage(format!(
            "Name must be between 1 and {MAX_NAME_CHARS} characters"
        )));
    }
    Ok(name.to_owned())
}

impl SavedQueryStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn load(&self) -> AppResult<Vec<SavedQuery>> {
        let path = self.dir.join(FILE_NAME);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let text = std::fs::read_to_string(&path).map_err(AppError::storage)?;
        serde_json::from_str(&text).map_err(AppError::storage)
    }

    pub fn upsert(
        &self,
        input: SavedQueryInput,
        connections: &ConnectionStore,
    ) -> AppResult<SavedQuery> {
        let name = validated_name(&input.name)?;
        if connections.get(&input.connection_id)?.is_none() {
            return Err(AppError::not_found(format!(
                "connection {}",
                input.connection_id
            )));
        }
        let mut all = self.load()?;
        let id = if input.id.trim().is_empty() {
            uuid::Uuid::new_v4().to_string()
        } else if all
            .iter()
            .any(|q| q.id == input.id && q.connection_id == input.connection_id)
        {
            input.id
        } else {
            return Err(AppError::not_found(format!("saved query {}", input.id)));
        };
        let lowered = name.to_lowercase();
        let clash = all.iter().any(|q| {
            q.id != id && q.connection_id == input.connection_id && q.name.to_lowercase() == lowered
        });
        if clash {
            return Err(AppError::storage(format!(
                "A saved query named \"{name}\" already exists"
            )));
        }
        let saved = SavedQuery {
            id,
            connection_id: input.connection_id,
            database: input.database,
            name,
            sql: input.sql,
            updated_at: chrono::Utc::now().to_rfc3339(),
        };
        match all.iter_mut().find(|q| q.id == saved.id) {
            Some(existing) => *existing = saved.clone(),
            None => all.push(saved.clone()),
        }
        self.save(&all)?;
        Ok(saved)
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        let mut all = self.load()?;
        all.retain(|q| q.id != id);
        self.save(&all)
    }

    pub fn delete_for_connection(&self, connection_id: &str) -> AppResult<()> {
        let mut all = self.load()?;
        all.retain(|q| q.connection_id != connection_id);
        self.save(&all)
    }

    fn save(&self, all: &[SavedQuery]) -> AppResult<()> {
        let text = serde_json::to_string_pretty(all).map_err(AppError::storage)?;
        write_atomic(&self.dir, FILE_NAME, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::types::{ConnectionConfig, Engine, SslMode};

    fn config(id: &str) -> ConnectionConfig {
        ConnectionConfig {
            id: id.to_string(),
            name: id.to_string(),
            engine: Engine::Mysql,
            host: "localhost".to_string(),
            port: 3306,
            username: "root".to_string(),
            password: None,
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

    fn input(id: &str, connection: &str, name: &str, sql: &str) -> SavedQueryInput {
        SavedQueryInput {
            id: id.to_string(),
            connection_id: connection.to_string(),
            database: Some("shop".to_string()),
            name: name.to_string(),
            sql: sql.to_string(),
        }
    }

    fn stores() -> (tempfile::TempDir, ConnectionStore, SavedQueryStore) {
        let dir = tempfile::tempdir().unwrap();
        let connections = ConnectionStore::new(dir.path().to_path_buf());
        connections.upsert(config("c1")).unwrap();
        connections.upsert(config("c2")).unwrap();
        let saved = SavedQueryStore::new(dir.path().to_path_buf());
        (dir, connections, saved)
    }

    #[test]
    fn unknown_or_foreign_id_is_rejected() {
        let (_dir, connections, saved) = stores();
        let first = saved
            .upsert(input("", "c1", "orders", "SELECT 1"), &connections)
            .unwrap();
        assert!(
            saved
                .upsert(input("ghost", "c1", "ghost", "SELECT 1"), &connections)
                .is_err()
        );
        assert!(
            saved
                .upsert(input(&first.id, "c2", "orders", "SELECT 2"), &connections)
                .is_err()
        );
        assert_eq!(saved.load().unwrap(), vec![first]);
    }

    #[test]
    fn create_assigns_id_and_timestamp() {
        let (_dir, connections, store) = stores();
        let saved = store
            .upsert(input("", "c1", "  Orders  ", "select 1"), &connections)
            .unwrap();
        assert!(uuid::Uuid::parse_str(&saved.id).is_ok());
        assert_eq!(saved.name, "Orders");
        assert!(chrono::DateTime::parse_from_rfc3339(&saved.updated_at).is_ok());
    }

    #[test]
    fn overwrite_keeps_id_and_updates_sql() {
        let (_dir, connections, store) = stores();
        let first = store
            .upsert(input("", "c1", "Orders", "select 1"), &connections)
            .unwrap();
        let second = store
            .upsert(input(&first.id, "c1", "Orders", "select 2"), &connections)
            .unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(second.sql, "select 2");
        assert!(second.updated_at >= first.updated_at);
        assert_eq!(store.load().unwrap().len(), 1);
    }

    #[test]
    fn save_as_creates_new_id() {
        let (_dir, connections, store) = stores();
        let first = store
            .upsert(input("", "c1", "Orders", "select 1"), &connections)
            .unwrap();
        let copy = store
            .upsert(input("", "c1", "Orders copy", "select 1"), &connections)
            .unwrap();
        assert_ne!(copy.id, first.id);
        assert_eq!(store.load().unwrap().len(), 2);
    }

    #[test]
    fn duplicate_name_same_connection_is_rejected_ignoring_case() {
        let (_dir, connections, store) = stores();
        store
            .upsert(input("", "c1", "Orders", "select 1"), &connections)
            .unwrap();
        let err = store
            .upsert(input("", "c1", "ORDERS", "select 2"), &connections)
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "storage error: A saved query named \"ORDERS\" already exists"
        );
    }

    #[test]
    fn rename_to_own_name_with_other_case_is_allowed() {
        let (_dir, connections, store) = stores();
        let first = store
            .upsert(input("", "c1", "Orders", "select 1"), &connections)
            .unwrap();
        let renamed = store
            .upsert(input(&first.id, "c1", "orders", "select 1"), &connections)
            .unwrap();
        assert_eq!(renamed.name, "orders");
    }

    #[test]
    fn same_name_on_another_connection_is_allowed() {
        let (_dir, connections, store) = stores();
        store
            .upsert(input("", "c1", "Orders", "select 1"), &connections)
            .unwrap();
        store
            .upsert(input("", "c2", "Orders", "select 1"), &connections)
            .unwrap();
        assert_eq!(store.load().unwrap().len(), 2);
    }

    #[test]
    fn invalid_names_are_rejected() {
        let (_dir, connections, store) = stores();
        for name in ["", "   ", &"x".repeat(129)] {
            assert!(
                store
                    .upsert(input("", "c1", name, "select 1"), &connections)
                    .is_err()
            );
        }
        let longest = "x".repeat(128);
        assert!(
            store
                .upsert(input("", "c1", &longest, "select 1"), &connections)
                .is_ok()
        );
    }

    #[test]
    fn unknown_connection_is_rejected() {
        let (_dir, connections, store) = stores();
        let err = store
            .upsert(input("", "nope", "Orders", "select 1"), &connections)
            .unwrap_err();
        assert!(matches!(err, AppError::NotFound(_)));
    }

    #[test]
    fn reload_from_disk_returns_same_records() {
        let (dir, connections, store) = stores();
        let saved = store
            .upsert(input("", "c1", "Orders", "select 1"), &connections)
            .unwrap();
        let reopened = SavedQueryStore::new(dir.path().to_path_buf());
        assert_eq!(reopened.load().unwrap(), vec![saved]);
    }

    #[test]
    fn delete_removes_one_record() {
        let (_dir, connections, store) = stores();
        let first = store
            .upsert(input("", "c1", "A", "select 1"), &connections)
            .unwrap();
        store
            .upsert(input("", "c1", "B", "select 2"), &connections)
            .unwrap();
        store.delete(&first.id).unwrap();
        let all = store.load().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "B");
    }

    #[test]
    fn delete_for_connection_removes_only_its_queries() {
        let (_dir, connections, store) = stores();
        store
            .upsert(input("", "c1", "A", "select 1"), &connections)
            .unwrap();
        store
            .upsert(input("", "c2", "B", "select 2"), &connections)
            .unwrap();
        store.delete_for_connection("c1").unwrap();
        let all = store.load().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].connection_id, "c2");
    }

    #[test]
    fn atomic_save_leaves_no_tmp() {
        let (dir, connections, store) = stores();
        store
            .upsert(input("", "c1", "A", "select 1"), &connections)
            .unwrap();
        assert!(!dir.path().join("saved_queries.json.tmp").exists());
        assert!(dir.path().join(FILE_NAME).exists());
    }
}

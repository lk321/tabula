use std::path::PathBuf;

use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::storage::write_atomic;

const FILE_NAME: &str = "session.json";
const MAX_BYTES: usize = 5 * 1024 * 1024;

pub struct SessionStore {
    dir: PathBuf,
}

impl SessionStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn load(&self) -> Option<Value> {
        let text = std::fs::read_to_string(self.dir.join(FILE_NAME)).ok()?;
        serde_json::from_str::<Value>(&text)
            .ok()
            .filter(Value::is_object)
    }

    pub fn save(&self, session: &Value) -> AppResult<()> {
        if !session.is_object() {
            return Err(AppError::storage("Session must be a JSON object"));
        }
        let text = serde_json::to_string(session).map_err(AppError::storage)?;
        if text.len() > MAX_BYTES {
            return Err(AppError::storage("Session is too large to save"));
        }
        write_atomic(&self.dir, FILE_NAME, &text)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn store() -> (tempfile::TempDir, SessionStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = SessionStore::new(dir.path().to_path_buf());
        (dir, store)
    }

    #[test]
    fn round_trip() {
        let (_dir, store) = store();
        let session = json!({ "version": 1, "tabs": [{ "id": "a", "text": "select 1" }] });
        store.save(&session).unwrap();
        assert_eq!(store.load(), Some(session));
    }

    #[test]
    fn missing_file_loads_none() {
        let (_dir, store) = store();
        assert_eq!(store.load(), None);
    }

    #[test]
    fn corrupt_file_loads_none() {
        let (dir, store) = store();
        std::fs::write(dir.path().join(FILE_NAME), "{ not json").unwrap();
        assert_eq!(store.load(), None);
    }

    #[test]
    fn non_object_file_loads_none() {
        let (dir, store) = store();
        std::fs::write(dir.path().join(FILE_NAME), "[1, 2]").unwrap();
        assert_eq!(store.load(), None);
    }

    #[test]
    fn oversize_is_rejected_and_keeps_previous() {
        let (_dir, store) = store();
        let small = json!({ "version": 1 });
        store.save(&small).unwrap();
        let big = json!({ "text": "x".repeat(MAX_BYTES + 1) });
        assert!(store.save(&big).is_err());
        assert_eq!(store.load(), Some(small));
    }

    #[test]
    fn non_object_is_rejected() {
        let (_dir, store) = store();
        assert!(store.save(&json!([1])).is_err());
        assert_eq!(store.load(), None);
    }
}

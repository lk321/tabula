use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::storage::write_atomic;

pub const MAX_SQL_CHARS: usize = 20_000;
const COMPACT_ABOVE_LINES: usize = 1_000;
const KEEP_LINES: usize = 500;
const DEFAULT_LIMIT: u32 = 200;
const MAX_LIMIT: u32 = 500;
const MAX_ID_CHARS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistoryStatus {
    Ok,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub connection_id: String,
    pub database: Option<String>,
    pub sql: String,
    pub truncated: bool,
    pub executed_at: String,
    pub elapsed_ms: u64,
    pub rows: u64,
    pub status: HistoryStatus,
    pub error: Option<String>,
}

pub struct HistoryStore {
    dir: PathBuf,
    lock: Mutex<()>,
}

fn validated_id(connection_id: &str) -> AppResult<&str> {
    let valid = !connection_id.is_empty()
        && connection_id.chars().count() <= MAX_ID_CHARS
        && connection_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if valid {
        Ok(connection_id)
    } else {
        Err(AppError::storage("invalid connection id"))
    }
}

fn truncate_sql(sql: &str) -> (String, bool) {
    match sql.char_indices().nth(MAX_SQL_CHARS) {
        Some((end, _)) => (sql[..end].to_owned(), true),
        None => (sql.to_owned(), false),
    }
}

fn file_name(connection_id: &str) -> String {
    format!("{connection_id}.jsonl")
}

impl HistoryStore {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            lock: Mutex::new(()),
        }
    }

    pub fn append(&self, mut entry: HistoryEntry) -> AppResult<()> {
        let id = validated_id(&entry.connection_id)?.to_owned();
        let (sql, truncated) = truncate_sql(&entry.sql);
        entry.sql = sql;
        entry.truncated = entry.truncated || truncated;
        let mut line = serde_json::to_string(&entry).map_err(AppError::storage)?;
        line.push('\n');
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        fs::create_dir_all(&self.dir).map_err(AppError::storage)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join(file_name(&id)))
            .map_err(AppError::storage)?;
        file.write_all(line.as_bytes()).map_err(AppError::storage)?;
        drop(file);
        self.compact_if_needed(&id)
    }

    fn compact_if_needed(&self, id: &str) -> AppResult<()> {
        let name = file_name(id);
        let text = fs::read_to_string(self.dir.join(&name)).map_err(AppError::storage)?;
        let lines: Vec<&str> = text.lines().collect();
        if lines.len() <= COMPACT_ABOVE_LINES {
            return Ok(());
        }
        let mut kept = lines[lines.len() - KEEP_LINES..].join("\n");
        kept.push('\n');
        write_atomic(&self.dir, &name, &kept)
    }

    pub fn list(
        &self,
        connection_id: &str,
        term: Option<&str>,
        limit: Option<u32>,
    ) -> AppResult<Vec<HistoryEntry>> {
        let id = validated_id(connection_id)?;
        let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) as usize;
        let needle = term
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_lowercase);
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let text = match fs::read_to_string(self.dir.join(file_name(id))) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(AppError::storage(err)),
        };
        Ok(text
            .lines()
            .rev()
            .filter_map(|line| serde_json::from_str::<HistoryEntry>(line).ok())
            .filter(|entry| {
                needle
                    .as_deref()
                    .is_none_or(|n| entry.sql.to_lowercase().contains(n))
            })
            .take(limit)
            .collect())
    }

    pub fn clear(&self, connection_id: &str) -> AppResult<()> {
        let id = validated_id(connection_id)?;
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        match fs::remove_file(self.dir.join(file_name(id))) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(AppError::storage(err)),
        }
    }

    pub fn delete_for_connection(&self, connection_id: &str) -> AppResult<()> {
        self.clear(connection_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(connection: &str, sql: &str) -> HistoryEntry {
        HistoryEntry {
            id: uuid::Uuid::new_v4().to_string(),
            connection_id: connection.to_owned(),
            database: Some("shop".to_owned()),
            sql: sql.to_owned(),
            truncated: false,
            executed_at: chrono::Utc::now().to_rfc3339(),
            elapsed_ms: 5,
            rows: 1,
            status: HistoryStatus::Ok,
            error: None,
        }
    }

    fn store() -> (tempfile::TempDir, HistoryStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::new(dir.path().join("history"));
        (dir, store)
    }

    fn sqls(entries: &[HistoryEntry]) -> Vec<&str> {
        entries.iter().map(|e| e.sql.as_str()).collect()
    }

    #[test]
    fn append_then_list_returns_newest_first() {
        let (_dir, store) = store();
        for sql in ["one", "two", "three"] {
            store.append(entry("c1", sql)).unwrap();
        }
        let listed = store.list("c1", None, None).unwrap();
        assert_eq!(sqls(&listed), ["three", "two", "one"]);
    }

    #[test]
    fn list_of_unknown_connection_is_empty() {
        let (_dir, store) = store();
        assert_eq!(store.list("nobody", None, None).unwrap(), Vec::new());
    }

    #[test]
    fn search_is_case_insensitive_substring() {
        let (_dir, store) = store();
        store.append(entry("c1", "SELECT * FROM Orders")).unwrap();
        store.append(entry("c1", "select 1")).unwrap();
        let found = store.list("c1", Some("  orders "), None).unwrap();
        assert_eq!(sqls(&found), ["SELECT * FROM Orders"]);
        assert_eq!(store.list("c1", Some(""), None).unwrap().len(), 2);
        assert_eq!(store.list("c1", Some("zzz"), None).unwrap(), Vec::new());
    }

    #[test]
    fn limit_defaults_and_clamps() {
        let (_dir, store) = store();
        for i in 0..250 {
            store.append(entry("c1", &format!("select {i}"))).unwrap();
        }
        assert_eq!(store.list("c1", None, None).unwrap().len(), 200);
        assert_eq!(store.list("c1", None, Some(3)).unwrap().len(), 3);
        assert_eq!(store.list("c1", None, Some(0)).unwrap().len(), 1);
        assert_eq!(store.list("c1", None, Some(10_000)).unwrap().len(), 250);
    }

    #[test]
    fn long_sql_is_truncated_on_a_char_boundary() {
        let (_dir, store) = store();
        let sql = "é".repeat(MAX_SQL_CHARS + 10);
        store.append(entry("c1", &sql)).unwrap();
        store
            .append(entry("c1", &"x".repeat(MAX_SQL_CHARS)))
            .unwrap();
        let listed = store.list("c1", None, None).unwrap();
        assert!(!listed[0].truncated);
        assert_eq!(listed[0].sql.chars().count(), MAX_SQL_CHARS);
        assert!(listed[1].truncated);
        assert_eq!(listed[1].sql.chars().count(), MAX_SQL_CHARS);
        assert!(listed[1].sql.chars().all(|c| c == 'é'));
    }

    #[test]
    fn exactly_1000_lines_are_kept_and_1001_compacts_to_newest_500() {
        let (dir, store) = store();
        for i in 0..1_000 {
            store.append(entry("c1", &format!("q{i}"))).unwrap();
        }
        let path = dir.path().join("history").join("c1.jsonl");
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 1_000);
        store.append(entry("c1", "q1000")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 500);
        assert!(!dir.path().join("history").join("c1.jsonl.tmp").exists());
        let listed = store.list("c1", None, Some(500)).unwrap();
        assert_eq!(listed.len(), 500);
        assert_eq!(listed[0].sql, "q1000");
        assert_eq!(listed[499].sql, "q501");
    }

    #[test]
    fn appending_after_compaction_keeps_working() {
        let (_dir, store) = store();
        for i in 0..1_002 {
            store.append(entry("c1", &format!("q{i}"))).unwrap();
        }
        let listed = store.list("c1", None, Some(1)).unwrap();
        assert_eq!(listed[0].sql, "q1001");
    }

    #[test]
    fn survives_reload() {
        let (dir, store) = store();
        store.append(entry("c1", "select 1")).unwrap();
        let reopened = HistoryStore::new(dir.path().join("history"));
        assert_eq!(
            sqls(&reopened.list("c1", None, None).unwrap()),
            ["select 1"]
        );
    }

    #[test]
    fn corrupt_lines_are_skipped() {
        let (dir, store) = store();
        store.append(entry("c1", "select 1")).unwrap();
        let path = dir.path().join("history").join("c1.jsonl");
        let mut text = fs::read_to_string(&path).unwrap();
        text.push_str("not json\n");
        fs::write(&path, text).unwrap();
        assert_eq!(store.list("c1", None, None).unwrap().len(), 1);
    }

    #[test]
    fn clear_and_delete_only_touch_one_connection() {
        let (_dir, store) = store();
        store.append(entry("c1", "a")).unwrap();
        store.append(entry("c2", "b")).unwrap();
        store.clear("c1").unwrap();
        assert_eq!(store.list("c1", None, None).unwrap(), Vec::new());
        assert_eq!(store.list("c2", None, None).unwrap().len(), 1);
        store.delete_for_connection("c2").unwrap();
        assert_eq!(store.list("c2", None, None).unwrap(), Vec::new());
        store.clear("c2").unwrap();
    }

    #[test]
    fn unsafe_connection_ids_are_rejected() {
        let (_dir, store) = store();
        for id in ["", "..", "../x", "a/b", "a\\b", "a.b", &"x".repeat(129)] {
            assert!(store.append(entry(id, "select 1")).is_err(), "{id}");
            assert!(store.list(id, None, None).is_err(), "{id}");
            assert!(store.clear(id).is_err(), "{id}");
        }
        let uuid = uuid::Uuid::new_v4().to_string();
        assert!(store.append(entry(&uuid, "select 1")).is_ok());
    }

    #[test]
    fn entry_serializes_camel_case_with_lowercase_status() {
        let json = serde_json::to_value(entry("c1", "select 1")).unwrap();
        assert_eq!(json["connectionId"], "c1");
        assert_eq!(json["elapsedMs"], 5);
        assert_eq!(json["status"], "ok");
    }
}

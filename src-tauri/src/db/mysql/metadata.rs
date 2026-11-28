use mysql_async::Conn;
use mysql_async::prelude::Queryable;

use super::convert::kind_from_type_name;
use super::query_error;
use crate::db::types::{ColumnInfo, DatabaseInfo, DbObject, ObjectKind, ObjectRef};
use crate::error::{AppError, AppResult};

const SYSTEM_SCHEMAS: [&str; 4] = ["information_schema", "mysql", "performance_schema", "sys"];

pub async fn list_databases(conn: &mut Conn) -> AppResult<Vec<DatabaseInfo>> {
    let names: Vec<String> = conn
        .query("SELECT SCHEMA_NAME FROM information_schema.SCHEMATA ORDER BY SCHEMA_NAME")
        .await
        .map_err(query_error)?;
    Ok(names
        .into_iter()
        .map(|name| DatabaseInfo {
            is_system: SYSTEM_SCHEMAS.contains(&name.to_ascii_lowercase().as_str()),
            name,
        })
        .collect())
}

pub async fn list_objects(conn: &mut Conn, database: &str) -> AppResult<Vec<DbObject>> {
    let tables: Vec<(String, String)> = conn
        .exec(
            "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES WHERE TABLE_SCHEMA = ?",
            (database,),
        )
        .await
        .map_err(query_error)?;
    let routines: Vec<(String, String)> = conn
        .exec(
            "SELECT ROUTINE_NAME, ROUTINE_TYPE FROM information_schema.ROUTINES \
             WHERE ROUTINE_SCHEMA = ?",
            (database,),
        )
        .await
        .map_err(query_error)?;
    let mut objects: Vec<DbObject> = tables
        .into_iter()
        .chain(routines)
        .filter_map(|(name, raw_kind)| {
            object_kind(&raw_kind).map(|kind| DbObject {
                id: ObjectRef {
                    database: database.to_owned(),
                    schema: None,
                    name,
                },
                kind,
            })
        })
        .collect();
    objects.sort_by(|a, b| {
        kind_rank(a.kind)
            .cmp(&kind_rank(b.kind))
            .then_with(|| a.id.name.cmp(&b.id.name))
    });
    Ok(objects)
}

pub async fn list_columns(conn: &mut Conn, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
    let rows: Vec<(String, String, String, String)> = conn
        .exec(
            "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_KEY \
             FROM information_schema.COLUMNS \
             WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? ORDER BY ORDINAL_POSITION",
            (object.database.as_str(), object.name.as_str()),
        )
        .await
        .map_err(query_error)?;
    if rows.is_empty() {
        return Err(AppError::not_found(format!(
            "{}.{}",
            object.database, object.name
        )));
    }
    Ok(rows
        .into_iter()
        .map(|(name, data_type, nullable, key)| ColumnInfo {
            name,
            kind: kind_from_type_name(&data_type),
            data_type,
            nullable: nullable.eq_ignore_ascii_case("YES"),
            primary_key: key == "PRI",
        })
        .collect())
}

pub async fn search_objects(conn: &mut Conn, term: &str, limit: u32) -> AppResult<Vec<DbObject>> {
    let lowered = term.to_lowercase();
    let pattern = format!("%{}%", escape_like(&lowered));
    let rows: Vec<(String, String, String)> = conn
        .exec(
            SEARCH_SQL,
            (pattern.as_str(), pattern.as_str(), lowered.as_str(), limit),
        )
        .await
        .map_err(query_error)?;
    Ok(rows
        .into_iter()
        .filter_map(|(database, name, raw_kind)| {
            object_kind(&raw_kind).map(|kind| DbObject {
                id: ObjectRef {
                    database,
                    schema: None,
                    name,
                },
                kind,
            })
        })
        .collect())
}

const SEARCH_SQL: &str = "SELECT db, name, kind FROM ( \
    SELECT CAST(TABLE_SCHEMA AS CHAR CHARACTER SET utf8mb4) AS db, \
           CAST(TABLE_NAME AS CHAR CHARACTER SET utf8mb4) AS name, \
           CAST(TABLE_TYPE AS CHAR CHARACTER SET utf8mb4) AS kind \
    FROM information_schema.TABLES \
    WHERE TABLE_TYPE IN ('BASE TABLE', 'VIEW') \
      AND TABLE_SCHEMA NOT IN ('information_schema', 'mysql', 'performance_schema', 'sys') \
      AND LOWER(TABLE_NAME) LIKE ? ESCAPE '\\\\' \
    UNION ALL \
    SELECT CAST(ROUTINE_SCHEMA AS CHAR CHARACTER SET utf8mb4), \
           CAST(ROUTINE_NAME AS CHAR CHARACTER SET utf8mb4), \
           CAST(ROUTINE_TYPE AS CHAR CHARACTER SET utf8mb4) \
    FROM information_schema.ROUTINES \
    WHERE ROUTINE_TYPE IN ('PROCEDURE', 'FUNCTION') \
      AND ROUTINE_SCHEMA NOT IN ('information_schema', 'mysql', 'performance_schema', 'sys') \
      AND LOWER(ROUTINE_NAME) LIKE ? ESCAPE '\\\\' \
) AS matches \
ORDER BY (LOWER(name) = ?) DESC, CHAR_LENGTH(name), name \
LIMIT ?";

fn escape_like(term: &str) -> String {
    let mut escaped = String::with_capacity(term.len());
    for ch in term.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

pub(super) fn object_kind(raw: &str) -> Option<ObjectKind> {
    match raw {
        "BASE TABLE" => Some(ObjectKind::Table),
        "VIEW" | "SYSTEM VIEW" => Some(ObjectKind::View),
        "PROCEDURE" => Some(ObjectKind::Procedure),
        "FUNCTION" => Some(ObjectKind::Function),
        _ => None,
    }
}

fn kind_rank(kind: ObjectKind) -> u8 {
    match kind {
        ObjectKind::Table => 0,
        ObjectKind::View => 1,
        ObjectKind::Procedure => 2,
        ObjectKind::Function => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_like_escapes_wildcards_and_backslash() {
        assert_eq!(escape_like("a_b%c\\d"), "a\\_b\\%c\\\\d");
        assert_eq!(escape_like("plain"), "plain");
    }

    #[test]
    fn maps_information_schema_kinds() {
        assert_eq!(object_kind("BASE TABLE"), Some(ObjectKind::Table));
        assert_eq!(object_kind("SYSTEM VIEW"), Some(ObjectKind::View));
        assert_eq!(object_kind("PROCEDURE"), Some(ObjectKind::Procedure));
        assert_eq!(object_kind("SEQUENCE"), None);
    }
}

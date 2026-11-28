use rusqlite::Connection;

use super::convert::kind_from_declared_type;
use super::{query_error, quote_ident};
use crate::db::types::{ColumnInfo, DatabaseInfo, DbObject, ObjectKind, ObjectRef};
use crate::error::{AppError, AppResult};

pub fn list_databases(conn: &Connection) -> AppResult<Vec<DatabaseInfo>> {
    let mut stmt = conn
        .prepare("SELECT name FROM pragma_database_list WHERE name <> 'temp' ORDER BY seq")
        .map_err(query_error)?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(query_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_error)?;
    Ok(names
        .into_iter()
        .map(|name| DatabaseInfo {
            name,
            is_system: false,
        })
        .collect())
}

pub fn list_objects(conn: &Connection, database: &str) -> AppResult<Vec<DbObject>> {
    let sql = format!(
        "SELECT name, type FROM {}.sqlite_schema \
         WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
         ORDER BY type DESC, name",
        quote_ident(database)
    );
    let mut stmt = conn.prepare(&sql).map_err(query_error)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(query_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_error)?;
    Ok(rows
        .into_iter()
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
        .collect())
}

pub fn list_columns(conn: &Connection, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
    let mut stmt = conn
        .prepare(
            "SELECT name, type, \"notnull\", pk FROM pragma_table_xinfo(?1, ?2) \
             WHERE hidden <> 1 ORDER BY cid",
        )
        .map_err(query_error)?;
    let columns = stmt
        .query_map([object.name.as_str(), object.database.as_str()], |row| {
            let declared: String = row.get(1)?;
            let not_null: i64 = row.get(2)?;
            let pk: i64 = row.get(3)?;
            Ok(ColumnInfo {
                name: row.get(0)?,
                kind: kind_from_declared_type(&declared),
                data_type: declared,
                nullable: not_null == 0 && pk == 0,
                primary_key: pk > 0,
            })
        })
        .map_err(query_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_error)?;
    if columns.is_empty() {
        return Err(AppError::not_found(format!(
            "{}.{}",
            object.database, object.name
        )));
    }
    Ok(columns)
}

pub fn search_objects(conn: &Connection, term: &str, limit: u32) -> AppResult<Vec<DbObject>> {
    let lowered = term.to_lowercase();
    let pattern = format!("%{}%", escape_like(&lowered));
    let mut found = Vec::new();
    for database in list_databases(conn)? {
        let sql = format!(
            "SELECT name, type FROM {}.sqlite_schema \
             WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
               AND lower(name) LIKE ?1 ESCAPE '\\' LIMIT ?2",
            quote_ident(&database.name)
        );
        let mut stmt = conn.prepare(&sql).map_err(query_error)?;
        let rows = stmt
            .query_map(rusqlite::params![pattern, i64::from(limit)], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(query_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(query_error)?;
        for (name, raw_kind) in rows {
            if let Some(kind) = object_kind(&raw_kind) {
                found.push(DbObject {
                    id: ObjectRef {
                        database: database.name.clone(),
                        schema: None,
                        name,
                    },
                    kind,
                });
            }
        }
    }
    found.sort_by(|a, b| {
        let rank = |object: &DbObject| {
            (
                object.id.name.to_lowercase() != lowered,
                object.id.name.chars().count(),
            )
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.id.name.cmp(&b.id.name))
    });
    found.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    Ok(found)
}

pub fn escape_like(term: &str) -> String {
    let mut escaped = String::with_capacity(term.len());
    for ch in term.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn object_kind(raw: &str) -> Option<ObjectKind> {
    match raw {
        "table" => Some(ObjectKind::Table),
        "view" => Some(ObjectKind::View),
        _ => None,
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
    fn maps_schema_kinds() {
        assert_eq!(object_kind("table"), Some(ObjectKind::Table));
        assert_eq!(object_kind("view"), Some(ObjectKind::View));
        assert_eq!(object_kind("index"), None);
    }
}

use rusqlite::Connection;

use super::metadata::list_columns;
use super::{query_error, quote_ident};
use crate::db::types::{
    ForeignKeyInfo, IndexInfo, ObjectKind, ObjectRef, TableStructure, normalize_fk_action,
};
use crate::error::{AppError, AppResult};

const PRIMARY_KEY_NAME: &str = "PRIMARY";

struct RawForeignKey {
    id: i64,
    table: String,
    from: String,
    to: Option<String>,
    on_update: String,
    on_delete: String,
}

pub fn load_structure(conn: &Connection, object: &ObjectRef) -> AppResult<TableStructure> {
    let (kind, table_sql) = object_definition(conn, object)?;
    let columns = list_columns(conn, object)?;
    let indexes = list_indexes(conn, object)?;
    let foreign_keys = list_foreign_keys(conn, object)?;
    let mut parts = vec![table_sql];
    parts.extend(index_definitions(conn, object)?);
    Ok(TableStructure {
        object: object.clone(),
        kind,
        columns,
        indexes,
        foreign_keys,
        ddl: Some(parts.join(";\n\n") + ";"),
    })
}

fn object_definition(conn: &Connection, object: &ObjectRef) -> AppResult<(ObjectKind, String)> {
    let sql = format!(
        "SELECT type, sql FROM {}.sqlite_schema WHERE name = ?1 AND type IN ('table', 'view')",
        quote_ident(&object.database)
    );
    let found = conn
        .query_row(&sql, [object.name.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                AppError::not_found(format!("{}.{}", object.database, object.name))
            }
            other => query_error(other),
        })?;
    let kind = if found.0 == "view" {
        ObjectKind::View
    } else {
        ObjectKind::Table
    };
    Ok((kind, found.1.unwrap_or_default()))
}

fn index_definitions(conn: &Connection, object: &ObjectRef) -> AppResult<Vec<String>> {
    let sql = format!(
        "SELECT sql FROM {}.sqlite_schema \
         WHERE type = 'index' AND tbl_name = ?1 AND sql IS NOT NULL ORDER BY name",
        quote_ident(&object.database)
    );
    let mut stmt = conn.prepare(&sql).map_err(query_error)?;
    stmt.query_map([object.name.as_str()], |row| row.get::<_, String>(0))
        .map_err(query_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_error)
}

fn primary_key_columns(conn: &Connection, object: &ObjectRef) -> AppResult<Vec<String>> {
    let mut stmt = conn
        .prepare("SELECT name FROM pragma_table_xinfo(?1, ?2) WHERE pk > 0 ORDER BY pk")
        .map_err(query_error)?;
    stmt.query_map([object.name.as_str(), object.database.as_str()], |row| {
        row.get::<_, String>(0)
    })
    .map_err(query_error)?
    .collect::<Result<Vec<_>, _>>()
    .map_err(query_error)
}

fn index_columns(conn: &Connection, object: &ObjectRef, index: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(name, '<expression>') FROM pragma_index_info(?1, ?2) ORDER BY seqno",
        )
        .map_err(query_error)?;
    stmt.query_map([index, object.database.as_str()], |row| {
        row.get::<_, String>(0)
    })
    .map_err(query_error)?
    .collect::<Result<Vec<_>, _>>()
    .map_err(query_error)
}

fn list_indexes(conn: &Connection, object: &ObjectRef) -> AppResult<Vec<IndexInfo>> {
    let mut stmt = conn
        .prepare("SELECT name, \"unique\", origin FROM pragma_index_list(?1, ?2) ORDER BY seq")
        .map_err(query_error)?;
    let raw = stmt
        .query_map([object.name.as_str(), object.database.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(query_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_error)?;
    let mut indexes = Vec::with_capacity(raw.len() + 1);
    let mut has_primary = false;
    for (name, unique, origin) in raw {
        let primary = origin == "pk";
        has_primary |= primary;
        indexes.push(IndexInfo {
            columns: index_columns(conn, object, &name)?,
            name,
            unique: unique != 0,
            primary,
        });
    }
    if !has_primary {
        let columns = primary_key_columns(conn, object)?;
        if !columns.is_empty() {
            indexes.insert(
                0,
                IndexInfo {
                    name: PRIMARY_KEY_NAME.to_owned(),
                    columns,
                    unique: true,
                    primary: true,
                },
            );
        }
    }
    Ok(indexes)
}

fn list_foreign_keys(conn: &Connection, object: &ObjectRef) -> AppResult<Vec<ForeignKeyInfo>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, \"table\", \"from\", \"to\", on_update, on_delete \
             FROM pragma_foreign_key_list(?1, ?2) ORDER BY id, seq",
        )
        .map_err(query_error)?;
    let raw = stmt
        .query_map([object.name.as_str(), object.database.as_str()], |row| {
            Ok(RawForeignKey {
                id: row.get(0)?,
                table: row.get(1)?,
                from: row.get(2)?,
                to: row.get(3)?,
                on_update: row.get(4)?,
                on_delete: row.get(5)?,
            })
        })
        .map_err(query_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(query_error)?;
    let mut keys: Vec<ForeignKeyInfo> = Vec::new();
    let mut last_id = None;
    for row in raw {
        if last_id == Some(row.id) {
            if let Some(key) = keys.last_mut() {
                key.columns.push(row.from);
                key.referenced_columns.extend(row.to);
            }
            continue;
        }
        last_id = Some(row.id);
        keys.push(ForeignKeyInfo {
            name: format!("fk_{}_{}", object.name, row.id),
            columns: vec![row.from],
            referenced: ObjectRef {
                database: object.database.clone(),
                schema: None,
                name: row.table,
            },
            referenced_columns: row.to.into_iter().collect(),
            on_update: normalize_fk_action(&row.on_update),
            on_delete: normalize_fk_action(&row.on_delete),
        });
    }
    for key in &mut keys {
        if key.referenced_columns.is_empty() {
            key.referenced_columns = primary_key_columns(conn, &key.referenced)?;
        }
    }
    Ok(keys)
}

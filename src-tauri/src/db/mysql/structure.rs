use mysql_async::prelude::Queryable;
use mysql_async::{Conn, Row};

use super::metadata::{list_columns, object_kind};
use super::{query_error, quote_ident};
use crate::db::types::{
    ForeignKeyInfo, IndexInfo, ObjectKind, ObjectRef, TableStructure, normalize_fk_action,
};
use crate::error::{AppError, AppResult};

const PRIMARY_KEY_NAME: &str = "PRIMARY";

const INDEXES_SQL: &str = "SELECT INDEX_NAME, COLUMN_NAME, NON_UNIQUE \
     FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? \
     ORDER BY (INDEX_NAME = 'PRIMARY') DESC, INDEX_NAME, SEQ_IN_INDEX";

const FOREIGN_KEYS_SQL: &str = "SELECT k.CONSTRAINT_NAME, k.COLUMN_NAME, k.REFERENCED_TABLE_SCHEMA, \
            k.REFERENCED_TABLE_NAME, k.REFERENCED_COLUMN_NAME, r.UPDATE_RULE, r.DELETE_RULE \
     FROM information_schema.KEY_COLUMN_USAGE k \
     JOIN information_schema.REFERENTIAL_CONSTRAINTS r \
       ON r.CONSTRAINT_SCHEMA = k.CONSTRAINT_SCHEMA AND r.CONSTRAINT_NAME = k.CONSTRAINT_NAME \
      AND r.TABLE_NAME = k.TABLE_NAME \
     WHERE k.TABLE_SCHEMA = ? AND k.TABLE_NAME = ? AND k.REFERENCED_TABLE_NAME IS NOT NULL \
     ORDER BY k.CONSTRAINT_NAME, k.ORDINAL_POSITION";

pub async fn load_structure(conn: &mut Conn, object: &ObjectRef) -> AppResult<TableStructure> {
    let kind = resolve_kind(conn, object).await?;
    let is_relation = matches!(kind, ObjectKind::Table | ObjectKind::View);
    let columns = if is_relation {
        list_columns(conn, object).await?
    } else {
        Vec::new()
    };
    let (indexes, foreign_keys) = if kind == ObjectKind::Table {
        (
            list_indexes(conn, object).await?,
            list_foreign_keys(conn, object).await?,
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let ddl = show_create(conn, object, kind).await?;
    Ok(TableStructure {
        object: object.clone(),
        kind,
        columns,
        indexes,
        foreign_keys,
        ddl,
    })
}

async fn resolve_kind(conn: &mut Conn, object: &ObjectRef) -> AppResult<ObjectKind> {
    let params = (object.database.as_str(), object.name.as_str());
    let table: Option<String> = conn
        .exec_first(
            "SELECT TABLE_TYPE FROM information_schema.TABLES \
             WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?",
            params,
        )
        .await
        .map_err(query_error)?;
    let routine: Option<String> = if table.is_some() {
        None
    } else {
        conn.exec_first(
            "SELECT ROUTINE_TYPE FROM information_schema.ROUTINES \
             WHERE ROUTINE_SCHEMA = ? AND ROUTINE_NAME = ?",
            params,
        )
        .await
        .map_err(query_error)?
    };
    table
        .or(routine)
        .and_then(|raw| object_kind(&raw))
        .ok_or_else(|| AppError::not_found(format!("{}.{}", object.database, object.name)))
}

async fn show_create(
    conn: &mut Conn,
    object: &ObjectRef,
    kind: ObjectKind,
) -> AppResult<Option<String>> {
    let (keyword, column) = match kind {
        ObjectKind::Table => ("TABLE", 1),
        ObjectKind::View => ("VIEW", 1),
        ObjectKind::Procedure => ("PROCEDURE", 2),
        ObjectKind::Function => ("FUNCTION", 2),
    };
    let sql = format!(
        "SHOW CREATE {keyword} {}.{}",
        quote_ident(&object.database),
        quote_ident(&object.name)
    );
    let row: Option<Row> = conn.query_first(sql).await.map_err(query_error)?;
    Ok(row.and_then(|row| row.get_opt::<Option<String>, usize>(column)?.ok().flatten()))
}

async fn list_indexes(conn: &mut Conn, object: &ObjectRef) -> AppResult<Vec<IndexInfo>> {
    let rows: Vec<(String, Option<String>, i64)> = conn
        .exec(
            INDEXES_SQL,
            (object.database.as_str(), object.name.as_str()),
        )
        .await
        .map_err(query_error)?;
    let mut indexes: Vec<IndexInfo> = Vec::new();
    for (name, column, non_unique) in rows {
        let column = column.unwrap_or_else(|| "<expression>".to_owned());
        match indexes.last_mut() {
            Some(last) if last.name == name => last.columns.push(column),
            _ => indexes.push(IndexInfo {
                primary: name == PRIMARY_KEY_NAME,
                unique: non_unique == 0,
                columns: vec![column],
                name,
            }),
        }
    }
    Ok(indexes)
}

async fn list_foreign_keys(conn: &mut Conn, object: &ObjectRef) -> AppResult<Vec<ForeignKeyInfo>> {
    let rows: Vec<(String, String, String, String, String, String, String)> = conn
        .exec(
            FOREIGN_KEYS_SQL,
            (object.database.as_str(), object.name.as_str()),
        )
        .await
        .map_err(query_error)?;
    let mut keys: Vec<ForeignKeyInfo> = Vec::new();
    for (name, column, ref_schema, ref_table, ref_column, update_rule, delete_rule) in rows {
        match keys.last_mut() {
            Some(last) if last.name == name => {
                last.columns.push(column);
                last.referenced_columns.push(ref_column);
            }
            _ => keys.push(ForeignKeyInfo {
                name,
                columns: vec![column],
                referenced: ObjectRef {
                    database: ref_schema,
                    schema: None,
                    name: ref_table,
                },
                referenced_columns: vec![ref_column],
                on_update: normalize_fk_action(&update_rule),
                on_delete: normalize_fk_action(&delete_rule),
            }),
        }
    }
    Ok(keys)
}

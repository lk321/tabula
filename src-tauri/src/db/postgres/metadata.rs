use tokio_postgres::Client;

use super::convert::kind_from_oid;
use super::query_error;
use crate::db::types::{ColumnInfo, DatabaseInfo, DbObject, ObjectKind, ObjectRef};
use crate::error::{AppError, AppResult};

const DEFAULT_SCHEMA: &str = "public";
const SYSTEM_DATABASES: [&str; 1] = ["postgres"];

const SCHEMA_FILTER: &str = "n.nspname NOT IN ('pg_catalog', 'information_schema') \
     AND n.nspname NOT LIKE 'pg\\_toast%' AND n.nspname NOT LIKE 'pg\\_temp%'";

const OBJECTS_SQL: &str = "SELECT n.nspname::text, c.relname::text, \
        CASE c.relkind WHEN 'v' THEN 'view' WHEN 'm' THEN 'view' ELSE 'table' END \
     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f') AND SCHEMA_FILTER \
       AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = c.oid AND d.deptype = 'e') \
     UNION ALL \
     SELECT n.nspname::text, p.proname::text, \
        CASE p.prokind WHEN 'p' THEN 'procedure' ELSE 'function' END \
     FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
     WHERE p.prokind IN ('f', 'p') AND SCHEMA_FILTER \
       AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = p.oid AND d.deptype = 'e')";

const COLUMNS_SQL: &str = "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), a.atttypid, NOT a.attnotnull, \
        EXISTS (SELECT 1 FROM pg_index i WHERE i.indrelid = a.attrelid \
                AND i.indisprimary AND a.attnum = ANY (i.indkey)) \
     FROM pg_attribute a \
     JOIN pg_class c ON c.oid = a.attrelid \
     JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = $1::text AND c.relname = $2::text \
       AND a.attnum > 0 AND NOT a.attisdropped \
     ORDER BY a.attnum";

const SEARCH_SQL: &str = "SELECT schema, name, kind FROM ( \
        SELECT n.nspname::text AS schema, c.relname::text AS name, \
            CASE c.relkind WHEN 'v' THEN 'view' WHEN 'm' THEN 'view' ELSE 'table' END AS kind \
        FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
        WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f') AND SCHEMA_FILTER \
          AND c.relname ILIKE $1::text ESCAPE '\\' \
        UNION ALL \
        SELECT n.nspname::text, p.proname::text, \
            CASE p.prokind WHEN 'p' THEN 'procedure' ELSE 'function' END \
        FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
        WHERE p.prokind IN ('f', 'p') AND SCHEMA_FILTER \
          AND p.proname ILIKE $1::text ESCAPE '\\' \
     ) AS matches \
     ORDER BY (lower(name) = lower($2::text)) DESC, length(name), name, schema \
     LIMIT $3";

pub async fn list_databases(client: &Client) -> AppResult<Vec<DatabaseInfo>> {
    let rows = client
        .query(
            "SELECT datname::text FROM pg_database \
             WHERE datallowconn AND NOT datistemplate ORDER BY datname",
            &[],
        )
        .await
        .map_err(|error| query_error(&error))?;
    Ok(rows
        .iter()
        .map(|row| {
            let name: String = row.get(0);
            DatabaseInfo {
                is_system: SYSTEM_DATABASES.contains(&name.as_str()),
                name,
            }
        })
        .collect())
}

pub async fn list_objects(client: &Client, database: &str) -> AppResult<Vec<DbObject>> {
    let sql = OBJECTS_SQL.replace("SCHEMA_FILTER", SCHEMA_FILTER);
    let rows = client
        .query(&sql, &[])
        .await
        .map_err(|error| query_error(&error))?;
    let mut objects: Vec<DbObject> = rows
        .iter()
        .filter_map(|row| {
            let schema: String = row.get(0);
            let name: String = row.get(1);
            let raw_kind: String = row.get(2);
            object_kind(&raw_kind).map(|kind| DbObject {
                id: ObjectRef {
                    database: database.to_owned(),
                    schema: Some(schema),
                    name,
                },
                kind,
            })
        })
        .collect();
    objects.sort_by(|a, b| {
        a.id.schema
            .cmp(&b.id.schema)
            .then_with(|| kind_rank(a.kind).cmp(&kind_rank(b.kind)))
            .then_with(|| a.id.name.cmp(&b.id.name))
    });
    Ok(objects)
}

pub async fn list_columns(client: &Client, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
    let schema = object.schema.as_deref().unwrap_or(DEFAULT_SCHEMA);
    let rows = client
        .query(COLUMNS_SQL, &[&schema, &object.name])
        .await
        .map_err(|error| query_error(&error))?;
    if rows.is_empty() {
        return Err(AppError::not_found(format!("{schema}.{}", object.name)));
    }
    Ok(rows
        .iter()
        .map(|row| {
            let oid: u32 = row.get(2);
            ColumnInfo {
                name: row.get(0),
                data_type: row.get(1),
                kind: kind_from_oid(oid),
                nullable: row.get(3),
                primary_key: row.get(4),
            }
        })
        .collect())
}

pub async fn search_objects(
    client: &Client,
    database: &str,
    term: &str,
    limit: u32,
) -> AppResult<Vec<DbObject>> {
    let pattern = format!("%{}%", escape_like(term));
    let rows = client
        .query(
            SEARCH_SQL.replace("SCHEMA_FILTER", SCHEMA_FILTER).as_str(),
            &[&pattern, &term, &i64::from(limit)],
        )
        .await
        .map_err(|error| query_error(&error))?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            let schema: String = row.get(0);
            let name: String = row.get(1);
            let raw_kind: String = row.get(2);
            object_kind(&raw_kind).map(|kind| DbObject {
                id: ObjectRef {
                    database: database.to_owned(),
                    schema: Some(schema),
                    name,
                },
                kind,
            })
        })
        .collect())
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
        "procedure" => Some(ObjectKind::Procedure),
        "function" => Some(ObjectKind::Function),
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
    fn maps_catalog_kinds() {
        assert_eq!(object_kind("table"), Some(ObjectKind::Table));
        assert_eq!(object_kind("view"), Some(ObjectKind::View));
        assert_eq!(object_kind("procedure"), Some(ObjectKind::Procedure));
        assert_eq!(object_kind("sequence"), None);
    }
}

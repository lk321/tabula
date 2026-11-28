use tokio_postgres::Client;

use super::metadata::list_columns;
use super::{query_error, quote_ident};
use crate::db::types::{
    ForeignKeyInfo, IndexInfo, ObjectKind, ObjectRef, TableStructure, normalize_fk_action,
};
use crate::error::{AppError, AppResult};

const DEFAULT_SCHEMA: &str = "public";

const RELATION_SQL: &str = "SELECT c.oid, c.relkind::text \
     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = $1::text AND c.relname = $2::text AND c.relkind IN ('r', 'p', 'v', 'm', 'f')";

const ROUTINE_SQL: &str = "SELECT p.oid, p.prokind::text \
     FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
     WHERE n.nspname = $1::text AND p.proname = $2::text AND p.prokind IN ('f', 'p') \
     ORDER BY p.oid LIMIT 1";

const INDEXES_SQL: &str = "SELECT i.relname::text, ix.indisunique, ix.indisprimary, \
        ARRAY(SELECT pg_get_indexdef(ix.indexrelid, k, true) \
              FROM generate_series(1, ix.indnkeyatts::int) k ORDER BY k)::text[] \
     FROM pg_index ix JOIN pg_class i ON i.oid = ix.indexrelid \
     WHERE ix.indrelid = $1::oid ORDER BY ix.indisprimary DESC, i.relname";

const FOREIGN_KEYS_SQL: &str = "SELECT con.conname::text, \
        ARRAY(SELECT a.attname::text FROM unnest(con.conkey) WITH ORDINALITY u(attnum, ord) \
              JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = u.attnum \
              ORDER BY u.ord)::text[], \
        rn.nspname::text, rc.relname::text, \
        ARRAY(SELECT a.attname::text FROM unnest(con.confkey) WITH ORDINALITY u(attnum, ord) \
              JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = u.attnum \
              ORDER BY u.ord)::text[], \
        con.confupdtype::text, con.confdeltype::text \
     FROM pg_constraint con \
     JOIN pg_class rc ON rc.oid = con.confrelid \
     JOIN pg_namespace rn ON rn.oid = rc.relnamespace \
     WHERE con.contype = 'f' AND con.conrelid = $1::oid ORDER BY con.conname";

const COLUMN_DDL_SQL: &str = "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), \
        a.attnotnull, pg_get_expr(d.adbin, d.adrelid), a.attidentity::text, a.attgenerated::text \
     FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
     WHERE a.attrelid = $1::oid AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum";

const CONSTRAINTS_SQL: &str = "SELECT conname::text, pg_get_constraintdef(oid, true) \
     FROM pg_constraint WHERE conrelid = $1::oid AND contype IN ('p', 'u', 'c', 'f', 'x') \
     ORDER BY CASE contype WHEN 'p' THEN 0 WHEN 'u' THEN 1 WHEN 'c' THEN 2 ELSE 3 END, conname";

const STANDALONE_INDEXES_SQL: &str = "SELECT pg_get_indexdef(ix.indexrelid) FROM pg_index ix \
     JOIN pg_class i ON i.oid = ix.indexrelid \
     WHERE ix.indrelid = $1::oid AND NOT ix.indisprimary \
       AND NOT EXISTS (SELECT 1 FROM pg_constraint c WHERE c.conindid = ix.indexrelid) \
     ORDER BY i.relname";

struct ColumnDdl {
    name: String,
    data_type: String,
    not_null: bool,
    default: Option<String>,
    identity: String,
    generated: String,
}

pub async fn load_structure(client: &Client, object: &ObjectRef) -> AppResult<TableStructure> {
    let schema = object.schema.as_deref().unwrap_or(DEFAULT_SCHEMA);
    let (oid, relkind, kind) = resolve(client, schema, &object.name).await?;
    let is_relation = matches!(kind, ObjectKind::Table | ObjectKind::View);
    let has_keys = matches!(relkind.as_str(), "r" | "p");
    let columns = if is_relation {
        list_columns(client, object).await?
    } else {
        Vec::new()
    };
    let indexes = if has_keys || relkind == "m" {
        list_indexes(client, oid).await?
    } else {
        Vec::new()
    };
    let foreign_keys = if has_keys {
        list_foreign_keys(client, oid, &object.database).await?
    } else {
        Vec::new()
    };
    let ddl = build_ddl(client, oid, &relkind, schema, &object.name).await?;
    Ok(TableStructure {
        object: object.clone(),
        kind,
        columns,
        indexes,
        foreign_keys,
        ddl: Some(ddl),
    })
}

async fn resolve(
    client: &Client,
    schema: &str,
    name: &str,
) -> AppResult<(u32, String, ObjectKind)> {
    let relation = client
        .query_opt(RELATION_SQL, &[&schema, &name])
        .await
        .map_err(|error| query_error(&error))?;
    if let Some(row) = relation {
        let relkind: String = row.get(1);
        let kind = match relkind.as_str() {
            "v" | "m" => ObjectKind::View,
            _ => ObjectKind::Table,
        };
        return Ok((row.get(0), relkind, kind));
    }
    let routine = client
        .query_opt(ROUTINE_SQL, &[&schema, &name])
        .await
        .map_err(|error| query_error(&error))?;
    if let Some(row) = routine {
        let prokind: String = row.get(1);
        let kind = if prokind == "p" {
            ObjectKind::Procedure
        } else {
            ObjectKind::Function
        };
        return Ok((row.get(0), String::new(), kind));
    }
    Err(AppError::not_found(format!("{schema}.{name}")))
}

async fn list_indexes(client: &Client, oid: u32) -> AppResult<Vec<IndexInfo>> {
    let rows = client
        .query(INDEXES_SQL, &[&oid])
        .await
        .map_err(|error| query_error(&error))?;
    Ok(rows
        .iter()
        .map(|row| IndexInfo {
            name: row.get(0),
            unique: row.get(1),
            primary: row.get(2),
            columns: row.get(3),
        })
        .collect())
}

async fn list_foreign_keys(
    client: &Client,
    oid: u32,
    database: &str,
) -> AppResult<Vec<ForeignKeyInfo>> {
    let rows = client
        .query(FOREIGN_KEYS_SQL, &[&oid])
        .await
        .map_err(|error| query_error(&error))?;
    Ok(rows
        .iter()
        .map(|row| {
            let update: String = row.get(5);
            let delete: String = row.get(6);
            ForeignKeyInfo {
                name: row.get(0),
                columns: row.get(1),
                referenced: ObjectRef {
                    database: database.to_owned(),
                    schema: Some(row.get(2)),
                    name: row.get(3),
                },
                referenced_columns: row.get(4),
                on_update: fk_action(&update),
                on_delete: fk_action(&delete),
            }
        })
        .collect())
}

fn fk_action(code: &str) -> Option<String> {
    let word = match code {
        "a" => "NO ACTION",
        "r" => "RESTRICT",
        "c" => "CASCADE",
        "n" => "SET NULL",
        "d" => "SET DEFAULT",
        _ => return None,
    };
    normalize_fk_action(word)
}

async fn build_ddl(
    client: &Client,
    oid: u32,
    relkind: &str,
    schema: &str,
    name: &str,
) -> AppResult<String> {
    let target = format!("{}.{}", quote_ident(schema), quote_ident(name));
    match relkind {
        "v" | "m" => {
            let row = client
                .query_one("SELECT pg_get_viewdef($1::oid, true)", &[&oid])
                .await
                .map_err(|error| query_error(&error))?;
            let body: String = row.get(0);
            let keyword = if relkind == "m" {
                "MATERIALIZED VIEW"
            } else {
                "VIEW"
            };
            Ok(format!("CREATE {keyword} {target} AS\n{body}"))
        }
        "" => routine_ddl(client, oid).await,
        _ => table_ddl(client, oid, &target).await,
    }
}

async fn routine_ddl(client: &Client, oid: u32) -> AppResult<String> {
    let row = client
        .query_one("SELECT pg_get_functiondef($1::oid)", &[&oid])
        .await
        .map_err(|error| query_error(&error))?;
    Ok(row.get(0))
}

async fn table_ddl(client: &Client, oid: u32, target: &str) -> AppResult<String> {
    let columns = client
        .query(COLUMN_DDL_SQL, &[&oid])
        .await
        .map_err(|error| query_error(&error))?
        .iter()
        .map(|row| ColumnDdl {
            name: row.get(0),
            data_type: row.get(1),
            not_null: row.get(2),
            default: row.get(3),
            identity: row.get(4),
            generated: row.get(5),
        })
        .collect::<Vec<_>>();
    let constraints = client
        .query(CONSTRAINTS_SQL, &[&oid])
        .await
        .map_err(|error| query_error(&error))?
        .iter()
        .map(|row| (row.get::<_, String>(0), row.get::<_, String>(1)))
        .collect::<Vec<_>>();
    let indexes = client
        .query(STANDALONE_INDEXES_SQL, &[&oid])
        .await
        .map_err(|error| query_error(&error))?
        .iter()
        .map(|row| row.get::<_, String>(0))
        .collect::<Vec<_>>();
    Ok(render_table_ddl(target, &columns, &constraints, &indexes))
}

fn render_column(column: &ColumnDdl) -> String {
    let mut line = format!("{} {}", quote_ident(&column.name), column.data_type);
    match (column.identity.as_str(), column.generated.as_str()) {
        ("a", _) => line.push_str(" GENERATED ALWAYS AS IDENTITY"),
        ("d", _) => line.push_str(" GENERATED BY DEFAULT AS IDENTITY"),
        (_, "s") => {
            if let Some(expression) = &column.default {
                line = format!("{line} GENERATED ALWAYS AS ({expression}) STORED");
            }
        }
        _ => {
            if let Some(expression) = &column.default {
                line = format!("{line} DEFAULT {expression}");
            }
        }
    }
    if column.not_null {
        line.push_str(" NOT NULL");
    }
    line
}

fn render_table_ddl(
    target: &str,
    columns: &[ColumnDdl],
    constraints: &[(String, String)],
    indexes: &[String],
) -> String {
    let mut lines: Vec<String> = columns.iter().map(render_column).collect();
    lines.extend(
        constraints
            .iter()
            .map(|(name, definition)| format!("CONSTRAINT {} {definition}", quote_ident(name))),
    );
    let body = lines
        .iter()
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join(",\n");
    let mut ddl = format!("CREATE TABLE {target} (\n{body}\n);");
    for index in indexes {
        ddl = format!("{ddl}\n\n{index};");
    }
    ddl
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, data_type: &str) -> ColumnDdl {
        ColumnDdl {
            name: name.to_owned(),
            data_type: data_type.to_owned(),
            not_null: false,
            default: None,
            identity: String::new(),
            generated: String::new(),
        }
    }

    #[test]
    fn renders_columns_constraints_and_indexes() {
        let mut id = column("id", "integer");
        id.not_null = true;
        id.identity = "d".to_owned();
        let mut label = column("label", "text");
        label.default = Some("'x'::text".to_owned());
        let ddl = render_table_ddl(
            "\"public\".\"t\"",
            &[id, label],
            &[("t_pkey".to_owned(), "PRIMARY KEY (id)".to_owned())],
            &["CREATE INDEX t_label ON public.t (label)".to_owned()],
        );
        assert!(ddl.starts_with("CREATE TABLE \"public\".\"t\" (\n"));
        assert!(ddl.contains("\"id\" integer GENERATED BY DEFAULT AS IDENTITY NOT NULL,"));
        assert!(ddl.contains("\"label\" text DEFAULT 'x'::text,"));
        assert!(ddl.contains("CONSTRAINT \"t_pkey\" PRIMARY KEY (id)\n);"));
        assert!(ddl.ends_with("CREATE INDEX t_label ON public.t (label);"));
    }

    #[test]
    fn maps_foreign_key_action_codes() {
        assert_eq!(fk_action("c").as_deref(), Some("CASCADE"));
        assert_eq!(fk_action("n").as_deref(), Some("SET NULL"));
        assert_eq!(fk_action("a").as_deref(), Some("NO ACTION"));
        assert_eq!(fk_action("x"), None);
    }
}

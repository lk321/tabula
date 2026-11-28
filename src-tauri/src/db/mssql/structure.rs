use tiberius::{Row, ToSql};

use super::metadata::{
    ColumnMeta, int, load_columns, quote_ident, render_data_type, schema_of, text,
};
use super::pool::MssqlClient;
use super::query::query_error;
use crate::db::types::{
    ForeignKeyInfo, IndexInfo, ObjectKind, ObjectRef, TableStructure, normalize_fk_action,
};
use crate::error::{AppError, AppResult};

struct ColumnDdl {
    name: String,
    data_type: String,
    nullable: bool,
    identity: Option<(String, String)>,
    default: Option<String>,
}

fn resolve_sql(database: &str) -> String {
    let db = quote_ident(database);
    format!(
        "SELECT CAST(o.object_id AS int), CAST(RTRIM(o.type) AS nvarchar(2)) \
         FROM {db}.sys.objects o JOIN {db}.sys.schemas s ON s.schema_id = o.schema_id \
         WHERE s.name = @P1 AND o.name = @P2 AND o.type IN ('U', 'V', 'P', 'FN', 'IF', 'TF')"
    )
}

fn column_ddl_sql(database: &str) -> String {
    let db = quote_ident(database);
    format!(
        "SELECT c.name, t.name, CAST(c.max_length AS int), CAST(c.precision AS int), \
                CAST(c.scale AS int), CAST(c.is_nullable AS int), CAST(c.is_identity AS int), \
                CAST(ic.seed_value AS nvarchar(40)), CAST(ic.increment_value AS nvarchar(40)), \
                dc.definition \
         FROM {db}.sys.columns c \
         JOIN {db}.sys.types t ON t.user_type_id = c.user_type_id \
         LEFT JOIN {db}.sys.identity_columns ic \
           ON ic.object_id = c.object_id AND ic.column_id = c.column_id \
         LEFT JOIN {db}.sys.default_constraints dc \
           ON dc.parent_object_id = c.object_id AND dc.parent_column_id = c.column_id \
         WHERE c.object_id = @P1 ORDER BY c.column_id"
    )
}

fn indexes_sql(database: &str) -> String {
    let db = quote_ident(database);
    format!(
        "SELECT i.name, CAST(i.is_unique AS int), CAST(i.is_primary_key AS int), col.name \
         FROM {db}.sys.indexes i \
         JOIN {db}.sys.index_columns ic ON ic.object_id = i.object_id AND ic.index_id = i.index_id \
         JOIN {db}.sys.columns col ON col.object_id = ic.object_id AND col.column_id = ic.column_id \
         WHERE i.object_id = @P1 AND i.type > 0 AND ic.is_included_column = 0 \
         ORDER BY i.is_primary_key DESC, i.name, ic.key_ordinal"
    )
}

fn foreign_keys_sql(database: &str) -> String {
    let db = quote_ident(database);
    format!(
        "SELECT fk.name, pc.name, rs.name, ro.name, rc.name, \
                fk.update_referential_action_desc, fk.delete_referential_action_desc \
         FROM {db}.sys.foreign_keys fk \
         JOIN {db}.sys.foreign_key_columns fkc ON fkc.constraint_object_id = fk.object_id \
         JOIN {db}.sys.columns pc \
           ON pc.object_id = fkc.parent_object_id AND pc.column_id = fkc.parent_column_id \
         JOIN {db}.sys.columns rc \
           ON rc.object_id = fkc.referenced_object_id AND rc.column_id = fkc.referenced_column_id \
         JOIN {db}.sys.objects ro ON ro.object_id = fk.referenced_object_id \
         JOIN {db}.sys.schemas rs ON rs.schema_id = ro.schema_id \
         WHERE fk.parent_object_id = @P1 ORDER BY fk.name, fkc.constraint_column_id"
    )
}

fn definition_sql(database: &str) -> String {
    format!(
        "SELECT m.definition FROM {}.sys.sql_modules m WHERE m.object_id = @P1",
        quote_ident(database)
    )
}

async fn fetch(
    client: &mut MssqlClient,
    sql: String,
    params: &[&dyn ToSql],
) -> AppResult<Vec<Row>> {
    client
        .query(sql, params)
        .await
        .map_err(query_error)?
        .into_first_result()
        .await
        .map_err(query_error)
}

pub async fn load_structure(
    client: &mut MssqlClient,
    object: &ObjectRef,
) -> AppResult<TableStructure> {
    let schema = schema_of(object).to_owned();
    let (object_id, kind) = resolve(client, object, &schema).await?;
    let (columns, indexes, foreign_keys) = if kind == ObjectKind::Table {
        let columns = load_columns(client, object).await?;
        let indexes = list_indexes(client, object, object_id).await?;
        let keys = list_foreign_keys(client, object, object_id).await?;
        (columns, indexes, keys)
    } else if kind == ObjectKind::View {
        (load_columns(client, object).await?, Vec::new(), Vec::new())
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };
    let ddl = if kind == ObjectKind::Table {
        Some(table_ddl(client, object, object_id, &schema, &indexes).await?)
    } else {
        module_definition(client, object, object_id).await?
    };
    Ok(TableStructure {
        object: object.clone(),
        kind,
        columns: columns
            .into_iter()
            .map(|column: ColumnMeta| column.info)
            .collect(),
        indexes,
        foreign_keys,
        ddl,
    })
}

async fn resolve(
    client: &mut MssqlClient,
    object: &ObjectRef,
    schema: &str,
) -> AppResult<(i32, ObjectKind)> {
    let params: [&dyn ToSql; 2] = [&schema, &object.name];
    let rows = fetch(client, resolve_sql(&object.database), &params).await?;
    let found = match rows.first() {
        Some(row) => int(row, 0)?.map(|id| (id, text(row, 1))),
        None => None,
    };
    let Some((object_id, code)) = found else {
        return Err(AppError::not_found(format!(
            "{}.{schema}.{}",
            object.database, object.name
        )));
    };
    let kind = match code?.as_str() {
        "U" => ObjectKind::Table,
        "V" => ObjectKind::View,
        "P" => ObjectKind::Procedure,
        _ => ObjectKind::Function,
    };
    Ok((object_id, kind))
}

async fn module_definition(
    client: &mut MssqlClient,
    object: &ObjectRef,
    object_id: i32,
) -> AppResult<Option<String>> {
    let params: [&dyn ToSql; 1] = [&object_id];
    let rows = fetch(client, definition_sql(&object.database), &params).await?;
    Ok(match rows.first() {
        Some(row) => row
            .try_get::<&str, _>(0)
            .map_err(query_error)?
            .map(str::to_owned),
        None => None,
    })
}

async fn list_indexes(
    client: &mut MssqlClient,
    object: &ObjectRef,
    object_id: i32,
) -> AppResult<Vec<IndexInfo>> {
    let params: [&dyn ToSql; 1] = [&object_id];
    let rows = fetch(client, indexes_sql(&object.database), &params).await?;
    let mut indexes: Vec<IndexInfo> = Vec::new();
    for row in &rows {
        let name = text(row, 0)?;
        let column = text(row, 3)?;
        match indexes.last_mut() {
            Some(last) if last.name == name => last.columns.push(column),
            _ => indexes.push(IndexInfo {
                unique: int(row, 1)?.is_some_and(|flag| flag != 0),
                primary: int(row, 2)?.is_some_and(|flag| flag != 0),
                columns: vec![column],
                name,
            }),
        }
    }
    Ok(indexes)
}

async fn list_foreign_keys(
    client: &mut MssqlClient,
    object: &ObjectRef,
    object_id: i32,
) -> AppResult<Vec<ForeignKeyInfo>> {
    let params: [&dyn ToSql; 1] = [&object_id];
    let rows = fetch(client, foreign_keys_sql(&object.database), &params).await?;
    let mut keys: Vec<ForeignKeyInfo> = Vec::new();
    for row in &rows {
        let name = text(row, 0)?;
        let column = text(row, 1)?;
        let referenced_column = text(row, 4)?;
        match keys.last_mut() {
            Some(last) if last.name == name => {
                last.columns.push(column);
                last.referenced_columns.push(referenced_column);
            }
            _ => keys.push(ForeignKeyInfo {
                name,
                columns: vec![column],
                referenced: ObjectRef {
                    database: object.database.clone(),
                    schema: Some(text(row, 2)?),
                    name: text(row, 3)?,
                },
                referenced_columns: vec![referenced_column],
                on_update: normalize_fk_action(&text(row, 5)?),
                on_delete: normalize_fk_action(&text(row, 6)?),
            }),
        }
    }
    Ok(keys)
}

async fn table_ddl(
    client: &mut MssqlClient,
    object: &ObjectRef,
    object_id: i32,
    schema: &str,
    indexes: &[IndexInfo],
) -> AppResult<String> {
    let params: [&dyn ToSql; 1] = [&object_id];
    let rows = fetch(client, column_ddl_sql(&object.database), &params).await?;
    let columns = rows.iter().map(column_ddl).collect::<AppResult<Vec<_>>>()?;
    let target = format!("{}.{}", quote_ident(schema), quote_ident(&object.name));
    Ok(render_table_ddl(&target, &columns, indexes))
}

fn column_ddl(row: &Row) -> AppResult<ColumnDdl> {
    let type_name = text(row, 1)?;
    let max_length = int(row, 2)?;
    let wide = matches!(
        type_name.to_ascii_lowercase().as_str(),
        "nchar" | "nvarchar"
    );
    let char_length = max_length.map(|length| {
        if wide && length > 0 {
            length / 2
        } else {
            length
        }
    });
    let scale = int(row, 4)?;
    let identity = if int(row, 6)?.is_some_and(|flag| flag != 0) {
        Some((
            row.try_get::<&str, _>(7)
                .map_err(query_error)?
                .unwrap_or("1")
                .to_owned(),
            row.try_get::<&str, _>(8)
                .map_err(query_error)?
                .unwrap_or("1")
                .to_owned(),
        ))
    } else {
        None
    };
    Ok(ColumnDdl {
        name: text(row, 0)?,
        data_type: render_data_type(&type_name, char_length, int(row, 3)?, scale, scale),
        nullable: int(row, 5)?.is_some_and(|flag| flag != 0),
        identity,
        default: row
            .try_get::<&str, _>(9)
            .map_err(query_error)?
            .map(str::to_owned),
    })
}

fn render_column(column: &ColumnDdl) -> String {
    let mut line = format!("{} {}", quote_ident(&column.name), column.data_type);
    if let Some((seed, increment)) = &column.identity {
        line = format!("{line} IDENTITY({seed},{increment})");
    }
    line.push_str(if column.nullable {
        " NULL"
    } else {
        " NOT NULL"
    });
    if let Some(default) = &column.default {
        line = format!("{line} DEFAULT {default}");
    }
    line
}

fn render_table_ddl(target: &str, columns: &[ColumnDdl], indexes: &[IndexInfo]) -> String {
    let mut lines: Vec<String> = columns.iter().map(render_column).collect();
    if let Some(primary) = indexes.iter().find(|index| index.primary) {
        let keys = primary
            .columns
            .iter()
            .map(|column| quote_ident(column))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!(
            "CONSTRAINT {} PRIMARY KEY ({keys})",
            quote_ident(&primary.name)
        ));
    }
    let body = lines
        .iter()
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join(",\n");
    format!("CREATE TABLE {target} (\n{body}\n);")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_identity_default_and_primary_key() {
        let columns = vec![
            ColumnDdl {
                name: "id".to_owned(),
                data_type: "int".to_owned(),
                nullable: false,
                identity: Some(("1".to_owned(), "1".to_owned())),
                default: None,
            },
            ColumnDdl {
                name: "label".to_owned(),
                data_type: "nvarchar(20)".to_owned(),
                nullable: true,
                identity: None,
                default: Some("('x')".to_owned()),
            },
        ];
        let indexes = vec![IndexInfo {
            name: "PK_t".to_owned(),
            columns: vec!["id".to_owned()],
            unique: true,
            primary: true,
        }];
        let ddl = render_table_ddl("[dbo].[t]", &columns, &indexes);
        assert!(ddl.contains("[id] int IDENTITY(1,1) NOT NULL,"));
        assert!(ddl.contains("[label] nvarchar(20) NULL DEFAULT ('x'),"));
        assert!(ddl.contains("CONSTRAINT [PK_t] PRIMARY KEY ([id])\n);"));
    }
}

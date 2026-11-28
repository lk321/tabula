use tiberius::{Row, ToSql};

use super::convert::kind_for_type_name;
use super::pool::MssqlClient;
use super::query::query_error;
use crate::db::types::{ColumnInfo, DatabaseInfo, DbObject, ObjectKind, ObjectRef, Page};
use crate::error::{AppError, AppResult};

const DEFAULT_SCHEMA: &str = "dbo";
const LAST_SYSTEM_DATABASE_ID: i32 = 4;

const DATABASES_SQL: &str = "SELECT name, database_id FROM sys.databases ORDER BY name";

const SEARCHABLE_DATABASES_SQL: &str = "SELECT name FROM sys.databases \
     WHERE state_desc = 'ONLINE' AND HAS_DBACCESS(name) = 1 AND database_id > 4 ORDER BY name";

pub struct ColumnMeta {
    pub info: ColumnInfo,
    pub pk_ordinal: Option<i32>,
}

pub fn quote_ident(name: &str) -> String {
    format!("[{}]", name.replace(']', "]]"))
}

pub fn page_sql(object: &ObjectRef, page: Page, order_by: &[String]) -> String {
    let order = if order_by.is_empty() {
        "(SELECT NULL)".to_owned()
    } else {
        order_by
            .iter()
            .map(|column| quote_ident(column))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "SELECT * FROM {}.{}.{} ORDER BY {} OFFSET {} ROWS FETCH NEXT {} ROWS ONLY",
        quote_ident(&object.database),
        quote_ident(schema_of(object)),
        quote_ident(&object.name),
        order,
        page.offset,
        u64::from(page.limit) + 1
    )
}

pub fn schema_of(object: &ObjectRef) -> &str {
    object.schema.as_deref().unwrap_or(DEFAULT_SCHEMA)
}

pub fn render_data_type(
    data_type: &str,
    char_length: Option<i32>,
    precision: Option<i32>,
    scale: Option<i32>,
    datetime_precision: Option<i32>,
) -> String {
    let name = data_type.to_ascii_lowercase();
    let suffix = match name.as_str() {
        "char" | "varchar" | "nchar" | "nvarchar" | "binary" | "varbinary" => match char_length {
            Some(-1) => "(max)".to_owned(),
            Some(length) => format!("({length})"),
            None => String::new(),
        },
        "decimal" | "numeric" => match (precision, scale) {
            (Some(p), Some(s)) => format!("({p},{s})"),
            _ => String::new(),
        },
        "time" | "datetime2" | "datetimeoffset" => {
            datetime_precision.map_or_else(String::new, |p| format!("({p})"))
        }
        _ => String::new(),
    };
    format!("{name}{suffix}")
}

fn tables_sql(database: &str) -> String {
    let db = quote_ident(database);
    format!(
        "SELECT s.name, o.name, CAST(RTRIM(o.type) AS nvarchar(2)) \
         FROM {db}.sys.objects o JOIN {db}.sys.schemas s ON s.schema_id = o.schema_id \
         WHERE o.is_ms_shipped = 0 AND o.type IN ('U', 'V', 'P', 'FN', 'IF', 'TF') \
         ORDER BY CASE RTRIM(o.type) WHEN 'U' THEN 0 WHEN 'V' THEN 1 WHEN 'P' THEN 2 ELSE 3 END, \
         s.name, o.name"
    )
}

pub fn like_pattern(term: &str) -> String {
    let mut pattern = String::with_capacity(term.len() + 2);
    pattern.push('%');
    for ch in term.chars() {
        if matches!(ch, '\\' | '%' | '_' | '[') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

pub fn search_sql(databases: &[String]) -> Option<String> {
    if databases.is_empty() {
        return None;
    }
    let branches = databases
        .iter()
        .map(|database| {
            let db = quote_ident(database);
            format!(
                "SELECT N'{literal}' AS database_name, \
                 s.name COLLATE DATABASE_DEFAULT AS schema_name, \
                 o.name COLLATE DATABASE_DEFAULT AS object_name, \
                 CAST(RTRIM(o.type) AS nvarchar(2)) AS type_code \
                 FROM {db}.sys.objects o JOIN {db}.sys.schemas s ON s.schema_id = o.schema_id \
                 WHERE o.is_ms_shipped = 0 AND o.type IN ('U', 'V', 'P', 'FN', 'IF', 'TF') \
                 AND o.name LIKE @P1 ESCAPE '\\'",
                literal = database.replace('\'', "''"),
            )
        })
        .collect::<Vec<_>>()
        .join(" UNION ALL ");
    Some(format!(
        "SELECT TOP (@P2) database_name, schema_name, object_name, type_code FROM ({branches}) x \
         ORDER BY CASE WHEN x.object_name = @P3 THEN 0 ELSE 1 END, LEN(x.object_name), \
         x.object_name"
    ))
}

fn columns_sql(database: &str) -> String {
    let db = quote_ident(database);
    format!(
        "SELECT c.COLUMN_NAME, c.DATA_TYPE, \
         CAST(c.CHARACTER_MAXIMUM_LENGTH AS int), CAST(c.NUMERIC_PRECISION AS int), \
         CAST(c.NUMERIC_SCALE AS int), CAST(c.DATETIME_PRECISION AS int), \
         CAST(CASE WHEN c.IS_NULLABLE = 'YES' THEN 1 ELSE 0 END AS int), \
         CAST(pk.ORDINAL_POSITION AS int) \
         FROM {db}.INFORMATION_SCHEMA.COLUMNS c \
         LEFT JOIN (SELECT k.TABLE_SCHEMA, k.TABLE_NAME, k.COLUMN_NAME, k.ORDINAL_POSITION \
           FROM {db}.INFORMATION_SCHEMA.TABLE_CONSTRAINTS t \
           JOIN {db}.INFORMATION_SCHEMA.KEY_COLUMN_USAGE k \
             ON k.CONSTRAINT_SCHEMA = t.CONSTRAINT_SCHEMA AND k.CONSTRAINT_NAME = t.CONSTRAINT_NAME \
           WHERE t.CONSTRAINT_TYPE = 'PRIMARY KEY') pk \
           ON pk.TABLE_SCHEMA = c.TABLE_SCHEMA AND pk.TABLE_NAME = c.TABLE_NAME \
           AND pk.COLUMN_NAME = c.COLUMN_NAME \
         WHERE c.TABLE_SCHEMA = @P1 AND c.TABLE_NAME = @P2 \
         ORDER BY c.ORDINAL_POSITION"
    )
}

pub(super) fn text(row: &Row, index: usize) -> AppResult<String> {
    Ok(row
        .try_get::<&str, _>(index)
        .map_err(query_error)?
        .unwrap_or_default()
        .to_owned())
}

pub(super) fn int(row: &Row, index: usize) -> AppResult<Option<i32>> {
    row.try_get::<i32, _>(index).map_err(query_error)
}

fn object_kind(code: &str) -> Option<ObjectKind> {
    match code {
        "U" => Some(ObjectKind::Table),
        "V" => Some(ObjectKind::View),
        "P" => Some(ObjectKind::Procedure),
        "FN" | "IF" | "TF" => Some(ObjectKind::Function),
        _ => None,
    }
}

pub async fn list_databases(client: &mut MssqlClient) -> AppResult<Vec<DatabaseInfo>> {
    let rows = client
        .simple_query(DATABASES_SQL)
        .await
        .map_err(query_error)?
        .into_first_result()
        .await
        .map_err(query_error)?;
    rows.iter()
        .map(|row| {
            Ok(DatabaseInfo {
                name: text(row, 0)?,
                is_system: int(row, 1)?.is_some_and(|id| id <= LAST_SYSTEM_DATABASE_ID),
            })
        })
        .collect()
}

pub async fn list_objects(client: &mut MssqlClient, database: &str) -> AppResult<Vec<DbObject>> {
    let rows = client
        .simple_query(tables_sql(database))
        .await
        .map_err(query_error)?
        .into_first_result()
        .await
        .map_err(query_error)?;
    let mut objects = Vec::with_capacity(rows.len());
    for row in &rows {
        let Some(kind) = object_kind(&text(row, 2)?) else {
            continue;
        };
        objects.push(DbObject {
            id: ObjectRef {
                database: database.to_owned(),
                schema: Some(text(row, 0)?),
                name: text(row, 1)?,
            },
            kind,
        });
    }
    Ok(objects)
}

pub async fn search_objects(
    client: &mut MssqlClient,
    term: &str,
    limit: u32,
) -> AppResult<Vec<DbObject>> {
    let databases = client
        .simple_query(SEARCHABLE_DATABASES_SQL)
        .await
        .map_err(query_error)?
        .into_first_result()
        .await
        .map_err(query_error)?
        .iter()
        .map(|row| text(row, 0))
        .collect::<AppResult<Vec<_>>>()?;
    let Some(sql) = search_sql(&databases) else {
        return Ok(Vec::new());
    };
    let pattern = like_pattern(term);
    let limit = i64::from(limit);
    let params: [&dyn ToSql; 3] = [&pattern, &limit, &term];
    let rows = client
        .query(sql, &params)
        .await
        .map_err(query_error)?
        .into_first_result()
        .await
        .map_err(query_error)?;
    let mut objects = Vec::with_capacity(rows.len());
    for row in &rows {
        let Some(kind) = object_kind(&text(row, 3)?) else {
            continue;
        };
        objects.push(DbObject {
            id: ObjectRef {
                database: text(row, 0)?,
                schema: Some(text(row, 1)?),
                name: text(row, 2)?,
            },
            kind,
        });
    }
    Ok(objects)
}

pub async fn load_columns(
    client: &mut MssqlClient,
    object: &ObjectRef,
) -> AppResult<Vec<ColumnMeta>> {
    let schema = schema_of(object).to_owned();
    let params: [&dyn ToSql; 2] = [&schema, &object.name];
    let rows = client
        .query(columns_sql(&object.database), &params)
        .await
        .map_err(query_error)?
        .into_first_result()
        .await
        .map_err(query_error)?;
    if rows.is_empty() {
        return Err(AppError::not_found(format!(
            "{}.{}.{}",
            object.database, schema, object.name
        )));
    }
    rows.iter().map(column_meta).collect()
}

fn column_meta(row: &Row) -> AppResult<ColumnMeta> {
    let data_type = text(row, 1)?;
    let pk_ordinal = int(row, 7)?;
    Ok(ColumnMeta {
        info: ColumnInfo {
            name: text(row, 0)?,
            kind: kind_for_type_name(&data_type),
            data_type: render_data_type(
                &data_type,
                int(row, 2)?,
                int(row, 3)?,
                int(row, 4)?,
                int(row, 5)?,
            ),
            nullable: int(row, 6)?.is_some_and(|flag| flag != 0),
            primary_key: pk_ordinal.is_some(),
        },
        pk_ordinal,
    })
}

pub fn primary_key_columns(columns: &[ColumnMeta]) -> Vec<String> {
    let mut keyed: Vec<(i32, &str)> = columns
        .iter()
        .filter_map(|c| c.pk_ordinal.map(|ordinal| (ordinal, c.info.name.as_str())))
        .collect();
    keyed.sort_unstable_by_key(|(ordinal, _)| *ordinal);
    keyed.into_iter().map(|(_, name)| name.to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::types::ColumnKind;

    fn object(schema: Option<&str>) -> ObjectRef {
        ObjectRef {
            database: "shop".to_owned(),
            schema: schema.map(str::to_owned),
            name: "orders".to_owned(),
        }
    }

    #[test]
    fn quote_ident_doubles_closing_brackets() {
        assert_eq!(quote_ident("plain"), "[plain]");
        assert_eq!(quote_ident("we]ird"), "[we]]ird]");
        assert_eq!(quote_ident("a]]b"), "[a]]]]b]");
    }

    #[test]
    fn like_pattern_escapes_wildcards() {
        assert_eq!(like_pattern("order"), "%order%");
        assert_eq!(like_pattern("a_b"), "%a\\_b%");
        assert_eq!(like_pattern("50%"), "%50\\%%");
        assert_eq!(like_pattern("[x]"), "%\\[x]%");
        assert_eq!(like_pattern("a\\b"), "%a\\\\b%");
        assert_eq!(like_pattern(""), "%%");
    }

    #[test]
    fn search_sql_is_none_without_databases() {
        assert_eq!(search_sql(&[]), None);
    }

    #[test]
    fn search_sql_unions_one_branch_per_database() {
        let sql = search_sql(&["shop".to_owned(), "we]ird'db".to_owned()]).unwrap();
        assert_eq!(sql.matches(" UNION ALL ").count(), 1);
        assert!(sql.starts_with("SELECT TOP (@P2) "));
        assert!(sql.contains("FROM [shop].sys.objects o JOIN [shop].sys.schemas s"));
        assert!(sql.contains("FROM [we]]ird'db].sys.objects o JOIN [we]]ird'db].sys.schemas s"));
        assert!(sql.contains("N'we]ird''db' AS database_name"));
        assert_eq!(sql.matches("LIKE @P1 ESCAPE '\\'").count(), 2);
        assert!(sql.contains("ORDER BY CASE WHEN x.object_name = @P3 THEN 0 ELSE 1 END"));
    }

    #[test]
    fn search_sql_single_database_has_no_union() {
        let sql = search_sql(&["shop".to_owned()]).unwrap();
        assert!(!sql.contains("UNION ALL"));
    }

    #[test]
    fn page_sql_orders_by_primary_key() {
        let sql = page_sql(
            &object(Some("sales")),
            Page {
                offset: 500,
                limit: 500,
            },
            &["id".to_owned(), "ten]ant".to_owned()],
        );
        assert_eq!(
            sql,
            "SELECT * FROM [shop].[sales].[orders] ORDER BY [id], [ten]]ant] \
             OFFSET 500 ROWS FETCH NEXT 501 ROWS ONLY"
        );
    }

    #[test]
    fn page_sql_without_primary_key_uses_constant_order() {
        let sql = page_sql(
            &object(None),
            Page {
                offset: 0,
                limit: 10,
            },
            &[],
        );
        assert_eq!(
            sql,
            "SELECT * FROM [shop].[dbo].[orders] ORDER BY (SELECT NULL) \
             OFFSET 0 ROWS FETCH NEXT 11 ROWS ONLY"
        );
    }

    #[test]
    fn page_sql_survives_maximum_limit() {
        let sql = page_sql(
            &object(None),
            Page {
                offset: u64::MAX,
                limit: u32::MAX,
            },
            &[],
        );
        assert!(sql.ends_with("FETCH NEXT 4294967296 ROWS ONLY"));
    }

    #[test]
    fn renders_data_types_like_ssms() {
        assert_eq!(
            render_data_type("nvarchar", Some(50), None, None, None),
            "nvarchar(50)"
        );
        assert_eq!(
            render_data_type("NVARCHAR", Some(-1), None, None, None),
            "nvarchar(max)"
        );
        assert_eq!(
            render_data_type("varbinary", Some(-1), None, None, None),
            "varbinary(max)"
        );
        assert_eq!(
            render_data_type("decimal", None, Some(18), Some(2), None),
            "decimal(18,2)"
        );
        assert_eq!(
            render_data_type("int", None, Some(10), Some(0), None),
            "int"
        );
        assert_eq!(
            render_data_type("datetime2", None, None, None, Some(7)),
            "datetime2(7)"
        );
        assert_eq!(
            render_data_type("datetime", None, None, None, Some(3)),
            "datetime"
        );
        assert_eq!(render_data_type("xml", None, None, None, None), "xml");
        assert_eq!(
            render_data_type("text", Some(i32::MAX), None, None, None),
            "text"
        );
    }

    #[test]
    fn primary_key_columns_follow_key_order() {
        let column = |name: &str, pk_ordinal: Option<i32>| ColumnMeta {
            info: ColumnInfo {
                name: name.to_owned(),
                data_type: "int".to_owned(),
                kind: ColumnKind::Integer,
                nullable: false,
                primary_key: pk_ordinal.is_some(),
            },
            pk_ordinal,
        };
        let columns = [
            column("a", Some(2)),
            column("b", None),
            column("c", Some(1)),
        ];
        assert_eq!(primary_key_columns(&columns), vec!["c", "a"]);
    }

    #[test]
    fn maps_object_type_codes() {
        assert_eq!(object_kind("U"), Some(ObjectKind::Table));
        assert_eq!(object_kind("V"), Some(ObjectKind::View));
        assert_eq!(object_kind("P"), Some(ObjectKind::Procedure));
        assert_eq!(object_kind("TF"), Some(ObjectKind::Function));
        assert_eq!(object_kind("IF"), Some(ObjectKind::Function));
        assert_eq!(object_kind("FN"), Some(ObjectKind::Function));
        assert_eq!(object_kind("X"), None);
    }
}

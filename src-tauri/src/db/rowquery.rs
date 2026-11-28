use std::fmt::Write;

use serde::Deserialize;
use serde_json::Value as Json;
use sqlparser::ast::Statement;
use sqlparser::dialect::{Dialect, MsSqlDialect, MySqlDialect, PostgreSqlDialect, SQLiteDialect};
use sqlparser::parser::Parser;
use sqlparser::tokenizer::{Token, Tokenizer};

use super::types::{ColumnInfo, ColumnKind, ObjectRef, Page};
use super::value::Value;
use crate::error::{AppError, AppResult};

const READ_ONLY_MESSAGE: &str = "The WHERE condition must be a read-only expression";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Like,
    NotLike,
    In,
    NotIn,
    IsNull,
    IsNotNull,
    Between,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowFilter {
    pub column: String,
    pub op: FilterOp,
    #[serde(default)]
    pub values: Vec<Json>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortKey {
    pub column: String,
    #[serde(default)]
    pub descending: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RowQuery {
    pub filters: Vec<RowFilter>,
    pub raw_where: Option<String>,
    pub sort: Vec<SortKey>,
}

impl RowQuery {
    pub fn is_empty(&self) -> bool {
        self.filters.is_empty() && self.raw_where_text().is_none() && self.sort.is_empty()
    }

    fn raw_where_text(&self) -> Option<&str> {
        self.raw_where
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    MySql,
    Postgres,
    Sqlite,
    Mssql,
}

impl Flavor {
    pub fn quote(self, name: &str) -> String {
        match self {
            Self::MySql => format!("`{}`", name.replace('`', "``")),
            Self::Mssql => format!("[{}]", name.replace(']', "]]")),
            Self::Postgres | Self::Sqlite => format!("\"{}\"", name.replace('"', "\"\"")),
        }
    }

    fn dialect(self) -> &'static dyn Dialect {
        match self {
            Self::MySql => &MySqlDialect {},
            Self::Mssql => &MsSqlDialect {},
            Self::Postgres => &PostgreSqlDialect {},
            Self::Sqlite => &SQLiteDialect {},
        }
    }

    pub(crate) fn table(self, object: &ObjectRef, default_schema: &str) -> String {
        match self {
            Self::MySql | Self::Sqlite => {
                format!(
                    "{}.{}",
                    self.quote(&object.database),
                    self.quote(&object.name)
                )
            }
            Self::Postgres => match &object.schema {
                Some(schema) => format!("{}.{}", self.quote(schema), self.quote(&object.name)),
                None => self.quote(&object.name),
            },
            Self::Mssql => format!(
                "{}.{}.{}",
                self.quote(&object.database),
                self.quote(object.schema.as_deref().unwrap_or(default_schema)),
                self.quote(&object.name)
            ),
        }
    }

    fn string_literal(self, text: &str) -> AppResult<String> {
        if text.contains('\0') {
            return Err(AppError::query(
                "filter values cannot contain NUL characters",
            ));
        }
        let doubled = text.replace('\'', "''");
        Ok(match self {
            Self::MySql => format!("'{}'", doubled.replace('\\', "\\\\")),
            Self::Mssql => format!("N'{doubled}'"),
            Self::Postgres if doubled.contains('\\') => {
                format!("E'{}'", doubled.replace('\\', "\\\\"))
            }
            Self::Postgres | Self::Sqlite => format!("'{doubled}'"),
        })
    }

    fn bool_literal(self, value: bool) -> &'static str {
        match (self, value) {
            (Self::Postgres, true) => "TRUE",
            (Self::Postgres, false) => "FALSE",
            (_, true) => "1",
            (_, false) => "0",
        }
    }

    fn text_cast(self, column: &str) -> String {
        match self {
            Self::Postgres => format!("{column}::text"),
            Self::Mssql => format!("CAST({column} AS NVARCHAR(MAX))"),
            Self::MySql | Self::Sqlite => column.to_owned(),
        }
    }
}

fn number_literal(value: &Json) -> Option<String> {
    let text = match value {
        Json::Number(number) => number.to_string(),
        Json::String(text) => text.trim().to_owned(),
        _ => return None,
    };
    let parsed = text.parse::<f64>().ok()?;
    parsed.is_finite().then_some(text)
}

pub(crate) fn literal(flavor: Flavor, column: &ColumnInfo, value: &Json) -> AppResult<String> {
    match (value, column.kind) {
        (Json::Null, _) => Ok("NULL".to_owned()),
        (_, ColumnKind::Integer | ColumnKind::Float | ColumnKind::Decimal) => number_literal(value)
            .ok_or_else(|| {
                AppError::query(format!(
                    "{value} is not a number for column {}",
                    column.name
                ))
            }),
        (Json::Bool(flag), ColumnKind::Bool) => Ok(flavor.bool_literal(*flag).to_owned()),
        (Json::String(text), ColumnKind::Bool) => match text.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "t" | "yes" => Ok(flavor.bool_literal(true).to_owned()),
            "false" | "0" | "f" | "no" => Ok(flavor.bool_literal(false).to_owned()),
            _ => Err(AppError::query(format!(
                "\"{text}\" is not a boolean for column {}",
                column.name
            ))),
        },
        (Json::String(text), _) => flavor.string_literal(text),
        (other, _) => flavor.string_literal(&other.to_string()),
    }
}

fn single(filter: &RowFilter) -> AppResult<&Json> {
    filter
        .values
        .first()
        .ok_or_else(|| AppError::query(format!("filter on {} needs a value", filter.column)))
}

fn condition(flavor: Flavor, columns: &[ColumnInfo], filter: &RowFilter) -> AppResult<String> {
    let info = columns
        .iter()
        .find(|column| column.name == filter.column)
        .ok_or_else(|| AppError::query(format!("unknown column {}", filter.column)))?;
    let name = flavor.quote(&info.name);
    let lit = |value: &Json| literal(flavor, info, value);
    let compare = |symbol: &str, null_form: &str| -> AppResult<String> {
        let value = single(filter)?;
        if value.is_null() {
            Ok(format!("{name} {null_form}"))
        } else {
            Ok(format!("{name} {symbol} {}", lit(value)?))
        }
    };
    match filter.op {
        FilterOp::Eq => compare("=", "IS NULL"),
        FilterOp::Ne => compare("<>", "IS NOT NULL"),
        FilterOp::Lt => Ok(format!("{name} < {}", lit(single(filter)?)?)),
        FilterOp::Le => Ok(format!("{name} <= {}", lit(single(filter)?)?)),
        FilterOp::Gt => Ok(format!("{name} > {}", lit(single(filter)?)?)),
        FilterOp::Ge => Ok(format!("{name} >= {}", lit(single(filter)?)?)),
        FilterOp::Like | FilterOp::NotLike => {
            let keyword = if filter.op == FilterOp::Like {
                "LIKE"
            } else {
                "NOT LIKE"
            };
            let target = if info.kind == ColumnKind::Text {
                name
            } else {
                flavor.text_cast(&name)
            };
            let pattern = flavor.string_literal(&match single(filter)? {
                Json::String(text) => text.clone(),
                other => other.to_string(),
            })?;
            Ok(format!("{target} {keyword} {pattern}"))
        }
        FilterOp::In | FilterOp::NotIn => {
            if filter.values.is_empty() {
                return Err(AppError::query(format!(
                    "filter on {} needs at least one value",
                    filter.column
                )));
            }
            let items = filter
                .values
                .iter()
                .map(lit)
                .collect::<AppResult<Vec<_>>>()?;
            let keyword = if filter.op == FilterOp::In {
                "IN"
            } else {
                "NOT IN"
            };
            Ok(format!("{name} {keyword} ({})", items.join(", ")))
        }
        FilterOp::IsNull => Ok(format!("{name} IS NULL")),
        FilterOp::IsNotNull => Ok(format!("{name} IS NOT NULL")),
        FilterOp::Between => match filter.values.as_slice() {
            [low, high] => Ok(format!("{name} BETWEEN {} AND {}", lit(low)?, lit(high)?)),
            _ => Err(AppError::query(format!(
                "filter on {} needs exactly two values",
                filter.column
            ))),
        },
    }
}

fn check_raw_where(flavor: Flavor, raw: &str) -> AppResult<()> {
    let tokens = Tokenizer::new(flavor.dialect(), raw)
        .tokenize()
        .map_err(|error| AppError::query(format!("Invalid WHERE condition: {error}")))?;
    let words: Vec<String> = tokens
        .iter()
        .filter_map(|token| match token {
            Token::Word(word) if word.quote_style.is_none() => {
                Some(word.value.to_ascii_uppercase())
            }
            Token::SemiColon => Some(";".to_owned()),
            _ => None,
        })
        .collect();
    let locking = words.windows(2).any(|pair| {
        pair[0] == "FOR" && matches!(pair[1].as_str(), "UPDATE" | "SHARE" | "NO" | "KEY")
    });
    if locking || words.iter().any(|word| word == "INTO" || word == ";") {
        return Err(AppError::query(READ_ONLY_MESSAGE));
    }
    Ok(())
}

fn verify_read_only(flavor: Flavor, sql: &str) -> AppResult<()> {
    let statements = Parser::parse_sql(flavor.dialect(), sql)
        .map_err(|error| AppError::query(format!("Invalid WHERE condition: {error}")))?;
    match statements.as_slice() {
        [Statement::Query(_)] => Ok(()),
        _ => Err(AppError::query(READ_ONLY_MESSAGE)),
    }
}

fn where_clause(flavor: Flavor, columns: &[ColumnInfo], query: &RowQuery) -> AppResult<String> {
    let mut parts = query
        .filters
        .iter()
        .map(|filter| condition(flavor, columns, filter).map(|text| format!("({text})")))
        .collect::<AppResult<Vec<_>>>()?;
    if let Some(raw) = query.raw_where_text() {
        check_raw_where(flavor, raw)?;
        parts.push(format!("({raw}\n)"));
    }
    if parts.is_empty() {
        Ok(String::new())
    } else {
        Ok(format!(" WHERE {}", parts.join(" AND ")))
    }
}

fn order_by(flavor: Flavor, columns: &[ColumnInfo], keys: &[SortKey]) -> AppResult<Vec<String>> {
    keys.iter()
        .map(|key| {
            columns
                .iter()
                .find(|column| column.name == key.column)
                .map(|column| {
                    let direction = if key.descending { " DESC" } else { "" };
                    format!("{}{direction}", flavor.quote(&column.name))
                })
                .ok_or_else(|| AppError::query(format!("unknown column {}", key.column)))
        })
        .collect()
}

pub struct SqlSpec<'a> {
    pub flavor: Flavor,
    pub object: &'a ObjectRef,
    pub columns: &'a [ColumnInfo],
    pub default_schema: &'a str,
    pub default_order: &'a [String],
}

pub fn select_sql(spec: &SqlSpec<'_>, page: Page, query: &RowQuery) -> AppResult<String> {
    let flavor = spec.flavor;
    let table = flavor.table(spec.object, spec.default_schema);
    let filter = where_clause(flavor, spec.columns, query)?;
    let mut keys = order_by(flavor, spec.columns, &query.sort)?;
    let fetch = u64::from(page.limit) + 1;
    let mut sql = format!("SELECT * FROM {table}{filter}");
    let suffix = if flavor == Flavor::Mssql {
        if keys.is_empty() {
            keys = spec
                .default_order
                .iter()
                .map(|name| flavor.quote(name))
                .collect();
        }
        let order = if keys.is_empty() {
            "(SELECT NULL)".to_owned()
        } else {
            keys.join(", ")
        };
        format!(
            " ORDER BY {order} OFFSET {} ROWS FETCH NEXT {fetch} ROWS ONLY",
            page.offset
        )
    } else {
        let order = if keys.is_empty() {
            String::new()
        } else {
            format!(" ORDER BY {}", keys.join(", "))
        };
        format!("{order} LIMIT {fetch} OFFSET {}", page.offset)
    };
    sql.write_str(&suffix).map_err(AppError::query)?;
    if query.raw_where_text().is_some() {
        verify_read_only(flavor, &sql)?;
    }
    Ok(sql)
}

pub fn count_sql(spec: &SqlSpec<'_>, query: &RowQuery) -> AppResult<String> {
    let flavor = spec.flavor;
    let table = flavor.table(spec.object, spec.default_schema);
    let filter = where_clause(flavor, spec.columns, query)?;
    let sql = format!("SELECT COUNT(*) FROM {table}{filter}");
    if query.raw_where_text().is_some() {
        verify_read_only(flavor, &sql)?;
    }
    Ok(sql)
}

pub fn count_from(value: Option<&Value>) -> AppResult<u64> {
    match value {
        Some(Value::Int(count)) => u64::try_from(*count).map_err(AppError::query),
        Some(Value::UInt(count)) => Ok(*count),
        Some(Value::Decimal(count)) => count.to_string().parse().map_err(AppError::query),
        Some(Value::Text(count)) => count.parse().map_err(AppError::query),
        _ => Err(AppError::query("the count query returned no number")),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const FLAVORS: [Flavor; 4] = [
        Flavor::MySql,
        Flavor::Postgres,
        Flavor::Sqlite,
        Flavor::Mssql,
    ];

    fn column(name: &str, kind: ColumnKind) -> ColumnInfo {
        ColumnInfo {
            name: name.to_owned(),
            data_type: String::new(),
            kind,
            nullable: true,
            primary_key: false,
        }
    }

    fn columns() -> Vec<ColumnInfo> {
        vec![
            column("id", ColumnKind::Integer),
            column("name", ColumnKind::Text),
            column("active", ColumnKind::Bool),
            column("we]ird`\"col", ColumnKind::Text),
        ]
    }

    fn object() -> ObjectRef {
        ObjectRef {
            database: "shop".to_owned(),
            schema: Some("sales".to_owned()),
            name: "orders".to_owned(),
        }
    }

    fn filter(column: &str, op: FilterOp, values: Vec<Json>) -> RowFilter {
        RowFilter {
            column: column.to_owned(),
            op,
            values,
        }
    }

    fn query(filters: Vec<RowFilter>) -> RowQuery {
        RowQuery {
            filters,
            ..RowQuery::default()
        }
    }

    fn raw(text: &str) -> RowQuery {
        RowQuery {
            raw_where: Some(text.to_owned()),
            ..RowQuery::default()
        }
    }

    fn page() -> Page {
        Page {
            offset: 100,
            limit: 50,
        }
    }

    fn select(flavor: Flavor, query: &RowQuery) -> AppResult<String> {
        let cols = columns();
        let target = object();
        let spec = SqlSpec {
            flavor,
            object: &target,
            columns: &cols,
            default_schema: "dbo",
            default_order: &[],
        };
        select_sql(&spec, page(), query)
    }

    fn count(flavor: Flavor, query: &RowQuery) -> AppResult<String> {
        let cols = columns();
        let target = object();
        let spec = SqlSpec {
            flavor,
            object: &target,
            columns: &cols,
            default_schema: "dbo",
            default_order: &[],
        };
        count_sql(&spec, query)
    }

    #[test]
    fn plain_paging_is_unchanged_per_engine() {
        let empty = RowQuery::default();
        assert_eq!(
            select(Flavor::MySql, &empty).unwrap(),
            "SELECT * FROM `shop`.`orders` LIMIT 51 OFFSET 100"
        );
        assert_eq!(
            select(Flavor::Postgres, &empty).unwrap(),
            "SELECT * FROM \"sales\".\"orders\" LIMIT 51 OFFSET 100"
        );
        assert_eq!(
            select(Flavor::Sqlite, &empty).unwrap(),
            "SELECT * FROM \"shop\".\"orders\" LIMIT 51 OFFSET 100"
        );
        assert_eq!(
            select(Flavor::Mssql, &empty).unwrap(),
            "SELECT * FROM [shop].[sales].[orders] ORDER BY (SELECT NULL) OFFSET 100 ROWS FETCH NEXT 51 ROWS ONLY"
        );
    }

    #[test]
    fn mssql_orders_by_primary_key_when_unsorted() {
        let cols = columns();
        let target = object();
        let order = vec!["id".to_owned(), "ten]ant".to_owned()];
        let spec = SqlSpec {
            flavor: Flavor::Mssql,
            object: &target,
            columns: &cols,
            default_schema: "dbo",
            default_order: &order,
        };
        let sql = select_sql(&spec, page(), &RowQuery::default()).unwrap();
        assert!(sql.contains("ORDER BY [id], [ten]]ant] OFFSET 100 ROWS FETCH NEXT 51 ROWS ONLY"));
        let sorted = RowQuery {
            sort: vec![SortKey {
                column: "name".to_owned(),
                descending: true,
            }],
            ..RowQuery::default()
        };
        let sql = select_sql(&spec, page(), &sorted).unwrap();
        assert!(sql.contains("ORDER BY [name] DESC OFFSET"));
    }

    #[test]
    fn mssql_survives_maximum_limit() {
        let cols = columns();
        let target = object();
        let spec = SqlSpec {
            flavor: Flavor::Mssql,
            object: &target,
            columns: &cols,
            default_schema: "dbo",
            default_order: &[],
        };
        let max = Page {
            offset: 0,
            limit: u32::MAX,
        };
        let sql = select_sql(&spec, max, &RowQuery::default()).unwrap();
        assert!(sql.contains("FETCH NEXT 4294967296 ROWS ONLY"));
    }

    #[test]
    fn every_operator_renders() {
        let cases = [
            (FilterOp::Eq, vec![json!(5)], "\"id\" = 5"),
            (FilterOp::Ne, vec![json!(5)], "\"id\" <> 5"),
            (FilterOp::Lt, vec![json!(5)], "\"id\" < 5"),
            (FilterOp::Le, vec![json!(5)], "\"id\" <= 5"),
            (FilterOp::Gt, vec![json!(5)], "\"id\" > 5"),
            (FilterOp::Ge, vec![json!(5)], "\"id\" >= 5"),
            (FilterOp::In, vec![json!(1), json!(2)], "\"id\" IN (1, 2)"),
            (FilterOp::NotIn, vec![json!(1)], "\"id\" NOT IN (1)"),
            (FilterOp::IsNull, vec![], "\"id\" IS NULL"),
            (FilterOp::IsNotNull, vec![], "\"id\" IS NOT NULL"),
            (
                FilterOp::Between,
                vec![json!(1), json!("9")],
                "\"id\" BETWEEN 1 AND 9",
            ),
        ];
        for (op, values, expected) in cases {
            let sql = select(Flavor::Sqlite, &query(vec![filter("id", op, values)])).unwrap();
            assert!(sql.contains(&format!(" WHERE ({expected})")), "{sql}");
        }
    }

    #[test]
    fn like_operators_cast_non_text_columns() {
        let like = query(vec![filter("id", FilterOp::Like, vec![json!("1%")])]);
        assert!(
            select(Flavor::Postgres, &like)
                .unwrap()
                .contains("\"id\"::text LIKE '1%'")
        );
        assert!(
            select(Flavor::Mssql, &like)
                .unwrap()
                .contains("CAST([id] AS NVARCHAR(MAX)) LIKE N'1%'")
        );
        let not_like = query(vec![filter("name", FilterOp::NotLike, vec![json!("a%")])]);
        assert!(
            select(Flavor::MySql, &not_like)
                .unwrap()
                .contains("`name` NOT LIKE 'a%'")
        );
    }

    #[test]
    fn in_accepts_many_values() {
        let values: Vec<Json> = (0..2000).map(|n| json!(n)).collect();
        let sql = select(
            Flavor::MySql,
            &query(vec![filter("id", FilterOp::In, values)]),
        )
        .unwrap();
        assert!(sql.contains("1999)"));
        assert_eq!(sql.matches(", ").count(), 1999);
    }

    #[test]
    fn null_values_become_null_checks() {
        let eq = query(vec![filter("name", FilterOp::Eq, vec![Json::Null])]);
        assert!(
            select(Flavor::Sqlite, &eq)
                .unwrap()
                .contains("\"name\" IS NULL")
        );
        let ne = query(vec![filter("name", FilterOp::Ne, vec![Json::Null])]);
        assert!(
            select(Flavor::Sqlite, &ne)
                .unwrap()
                .contains("\"name\" IS NOT NULL")
        );
    }

    #[test]
    fn values_are_escaped_per_engine() {
        let tricky = query(vec![filter(
            "name",
            FilterOp::Eq,
            vec![json!("o'rei\\lly")],
        )]);
        assert!(
            select(Flavor::Sqlite, &tricky)
                .unwrap()
                .contains("'o''rei\\lly'")
        );
        assert!(
            select(Flavor::MySql, &tricky)
                .unwrap()
                .contains("'o''rei\\\\lly'")
        );
        assert!(
            select(Flavor::Postgres, &tricky)
                .unwrap()
                .contains("E'o''rei\\\\lly'")
        );
        assert!(
            select(Flavor::Mssql, &tricky)
                .unwrap()
                .contains("N'o''rei\\lly'")
        );
        let nul = query(vec![filter("name", FilterOp::Eq, vec![json!("a\u{0}b")])]);
        assert!(select(Flavor::Sqlite, &nul).is_err());
    }

    #[test]
    fn typed_literals_follow_the_column_kind() {
        let number = query(vec![filter("id", FilterOp::Eq, vec![json!("12")])]);
        assert!(
            select(Flavor::Postgres, &number)
                .unwrap()
                .contains("\"id\" = 12")
        );
        let injected = query(vec![filter("id", FilterOp::Eq, vec![json!("1 OR 1=1")])]);
        assert!(select(Flavor::Postgres, &injected).is_err());
        let flag = query(vec![filter("active", FilterOp::Eq, vec![json!(true)])]);
        assert!(select(Flavor::Postgres, &flag).unwrap().contains("= TRUE"));
        assert!(select(Flavor::Mssql, &flag).unwrap().contains("= 1"));
    }

    #[test]
    fn arity_errors_are_reported() {
        for bad in [
            filter("id", FilterOp::Eq, vec![]),
            filter("id", FilterOp::In, vec![]),
            filter("id", FilterOp::Between, vec![json!(1)]),
        ] {
            assert!(select(Flavor::Sqlite, &query(vec![bad])).is_err());
        }
    }

    #[test]
    fn multi_sort_and_weird_identifiers_are_quoted() {
        let sorted = RowQuery {
            filters: vec![filter("we]ird`\"col", FilterOp::IsNull, vec![])],
            sort: vec![
                SortKey {
                    column: "name".to_owned(),
                    descending: true,
                },
                SortKey {
                    column: "we]ird`\"col".to_owned(),
                    descending: false,
                },
            ],
            ..RowQuery::default()
        };
        assert!(select(Flavor::MySql, &sorted).unwrap().contains(
            "WHERE (`we]ird``\"col` IS NULL) ORDER BY `name` DESC, `we]ird``\"col` LIMIT"
        ));
        assert!(
            select(Flavor::Mssql, &sorted)
                .unwrap()
                .contains("[we]]ird`\"col] IS NULL) ORDER BY [name] DESC, [we]]ird`\"col] OFFSET")
        );
        assert!(select(Flavor::Postgres, &sorted).unwrap().contains(
            "\"we]ird`\"\"col\" IS NULL) ORDER BY \"name\" DESC, \"we]ird`\"\"col\" LIMIT"
        ));
    }

    #[test]
    fn unknown_columns_are_rejected() {
        let bad_filter = query(vec![filter("ghost", FilterOp::IsNull, vec![])]);
        let bad_sort = RowQuery {
            sort: vec![SortKey {
                column: "ghost".to_owned(),
                descending: false,
            }],
            ..RowQuery::default()
        };
        for flavor in FLAVORS {
            assert!(
                select(flavor, &bad_filter)
                    .unwrap_err()
                    .to_string()
                    .contains("unknown column")
            );
            assert!(select(flavor, &bad_sort).is_err());
            assert!(count(flavor, &bad_filter).is_err());
        }
    }

    #[test]
    fn filters_and_raw_where_are_combined_with_and() {
        let combined = RowQuery {
            filters: vec![filter("id", FilterOp::Gt, vec![json!(1)])],
            raw_where: Some("name = 'x'".to_owned()),
            sort: Vec::new(),
        };
        for flavor in FLAVORS {
            let sql = count(flavor, &combined).unwrap();
            assert!(sql.starts_with("SELECT COUNT(*) FROM "), "{sql}");
            assert!(sql.contains(" WHERE ("));
            assert!(sql.contains(") AND (name = 'x'\n)"), "{sql}");
        }
    }

    #[test]
    fn raw_where_rejects_stacked_statements() {
        for flavor in FLAVORS {
            for bad in [
                "1=1; DROP TABLE t",
                "1=1) ; DELETE FROM t --",
                "1=1 FOR UPDATE",
                "id IN (SELECT id FROM t FOR SHARE)",
                "id = (SELECT 1 INTO x)",
            ] {
                let error = select(flavor, &raw(bad)).unwrap_err().to_string();
                assert!(!error.is_empty(), "{bad}");
                assert!(count(flavor, &raw(bad)).is_err(), "{bad}");
            }
            let readonly = select(flavor, &raw("1=1; DROP TABLE t"))
                .unwrap_err()
                .to_string();
            assert!(readonly.contains("read-only"), "{readonly}");
        }
    }

    #[test]
    fn raw_where_accepts_read_only_expressions() {
        for flavor in FLAVORS {
            for good in [
                "id > 5 AND name LIKE 'a%'",
                "id IN (SELECT id FROM other WHERE id > 1)",
                "name = 'semi;colon'",
                "id = 1 -- trailing comment",
            ] {
                assert!(select(flavor, &raw(good)).is_ok(), "{good}");
                assert!(count(flavor, &raw(good)).is_ok(), "{good}");
            }
        }
    }

    #[test]
    fn blank_raw_where_is_ignored() {
        let blank = raw("   ");
        assert!(blank.is_empty());
        assert!(!select(Flavor::MySql, &blank).unwrap().contains("WHERE"));
    }

    #[test]
    fn count_from_reads_every_numeric_shape() {
        assert_eq!(count_from(Some(&Value::Int(7))).unwrap(), 7);
        assert_eq!(count_from(Some(&Value::UInt(8))).unwrap(), 8);
        assert_eq!(count_from(Some(&Value::Text("9".to_owned()))).unwrap(), 9);
        assert!(count_from(None).is_err());
        assert!(count_from(Some(&Value::Null)).is_err());
    }

    #[test]
    fn query_deserializes_from_camel_case() {
        let parsed: RowQuery = serde_json::from_value(json!({
            "filters": [{"column": "id", "op": "notLike", "values": ["a"]}],
            "rawWhere": "id > 1",
            "sort": [{"column": "id", "descending": true}]
        }))
        .unwrap();
        assert_eq!(parsed.filters[0].op, FilterOp::NotLike);
        assert!(parsed.sort[0].descending);
        let empty: RowQuery = serde_json::from_value(json!({})).unwrap();
        assert!(empty.is_empty());
    }
}

use std::collections::HashSet;
use std::fmt::Write;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use super::driver::DatabaseDriver;
use super::rowquery::{Flavor, literal};
use super::types::{ColumnInfo, ColumnKind, ObjectKind, ObjectRef, TableStructure};
use crate::error::{AppError, AppResult};

const MAX_CHANGES: usize = 5_000;

#[derive(Debug, Clone, Deserialize)]
pub struct ColumnValue {
    pub column: String,
    pub value: Json,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RowChange {
    Update {
        key: Vec<ColumnValue>,
        set: Vec<ColumnValue>,
    },
    Insert {
        values: Vec<ColumnValue>,
    },
    Delete {
        key: Vec<ColumnValue>,
    },
    Replace {
        key: Vec<ColumnValue>,
        original: String,
        document: String,
    },
    InsertDocument {
        document: String,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSet {
    pub object: ObjectRef,
    pub key_columns: Vec<String>,
    pub changes: Vec<RowChange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ApplyResult {
    pub applied: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    pub text: String,
    pub change: usize,
    pub expect_one: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub updates: usize,
    pub inserts: usize,
    pub deletes: usize,
}

pub fn summarize(change_set: &ChangeSet) -> Summary {
    let mut summary = Summary::default();
    for change in &change_set.changes {
        match change {
            RowChange::Update { .. } | RowChange::Replace { .. } => summary.updates += 1,
            RowChange::Insert { .. } | RowChange::InsertDocument { .. } => summary.inserts += 1,
            RowChange::Delete { .. } => summary.deletes += 1,
        }
    }
    summary
}

pub fn summary_text(summary: Summary) -> String {
    let parts = [
        (summary.updates, "update"),
        (summary.inserts, "insert"),
        (summary.deletes, "delete"),
    ];
    parts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, noun)| format!("{count} {noun}{}", if *count == 1 { "" } else { "s" }))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn check_size(change_set: &ChangeSet) -> AppResult<()> {
    if change_set.changes.is_empty() {
        return Err(AppError::query("there are no changes to apply"));
    }
    if change_set.changes.len() > MAX_CHANGES {
        return Err(AppError::query(format!(
            "too many changes at once (limit {MAX_CHANGES})"
        )));
    }
    Ok(())
}

fn usable_keys(structure: &TableStructure) -> Vec<Vec<String>> {
    let mut keys = Vec::new();
    let primary: Vec<String> = structure
        .columns
        .iter()
        .filter(|column| column.primary_key)
        .map(|column| column.name.clone())
        .collect();
    if !primary.is_empty() {
        keys.push(primary);
    }
    for index in &structure.indexes {
        if index.primary || index.unique {
            let all_not_null = index.columns.iter().all(|name| {
                structure
                    .columns
                    .iter()
                    .any(|column| &column.name == name && !column.nullable)
            });
            if all_not_null && !index.columns.is_empty() {
                keys.push(index.columns.clone());
            }
        }
    }
    keys
}

pub fn validate_key(structure: &TableStructure, key_columns: &[String]) -> AppResult<()> {
    if structure.kind != ObjectKind::Table {
        return Err(AppError::query("only tables can be edited"));
    }
    let keys = usable_keys(structure);
    if keys.is_empty() {
        return Err(AppError::query(
            "this table has no primary key or unique not-null index, so rows cannot be edited safely",
        ));
    }
    let wanted: HashSet<&String> = key_columns.iter().collect();
    let matches = !wanted.is_empty()
        && wanted.len() == key_columns.len()
        && keys
            .iter()
            .any(|key| key.len() == wanted.len() && key.iter().all(|name| wanted.contains(name)));
    if matches {
        Ok(())
    } else {
        Err(AppError::query(format!(
            "({}) is not a primary key or unique not-null key of {}",
            key_columns.join(", "),
            structure.object.name
        )))
    }
}

fn find_column<'a>(columns: &'a [ColumnInfo], name: &str) -> AppResult<&'a ColumnInfo> {
    columns
        .iter()
        .find(|column| column.name == name)
        .ok_or_else(|| AppError::query(format!("unknown column {name}")))
}

fn hex_digits(text: &str) -> Option<&str> {
    let digits = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))?;
    (digits.len() % 2 == 0 && digits.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(digits)
}

fn binary_literal(flavor: Flavor, digits: &str) -> String {
    match flavor {
        Flavor::MySql if digits.is_empty() => "''".to_owned(),
        Flavor::MySql | Flavor::Mssql => format!("0x{digits}"),
        Flavor::Postgres => format!("decode('{digits}', 'hex')"),
        Flavor::Sqlite => format!("X'{digits}'"),
    }
}

fn render(flavor: Flavor, column: &ColumnInfo, value: &Json) -> AppResult<String> {
    if matches!(value, Json::String(text) if text.contains('\0')) {
        return Err(AppError::query("Values cannot contain NUL characters"));
    }
    if column.kind == ColumnKind::Binary
        && let Json::String(text) = value
    {
        let digits = hex_digits(text.trim()).ok_or_else(|| {
            AppError::query(format!(
                "column {} expects hexadecimal bytes like 0xDEADBEEF",
                column.name
            ))
        })?;
        return Ok(binary_literal(flavor, digits));
    }
    literal(flavor, column, value)
}

fn key_condition(
    flavor: Flavor,
    columns: &[ColumnInfo],
    key_columns: &[String],
    key: &[ColumnValue],
) -> AppResult<String> {
    if key.len() != key_columns.len() {
        return Err(AppError::query("a row key does not match the key columns"));
    }
    let mut parts = Vec::with_capacity(key.len());
    for name in key_columns {
        let part = key
            .iter()
            .find(|entry| &entry.column == name)
            .ok_or_else(|| AppError::query(format!("a row key is missing column {name}")))?;
        if part.value.is_null() {
            return Err(AppError::query(format!("key column {name} cannot be NULL")));
        }
        let info = find_column(columns, name)?;
        parts.push(format!(
            "{} = {}",
            flavor.quote(&info.name),
            render(flavor, info, &part.value)?
        ));
    }
    Ok(parts.join(" AND "))
}

fn assignments(
    flavor: Flavor,
    columns: &[ColumnInfo],
    entries: &[ColumnValue],
) -> AppResult<Vec<(String, String)>> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        if !seen.insert(entry.column.as_str()) {
            return Err(AppError::query(format!(
                "column {} appears twice in one change",
                entry.column
            )));
        }
        let info = find_column(columns, &entry.column)?;
        out.push((
            flavor.quote(&info.name),
            render(flavor, info, &entry.value)?,
        ));
    }
    Ok(out)
}

fn insert_statement(flavor: Flavor, table: &str, pairs: &[(String, String)]) -> String {
    if pairs.is_empty() {
        return match flavor {
            Flavor::MySql => format!("INSERT INTO {table} () VALUES ();"),
            _ => format!("INSERT INTO {table} DEFAULT VALUES;"),
        };
    }
    let names: Vec<&str> = pairs.iter().map(|(name, _)| name.as_str()).collect();
    let values: Vec<&str> = pairs.iter().map(|(_, value)| value.as_str()).collect();
    format!(
        "INSERT INTO {table} ({}) VALUES ({});",
        names.join(", "),
        values.join(", ")
    )
}

pub fn build_statements(
    flavor: Flavor,
    default_schema: &str,
    structure: &TableStructure,
    change_set: &ChangeSet,
) -> AppResult<Vec<Statement>> {
    check_size(change_set)?;
    validate_key(structure, &change_set.key_columns)?;
    let table = flavor.table(&change_set.object, default_schema);
    let columns = &structure.columns;
    let keys = &change_set.key_columns;
    let mut out = Vec::with_capacity(change_set.changes.len());
    for (index, change) in change_set.changes.iter().enumerate() {
        let number = index + 1;
        let (text, expect_one) = match change {
            RowChange::Update { key, set } => {
                if set.is_empty() {
                    return Err(AppError::query(format!("change {number} sets no columns")));
                }
                let pairs = assignments(flavor, columns, set)?;
                let mut sets = String::new();
                for (position, (name, value)) in pairs.iter().enumerate() {
                    if position > 0 {
                        sets.push_str(", ");
                    }
                    let _ = write!(sets, "{name} = {value}");
                }
                let condition = key_condition(flavor, columns, keys, key)?;
                (
                    format!("UPDATE {table} SET {sets} WHERE {condition};"),
                    true,
                )
            }
            RowChange::Insert { values } => {
                let pairs = assignments(flavor, columns, values)?;
                (insert_statement(flavor, &table, &pairs), false)
            }
            RowChange::Delete { key } => {
                let condition = key_condition(flavor, columns, keys, key)?;
                (format!("DELETE FROM {table} WHERE {condition};"), true)
            }
            RowChange::Replace { .. } | RowChange::InsertDocument { .. } => {
                return Err(AppError::query(
                    "document changes are only valid for MongoDB collections",
                ));
            }
        };
        out.push(Statement {
            text,
            change: number,
            expect_one,
        });
    }
    Ok(out)
}

pub async fn plan_sql(
    driver: &dyn DatabaseDriver,
    flavor: Flavor,
    default_schema: &str,
    change_set: &ChangeSet,
) -> AppResult<Vec<Statement>> {
    check_size(change_set)?;
    let structure = driver.get_structure(&change_set.object).await?;
    build_statements(flavor, default_schema, &structure, change_set)
}

pub fn texts(statements: &[Statement]) -> Vec<String> {
    statements
        .iter()
        .map(|statement| statement.text.clone())
        .collect()
}

pub fn stale_error(change: usize) -> AppError {
    AppError::query(format!(
        "Row {change} was changed or deleted by someone else; nothing was applied"
    ))
}

pub fn applied_count(statements: &[Statement]) -> ApplyResult {
    ApplyResult {
        applied: u32::try_from(statements.len()).unwrap_or(u32::MAX),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::db::types::IndexInfo;

    fn column(name: &str, kind: ColumnKind, primary: bool) -> ColumnInfo {
        ColumnInfo {
            name: name.to_owned(),
            data_type: String::new(),
            kind,
            nullable: !primary,
            primary_key: primary,
        }
    }

    fn structure(columns: Vec<ColumnInfo>, indexes: Vec<IndexInfo>) -> TableStructure {
        TableStructure {
            object: object(),
            kind: ObjectKind::Table,
            columns,
            indexes,
            foreign_keys: Vec::new(),
            ddl: None,
        }
    }

    fn object() -> ObjectRef {
        ObjectRef {
            database: "db".to_owned(),
            schema: Some("public".to_owned()),
            name: "we`ird\"]t".to_owned(),
        }
    }

    fn sample() -> TableStructure {
        structure(
            vec![
                column("id", ColumnKind::Integer, true),
                column("na`me\"]", ColumnKind::Text, false),
                column("flag", ColumnKind::Bool, false),
                column("price", ColumnKind::Decimal, false),
                column("born", ColumnKind::Date, false),
                column("blob", ColumnKind::Binary, false),
            ],
            Vec::new(),
        )
    }

    fn pairs(entries: &[(&str, Json)]) -> Vec<ColumnValue> {
        entries
            .iter()
            .map(|(column, value)| ColumnValue {
                column: (*column).to_owned(),
                value: value.clone(),
            })
            .collect()
    }

    fn set_of(changes: Vec<RowChange>) -> ChangeSet {
        ChangeSet {
            object: object(),
            key_columns: vec!["id".to_owned()],
            changes,
        }
    }

    fn run(flavor: Flavor, changes: Vec<RowChange>) -> AppResult<Vec<String>> {
        build_statements(flavor, "dbo", &sample(), &set_of(changes)).map(|s| texts(&s))
    }

    #[test]
    fn deserializes_tagged_changes() {
        let change: RowChange = serde_json::from_value(json!({
            "kind": "update",
            "key": [{"column": "id", "value": 1}],
            "set": [{"column": "name", "value": "x"}]
        }))
        .unwrap();
        assert!(matches!(change, RowChange::Update { .. }));
    }

    #[test]
    fn update_quotes_identifiers_per_engine() {
        let change = RowChange::Update {
            key: pairs(&[("id", json!(7))]),
            set: pairs(&[("na`me\"]", json!("O'Brien"))]),
        };
        let my = run(Flavor::MySql, vec![change.clone()]).unwrap();
        assert_eq!(
            my[0],
            "UPDATE `db`.`we``ird\"]t` SET `na``me\"]` = 'O''Brien' WHERE `id` = 7;"
        );
        let ms = run(Flavor::Mssql, vec![change.clone()]).unwrap();
        assert_eq!(
            ms[0],
            "UPDATE [db].[public].[we`ird\"]]t] SET [na`me\"]]] = N'O''Brien' WHERE [id] = 7;"
        );
        let pg = run(Flavor::Postgres, vec![change.clone()]).unwrap();
        assert_eq!(
            pg[0],
            "UPDATE \"public\".\"we`ird\"\"]t\" SET \"na`me\"\"]\" = 'O''Brien' WHERE \"id\" = 7;"
        );
        let lite = run(Flavor::Sqlite, vec![change]).unwrap();
        assert!(lite[0].starts_with("UPDATE \"db\".\"we`ird\"\"]t\" SET"));
    }

    #[test]
    fn values_follow_column_kinds() {
        let change = RowChange::Insert {
            values: pairs(&[
                ("flag", json!(true)),
                ("price", json!("12.50")),
                ("born", json!("2024-02-29")),
                ("na`me\"]", Json::Null),
                ("blob", json!("0xDEADBEEF")),
            ]),
        };
        let pg = run(Flavor::Postgres, vec![change.clone()]).unwrap();
        assert!(
            pg[0].ends_with("VALUES (TRUE, 12.50, '2024-02-29', NULL, decode('DEADBEEF', 'hex'));")
        );
        let my = run(Flavor::MySql, vec![change.clone()]).unwrap();
        assert!(my[0].ends_with("VALUES (1, 12.50, '2024-02-29', NULL, 0xDEADBEEF);"));
        let lite = run(Flavor::Sqlite, vec![change.clone()]).unwrap();
        assert!(lite[0].ends_with("X'DEADBEEF');"));
        let ms = run(Flavor::Mssql, vec![change]).unwrap();
        assert!(ms[0].ends_with("N'2024-02-29', NULL, 0xDEADBEEF);"));
    }

    #[test]
    fn nul_characters_are_rejected_with_a_clear_message() {
        let change = RowChange::Insert {
            values: pairs(&[("na`me\"]", json!("a\u{0}b"))]),
        };
        let error = run(Flavor::MySql, vec![change]).unwrap_err();
        assert_eq!(error.to_string(), "Values cannot contain NUL characters");
    }

    #[test]
    fn numbers_are_never_injected_as_text() {
        let change = RowChange::Update {
            key: pairs(&[("id", json!(1))]),
            set: pairs(&[("price", json!("1; DROP TABLE x"))]),
        };
        assert!(run(Flavor::MySql, vec![change]).is_err());
        let bad_binary = RowChange::Insert {
            values: pairs(&[("blob", json!("0x00'; DROP"))]),
        };
        assert!(run(Flavor::MySql, vec![bad_binary]).is_err());
    }

    #[test]
    fn backslashes_are_escaped() {
        let change = RowChange::Insert {
            values: pairs(&[("na`me\"]", json!("a\\b"))]),
        };
        let my = run(Flavor::MySql, vec![change.clone()]).unwrap();
        assert!(my[0].contains("'a\\\\b'"));
        let pg = run(Flavor::Postgres, vec![change]).unwrap();
        assert!(pg[0].contains("E'a\\\\b'"));
    }

    #[test]
    fn delete_and_empty_insert() {
        let delete = RowChange::Delete {
            key: pairs(&[("id", json!(3))]),
        };
        let empty = RowChange::Insert { values: Vec::new() };
        let my = run(Flavor::MySql, vec![delete.clone(), empty.clone()]).unwrap();
        assert_eq!(my[0], "DELETE FROM `db`.`we``ird\"]t` WHERE `id` = 3;");
        assert_eq!(my[1], "INSERT INTO `db`.`we``ird\"]t` () VALUES ();");
        let pg = run(Flavor::Postgres, vec![empty]).unwrap();
        assert!(pg[0].ends_with("DEFAULT VALUES;"));
    }

    #[test]
    fn statements_flag_single_row_expectations() {
        let changes = vec![
            RowChange::Update {
                key: pairs(&[("id", json!(1))]),
                set: pairs(&[("flag", json!(false))]),
            },
            RowChange::Insert { values: Vec::new() },
            RowChange::Delete {
                key: pairs(&[("id", json!(2))]),
            },
        ];
        let statements = build_statements(Flavor::Sqlite, "", &sample(), &set_of(changes)).unwrap();
        let flags: Vec<bool> = statements.iter().map(|s| s.expect_one).collect();
        assert_eq!(flags, vec![true, false, true]);
        let numbers: Vec<usize> = statements.iter().map(|s| s.change).collect();
        assert_eq!(numbers, vec![1, 2, 3]);
    }

    #[test]
    fn rejects_non_key_columns_and_missing_keys() {
        let mut bad = set_of(vec![RowChange::Delete {
            key: pairs(&[("flag", json!(true))]),
        }]);
        bad.key_columns = vec!["flag".to_owned()];
        assert!(build_statements(Flavor::Sqlite, "", &sample(), &bad).is_err());
        let no_pk = structure(vec![column("a", ColumnKind::Text, false)], Vec::new());
        let change = set_of(vec![RowChange::Delete {
            key: pairs(&[("id", json!(1))]),
        }]);
        assert!(build_statements(Flavor::Sqlite, "", &no_pk, &change).is_err());
    }

    #[test]
    fn rejects_null_keys_unknown_columns_and_views() {
        let null_key = RowChange::Delete {
            key: pairs(&[("id", Json::Null)]),
        };
        assert!(run(Flavor::MySql, vec![null_key]).is_err());
        let unknown = RowChange::Insert {
            values: pairs(&[("nope", json!(1))]),
        };
        assert!(run(Flavor::MySql, vec![unknown]).is_err());
        let mut view = sample();
        view.kind = ObjectKind::View;
        let change = set_of(vec![RowChange::Insert { values: Vec::new() }]);
        assert!(build_statements(Flavor::MySql, "", &view, &change).is_err());
    }

    #[test]
    fn composite_and_unique_not_null_keys() {
        let mut cols = vec![
            column("a", ColumnKind::Integer, true),
            column("b", ColumnKind::Text, true),
            column("c", ColumnKind::Text, false),
        ];
        let composite = structure(cols.clone(), Vec::new());
        let mut change = set_of(vec![RowChange::Delete {
            key: pairs(&[("a", json!(1)), ("b", json!("x"))]),
        }]);
        change.key_columns = vec!["a".to_owned(), "b".to_owned()];
        let statements = build_statements(Flavor::Postgres, "", &composite, &change).unwrap();
        assert!(
            statements[0]
                .text
                .ends_with("WHERE \"a\" = 1 AND \"b\" = 'x';")
        );
        change.key_columns = vec!["a".to_owned()];
        assert!(build_statements(Flavor::Postgres, "", &composite, &change).is_err());

        cols[0].primary_key = false;
        cols[1].primary_key = false;
        cols[2].nullable = false;
        let unique = structure(
            cols,
            vec![IndexInfo {
                name: "u".to_owned(),
                columns: vec!["c".to_owned()],
                unique: true,
                primary: false,
            }],
        );
        let mut by_unique = set_of(vec![RowChange::Delete {
            key: pairs(&[("c", json!("k"))]),
        }]);
        by_unique.key_columns = vec!["c".to_owned()];
        assert!(build_statements(Flavor::Postgres, "", &unique, &by_unique).is_ok());
    }

    #[test]
    fn summary_text_pluralizes() {
        let set = set_of(vec![
            RowChange::Delete {
                key: pairs(&[("id", json!(1))]),
            },
            RowChange::Insert { values: Vec::new() },
            RowChange::Insert { values: Vec::new() },
        ]);
        assert_eq!(summary_text(summarize(&set)), "2 inserts, 1 delete");
    }
}

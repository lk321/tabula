use rusqlite::types::ValueRef;

use crate::db::types::ColumnKind;
use crate::db::value::Value;

pub fn convert_value(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(v) => Value::Int(v),
        ValueRef::Real(v) => Value::Float(v),
        ValueRef::Text(bytes) => Value::Text(String::from_utf8_lossy(bytes).into_owned()),
        ValueRef::Blob(bytes) => Value::binary(bytes),
    }
}

pub fn kind_from_declared_type(declared: &str) -> ColumnKind {
    let upper = declared.trim().to_ascii_uppercase();
    let has = |needle: &str| upper.contains(needle);
    if upper.is_empty() {
        ColumnKind::Other
    } else if has("BOOL") {
        ColumnKind::Bool
    } else if has("DATETIME") || has("TIMESTAMP") {
        ColumnKind::DateTime
    } else if has("DATE") {
        ColumnKind::Date
    } else if has("TIME") {
        ColumnKind::Time
    } else if has("JSON") {
        ColumnKind::Json
    } else if has("INT") {
        ColumnKind::Integer
    } else if has("CHAR") || has("CLOB") || has("TEXT") {
        ColumnKind::Text
    } else if has("BLOB") {
        ColumnKind::Binary
    } else if has("REAL") || has("FLOA") || has("DOUB") {
        ColumnKind::Float
    } else {
        ColumnKind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_classes_map_to_values() {
        assert_eq!(convert_value(ValueRef::Null), Value::Null);
        assert_eq!(convert_value(ValueRef::Integer(7)), Value::Int(7));
        assert_eq!(convert_value(ValueRef::Real(1.5)), Value::Float(1.5));
        assert_eq!(
            convert_value(ValueRef::Text(b"hi")),
            Value::Text("hi".to_owned())
        );
        assert_eq!(
            convert_value(ValueRef::Blob(&[0xde, 0xad])),
            Value::Bytes(vec![0xde, 0xad])
        );
    }

    #[test]
    fn declared_types_follow_affinity_rules() {
        assert_eq!(kind_from_declared_type("INTEGER"), ColumnKind::Integer);
        assert_eq!(kind_from_declared_type("bigint"), ColumnKind::Integer);
        assert_eq!(kind_from_declared_type("VARCHAR(20)"), ColumnKind::Text);
        assert_eq!(kind_from_declared_type("BLOB"), ColumnKind::Binary);
        assert_eq!(kind_from_declared_type("DOUBLE"), ColumnKind::Float);
        assert_eq!(kind_from_declared_type("BOOLEAN"), ColumnKind::Bool);
        assert_eq!(kind_from_declared_type("DATETIME"), ColumnKind::DateTime);
        assert_eq!(kind_from_declared_type("DATE"), ColumnKind::Date);
        assert_eq!(kind_from_declared_type(""), ColumnKind::Other);
        assert_eq!(kind_from_declared_type("NUMERIC"), ColumnKind::Other);
    }
}

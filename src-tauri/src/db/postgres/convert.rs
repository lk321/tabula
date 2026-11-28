use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::Decimal;
use tokio_postgres::types::{Kind, Type};
use uuid::Uuid;

use crate::db::types::{ColumnKind, ResultColumn};
use crate::db::value::Value;

pub const TEXT_OID: u32 = 25;
const BOOL: u32 = 16;
const BYTEA: u32 = 17;
const CHAR: u32 = 18;
const NAME: u32 = 19;
const INT8: u32 = 20;
const INT2: u32 = 21;
const INT4: u32 = 23;
const OID: u32 = 26;
const JSON: u32 = 114;
const FLOAT4: u32 = 700;
const FLOAT8: u32 = 701;
const BPCHAR: u32 = 1042;
const VARCHAR: u32 = 1043;
const DATE: u32 = 1082;
const TIME: u32 = 1083;
const TIMESTAMP: u32 = 1114;
const TIMESTAMPTZ: u32 = 1184;
const NUMERIC: u32 = 1700;
const UUID: u32 = 2950;
const JSONB: u32 = 3802;

const TIME_FORMAT: &str = "%H:%M:%S%.f";
const TIMESTAMP_FORMAT: &str = "%Y-%m-%d %H:%M:%S%.f";
const TIMESTAMPTZ_FORMAT: &str = "%Y-%m-%d %H:%M:%S%.f%#z";

pub fn kind_from_oid(oid: u32) -> ColumnKind {
    match oid {
        BOOL => ColumnKind::Bool,
        BYTEA => ColumnKind::Binary,
        INT2 | INT4 | INT8 | OID => ColumnKind::Integer,
        FLOAT4 | FLOAT8 => ColumnKind::Float,
        NUMERIC => ColumnKind::Decimal,
        TEXT_OID | VARCHAR | BPCHAR | NAME | CHAR => ColumnKind::Text,
        JSON | JSONB => ColumnKind::Json,
        DATE => ColumnKind::Date,
        TIME => ColumnKind::Time,
        TIMESTAMP => ColumnKind::DateTime,
        TIMESTAMPTZ => ColumnKind::DateTimeTz,
        UUID => ColumnKind::Uuid,
        _ => ColumnKind::Other,
    }
}

pub fn type_name(ty: &Type) -> String {
    match ty.kind() {
        Kind::Array(element) => format!("{}[]", element.name()),
        _ => ty.name().to_owned(),
    }
}

pub fn result_column(name: &str, ty: &Type) -> ResultColumn {
    ResultColumn {
        name: name.to_owned(),
        data_type: type_name(ty),
        kind: kind_from_oid(ty.oid()),
    }
}

pub fn convert_text(oid: u32, text: Option<&str>) -> Value {
    let Some(text) = text else {
        return Value::Null;
    };
    let parsed = match oid {
        BOOL => match text {
            "t" => Some(Value::Bool(true)),
            "f" => Some(Value::Bool(false)),
            _ => None,
        },
        INT2 | INT4 | INT8 | OID => text.parse().ok().map(Value::Int),
        FLOAT4 | FLOAT8 => text.parse().ok().map(Value::Float),
        NUMERIC => text.parse::<Decimal>().ok().map(Value::Decimal),
        BYTEA => parse_bytea(text).map(|bytes| Value::binary(&bytes)),
        UUID => Uuid::parse_str(text).ok().map(Value::Uuid),
        DATE => NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .ok()
            .map(Value::Date),
        TIME => NaiveTime::parse_from_str(text, TIME_FORMAT)
            .ok()
            .map(Value::Time),
        TIMESTAMP => NaiveDateTime::parse_from_str(text, TIMESTAMP_FORMAT)
            .ok()
            .map(Value::DateTime),
        TIMESTAMPTZ => DateTime::parse_from_str(text, TIMESTAMPTZ_FORMAT)
            .ok()
            .map(Value::DateTimeTz),
        _ => None,
    };
    parsed.unwrap_or_else(|| Value::Text(text.to_owned()))
}

fn parse_bytea(text: &str) -> Option<Vec<u8>> {
    let hex = text.strip_prefix("\\x")?;
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    hex.as_bytes()
        .chunks(2)
        .map(|pair| {
            let digits = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(digits, 16).ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalars_map_to_typed_values() {
        assert_eq!(convert_text(BOOL, Some("t")), Value::Bool(true));
        assert_eq!(convert_text(BOOL, Some("f")), Value::Bool(false));
        assert_eq!(
            convert_text(INT8, Some("9223372036854775807")),
            Value::Int(i64::MAX)
        );
        assert_eq!(convert_text(INT2, Some("-7")), Value::Int(-7));
        assert_eq!(convert_text(FLOAT8, Some("1.5")), Value::Float(1.5));
        assert_eq!(
            convert_text(NUMERIC, Some("12345678901234567890.0001")),
            Value::Decimal("12345678901234567890.0001".parse().unwrap())
        );
        assert_eq!(
            convert_text(TEXT_OID, Some("hi")),
            Value::Text("hi".to_owned())
        );
        assert_eq!(convert_text(INT4, None), Value::Null);
    }

    #[test]
    fn special_floats_and_numeric_nan_survive() {
        let Value::Float(infinity) = convert_text(FLOAT8, Some("Infinity")) else {
            panic!("expected float");
        };
        assert!(infinity.is_infinite());
        assert!(matches!(convert_text(FLOAT4, Some("NaN")), Value::Float(v) if v.is_nan()));
        assert_eq!(
            convert_text(NUMERIC, Some("NaN")),
            Value::Text("NaN".to_owned())
        );
    }

    #[test]
    fn bytea_uuid_and_json() {
        assert_eq!(
            convert_text(BYTEA, Some("\\xdead01")),
            Value::Bytes(vec![0xde, 0xad, 0x01])
        );
        assert_eq!(convert_text(BYTEA, Some("\\x")), Value::Bytes(Vec::new()));
        assert_eq!(
            convert_text(BYTEA, Some("garbage")),
            Value::Text("garbage".to_owned())
        );
        assert_eq!(
            convert_text(UUID, Some("00000000-0000-0000-0000-000000000000")),
            Value::Uuid(Uuid::nil())
        );
        assert_eq!(
            convert_text(JSONB, Some("{\"a\": 1}")),
            Value::Text("{\"a\": 1}".to_owned())
        );
    }

    #[test]
    fn temporal_types() {
        assert_eq!(
            convert_text(DATE, Some("2024-02-29")),
            Value::Date(NaiveDate::from_ymd_opt(2024, 2, 29).unwrap())
        );
        assert_eq!(
            convert_text(TIME, Some("13:05:09.5")),
            Value::Time(NaiveTime::from_hms_milli_opt(13, 5, 9, 500).unwrap())
        );
        assert_eq!(
            convert_text(TIMESTAMP, Some("2024-02-29 13:05:09.000120")),
            Value::DateTime(
                NaiveDate::from_ymd_opt(2024, 2, 29)
                    .unwrap()
                    .and_hms_micro_opt(13, 5, 9, 120)
                    .unwrap()
            )
        );
        let Value::DateTimeTz(tz) = convert_text(TIMESTAMPTZ, Some("2024-02-29 13:05:09+02"))
        else {
            panic!("expected timestamptz");
        };
        assert_eq!(tz.to_rfc3339(), "2024-02-29T13:05:09+02:00");
        assert_eq!(
            convert_text(DATE, Some("infinity")),
            Value::Text("infinity".to_owned())
        );
    }

    #[test]
    fn kinds_follow_oids() {
        assert_eq!(kind_from_oid(INT4), ColumnKind::Integer);
        assert_eq!(kind_from_oid(NUMERIC), ColumnKind::Decimal);
        assert_eq!(kind_from_oid(TIMESTAMPTZ), ColumnKind::DateTimeTz);
        assert_eq!(kind_from_oid(1007), ColumnKind::Other);
    }

    #[test]
    fn array_types_get_bracket_names() {
        assert_eq!(type_name(&Type::INT4_ARRAY), "int4[]");
        assert_eq!(type_name(&Type::TEXT), "text");
    }
}

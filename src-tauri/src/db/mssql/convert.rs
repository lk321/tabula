use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use tiberius::numeric::Numeric;
use tiberius::{ColumnData, ColumnType, FromSql};

use crate::db::types::ColumnKind;
use crate::db::value::Value;

pub fn column_type_name(column_type: ColumnType) -> &'static str {
    match column_type {
        ColumnType::Null => "null",
        ColumnType::Bit | ColumnType::Bitn => "bit",
        ColumnType::Int1 => "tinyint",
        ColumnType::Int2 => "smallint",
        ColumnType::Int4 | ColumnType::Intn => "int",
        ColumnType::Int8 => "bigint",
        ColumnType::Datetime4 => "smalldatetime",
        ColumnType::Float4 => "real",
        ColumnType::Float8 | ColumnType::Floatn => "float",
        ColumnType::Money => "money",
        ColumnType::Money4 => "smallmoney",
        ColumnType::Datetime | ColumnType::Datetimen => "datetime",
        ColumnType::Guid => "uniqueidentifier",
        ColumnType::Decimaln => "decimal",
        ColumnType::Numericn => "numeric",
        ColumnType::Daten => "date",
        ColumnType::Timen => "time",
        ColumnType::Datetime2 => "datetime2",
        ColumnType::DatetimeOffsetn => "datetimeoffset",
        ColumnType::BigVarBin => "varbinary",
        ColumnType::BigVarChar => "varchar",
        ColumnType::BigBinary => "binary",
        ColumnType::BigChar => "char",
        ColumnType::NVarchar => "nvarchar",
        ColumnType::NChar => "nchar",
        ColumnType::Xml => "xml",
        ColumnType::Udt => "udt",
        ColumnType::Text => "text",
        ColumnType::Image => "image",
        ColumnType::NText => "ntext",
        ColumnType::SSVariant => "sql_variant",
    }
}

pub fn kind_for_type_name(type_name: &str) -> ColumnKind {
    match type_name.to_ascii_lowercase().as_str() {
        "bit" => ColumnKind::Bool,
        "tinyint" | "smallint" | "int" | "bigint" => ColumnKind::Integer,
        "real" | "float" => ColumnKind::Float,
        "decimal" | "numeric" | "money" | "smallmoney" => ColumnKind::Decimal,
        "char" | "varchar" | "nchar" | "nvarchar" | "text" | "ntext" | "xml" => ColumnKind::Text,
        "binary" | "varbinary" | "image" | "timestamp" | "rowversion" => ColumnKind::Binary,
        "date" => ColumnKind::Date,
        "time" => ColumnKind::Time,
        "datetime" | "datetime2" | "smalldatetime" => ColumnKind::DateTime,
        "datetimeoffset" => ColumnKind::DateTimeTz,
        "uniqueidentifier" => ColumnKind::Uuid,
        _ => ColumnKind::Other,
    }
}

pub fn kind_for_column_type(column_type: ColumnType) -> ColumnKind {
    kind_for_type_name(column_type_name(column_type))
}

const MONEY_SCALE: u32 = 4;

pub fn convert_cell(column_type: ColumnType, data: ColumnData<'static>) -> Value {
    match (column_type, data) {
        (ColumnType::Money | ColumnType::Money4, ColumnData::F64(Some(amount))) => {
            Decimal::from_f64(amount).map_or(Value::Float(amount), |d| {
                Value::Decimal(d.round_dp(MONEY_SCALE))
            })
        }
        (_, data) => convert_value(data),
    }
}

pub fn convert_value(data: ColumnData<'static>) -> Value {
    match data {
        ColumnData::U8(v) => v.map_or(Value::Null, |v| Value::Int(i64::from(v))),
        ColumnData::I16(v) => v.map_or(Value::Null, |v| Value::Int(i64::from(v))),
        ColumnData::I32(v) => v.map_or(Value::Null, |v| Value::Int(i64::from(v))),
        ColumnData::I64(v) => v.map_or(Value::Null, Value::Int),
        ColumnData::F32(v) => v.map_or(Value::Null, |v| Value::Float(f64::from(v))),
        ColumnData::F64(v) => v.map_or(Value::Null, Value::Float),
        ColumnData::Bit(v) => v.map_or(Value::Null, Value::Bool),
        ColumnData::String(v) => Value::text_or_null(v),
        ColumnData::Guid(v) => v.map_or(Value::Null, Value::Uuid),
        ColumnData::Binary(v) => v.map_or(Value::Null, |bytes| Value::binary(&bytes)),
        ColumnData::Numeric(v) => v.map_or(Value::Null, convert_numeric),
        ColumnData::Xml(v) => Value::text_or_null(v.map(|xml| xml.into_owned().into_string())),
        ref temporal @ (ColumnData::DateTime(_)
        | ColumnData::SmallDateTime(_)
        | ColumnData::DateTime2(_)) => from_chrono::<NaiveDateTime>(temporal, Value::DateTime),
        ref temporal @ ColumnData::Date(_) => from_chrono::<NaiveDate>(temporal, Value::Date),
        ref temporal @ ColumnData::Time(_) => from_chrono::<NaiveTime>(temporal, Value::Time),
        ref temporal @ ColumnData::DateTimeOffset(_) => {
            from_chrono::<DateTime<FixedOffset>>(temporal, Value::DateTimeTz)
        }
    }
}

fn from_chrono<'a, T: FromSql<'a>>(data: &'a ColumnData<'static>, wrap: fn(T) -> Value) -> Value {
    T::from_sql(data).ok().flatten().map_or(Value::Null, wrap)
}

fn convert_numeric(numeric: Numeric) -> Value {
    Decimal::try_from_i128_with_scale(numeric.value(), u32::from(numeric.scale()))
        .map_or_else(|_| Value::Text(numeric_text(numeric)), Value::Decimal)
}

fn numeric_text(numeric: Numeric) -> String {
    let sign = if numeric.value() < 0 { "-" } else { "" };
    let scale = usize::from(numeric.scale());
    let digits = format!(
        "{:0>width$}",
        numeric.value().unsigned_abs(),
        width = scale + 1
    );
    let (whole, fraction) = digits.split_at(digits.len() - scale);
    if fraction.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{fraction}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_type_names_to_kinds() {
        let cases = [
            ("bit", ColumnKind::Bool),
            ("bigint", ColumnKind::Integer),
            ("real", ColumnKind::Float),
            ("money", ColumnKind::Decimal),
            ("numeric", ColumnKind::Decimal),
            ("nvarchar", ColumnKind::Text),
            ("xml", ColumnKind::Text),
            ("rowversion", ColumnKind::Binary),
            ("timestamp", ColumnKind::Binary),
            ("date", ColumnKind::Date),
            ("time", ColumnKind::Time),
            ("smalldatetime", ColumnKind::DateTime),
            ("datetime2", ColumnKind::DateTime),
            ("datetimeoffset", ColumnKind::DateTimeTz),
            ("uniqueidentifier", ColumnKind::Uuid),
            ("sql_variant", ColumnKind::Other),
            ("geography", ColumnKind::Other),
        ];
        for (name, kind) in cases {
            assert_eq!(kind_for_type_name(name), kind, "{name}");
        }
    }

    #[test]
    fn result_column_types_share_the_mapping() {
        assert_eq!(
            kind_for_column_type(ColumnType::DatetimeOffsetn),
            ColumnKind::DateTimeTz
        );
        assert_eq!(kind_for_column_type(ColumnType::Guid), ColumnKind::Uuid);
        assert_eq!(kind_for_column_type(ColumnType::Intn), ColumnKind::Integer);
        assert_eq!(
            kind_for_column_type(ColumnType::Money4),
            ColumnKind::Decimal
        );
        assert_eq!(
            kind_for_column_type(ColumnType::BigBinary),
            ColumnKind::Binary
        );
    }

    #[test]
    fn converts_scalars_and_nulls() {
        assert_eq!(convert_value(ColumnData::U8(Some(7))), Value::Int(7));
        assert_eq!(convert_value(ColumnData::I64(Some(-9))), Value::Int(-9));
        assert_eq!(
            convert_value(ColumnData::Bit(Some(true))),
            Value::Bool(true)
        );
        assert_eq!(convert_value(ColumnData::F32(Some(1.5))), Value::Float(1.5));
        assert_eq!(convert_value(ColumnData::I32(None)), Value::Null);
        assert_eq!(convert_value(ColumnData::String(None)), Value::Null);
        assert_eq!(
            convert_value(ColumnData::String(Some("hi".into()))),
            Value::Text("hi".to_owned())
        );
    }

    #[test]
    fn money_arrives_as_decimal() {
        let cell = convert_cell(ColumnType::Money, ColumnData::F64(Some(1234.5678)));
        assert_eq!(cell, Value::Decimal(Decimal::new(12_345_678, 4)));
        let plain = convert_cell(ColumnType::Float8, ColumnData::F64(Some(0.5)));
        assert_eq!(plain, Value::Float(0.5));
        assert_eq!(
            convert_cell(ColumnType::Money, ColumnData::F64(None)),
            Value::Null
        );
    }

    #[test]
    fn caps_binary_previews() {
        let data = ColumnData::Binary(Some(vec![1u8; 5000].into()));
        let Value::Bytes(bytes) = convert_value(data) else {
            panic!("expected bytes");
        };
        assert_eq!(bytes.len(), 4096);
    }

    #[test]
    fn converts_numeric_into_decimal() {
        let data = ColumnData::Numeric(Some(Numeric::new_with_scale(12345, 2)));
        assert_eq!(convert_value(data), Value::Decimal(Decimal::new(12345, 2)));
    }

    #[test]
    fn numeric_overflow_falls_back_to_text() {
        let big = ColumnData::Numeric(Some(Numeric::new_with_scale(i128::MAX, 0)));
        assert_eq!(
            convert_value(big),
            Value::Text("170141183460469231731687303715884105727".to_owned())
        );
        let small = ColumnData::Numeric(Some(Numeric::new_with_scale(-5 - (1i128 << 100), 2)));
        let Value::Text(text) = convert_value(small) else {
            panic!("expected text");
        };
        assert!(text.starts_with("-1267650600228229401496703205"));
        assert!(text.contains('.'));
        assert_eq!(numeric_text(Numeric::new_with_scale(-5, 2)), "-0.05");
    }

    #[test]
    fn converts_temporal_values() {
        use tiberius::time::{Date, DateTime2, Time};

        let date = ColumnData::Date(Some(Date::new(739_000)));
        assert!(matches!(convert_value(date), Value::Date(_)));
        let time = ColumnData::Time(Some(Time::new(0, 7)));
        assert!(matches!(convert_value(time), Value::Time(_)));
        let dt2 = ColumnData::DateTime2(Some(DateTime2::new(Date::new(739_000), Time::new(0, 7))));
        assert!(matches!(convert_value(dt2), Value::DateTime(_)));
        assert_eq!(convert_value(ColumnData::Date(None)), Value::Null);
    }
}

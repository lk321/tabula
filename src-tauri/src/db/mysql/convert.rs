use std::str::FromStr;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use mysql_async::consts::{ColumnFlags, ColumnType};
use mysql_async::{Column, Value as MyValue};
use rust_decimal::Decimal;

use crate::db::types::{ColumnKind, ResultColumn};
use crate::db::value::Value;

const BINARY_CHARSET: u16 = 63;
const DATETIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S%.f";

pub fn kind_from_type_name(type_name: &str) -> ColumnKind {
    let lower = type_name.trim().to_ascii_lowercase();
    let base = lower
        .split(|c: char| !c.is_ascii_alphabetic())
        .next()
        .unwrap_or_default();
    match base {
        "bool" | "boolean" => ColumnKind::Bool,
        "tinyint" if lower.starts_with("tinyint(1)") => ColumnKind::Bool,
        "bit" if lower.starts_with("bit(1)") => ColumnKind::Bool,
        "bit" | "binary" | "varbinary" | "tinyblob" | "blob" | "mediumblob" | "longblob" => {
            ColumnKind::Binary
        }
        "tinyint" | "smallint" | "mediumint" | "int" | "integer" | "bigint" | "year" => {
            ColumnKind::Integer
        }
        "float" | "double" | "real" => ColumnKind::Float,
        "decimal" | "numeric" | "dec" | "fixed" => ColumnKind::Decimal,
        "char" | "varchar" | "tinytext" | "text" | "mediumtext" | "longtext" | "enum" | "set" => {
            ColumnKind::Text
        }
        "json" => ColumnKind::Json,
        "date" => ColumnKind::Date,
        "time" => ColumnKind::Time,
        "datetime" | "timestamp" => ColumnKind::DateTime,
        _ => ColumnKind::Other,
    }
}

pub fn column_type_name(column: &Column) -> String {
    let flags = column.flags();
    let binary = column.character_set() == BINARY_CHARSET;
    let text_or_binary =
        |text: &'static str, bytes: &'static str| if binary { bytes } else { text };
    let column_type = column.column_type();
    let base = match column_type {
        ColumnType::MYSQL_TYPE_DECIMAL | ColumnType::MYSQL_TYPE_NEWDECIMAL => "decimal",
        ColumnType::MYSQL_TYPE_TINY if column.column_length() == 1 => "tinyint(1)",
        ColumnType::MYSQL_TYPE_TINY => "tinyint",
        ColumnType::MYSQL_TYPE_SHORT => "smallint",
        ColumnType::MYSQL_TYPE_INT24 => "mediumint",
        ColumnType::MYSQL_TYPE_LONG => "int",
        ColumnType::MYSQL_TYPE_LONGLONG => "bigint",
        ColumnType::MYSQL_TYPE_FLOAT => "float",
        ColumnType::MYSQL_TYPE_DOUBLE => "double",
        ColumnType::MYSQL_TYPE_NULL => "null",
        ColumnType::MYSQL_TYPE_TIMESTAMP | ColumnType::MYSQL_TYPE_TIMESTAMP2 => "timestamp",
        ColumnType::MYSQL_TYPE_DATE | ColumnType::MYSQL_TYPE_NEWDATE => "date",
        ColumnType::MYSQL_TYPE_TIME | ColumnType::MYSQL_TYPE_TIME2 => "time",
        ColumnType::MYSQL_TYPE_DATETIME | ColumnType::MYSQL_TYPE_DATETIME2 => "datetime",
        ColumnType::MYSQL_TYPE_YEAR => "year",
        ColumnType::MYSQL_TYPE_BIT if column.column_length() == 1 => "bit(1)",
        ColumnType::MYSQL_TYPE_BIT => "bit",
        ColumnType::MYSQL_TYPE_JSON => "json",
        ColumnType::MYSQL_TYPE_ENUM => "enum",
        ColumnType::MYSQL_TYPE_SET => "set",
        ColumnType::MYSQL_TYPE_VARCHAR | ColumnType::MYSQL_TYPE_VAR_STRING => {
            text_or_binary("varchar", "varbinary")
        }
        ColumnType::MYSQL_TYPE_STRING if flags.contains(ColumnFlags::ENUM_FLAG) => "enum",
        ColumnType::MYSQL_TYPE_STRING if flags.contains(ColumnFlags::SET_FLAG) => "set",
        ColumnType::MYSQL_TYPE_STRING => text_or_binary("char", "binary"),
        ColumnType::MYSQL_TYPE_TINY_BLOB => text_or_binary("tinytext", "tinyblob"),
        ColumnType::MYSQL_TYPE_MEDIUM_BLOB => text_or_binary("mediumtext", "mediumblob"),
        ColumnType::MYSQL_TYPE_LONG_BLOB => text_or_binary("longtext", "longblob"),
        ColumnType::MYSQL_TYPE_BLOB => text_or_binary("text", "blob"),
        ColumnType::MYSQL_TYPE_GEOMETRY => "geometry",
        ColumnType::MYSQL_TYPE_VECTOR => "vector",
        _ => "unknown",
    };
    let numeric = matches!(
        column_type,
        ColumnType::MYSQL_TYPE_DECIMAL
            | ColumnType::MYSQL_TYPE_NEWDECIMAL
            | ColumnType::MYSQL_TYPE_TINY
            | ColumnType::MYSQL_TYPE_SHORT
            | ColumnType::MYSQL_TYPE_INT24
            | ColumnType::MYSQL_TYPE_LONG
            | ColumnType::MYSQL_TYPE_LONGLONG
            | ColumnType::MYSQL_TYPE_FLOAT
            | ColumnType::MYSQL_TYPE_DOUBLE
    );
    if numeric && flags.contains(ColumnFlags::UNSIGNED_FLAG) {
        format!("{base} unsigned")
    } else {
        base.to_owned()
    }
}

pub fn result_column(column: &Column) -> ResultColumn {
    let data_type = column_type_name(column);
    ResultColumn {
        name: column.name_str().into_owned(),
        kind: kind_from_type_name(&data_type),
        data_type,
    }
}

pub fn convert_value(value: MyValue, column: &Column) -> Value {
    let kind = kind_from_type_name(&column_type_name(column));
    match value {
        MyValue::NULL => Value::Null,
        MyValue::Bytes(bytes) => decode_bytes(&bytes, column, kind),
        MyValue::Int(number) if kind == ColumnKind::Bool => Value::Bool(number != 0),
        MyValue::Int(number) => Value::Int(number),
        MyValue::UInt(number) if kind == ColumnKind::Bool => Value::Bool(number != 0),
        MyValue::UInt(number) => Value::UInt(number),
        MyValue::Float(number) => Value::Float(f64::from(number)),
        MyValue::Double(number) => Value::Float(number),
        MyValue::Date(year, month, day, hour, minute, second, micros) => {
            decode_binary_date(kind, (year, month, day), (hour, minute, second, micros))
        }
        MyValue::Time(negative, days, hours, minutes, seconds, micros) => {
            decode_binary_time(negative, days, (hours, minutes, seconds, micros))
        }
    }
}

fn decode_bytes(bytes: &[u8], column: &Column, kind: ColumnKind) -> Value {
    let unsigned = column.flags().contains(ColumnFlags::UNSIGNED_FLAG);
    match kind {
        ColumnKind::Binary => Value::binary(bytes),
        ColumnKind::Bool if column.column_type() == ColumnType::MYSQL_TYPE_BIT => {
            Value::Bool(bytes.iter().any(|byte| *byte != 0))
        }
        ColumnKind::Other if column.character_set() == BINARY_CHARSET => Value::binary(bytes),
        _ => {
            let text = String::from_utf8_lossy(bytes).into_owned();
            parse_text(&text, kind, unsigned).unwrap_or(Value::Text(text))
        }
    }
}

fn parse_text(text: &str, kind: ColumnKind, unsigned: bool) -> Option<Value> {
    match kind {
        ColumnKind::Bool => Some(Value::Bool(text.parse::<i64>().ok()? != 0)),
        ColumnKind::Integer if unsigned => text.parse().ok().map(Value::UInt),
        ColumnKind::Integer => text.parse().ok().map(Value::Int),
        ColumnKind::Float => text.parse().ok().map(Value::Float),
        ColumnKind::Decimal => parse_decimal(text).map(Value::Decimal),
        ColumnKind::Date => NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .ok()
            .map(Value::Date),
        ColumnKind::Time => NaiveTime::parse_from_str(text, "%H:%M:%S%.f")
            .ok()
            .map(Value::Time),
        ColumnKind::DateTime => NaiveDateTime::parse_from_str(text, DATETIME_FORMAT)
            .ok()
            .map(Value::DateTime),
        _ => None,
    }
}

fn parse_decimal(text: &str) -> Option<Decimal> {
    let decimal = Decimal::from_str(text).ok()?;
    let fraction_digits = text
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    (usize::try_from(decimal.scale()).ok()? == fraction_digits).then_some(decimal)
}

fn decode_binary_date(
    kind: ColumnKind,
    (year, month, day): (u16, u8, u8),
    (hour, minute, second, micros): (u8, u8, u8, u32),
) -> Value {
    let date = NaiveDate::from_ymd_opt(i32::from(year), u32::from(month), u32::from(day));
    if kind == ColumnKind::Date {
        return date.map_or_else(
            || Value::Text(format!("{year:04}-{month:02}-{day:02}")),
            Value::Date,
        );
    }
    date.and_then(|date| {
        date.and_hms_micro_opt(
            u32::from(hour),
            u32::from(minute),
            u32::from(second),
            micros,
        )
    })
    .map_or_else(
        || {
            Value::Text(format!(
                "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"
            ))
        },
        Value::DateTime,
    )
}

fn decode_binary_time(
    negative: bool,
    days: u32,
    (hours, minutes, seconds, micros): (u8, u8, u8, u32),
) -> Value {
    if !negative
        && days == 0
        && let Some(time) = NaiveTime::from_hms_micro_opt(
            u32::from(hours),
            u32::from(minutes),
            u32::from(seconds),
            micros,
        )
    {
        return Value::Time(time);
    }
    let sign = if negative { "-" } else { "" };
    let total_hours = days * 24 + u32::from(hours);
    Value::Text(format!("{sign}{total_hours}:{minutes:02}:{seconds:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(column_type: ColumnType) -> Column {
        Column::new(column_type)
    }

    fn bytes(text: &str) -> MyValue {
        MyValue::Bytes(text.as_bytes().to_vec())
    }

    #[test]
    fn maps_type_names_to_kinds() {
        assert_eq!(kind_from_type_name("tinyint(1)"), ColumnKind::Bool);
        assert_eq!(kind_from_type_name("tinyint(4)"), ColumnKind::Integer);
        assert_eq!(kind_from_type_name("int unsigned"), ColumnKind::Integer);
        assert_eq!(kind_from_type_name("bit(1)"), ColumnKind::Bool);
        assert_eq!(kind_from_type_name("varchar(255)"), ColumnKind::Text);
        assert_eq!(kind_from_type_name("decimal(10,2)"), ColumnKind::Decimal);
        assert_eq!(kind_from_type_name("double"), ColumnKind::Float);
        assert_eq!(kind_from_type_name("json"), ColumnKind::Json);
        assert_eq!(kind_from_type_name("longblob"), ColumnKind::Binary);
        assert_eq!(kind_from_type_name("timestamp"), ColumnKind::DateTime);
        assert_eq!(kind_from_type_name("geometry"), ColumnKind::Other);
    }

    #[test]
    fn names_result_column_types() {
        let unsigned = column(ColumnType::MYSQL_TYPE_LONG).with_flags(ColumnFlags::UNSIGNED_FLAG);
        assert_eq!(column_type_name(&unsigned), "int unsigned");
        let flag = column(ColumnType::MYSQL_TYPE_TINY).with_column_length(1);
        assert_eq!(
            kind_from_type_name(&column_type_name(&flag)),
            ColumnKind::Bool
        );
        let blob = column(ColumnType::MYSQL_TYPE_BLOB).with_character_set(BINARY_CHARSET);
        assert_eq!(column_type_name(&blob), "blob");
        let text = column(ColumnType::MYSQL_TYPE_BLOB).with_character_set(45);
        assert_eq!(column_type_name(&text), "text");
    }

    #[test]
    fn decodes_signed_integer_bytes() {
        let value = convert_value(bytes("-42"), &column(ColumnType::MYSQL_TYPE_LONG));
        assert_eq!(value, Value::Int(-42));
    }

    #[test]
    fn decodes_unsigned_bigint_above_i64() {
        let unsigned =
            column(ColumnType::MYSQL_TYPE_LONGLONG).with_flags(ColumnFlags::UNSIGNED_FLAG);
        let value = convert_value(bytes("18446744073709551615"), &unsigned);
        assert_eq!(value, Value::UInt(u64::MAX));
    }

    #[test]
    fn decimal_overflow_falls_back_to_text() {
        let digits = format!("{}.{}", "9".repeat(35), "1".repeat(30));
        let value = convert_value(bytes(&digits), &column(ColumnType::MYSQL_TYPE_NEWDECIMAL));
        assert_eq!(value, Value::Text(digits));
        let fits = convert_value(bytes("12.50"), &column(ColumnType::MYSQL_TYPE_NEWDECIMAL));
        assert_eq!(fits, Value::Decimal(Decimal::new(1250, 2)));
    }

    #[test]
    fn decimal_losing_precision_falls_back_to_text() {
        let digits = format!("0.{}", "1".repeat(30));
        let value = convert_value(bytes(&digits), &column(ColumnType::MYSQL_TYPE_NEWDECIMAL));
        assert_eq!(value, Value::Text(digits));
    }

    #[test]
    fn zero_and_invalid_dates_stay_text() {
        let date = convert_value(bytes("0000-00-00"), &column(ColumnType::MYSQL_TYPE_DATE));
        assert_eq!(date, Value::Text("0000-00-00".to_owned()));
        let stamp = convert_value(
            bytes("0000-00-00 00:00:00"),
            &column(ColumnType::MYSQL_TYPE_DATETIME),
        );
        assert_eq!(stamp, Value::Text("0000-00-00 00:00:00".to_owned()));
        let time = convert_value(bytes("-838:59:59"), &column(ColumnType::MYSQL_TYPE_TIME));
        assert_eq!(time, Value::Text("-838:59:59".to_owned()));
    }

    #[test]
    fn decodes_valid_temporal_bytes() {
        let date = convert_value(bytes("2024-02-29"), &column(ColumnType::MYSQL_TYPE_DATE));
        assert_eq!(
            date,
            Value::Date(NaiveDate::from_ymd_opt(2024, 2, 29).unwrap_or_default())
        );
        let time = convert_value(bytes("13:05:09"), &column(ColumnType::MYSQL_TYPE_TIME));
        assert_eq!(
            time,
            Value::Time(NaiveTime::from_hms_opt(13, 5, 9).unwrap_or_default())
        );
    }

    #[test]
    fn binary_charset_yields_bytes() {
        let blob = column(ColumnType::MYSQL_TYPE_BLOB).with_character_set(BINARY_CHARSET);
        let value = convert_value(MyValue::Bytes(vec![1, 2, 3]), &blob);
        assert_eq!(value, Value::Bytes(vec![1, 2, 3]));
    }

    #[test]
    fn invalid_utf8_text_is_lossy() {
        let text = column(ColumnType::MYSQL_TYPE_VAR_STRING).with_character_set(45);
        let value = convert_value(MyValue::Bytes(vec![b'a', 0xff]), &text);
        assert_eq!(value, Value::Text("a\u{fffd}".to_owned()));
    }

    #[test]
    fn decodes_bool_and_null() {
        let flag = column(ColumnType::MYSQL_TYPE_TINY).with_column_length(1);
        assert_eq!(convert_value(bytes("1"), &flag), Value::Bool(true));
        assert_eq!(convert_value(MyValue::NULL, &flag), Value::Null);
    }

    #[test]
    fn decodes_binary_protocol_values() {
        let date = column(ColumnType::MYSQL_TYPE_DATE);
        assert_eq!(
            convert_value(MyValue::Date(0, 0, 0, 0, 0, 0, 0), &date),
            Value::Text("0000-00-00".to_owned())
        );
        let time = column(ColumnType::MYSQL_TYPE_TIME);
        assert_eq!(
            convert_value(MyValue::Time(true, 34, 22, 59, 59, 0), &time),
            Value::Text("-838:59:59".to_owned())
        );
        assert_eq!(
            convert_value(MyValue::Double(1.5), &column(ColumnType::MYSQL_TYPE_DOUBLE)),
            Value::Float(1.5)
        );
    }
}

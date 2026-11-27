use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::Decimal;
use serde::{Serialize, Serializer};
use uuid::Uuid;

const JS_MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
pub const BINARY_PREVIEW_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    Decimal(Decimal),
    Text(String),
    Bytes(Vec<u8>),
    Date(NaiveDate),
    Time(NaiveTime),
    DateTime(NaiveDateTime),
    DateTimeTz(DateTime<FixedOffset>),
    Uuid(Uuid),
}

impl Value {
    pub fn binary(bytes: &[u8]) -> Self {
        Self::Bytes(bytes[..bytes.len().min(BINARY_PREVIEW_BYTES)].to_vec())
    }

    pub fn text_or_null(text: Option<impl Into<String>>) -> Self {
        text.map_or(Self::Null, |t| Self::Text(t.into()))
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Value::Null => s.serialize_none(),
            Value::Bool(v) => s.serialize_bool(*v),
            Value::Int(v) if v.unsigned_abs() <= JS_MAX_SAFE_INTEGER => s.serialize_i64(*v),
            Value::UInt(v) if *v <= JS_MAX_SAFE_INTEGER => s.serialize_u64(*v),
            Value::Float(v) if v.is_finite() => s.serialize_f64(*v),
            Value::Int(v) => s.collect_str(v),
            Value::UInt(v) => s.collect_str(v),
            Value::Float(v) => s.collect_str(v),
            Value::Decimal(v) => s.collect_str(v),
            Value::Text(v) => s.serialize_str(v),
            Value::Bytes(v) => s.serialize_str(&to_hex(v)),
            Value::Date(v) => s.collect_str(v),
            Value::Time(v) => s.collect_str(v),
            Value::DateTime(v) => s.collect_str(v),
            Value::DateTimeTz(v) => s.collect_str(v),
            Value::Uuid(v) => s.collect_str(v),
        }
    }
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("0x");
    for b in bytes {
        let _ = write!(out, "{b:02X}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn binary_is_capped() {
        let Value::Bytes(b) = Value::binary(&vec![7u8; BINARY_PREVIEW_BYTES + 10]) else {
            panic!("expected bytes");
        };
        assert_eq!(b.len(), BINARY_PREVIEW_BYTES);
    }

    #[test]
    fn serializes_to_lossless_json() {
        let d = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        let dt = d.and_hms_micro_opt(13, 5, 9, 120).unwrap();
        let tz = DateTime::parse_from_rfc3339("2024-02-29T13:05:09+02:00").unwrap();
        let row = vec![
            Value::Null,
            Value::Bool(true),
            Value::Int(-42),
            Value::Int(i64::MAX),
            Value::UInt(u64::MAX),
            Value::Float(1.5),
            Value::Float(f64::NAN),
            Value::Decimal("12345678901234567890.0001".parse().unwrap()),
            Value::Bytes(vec![0xde, 0xad, 0x01]),
            Value::Date(d),
            Value::DateTime(dt),
            Value::DateTimeTz(tz),
            Value::Uuid(Uuid::nil()),
        ];
        assert_eq!(
            serde_json::to_value(&row).unwrap(),
            json!([
                null,
                true,
                -42,
                "9223372036854775807",
                "18446744073709551615",
                1.5,
                "NaN",
                "12345678901234567890.0001",
                "0xDEAD01",
                "2024-02-29",
                "2024-02-29 13:05:09.000120",
                "2024-02-29 13:05:09 +02:00",
                "00000000-0000-0000-0000-000000000000"
            ])
        );
    }
}

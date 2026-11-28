use mongodb::bson::oid::ObjectId;
use mongodb::bson::spec::BinarySubtype;
use mongodb::bson::{Binary, Bson, DateTime, Decimal128, Regex};

pub fn is_constructor(name: &str) -> bool {
    matches!(
        name,
        "ObjectId"
            | "ISODate"
            | "Date"
            | "NumberLong"
            | "NumberInt"
            | "NumberDecimal"
            | "UUID"
            | "RegExp"
    )
}

pub fn construct(name: &str, args: &[Bson]) -> Result<Bson, String> {
    match name {
        "ObjectId" => object_id(args),
        "ISODate" | "Date" => date(args),
        "NumberLong" => integer(args, true),
        "NumberInt" => integer(args, false),
        "NumberDecimal" => decimal(args),
        "UUID" => uuid(args),
        "RegExp" => regexp(args),
        _ => Err(format!("unknown constructor '{name}'")),
    }
}

fn single_text<'a>(name: &str, args: &'a [Bson]) -> Result<&'a str, String> {
    match args {
        [Bson::String(text)] => Ok(text),
        _ => Err(format!("{name}() expects a single string argument")),
    }
}

fn object_id(args: &[Bson]) -> Result<Bson, String> {
    if args.is_empty() {
        return Ok(Bson::ObjectId(ObjectId::new()));
    }
    ObjectId::parse_str(single_text("ObjectId", args)?)
        .map(Bson::ObjectId)
        .map_err(|_| "ObjectId() expects a 24 character hex string".to_owned())
}

#[allow(clippy::cast_possible_truncation)]
fn date(args: &[Bson]) -> Result<Bson, String> {
    match args {
        [] => Ok(Bson::DateTime(DateTime::now())),
        [Bson::String(text)] => parse_date(text).map(Bson::DateTime),
        [Bson::Int32(ms)] => Ok(Bson::DateTime(DateTime::from_millis(i64::from(*ms)))),
        [Bson::Int64(ms)] => Ok(Bson::DateTime(DateTime::from_millis(*ms))),
        [Bson::Double(ms)] if ms.is_finite() => {
            Ok(Bson::DateTime(DateTime::from_millis(ms.round() as i64)))
        }
        [Bson::DateTime(value)] => Ok(Bson::DateTime(*value)),
        _ => Err("Date() expects a string, a number of milliseconds or no argument".to_owned()),
    }
}

fn parse_date(text: &str) -> Result<DateTime, String> {
    let text = text.trim();
    let candidate = if text.len() == 10 {
        format!("{text}T00:00:00Z")
    } else if text.ends_with('Z') || text.rfind(['+', '-']).is_some_and(|i| i > 10) {
        text.to_owned()
    } else {
        format!("{text}Z")
    };
    DateTime::parse_rfc3339_str(&candidate).map_err(|_| format!("invalid date '{text}'"))
}

#[allow(clippy::cast_possible_truncation)]
fn integer(args: &[Bson], long: bool) -> Result<Bson, String> {
    let value: i64 = match args {
        [Bson::Int32(v)] => i64::from(*v),
        [Bson::Int64(v)] => *v,
        [Bson::Double(v)] if v.fract() == 0.0 => *v as i64,
        [Bson::String(text)] => text
            .trim()
            .parse()
            .map_err(|_| format!("invalid integer '{text}'"))?,
        _ => return Err("expects a single integer or numeric string".to_owned()),
    };
    if long {
        Ok(Bson::Int64(value))
    } else {
        i32::try_from(value)
            .map(Bson::Int32)
            .map_err(|_| format!("{value} does not fit NumberInt"))
    }
}

fn decimal(args: &[Bson]) -> Result<Bson, String> {
    let text = match args {
        [Bson::String(text)] => text.clone(),
        [Bson::Int32(v)] => v.to_string(),
        [Bson::Int64(v)] => v.to_string(),
        [Bson::Double(v)] => v.to_string(),
        _ => return Err("NumberDecimal() expects a single numeric argument".to_owned()),
    };
    text.trim()
        .parse::<Decimal128>()
        .map(Bson::Decimal128)
        .map_err(|_| format!("invalid decimal '{text}'"))
}

fn uuid(args: &[Bson]) -> Result<Bson, String> {
    let parsed = mongodb::bson::Uuid::parse_str(single_text("UUID", args)?)
        .map_err(|_| "UUID() expects a valid UUID string".to_owned())?;
    Ok(Bson::Binary(Binary {
        subtype: BinarySubtype::Uuid,
        bytes: parsed.bytes().to_vec(),
    }))
}

fn regexp(args: &[Bson]) -> Result<Bson, String> {
    match args {
        [Bson::String(pattern)] => Ok(regex(pattern, "")),
        [Bson::String(pattern), Bson::String(flags)] => Ok(regex(pattern, flags)),
        _ => Err("RegExp() expects a pattern string and optional flags".to_owned()),
    }
}

pub fn regex(pattern: &str, flags: &str) -> Bson {
    let mut sorted: Vec<char> = flags.chars().collect();
    sorted.sort_unstable();
    sorted.dedup();
    Bson::RegularExpression(Regex {
        pattern: pattern.to_owned(),
        options: sorted.into_iter().collect(),
    })
}

use mongodb::bson::spec::BinarySubtype;
use mongodb::bson::{Bson, Document, doc};

use super::ast::{MethodCall, Statement, Target};
use super::{parse_document, parse_script};
use crate::error::AppError;

fn single(text: &str) -> (Target, Vec<MethodCall>) {
    let mut parsed = parse_script(text).unwrap();
    assert_eq!(parsed.len(), 1, "{text}");
    match parsed.remove(0).statement {
        Statement::Call { target, chain } => (target, chain),
        Statement::Use(_) => panic!("unexpected use"),
    }
}

fn arg(text: &str) -> Bson {
    let (_, chain) = single(&format!("db.c.find({text})"));
    chain[0].args[0].clone()
}

fn message(text: &str) -> String {
    match parse_script(text) {
        Err(AppError::Query(msg)) => msg,
        other => panic!("expected query error, got {other:?}"),
    }
}

#[test]
fn every_collection_method_parses() {
    let cases = [
        "find({})",
        "find({a: 1}, {b: 1})",
        "findOne({a: 1})",
        "aggregate([{$match: {a: 1}}])",
        "countDocuments({a: 1})",
        "estimatedDocumentCount()",
        "distinct('a', {b: 1})",
        "insertOne({a: 1})",
        "insertMany([{a: 1}, {a: 2}])",
        "updateOne({a: 1}, {$set: {a: 2}})",
        "updateMany({a: 1}, {$set: {a: 2}}, {upsert: true})",
        "replaceOne({a: 1}, {a: 3})",
        "deleteOne({a: 1})",
        "deleteMany({a: 1})",
        "createIndex({a: 1}, {unique: true})",
        "dropIndex('a_1')",
        "getIndexes()",
        "drop()",
    ];
    for case in cases {
        let (target, chain) = single(&format!("db.users.{case}"));
        assert_eq!(target, Target::Collection("users".into()), "{case}");
        assert_eq!(chain.len(), 1, "{case}");
        assert_eq!(chain[0].name, case.split('(').next().unwrap());
    }
}

#[test]
fn db_level_methods_parse() {
    for (text, name) in [
        ("db.dropDatabase()", "dropDatabase"),
        ("db.runCommand({ping: 1})", "runCommand"),
        ("db.getCollectionNames()", "getCollectionNames"),
    ] {
        let (target, chain) = single(text);
        assert_eq!(target, Target::Db);
        assert_eq!(chain[0].name, name);
    }
}

#[test]
fn get_collection_and_bracket_forms() {
    let (target, chain) = single("db.getCollection(\"my-coll\").find({})");
    assert_eq!(target, Target::Collection("my-coll".into()));
    assert_eq!(chain[0].name, "find");
    let (target, _) = single("db['weird name'].countDocuments()");
    assert_eq!(target, Target::Collection("weird name".into()));
}

#[test]
fn find_chain_modifiers_in_order() {
    let (_, chain) =
        single("db.u.find({a: 1}, {_id: 0}).sort({a: -1}).skip(5).limit(10).toArray()");
    let names: Vec<_> = chain.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["find", "sort", "skip", "limit", "toArray"]);
    assert_eq!(chain[2].args, vec![Bson::Int32(5)]);
    let (_, chain) = single("db.u.find().count()");
    assert_eq!(chain[1].name, "count");
}

#[test]
fn chain_may_continue_on_next_line() {
    let (_, chain) = single("db.u.find({})\n  .sort({a: 1})\n  .limit(2)");
    assert_eq!(chain.len(), 3);
}

#[test]
fn modifiers_rejected_after_other_methods() {
    assert!(message("db.u.deleteMany({}).limit(1)").contains("unsupported method 'limit()'"));
    assert!(message("db.u.frobnicate()").contains("unsupported method 'frobnicate()'"));
    assert!(message("db.frobnicate()").contains("unsupported method 'db.frobnicate()'"));
}

#[test]
fn unquoted_keys_single_quotes_and_trailing_commas() {
    let value = arg("{name: 'ann', $or: [{a: 1,}, {b: 2},], \"q-x\": 3,}");
    let expected = doc! {"name": "ann", "$or": [{"a": 1}, {"b": 2}], "q-x": 3};
    assert_eq!(value, Bson::Document(expected));
}

#[test]
fn comments_are_ignored_everywhere() {
    let text =
        "// lead\ndb.u /* mid */ .find(/* in */ {a: 1 // tail\n, b: /* x */ 2})\n/* after */";
    let (_, chain) = single(text);
    assert_eq!(chain[0].args[0], Bson::Document(doc! {"a": 1, "b": 2}));
}

#[test]
fn string_escapes() {
    assert_eq!(
        arg(r#""a\nb\t\"q\" A""#),
        Bson::String("a\nb\t\"q\" A".into())
    );
    assert_eq!(arg(r"'it\'s'"), Bson::String("it's".into()));
}

#[test]
fn numbers_map_to_bson_types() {
    assert_eq!(arg("5"), Bson::Int32(5));
    assert_eq!(arg("-5"), Bson::Int32(-5));
    assert_eq!(arg("3000000000"), Bson::Int64(3_000_000_000));
    assert_eq!(arg("1.5"), Bson::Double(1.5));
    assert_eq!(arg("1e3"), Bson::Double(1000.0));
    assert_eq!(arg("2.5e-1"), Bson::Double(0.25));
    assert_eq!(arg("-Infinity"), Bson::Double(f64::NEG_INFINITY));
}

#[test]
fn keyword_literals() {
    assert_eq!(arg("true"), Bson::Boolean(true));
    assert_eq!(arg("false"), Bson::Boolean(false));
    assert_eq!(arg("null"), Bson::Null);
}

#[test]
fn object_id_literal() {
    let Bson::ObjectId(id) = arg("ObjectId('507f1f77bcf86cd799439011')") else {
        panic!("expected object id");
    };
    assert_eq!(id.to_hex(), "507f1f77bcf86cd799439011");
    assert!(matches!(arg("ObjectId()"), Bson::ObjectId(_)));
    assert!(message("db.c.find(ObjectId('zz'))").contains("hex"));
}

#[test]
fn date_literals() {
    let expected = mongodb::bson::DateTime::parse_rfc3339_str("2024-02-29T13:05:09Z").unwrap();
    assert_eq!(
        arg("ISODate('2024-02-29T13:05:09Z')"),
        Bson::DateTime(expected)
    );
    assert_eq!(
        arg("new Date('2024-02-29T13:05:09Z')"),
        Bson::DateTime(expected)
    );
    assert_eq!(
        arg("new Date(0)"),
        Bson::DateTime(mongodb::bson::DateTime::from_millis(0))
    );
    assert_eq!(
        arg("ISODate('2024-01-02')"),
        Bson::DateTime(mongodb::bson::DateTime::parse_rfc3339_str("2024-01-02T00:00:00Z").unwrap())
    );
    assert!(matches!(arg("new Date()"), Bson::DateTime(_)));
    assert!(message("db.c.find(ISODate('nope'))").contains("invalid date"));
}

#[test]
fn number_constructors() {
    assert_eq!(
        arg("NumberLong('9007199254740993')"),
        Bson::Int64(9_007_199_254_740_993)
    );
    assert_eq!(arg("NumberLong(5)"), Bson::Int64(5));
    assert_eq!(arg("NumberInt('7')"), Bson::Int32(7));
    let Bson::Decimal128(decimal) = arg("NumberDecimal('1.25')") else {
        panic!("expected decimal");
    };
    assert_eq!(decimal.to_string(), "1.25");
}

#[test]
fn uuid_literal() {
    let Bson::Binary(binary) = arg("UUID('123e4567-e89b-12d3-a456-426614174000')") else {
        panic!("expected binary");
    };
    assert_eq!(binary.subtype, BinarySubtype::Uuid);
    assert_eq!(binary.bytes.len(), 16);
}

#[test]
fn regex_literals_with_flags() {
    let Bson::RegularExpression(re) = arg("/^a.b\\/c[/]d$/im") else {
        panic!("expected regex");
    };
    assert_eq!(re.pattern, "^a.b\\/c[/]d$");
    assert_eq!(re.options, "im");
    let Bson::RegularExpression(re) = arg("/x/gi") else {
        panic!("expected regex");
    };
    assert_eq!(re.options, "i");
    let doc = arg("{name: /^ann/i}");
    assert!(
        matches!(doc, Bson::Document(d) if matches!(d.get("name"), Some(Bson::RegularExpression(_))))
    );
    assert!(matches!(
        arg("new RegExp('a', 'i')"),
        Bson::RegularExpression(_)
    ));
}

#[test]
fn nested_arrays_and_documents() {
    let value = arg("{a: [1, [2, {b: [3]}]], c: {d: {e: null}}}");
    let expected = doc! {"a": [1, [2, {"b": [3]}]], "c": {"d": {"e": Bson::Null}}};
    assert_eq!(value, Bson::Document(expected));
}

#[test]
fn use_statement_and_multiple_statements() {
    let parsed =
        parse_script("use shop; db.a.find({})\ndb.b.countDocuments(); db.c.drop()").unwrap();
    assert_eq!(parsed.len(), 4);
    assert_eq!(parsed[0].statement, Statement::Use("shop".into()));
    assert_eq!(parsed[1].source, "db.a.find({})");
    let parsed = parse_script("use \"my-db\"\n").unwrap();
    assert_eq!(parsed[0].statement, Statement::Use("my-db".into()));
    assert_eq!(parse_script(";;  \n// nothing\n").unwrap().len(), 0);
}

#[test]
fn syntax_errors_report_line_and_column() {
    assert_eq!(
        message("db.users.find({a: 1})\ndb.users.find({a: })"),
        "line 2, column 19: unexpected character '}'"
    );
    assert_eq!(
        message("db.u.find({a 1})"),
        "line 1, column 14: expected ':'"
    );
    assert_eq!(
        message("db.u.find({a: 1"),
        "line 1, column 16: expected ',' or '}'"
    );
    assert!(message("foo.bar()").starts_with("line 1, column 1: unexpected 'foo'"));
    assert!(message("db.u.find() db.u.find()").starts_with("line 1, column 13:"));
    assert!(message("db.u.find({a: 'x})").starts_with("line 1, column 15: unterminated string"));
    assert!(message("db.u.find(/* x").starts_with("line 1, column 11: unterminated comment"));
    assert!(message("db.u.find({a: bogus})").contains("unexpected identifier 'bogus'"));
}

#[test]
fn parse_document_accepts_relaxed_json_only() {
    let parsed: Document = parse_document("{ a: 1, b: 'x', }").unwrap();
    assert_eq!(parsed, doc! {"a": 1, "b": "x"});
    assert!(parse_document("[1]").is_err());
    assert!(parse_document("{a: 1} trailing").is_err());
}

#[test]
fn deep_nesting_is_rejected_not_overflowed() {
    let deep = format!("db.c.find({}{})", "[".repeat(500), "]".repeat(500));
    assert!(message(&deep).contains("nested too deeply"));
}

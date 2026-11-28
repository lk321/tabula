use mongodb::bson::{Bson, Decimal128, Document, doc};
use mongodb::{ClientSession, Collection};
use serde_json::{Map, Number, Value as Json, json};

use super::MongoDriver;
use super::convert::compact_json;
use crate::db::edit::{ApplyResult, ChangeSet, ColumnValue, RowChange, check_size};
use crate::error::{AppError, AppResult};

const STANDALONE_NOTE: &str = "// Standalone MongoDB server: no transactions. Changes run one by one and cannot be rolled back.";
const SAFE_INTEGER: u64 = 1 << 53;

enum Op {
    Update {
        id: Bson,
        original: String,
        edited: Json,
        original_json: Json,
    },
    Insert {
        document: Document,
    },
    Delete {
        id: Bson,
    },
}

enum Outcome {
    Done,
    Stale,
}

pub fn to_json(value: &Bson) -> Json {
    match value {
        Bson::Document(document) => Json::Object(
            document
                .iter()
                .map(|(key, item)| (key.clone(), to_json(item)))
                .collect(),
        ),
        Bson::Array(items) => Json::Array(items.iter().map(to_json).collect()),
        Bson::Double(number) if number.is_finite() => {
            Number::from_f64(*number).map_or(Json::Null, Json::Number)
        }
        Bson::Int32(number) => Json::from(*number),
        Bson::Int64(number) if number.unsigned_abs() <= SAFE_INTEGER => Json::from(*number),
        Bson::Int64(number) => json!({"$numberLong": number.to_string()}),
        other => other.clone().into_relaxed_extjson(),
    }
}

pub fn to_text(document: &Document) -> String {
    serde_json::to_string_pretty(&to_json(&Bson::Document(document.clone()))).unwrap_or_default()
}

fn parse_text(text: &str) -> AppResult<Json> {
    let parsed: Json = serde_json::from_str(text)
        .map_err(|error| AppError::query(format!("Invalid document JSON: {error}")))?;
    if parsed.is_object() {
        Ok(parsed)
    } else {
        Err(AppError::query("a MongoDB document must be a JSON object"))
    }
}

fn bson_of(json: &Json) -> AppResult<Bson> {
    Bson::try_from(json.clone()).map_err(AppError::query)
}

fn document_of(text: &str) -> AppResult<Document> {
    match bson_of(&parse_text(text)?)? {
        Bson::Document(document) => Ok(document),
        _ => Err(AppError::query("a MongoDB document must be a JSON object")),
    }
}

fn unsafe_numeric_id(value: &serde_json::Value) -> bool {
    const LIMIT: f64 = 9_007_199_254_740_992.0;
    match value.as_f64() {
        Some(number) if value.is_number() => number.fract() == 0.0 && number.abs() >= LIMIT,
        _ => false,
    }
}

fn id_of(key: &[ColumnValue]) -> AppResult<Bson> {
    match key {
        [entry] if entry.column == "_id" && unsafe_numeric_id(&entry.value) => Err(
            AppError::query("Documents with a numeric _id beyond 2^53 cannot be edited safely"),
        ),
        [entry] if entry.column == "_id" && !entry.value.is_null() => bson_of(&entry.value),
        _ => Err(AppError::query(
            "MongoDB changes are keyed by a single _id value",
        )),
    }
}

fn plan(change_set: &ChangeSet) -> AppResult<Vec<Op>> {
    check_size(change_set)?;
    if change_set.key_columns != ["_id"] {
        return Err(AppError::query("MongoDB documents are keyed by _id"));
    }
    change_set
        .changes
        .iter()
        .map(|change| match change {
            RowChange::Replace {
                key,
                original,
                document,
            } => {
                let id = id_of(key)?;
                let original_json = parse_text(original)?;
                let edited = parse_text(document)?;
                if original_json.get("_id") != edited.get("_id") {
                    return Err(AppError::query("a document's _id cannot be changed"));
                }
                Ok(Op::Update {
                    id,
                    original: original.clone(),
                    edited,
                    original_json,
                })
            }
            RowChange::InsertDocument { document } => Ok(Op::Insert {
                document: document_of(document)?,
            }),
            RowChange::Delete { key } => Ok(Op::Delete { id: id_of(key)? }),
            RowChange::Update { .. } | RowChange::Insert { .. } => {
                Err(AppError::query("MongoDB changes must be whole documents"))
            }
        })
        .collect()
}

fn is_plain(map: &Map<String, Json>) -> bool {
    !map.keys().any(|key| key.starts_with('$'))
}

fn number_bson(number: &Number, existing: Option<&Bson>) -> AppResult<Bson> {
    let float = || {
        number
            .as_f64()
            .map(Bson::Double)
            .ok_or_else(|| AppError::query("number out of range"))
    };
    let integer = number.as_i64();
    match (existing, integer) {
        (Some(Bson::Double(_)), _) | (_, None) => float(),
        (Some(Bson::Decimal128(_)), _) => number
            .to_string()
            .parse::<Decimal128>()
            .map(Bson::Decimal128)
            .map_err(AppError::query),
        (Some(Bson::Int64(_)), Some(value)) => Ok(Bson::Int64(value)),
        (_, Some(value)) => Ok(i32::try_from(value).map_or(Bson::Int64(value), Bson::Int32)),
    }
}

fn convert(value: &Json, existing: Option<&Bson>) -> AppResult<Bson> {
    match value {
        Json::Number(number) => number_bson(number, existing),
        Json::String(text) if matches!(existing, Some(Bson::Decimal128(_))) => Ok(text
            .parse::<Decimal128>()
            .map_or_else(|_| Bson::String(text.clone()), Bson::Decimal128)),
        Json::Array(items) => {
            let previous = existing.and_then(Bson::as_array);
            items
                .iter()
                .enumerate()
                .map(|(index, item)| convert(item, previous.and_then(|list| list.get(index))))
                .collect::<AppResult<Vec<_>>>()
                .map(Bson::Array)
        }
        Json::Object(map) if is_plain(map) => {
            let previous = existing.and_then(Bson::as_document);
            map.iter()
                .map(|(key, item)| {
                    check_name(key)?;
                    Ok((
                        key.clone(),
                        convert(item, previous.and_then(|document| document.get(key)))?,
                    ))
                })
                .collect::<AppResult<Document>>()
                .map(Bson::Document)
        }
        other => bson_of(other),
    }
}

fn check_name(key: &str) -> AppResult<()> {
    if key.contains('.') || key.starts_with('$') {
        Err(AppError::query(format!(
            "field name \"{key}\" contains '.' or '$' and cannot be edited here"
        )))
    } else {
        Ok(())
    }
}

#[derive(Default)]
struct Delta {
    set: Document,
    unset: Document,
}

fn diff(
    original: &Map<String, Json>,
    edited: &Map<String, Json>,
    current: Option<&Document>,
    prefix: &str,
    delta: &mut Delta,
) -> AppResult<()> {
    let path_of = |key: &str| {
        if prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{prefix}.{key}")
        }
    };
    for (key, new) in edited {
        if prefix.is_empty() && key == "_id" {
            continue;
        }
        check_name(key)?;
        let path = path_of(key);
        let existing = current.and_then(|document| document.get(key));
        match (original.get(key), new) {
            (Some(old), _) if old == new => {}
            (Some(Json::Object(old)), Json::Object(next)) if is_plain(old) && is_plain(next) => {
                diff(
                    old,
                    next,
                    existing.and_then(Bson::as_document),
                    &path,
                    delta,
                )?;
            }
            _ => {
                delta.set.insert(path, convert(new, existing)?);
            }
        }
    }
    for key in original.keys() {
        if !(edited.contains_key(key) || prefix.is_empty() && key == "_id") {
            delta.unset.insert(path_of(key), 1_i32);
        }
    }
    Ok(())
}

fn build_update(current: &Document, original: &Json, edited: &Json) -> AppResult<Option<Document>> {
    let (Json::Object(old), Json::Object(new)) = (original, edited) else {
        return Err(AppError::query("a MongoDB document must be a JSON object"));
    };
    let mut delta = Delta::default();
    diff(old, new, Some(current), "", &mut delta)?;
    let mut update = Document::new();
    if !delta.set.is_empty() {
        update.insert("$set", delta.set);
    }
    if !delta.unset.is_empty() {
        update.insert("$unset", delta.unset);
    }
    Ok((!update.is_empty()).then_some(update))
}

fn target(change_set: &ChangeSet) -> String {
    format!(
        "db.getCollection({})",
        serde_json::to_string(&change_set.object.name).unwrap_or_default()
    )
}

fn stale(number: usize) -> AppError {
    AppError::query(format!(
        "Document {number} was changed by someone else; nothing was applied"
    ))
}

async fn load(
    collection: &Collection<Document>,
    id: &Bson,
    session: Option<&mut ClientSession>,
) -> AppResult<Option<Document>> {
    let action = collection.find_one(doc! {"_id": id.clone()});
    match session {
        Some(session) => action.session(session).await,
        None => action.await,
    }
    .map_err(AppError::query)
}

async fn supports_transactions(driver: &MongoDriver) -> AppResult<bool> {
    let hello = driver
        .client()
        .await?
        .database("admin")
        .run_command(doc! {"hello": 1})
        .await
        .map_err(AppError::query)?;
    Ok(hello.contains_key("setName") || hello.get_str("msg") == Ok("isdbgrid"))
}

fn collection_of(driver_client: &mongodb::Client, change_set: &ChangeSet) -> Collection<Document> {
    driver_client
        .database(&change_set.object.database)
        .collection::<Document>(&change_set.object.name)
}

async fn update_for(
    collection: &Collection<Document>,
    op: &Op,
    number: usize,
    session: Option<&mut ClientSession>,
) -> AppResult<Option<(Bson, Option<Document>)>> {
    let Op::Update {
        id,
        original,
        edited,
        original_json,
    } = op
    else {
        return Ok(None);
    };
    let Some(current) = load(collection, id, session).await? else {
        return Err(stale(number));
    };
    if to_text(&current) != *original {
        return Err(stale(number));
    }
    let update = build_update(&current, original_json, edited)?;
    Ok(Some((id.clone(), update)))
}

pub async fn preview(driver: &MongoDriver, change_set: &ChangeSet) -> AppResult<Vec<String>> {
    let ops = plan(change_set)?;
    let client = driver.client().await?;
    let collection = collection_of(client, change_set);
    let target = target(change_set);
    let mut lines = Vec::with_capacity(ops.len() + 1);
    if !supports_transactions(driver).await? {
        lines.push(STANDALONE_NOTE.to_owned());
    }
    for (index, op) in ops.iter().enumerate() {
        match op {
            Op::Update { .. } => {
                if let Some((id, Some(update))) =
                    update_for(&collection, op, index + 1, None).await?
                {
                    lines.push(format!(
                        "{target}.updateOne({{ \"_id\": {} }}, {});",
                        compact_json(&id),
                        to_text(&update)
                    ));
                }
            }
            Op::Insert { document } => {
                lines.push(format!("{target}.insertOne({});", to_text(document)));
            }
            Op::Delete { id } => lines.push(format!(
                "{target}.deleteOne({{ \"_id\": {} }});",
                compact_json(id)
            )),
        }
    }
    Ok(lines)
}

async fn execute(
    collection: &Collection<Document>,
    op: &Op,
    number: usize,
    mut session: Option<&mut ClientSession>,
) -> AppResult<Outcome> {
    match op {
        Op::Update { .. } => {
            let Some((id, update)) =
                update_for(collection, op, number, session.as_deref_mut()).await?
            else {
                return Ok(Outcome::Done);
            };
            let Some(update) = update else {
                return Ok(Outcome::Done);
            };
            let action = collection.update_one(doc! {"_id": id}, update);
            let result = match session {
                Some(session) => action.session(session).await,
                None => action.await,
            }
            .map_err(AppError::query)?;
            Ok(if result.matched_count == 1 {
                Outcome::Done
            } else {
                Outcome::Stale
            })
        }
        Op::Insert { document } => {
            let action = collection.insert_one(document.clone());
            match session {
                Some(session) => action.session(session).await,
                None => action.await,
            }
            .map_err(AppError::query)?;
            Ok(Outcome::Done)
        }
        Op::Delete { id } => {
            let action = collection.delete_one(doc! {"_id": id.clone()});
            let result = match session {
                Some(session) => action.session(session).await,
                None => action.await,
            }
            .map_err(AppError::query)?;
            Ok(if result.deleted_count == 1 {
                Outcome::Done
            } else {
                Outcome::Stale
            })
        }
    }
}

async fn apply_in_transaction(
    driver: &MongoDriver,
    collection: &Collection<Document>,
    ops: &[Op],
) -> AppResult<()> {
    let mut session = driver
        .client()
        .await?
        .start_session()
        .await
        .map_err(AppError::query)?;
    session.start_transaction().await.map_err(AppError::query)?;
    for (index, op) in ops.iter().enumerate() {
        let failure = match execute(collection, op, index + 1, Some(&mut session)).await {
            Ok(Outcome::Done) => continue,
            Ok(Outcome::Stale) => stale(index + 1),
            Err(error) => error,
        };
        let _ = session.abort_transaction().await;
        return Err(failure);
    }
    session.commit_transaction().await.map_err(AppError::query)
}

async fn apply_sequentially(collection: &Collection<Document>, ops: &[Op]) -> AppResult<()> {
    for (index, op) in ops.iter().enumerate() {
        let failure = match execute(collection, op, index + 1, None).await {
            Ok(Outcome::Done) => continue,
            Ok(Outcome::Stale) => AppError::query(format!(
                "Document {} was changed by someone else",
                index + 1
            )),
            Err(error) => AppError::query(
                error
                    .to_string()
                    .trim_end_matches("; nothing was applied")
                    .to_owned(),
            ),
        };
        let note = if index == 0 {
            "nothing was applied".to_owned()
        } else {
            format!(
                "{index} of {} changes were already applied and cannot be rolled back",
                ops.len()
            )
        };
        return Err(AppError::query(format!("{failure}; {note}")));
    }
    Ok(())
}

pub async fn apply(driver: &MongoDriver, change_set: &ChangeSet) -> AppResult<ApplyResult> {
    let ops = plan(change_set)?;
    let collection = collection_of(driver.client().await?, change_set);
    if supports_transactions(driver).await? {
        apply_in_transaction(driver, &collection, &ops).await?;
    } else {
        apply_sequentially(&collection, &ops).await?;
    }
    Ok(ApplyResult {
        applied: u32::try_from(ops.len()).unwrap_or(u32::MAX),
    })
}

pub async fn document_text(
    driver: &MongoDriver,
    object: &crate::db::types::ObjectRef,
    id_json: &str,
) -> AppResult<String> {
    let id = bson_of(&serde_json::from_str(id_json).map_err(AppError::query)?)?;
    let collection = driver
        .client()
        .await?
        .database(&object.database)
        .collection::<Document>(&object.name);
    load(&collection, &id, None)
        .await?
        .map(|document| to_text(&document))
        .ok_or_else(|| AppError::not_found("document"))
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{Bson, doc};

    use super::*;

    fn current() -> Document {
        doc! {
            "_id": 1_i32,
            "name": "a",
            "long": 7_i64,
            "big": 9_007_199_254_740_993_i64,
            "dbl": 2.0_f64,
            "int": 5_i32,
            "nested": { "arr": [Bson::Int64(1), Bson::Double(2.5)], "keep": 3_i64 },
        }
    }

    fn update(edit: impl FnOnce(&mut Json)) -> Document {
        let document = current();
        let original = serde_json::from_str::<Json>(&to_text(&document)).unwrap();
        let mut edited = original.clone();
        edit(&mut edited);
        build_update(&document, &original, &edited)
            .unwrap()
            .unwrap()
    }

    #[test]
    fn text_keeps_big_longs_and_integral_doubles_distinguishable() {
        let text = to_text(&current());
        assert!(text.contains("\"$numberLong\": \"9007199254740993\""));
        assert!(text.contains("\"dbl\": 2.0"));
        assert!(text.contains("\"long\": 7,"));
    }

    #[test]
    fn only_changed_paths_are_set() {
        let update = update(|doc| doc["name"] = json!("b"));
        assert_eq!(update, doc! {"$set": {"name": "b"}});
    }

    #[test]
    fn changed_scalars_keep_their_bson_type() {
        let update = update(|doc| {
            doc["long"] = json!(8);
            doc["dbl"] = json!(3);
            doc["int"] = json!(5_000_000_000_i64);
            doc["nested"]["keep"] = json!(4);
        });
        let set = update.get_document("$set").unwrap();
        assert_eq!(set.get("long"), Some(&Bson::Int64(8)));
        assert_eq!(set.get("dbl"), Some(&Bson::Double(3.0)));
        assert_eq!(set.get("int"), Some(&Bson::Int64(5_000_000_000)));
        assert_eq!(set.get("nested.keep"), Some(&Bson::Int64(4)));
    }

    #[test]
    fn removed_fields_are_unset_and_new_ones_inferred() {
        let update = update(|doc| {
            doc.as_object_mut().unwrap().remove("int");
            doc["fresh"] = json!(1.5);
            doc["small"] = json!(2);
        });
        assert_eq!(update.get_document("$unset").unwrap(), &doc! {"int": 1});
        let set = update.get_document("$set").unwrap();
        assert_eq!(set.get("fresh"), Some(&Bson::Double(1.5)));
        assert_eq!(set.get("small"), Some(&Bson::Int32(2)));
    }

    #[test]
    fn identical_text_produces_no_update() {
        let document = current();
        let parsed = serde_json::from_str::<Json>(&to_text(&document)).unwrap();
        assert!(build_update(&document, &parsed, &parsed).unwrap().is_none());
    }

    #[test]
    fn dotted_field_names_are_rejected() {
        let document = current();
        let original = serde_json::from_str::<Json>(&to_text(&document)).unwrap();
        let mut edited = original.clone();
        edited["a.b"] = json!(1);
        assert!(build_update(&document, &original, &edited).is_err());
    }
}

#[cfg(test)]
mod unsafe_id_tests {
    use super::unsafe_numeric_id;

    #[test]
    fn flags_numeric_ids_beyond_safe_range() {
        assert!(unsafe_numeric_id(&serde_json::json!(
            9_007_199_254_740_992_i64
        )));
        assert!(!unsafe_numeric_id(&serde_json::json!(42)));
        assert!(!unsafe_numeric_id(&serde_json::json!("9007199254740993")));
    }
}

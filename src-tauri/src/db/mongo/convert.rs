use std::collections::HashMap;

use mongodb::bson::{Bson, Document};

use crate::db::types::{ColumnKind, ResultColumn, ResultSet};
use crate::db::value::Value;

pub fn type_name(value: &Bson) -> &'static str {
    match value {
        Bson::Double(_) => "double",
        Bson::String(_) => "string",
        Bson::Array(_) => "array",
        Bson::Document(_) => "object",
        Bson::Boolean(_) => "bool",
        Bson::Null => "null",
        Bson::RegularExpression(_) => "regex",
        Bson::Int32(_) => "int",
        Bson::Int64(_) => "long",
        Bson::Timestamp(_) => "timestamp",
        Bson::Binary(_) => "binData",
        Bson::ObjectId(_) => "objectId",
        Bson::DateTime(_) => "date",
        Bson::Decimal128(_) => "decimal",
        _ => "other",
    }
}

fn kind_of(value: &Bson) -> ColumnKind {
    match value {
        Bson::String(_) | Bson::ObjectId(_) => ColumnKind::Text,
        Bson::Int32(_) | Bson::Int64(_) => ColumnKind::Integer,
        Bson::Double(_) => ColumnKind::Float,
        Bson::Decimal128(_) => ColumnKind::Decimal,
        Bson::Boolean(_) => ColumnKind::Bool,
        Bson::DateTime(_) => ColumnKind::DateTimeTz,
        Bson::Binary(_) => ColumnKind::Binary,
        Bson::Document(_) | Bson::Array(_) => ColumnKind::Json,
        _ => ColumnKind::Other,
    }
}

fn merge_kinds(kinds: &[ColumnKind]) -> ColumnKind {
    match kinds {
        [] => ColumnKind::Other,
        [only] => *only,
        many if many
            .iter()
            .all(|k| matches!(k, ColumnKind::Integer | ColumnKind::Float)) =>
        {
            ColumnKind::Float
        }
        many if many
            .iter()
            .all(|k| matches!(k, ColumnKind::Json | ColumnKind::Text)) =>
        {
            ColumnKind::Text
        }
        _ => ColumnKind::Other,
    }
}

pub fn compact_json(value: &Bson) -> String {
    serde_json::to_string(&value.clone().into_relaxed_extjson()).unwrap_or_default()
}

pub fn to_value(value: &Bson) -> Value {
    match value {
        Bson::Null | Bson::Undefined => Value::Null,
        Bson::Boolean(v) => Value::Bool(*v),
        Bson::Int32(v) => Value::Int(i64::from(*v)),
        Bson::Int64(v) => Value::Int(*v),
        Bson::Double(v) => Value::Float(*v),
        Bson::String(v) => Value::Text(v.clone()),
        Bson::ObjectId(v) => Value::Text(v.to_hex()),
        Bson::Decimal128(v) => Value::Text(v.to_string()),
        Bson::DateTime(v) => chrono::DateTime::from_timestamp_millis(v.timestamp_millis())
            .map_or_else(
                || Value::Text(compact_json(value)),
                |date| Value::DateTimeTz(date.fixed_offset()),
            ),
        Bson::Binary(v) => Value::binary(&v.bytes),
        other => Value::Text(compact_json(other)),
    }
}

pub fn document_json(doc: Document) -> serde_json::Value {
    Bson::Document(doc).into_relaxed_extjson()
}

#[derive(Debug, Clone)]
pub struct FieldShape {
    pub name: String,
    pub types: Vec<&'static str>,
    pub kind: ColumnKind,
    pub nullable: bool,
}

#[derive(Default)]
pub struct Inference {
    names: Vec<String>,
    index: HashMap<String, usize>,
    types: Vec<Vec<&'static str>>,
    kinds: Vec<Vec<ColumnKind>>,
    counts: Vec<usize>,
}

impl Inference {
    pub fn observe(&mut self, doc: &Document) {
        for (key, value) in doc {
            let slot = if let Some(&slot) = self.index.get(key) {
                slot
            } else {
                let slot = self.names.len();
                self.index.insert(key.clone(), slot);
                self.names.push(key.clone());
                self.types.push(Vec::new());
                self.kinds.push(Vec::new());
                self.counts.push(0);
                slot
            };
            self.counts[slot] += 1;
            let name = type_name(value);
            if !self.types[slot].contains(&name) {
                self.types[slot].push(name);
            }
            if !matches!(value, Bson::Null) {
                let kind = kind_of(value);
                if !self.kinds[slot].contains(&kind) {
                    self.kinds[slot].push(kind);
                }
            }
        }
    }

    pub fn finish(self, documents: usize) -> Vec<FieldShape> {
        let mut shapes: Vec<FieldShape> = self
            .names
            .into_iter()
            .enumerate()
            .map(|(slot, name)| {
                let nullable = self.counts[slot] < documents || self.types[slot].contains(&"null");
                FieldShape {
                    name,
                    kind: merge_kinds(&self.kinds[slot]),
                    types: self.types[slot].clone(),
                    nullable,
                }
            })
            .collect();
        if let Some(position) = shapes.iter().position(|s| s.name == "_id") {
            let id = shapes.remove(position);
            shapes.insert(0, id);
        }
        shapes
    }
}

pub fn infer(docs: &[Document]) -> Vec<FieldShape> {
    let mut inference = Inference::default();
    for doc in docs {
        inference.observe(doc);
    }
    inference.finish(docs.len())
}

pub fn result_from_docs(mut docs: Vec<Document>, limit: usize) -> ResultSet {
    let has_more = docs.len() > limit;
    docs.truncate(limit);
    let shapes = infer(&docs);
    let columns = shapes
        .iter()
        .map(|shape| ResultColumn {
            name: shape.name.clone(),
            data_type: shape.types.join("|"),
            kind: shape.kind,
        })
        .collect();
    let rows = docs
        .iter()
        .map(|doc| {
            shapes
                .iter()
                .map(|shape| doc.get(&shape.name).map_or(Value::Null, to_value))
                .collect()
        })
        .collect();
    ResultSet {
        columns,
        rows,
        rows_affected: None,
        has_more,
        documents: Some(docs.into_iter().map(document_json).collect()),
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{DateTime, doc, oid::ObjectId};

    use super::*;

    #[test]
    fn columns_follow_first_seen_order_with_id_first() {
        let docs = vec![
            doc! {"b": 1, "_id": 1, "a": "x"},
            doc! {"c": true, "_id": 2, "a": Bson::Null},
        ];
        let set = result_from_docs(docs, 10);
        let names: Vec<_> = set.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["_id", "b", "a", "c"]);
        assert_eq!(set.columns[2].data_type, "string|null");
        assert_eq!(set.rows[1][1], Value::Null);
        assert_eq!(set.documents.as_ref().unwrap().len(), 2);
    }

    #[test]
    fn values_are_converted_by_type() {
        let id = ObjectId::parse_str("507f1f77bcf86cd799439011").unwrap();
        let set = result_from_docs(
            vec![doc! {
                "_id": id,
                "when": DateTime::parse_rfc3339_str("2024-02-29T13:05:09Z").unwrap(),
                "n": 5_i64,
                "f": 1.5,
                "nested": {"a": [1, 2]},
            }],
            10,
        );
        assert_eq!(
            set.rows[0][0],
            Value::Text("507f1f77bcf86cd799439011".into())
        );
        assert!(matches!(set.rows[0][1], Value::DateTimeTz(_)));
        assert_eq!(set.rows[0][2], Value::Int(5));
        assert_eq!(set.rows[0][3], Value::Float(1.5));
        assert_eq!(set.rows[0][4], Value::Text("{\"a\":[1,2]}".into()));
        assert_eq!(set.columns[4].kind, ColumnKind::Json);
        assert_eq!(set.columns[0].data_type, "objectId");
    }

    #[test]
    fn limit_flags_has_more_and_trims_documents() {
        let docs = (0..5).map(|i| doc! {"i": i}).collect();
        let set = result_from_docs(docs, 3);
        assert!(set.has_more);
        assert_eq!(set.rows.len(), 3);
        assert_eq!(set.documents.unwrap().len(), 3);
    }

    #[test]
    fn mixed_types_form_a_union() {
        let shapes = infer(&[doc! {"v": 1}, doc! {"v": "x"}, doc! {}]);
        assert_eq!(shapes[0].types, ["int", "string"]);
        assert!(shapes[0].nullable);
        assert_eq!(shapes[0].kind, ColumnKind::Other);
    }
}

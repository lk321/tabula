use futures_util::TryStreamExt;
use mongodb::bson::{Bson, Document, doc};
use mongodb::results::CollectionType;
use mongodb::{Client, Collection};

use super::convert::{document_json, infer};
use super::exec::{first_batch, query_error};
use crate::db::types::{
    ColumnInfo, DatabaseInfo, DbObject, IndexInfo, ObjectKind, ObjectRef, TableStructure,
};
use crate::error::{AppError, AppResult};

const SAMPLE_SIZE: i64 = 100;
const SYSTEM_DATABASES: &[&str] = &["admin", "config", "local"];

fn is_system_database(name: &str) -> bool {
    SYSTEM_DATABASES.contains(&name)
}

fn object(database: &str, name: String, kind: ObjectKind) -> DbObject {
    DbObject {
        id: ObjectRef {
            database: database.to_owned(),
            schema: None,
            name,
        },
        kind,
    }
}

fn kind_of(collection_type: &CollectionType) -> ObjectKind {
    match collection_type {
        CollectionType::View => ObjectKind::View,
        _ => ObjectKind::Table,
    }
}

pub async fn list_databases(client: &Client) -> AppResult<Vec<DatabaseInfo>> {
    let mut names = client
        .list_database_names()
        .await
        .map_err(|e| query_error(&e))?;
    names.sort();
    Ok(names
        .into_iter()
        .map(|name| DatabaseInfo {
            is_system: is_system_database(&name),
            name,
        })
        .collect())
}

pub async fn list_objects(client: &Client, database: &str) -> AppResult<Vec<DbObject>> {
    let mut cursor = client
        .database(database)
        .list_collections()
        .await
        .map_err(|e| query_error(&e))?;
    let mut objects = Vec::new();
    while let Some(spec) = cursor.try_next().await.map_err(|e| query_error(&e))? {
        if spec.name.starts_with("system.") {
            continue;
        }
        objects.push(object(database, spec.name, kind_of(&spec.collection_type)));
    }
    objects.sort_by(|a, b| a.id.name.cmp(&b.id.name));
    Ok(objects)
}

pub async fn search_objects(client: &Client, term: &str, limit: u32) -> AppResult<Vec<DbObject>> {
    let needle = term.to_lowercase();
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let mut found = Vec::new();
    for database in list_databases(client).await? {
        if database.is_system {
            continue;
        }
        for item in list_objects(client, &database.name).await? {
            if item.id.name.to_lowercase().contains(&needle) {
                found.push(item);
                if found.len() >= limit {
                    return Ok(found);
                }
            }
        }
    }
    Ok(found)
}

pub async fn sample(coll: &Collection<Document>) -> AppResult<Vec<Document>> {
    let mut cursor = coll
        .find(doc! {})
        .limit(SAMPLE_SIZE)
        .await
        .map_err(|e| query_error(&e))?;
    let mut docs = Vec::new();
    while let Some(doc) = cursor.try_next().await.map_err(|e| query_error(&e))? {
        docs.push(doc);
    }
    Ok(docs)
}

fn columns_from(docs: &[Document]) -> Vec<ColumnInfo> {
    infer(docs)
        .into_iter()
        .map(|shape| ColumnInfo {
            primary_key: shape.name == "_id",
            name: shape.name,
            data_type: shape.types.join("|"),
            kind: shape.kind,
            nullable: shape.nullable,
        })
        .collect()
}

pub async fn list_columns(client: &Client, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
    let coll = client
        .database(&object.database)
        .collection::<Document>(&object.name);
    Ok(columns_from(&sample(&coll).await?))
}

async fn collection_spec(client: &Client, object: &ObjectRef) -> AppResult<Document> {
    let response = client
        .database(&object.database)
        .run_command(doc! {"listCollections": 1, "filter": {"name": object.name.clone()}})
        .await
        .map_err(|e| query_error(&e))?;
    first_batch(&response)
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found(format!("collection {}", object.name)))
}

fn index_from(index: &Document) -> IndexInfo {
    let name = index.get_str("name").unwrap_or_default().to_owned();
    IndexInfo {
        primary: name == "_id_",
        columns: index
            .get_document("key")
            .map(|keys| keys.keys().cloned().collect())
            .unwrap_or_default(),
        unique: index.get_bool("unique").unwrap_or(false) || name == "_id_",
        name,
    }
}

pub async fn load_structure(client: &Client, object: &ObjectRef) -> AppResult<TableStructure> {
    let spec = collection_spec(client, object).await?;
    let kind = if spec.get_str("type") == Ok("view") {
        ObjectKind::View
    } else {
        ObjectKind::Table
    };
    let db = client.database(&object.database);
    let coll = db.collection::<Document>(&object.name);
    let columns = columns_from(&sample(&coll).await?);
    let indexes = if kind == ObjectKind::View {
        Vec::new()
    } else {
        let response = db
            .run_command(doc! {"listIndexes": object.name.clone()})
            .await
            .map_err(|e| query_error(&e))?;
        first_batch(&response).iter().map(index_from).collect()
    };
    let mut described = Document::new();
    described.insert("name", Bson::String(object.name.clone()));
    for key in ["type", "options"] {
        if let Some(value) = spec.get(key) {
            described.insert(key, value.clone());
        }
    }
    let ddl = serde_json::to_string_pretty(&document_json(described)).ok();
    Ok(TableStructure {
        object: object.clone(),
        kind,
        columns,
        indexes,
        foreign_keys: Vec::new(),
        ddl,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_keys_become_columns() {
        let index =
            index_from(&doc! {"name": "a_1_b_-1", "key": {"a": 1, "b": -1}, "unique": true});
        assert_eq!(index.columns, ["a", "b"]);
        assert!(index.unique);
        assert!(!index.primary);
        let id = index_from(&doc! {"name": "_id_", "key": {"_id": 1}});
        assert!(id.primary && id.unique);
    }

    #[test]
    fn system_databases_are_marked() {
        assert!(is_system_database("admin"));
        assert!(!is_system_database("shop"));
    }
}

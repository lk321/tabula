use futures_util::TryStreamExt;
use mongodb::bson::{Bson, Document, doc};
use mongodb::options::UpdateModifications;
use mongodb::{Client, Collection, Cursor, Database};

use super::convert::result_from_docs;
use super::shell::ast::{MethodCall, Parsed, Statement, Target};
use crate::db::types::ResultSet;
use crate::error::{AppError, AppResult};

pub struct Context<'a> {
    pub client: &'a Client,
    pub comment: Option<Bson>,
    pub max_rows: usize,
}

pub fn query_error(error: &mongodb::error::Error) -> AppError {
    AppError::query(error)
}

fn bad(call: &MethodCall, message: &str) -> AppError {
    AppError::query(format!(
        "line {}, column {}: {}() {message}",
        call.line, call.column, call.name
    ))
}

fn optional_document(call: &MethodCall, index: usize) -> AppResult<Option<Document>> {
    match call.args.get(index) {
        None | Some(Bson::Null) => Ok(None),
        Some(Bson::Document(doc)) => Ok(Some(doc.clone())),
        Some(_) => Err(bad(
            call,
            &format!("argument {} must be an object", index + 1),
        )),
    }
}

fn required_document(call: &MethodCall, index: usize) -> AppResult<Document> {
    optional_document(call, index)?
        .ok_or_else(|| bad(call, &format!("argument {} must be an object", index + 1)))
}

fn documents_arg(call: &MethodCall, index: usize) -> AppResult<Vec<Document>> {
    let Some(Bson::Array(items)) = call.args.get(index) else {
        return Err(bad(
            call,
            &format!("argument {} must be an array of objects", index + 1),
        ));
    };
    items
        .iter()
        .map(|item| match item {
            Bson::Document(doc) => Ok(doc.clone()),
            _ => Err(bad(call, "expects only objects in the array")),
        })
        .collect()
}

#[allow(clippy::cast_possible_truncation)]
fn integer_arg(call: &MethodCall) -> AppResult<i64> {
    match call.args.first() {
        Some(Bson::Int32(v)) => Ok(i64::from(*v)),
        Some(Bson::Int64(v)) => Ok(*v),
        Some(Bson::Double(v)) if v.fract() == 0.0 => Ok(*v as i64),
        _ => Err(bad(call, "expects an integer")),
    }
}

fn string_arg(call: &MethodCall, index: usize) -> AppResult<String> {
    match call.args.get(index) {
        Some(Bson::String(text)) => Ok(text.clone()),
        _ => Err(bad(
            call,
            &format!("argument {} must be a string", index + 1),
        )),
    }
}

fn upsert_flag(call: &MethodCall) -> AppResult<bool> {
    Ok(optional_document(call, 2)?
        .and_then(|options| options.get_bool("upsert").ok())
        .unwrap_or(false))
}

fn update_modifications(call: &MethodCall) -> AppResult<UpdateModifications> {
    match call.args.get(1) {
        Some(Bson::Document(doc)) => Ok(UpdateModifications::Document(doc.clone())),
        Some(Bson::Array(_)) => Ok(UpdateModifications::Pipeline(documents_arg(call, 1)?)),
        _ => Err(bad(
            call,
            "argument 2 must be an update document or pipeline",
        )),
    }
}

fn pipeline_stages(call: &MethodCall) -> AppResult<Vec<Document>> {
    documents_arg(call, 0)
}

async fn collect(cursor: &mut Cursor<Document>, limit: usize) -> AppResult<Vec<Document>> {
    let mut docs = Vec::new();
    while docs.len() < limit {
        match cursor.try_next().await.map_err(|e| query_error(&e))? {
            Some(doc) => docs.push(doc),
            None => break,
        }
    }
    Ok(docs)
}

impl Context<'_> {
    fn single(&self, doc: Document) -> ResultSet {
        result_from_docs(vec![doc], self.max_rows)
    }

    pub async fn run_script(
        &self,
        mut database: String,
        statements: Vec<Parsed>,
    ) -> AppResult<Vec<ResultSet>> {
        let mut sets = Vec::new();
        for parsed in statements {
            match parsed.statement {
                Statement::Use(name) => {
                    sets.push(self.single(doc! {"database": name.clone()}));
                    database = name;
                }
                Statement::Call { target, chain } => {
                    let db = self.client.database(&database);
                    sets.push(self.run_call(&db, &target, &chain).await?);
                }
            }
        }
        Ok(sets)
    }

    async fn run_call(
        &self,
        db: &Database,
        target: &Target,
        chain: &[MethodCall],
    ) -> AppResult<ResultSet> {
        let call = &chain[0];
        match target {
            Target::Db => self.run_db(db, call).await,
            Target::Collection(name) => {
                let collection = db.collection::<Document>(name);
                self.run_collection(db, &collection, name, chain).await
            }
        }
    }

    pub async fn run_command(&self, db: &Database, mut command: Document) -> AppResult<Document> {
        if let Some(comment) = &self.comment
            && !command.contains_key("comment")
        {
            command.insert("comment", comment.clone());
        }
        db.run_command(command).await.map_err(|e| query_error(&e))
    }

    async fn run_db(&self, db: &Database, call: &MethodCall) -> AppResult<ResultSet> {
        match call.name.as_str() {
            "dropDatabase" => {
                db.drop().await.map_err(|e| query_error(&e))?;
                Ok(self.single(doc! {"ok": 1, "dropped": db.name()}))
            }
            "runCommand" => {
                let command = required_document(call, 0)?;
                let response = self.run_command(db, command).await?;
                Ok(self.single(response))
            }
            _ => {
                let mut names = db
                    .list_collection_names()
                    .await
                    .map_err(|e| query_error(&e))?;
                names.sort();
                let docs = names.into_iter().map(|name| doc! {"name": name}).collect();
                Ok(result_from_docs(docs, self.max_rows))
            }
        }
    }

    async fn run_collection(
        &self,
        db: &Database,
        collection: &Collection<Document>,
        name: &str,
        chain: &[MethodCall],
    ) -> AppResult<ResultSet> {
        let call = &chain[0];
        match call.name.as_str() {
            "find" => self.find(collection, chain).await,
            "findOne" => self.find_one(collection, call).await,
            "aggregate" => self.aggregate(collection, call).await,
            "countDocuments" => {
                let filter = optional_document(call, 0)?.unwrap_or_default();
                let mut action = collection.count_documents(filter);
                if let Some(comment) = &self.comment {
                    action = action.comment(comment.clone());
                }
                let count = action.await.map_err(|e| query_error(&e))?;
                Ok(self.single(doc! {"count": i64::try_from(count).unwrap_or(i64::MAX)}))
            }
            "estimatedDocumentCount" => {
                let mut action = collection.estimated_document_count();
                if let Some(comment) = &self.comment {
                    action = action.comment(comment.clone());
                }
                let count = action.await.map_err(|e| query_error(&e))?;
                Ok(self.single(doc! {"count": i64::try_from(count).unwrap_or(i64::MAX)}))
            }
            "distinct" => {
                let field = string_arg(call, 0)?;
                let filter = optional_document(call, 1)?.unwrap_or_default();
                let mut action = collection.distinct(field, filter);
                if let Some(comment) = &self.comment {
                    action = action.comment(comment.clone());
                }
                let values = action.await.map_err(|e| query_error(&e))?;
                let docs = values
                    .into_iter()
                    .map(|value| doc! {"value": value})
                    .collect();
                Ok(result_from_docs(docs, self.max_rows))
            }
            "getIndexes" => {
                let response = self.run_command(db, doc! {"listIndexes": name}).await?;
                Ok(result_from_docs(first_batch(&response), self.max_rows))
            }
            "drop" => {
                collection.drop().await.map_err(|e| query_error(&e))?;
                Ok(self.single(doc! {"ok": 1, "dropped": name}))
            }
            "createIndex" => {
                let response = self.create_index(db, name, call).await?;
                Ok(self.single(response))
            }
            "dropIndex" | "dropIndexes" => {
                let index = call
                    .args
                    .first()
                    .cloned()
                    .unwrap_or_else(|| Bson::String("*".into()));
                let response = self
                    .run_command(db, doc! {"dropIndexes": name, "index": index})
                    .await?;
                Ok(self.single(response))
            }
            _ => self.write(collection, call).await,
        }
    }

    async fn create_index(
        &self,
        db: &Database,
        name: &str,
        call: &MethodCall,
    ) -> AppResult<Document> {
        let keys = required_document(call, 0)?;
        let mut spec = optional_document(call, 1)?.unwrap_or_default();
        if !spec.contains_key("name") {
            let generated: Vec<String> = keys
                .iter()
                .map(|(key, direction)| format!("{key}_{}", direction_label(direction)))
                .collect();
            spec.insert("name", generated.join("_"));
        }
        spec.insert("key", keys);
        self.run_command(db, doc! {"createIndexes": name, "indexes": [spec]})
            .await
    }

    async fn find(
        &self,
        collection: &Collection<Document>,
        chain: &[MethodCall],
    ) -> AppResult<ResultSet> {
        let call = &chain[0];
        let filter = optional_document(call, 0)?.unwrap_or_default();
        let projection = optional_document(call, 1)?;
        let mut sort = None;
        let mut skip = 0u64;
        let mut limit = 0i64;
        let mut count = false;
        for modifier in &chain[1..] {
            match modifier.name.as_str() {
                "sort" => sort = optional_document(modifier, 0)?,
                "skip" => skip = u64::try_from(integer_arg(modifier)?.max(0)).unwrap_or(0),
                "limit" => limit = integer_arg(modifier)?,
                "count" => count = true,
                _ => {}
            }
        }
        if count {
            let mut action = collection.count_documents(filter);
            if let Some(comment) = &self.comment {
                action = action.comment(comment.clone());
            }
            let total = action.await.map_err(|e| query_error(&e))?;
            return Ok(self.single(doc! {"count": i64::try_from(total).unwrap_or(i64::MAX)}));
        }
        let cap = self.max_rows.saturating_add(1);
        let fetch = match usize::try_from(limit.unsigned_abs()).unwrap_or(usize::MAX) {
            0 => cap,
            requested => requested.min(cap),
        };
        let docs = self
            .fetch(collection, filter, projection, sort, skip, fetch)
            .await?;
        Ok(result_from_docs(docs, self.max_rows))
    }

    pub async fn fetch(
        &self,
        collection: &Collection<Document>,
        filter: Document,
        projection: Option<Document>,
        sort: Option<Document>,
        skip: u64,
        fetch: usize,
    ) -> AppResult<Vec<Document>> {
        let mut action = collection
            .find(filter)
            .skip(skip)
            .limit(i64::try_from(fetch).unwrap_or(i64::MAX));
        if let Some(projection) = projection {
            action = action.projection(projection);
        }
        if let Some(sort) = sort {
            action = action.sort(sort);
        }
        if let Some(comment) = &self.comment {
            action = action.comment(comment.clone());
        }
        let mut cursor = action.await.map_err(|e| query_error(&e))?;
        collect(&mut cursor, fetch).await
    }

    async fn find_one(
        &self,
        collection: &Collection<Document>,
        call: &MethodCall,
    ) -> AppResult<ResultSet> {
        let filter = optional_document(call, 0)?.unwrap_or_default();
        let projection = optional_document(call, 1)?;
        let docs = self
            .fetch(collection, filter, projection, None, 0, 1)
            .await?;
        Ok(result_from_docs(docs, self.max_rows))
    }

    async fn aggregate(
        &self,
        collection: &Collection<Document>,
        call: &MethodCall,
    ) -> AppResult<ResultSet> {
        let mut action = collection.aggregate(pipeline_stages(call)?);
        if let Some(comment) = &self.comment {
            action = action.comment(comment.clone());
        }
        let mut cursor = action.await.map_err(|e| query_error(&e))?;
        let docs = collect(&mut cursor, self.max_rows.saturating_add(1)).await?;
        Ok(result_from_docs(docs, self.max_rows))
    }

    async fn write(
        &self,
        collection: &Collection<Document>,
        call: &MethodCall,
    ) -> AppResult<ResultSet> {
        let comment = self.comment.clone();
        let affected = match call.name.as_str() {
            "insertOne" => {
                let mut action = collection.insert_one(required_document(call, 0)?);
                if let Some(comment) = comment {
                    action = action.comment(comment);
                }
                action.await.map_err(|e| query_error(&e))?;
                1
            }
            "insertMany" => {
                let mut action = collection.insert_many(documents_arg(call, 0)?);
                if let Some(comment) = comment {
                    action = action.comment(comment);
                }
                let result = action.await.map_err(|e| query_error(&e))?;
                result.inserted_ids.len() as u64
            }
            "updateOne" | "updateMany" => {
                let filter = optional_document(call, 0)?.unwrap_or_default();
                let update = update_modifications(call)?;
                let upsert = upsert_flag(call)?;
                let result = if call.name == "updateOne" {
                    let mut action = collection.update_one(filter, update).upsert(upsert);
                    if let Some(comment) = comment {
                        action = action.comment(comment);
                    }
                    action.await
                } else {
                    let mut action = collection.update_many(filter, update).upsert(upsert);
                    if let Some(comment) = comment {
                        action = action.comment(comment);
                    }
                    action.await
                }
                .map_err(|e| query_error(&e))?;
                result.modified_count + u64::from(result.upserted_id.is_some())
            }
            "replaceOne" => {
                let filter = optional_document(call, 0)?.unwrap_or_default();
                let replacement = required_document(call, 1)?;
                let mut action = collection
                    .replace_one(filter, replacement)
                    .upsert(upsert_flag(call)?);
                if let Some(comment) = comment {
                    action = action.comment(comment);
                }
                let result = action.await.map_err(|e| query_error(&e))?;
                result.modified_count + u64::from(result.upserted_id.is_some())
            }
            "deleteOne" => {
                let filter = optional_document(call, 0)?.unwrap_or_default();
                let mut action = collection.delete_one(filter);
                if let Some(comment) = comment {
                    action = action.comment(comment);
                }
                action.await.map_err(|e| query_error(&e))?.deleted_count
            }
            _ => {
                let filter = optional_document(call, 0)?.unwrap_or_default();
                let mut action = collection.delete_many(filter);
                if let Some(comment) = comment {
                    action = action.comment(comment);
                }
                action.await.map_err(|e| query_error(&e))?.deleted_count
            }
        };
        Ok(ResultSet::affected(affected))
    }
}

fn direction_label(direction: &Bson) -> String {
    match direction {
        Bson::Int32(v) => v.to_string(),
        Bson::Int64(v) => v.to_string(),
        Bson::Double(v) => format!("{v}"),
        Bson::String(text) => text.clone(),
        _ => "1".to_owned(),
    }
}

pub fn first_batch(response: &Document) -> Vec<Document> {
    response
        .get_document("cursor")
        .and_then(|cursor| cursor.get_array("firstBatch"))
        .map(|batch| {
            batch
                .iter()
                .filter_map(|item| item.as_document().cloned())
                .collect()
        })
        .unwrap_or_default()
}

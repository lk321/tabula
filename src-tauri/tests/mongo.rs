use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;
use tabula_lib::db::driver::DatabaseDriver;
use tabula_lib::db::mongo::MongoDriver;
use tabula_lib::db::rowquery::RowQuery;
use tabula_lib::db::types::{
    ColumnKind, ConnectionConfig, DocumentQuery, Engine, GuardKind, ObjectKind, ObjectRef, Page,
    QueryLanguage, QueryOptions, ResultSet, SslMode,
};
use tabula_lib::db::value::Value;
use tabula_lib::error::AppError;
use tokio_util::sync::CancellationToken;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn base_config() -> ConnectionConfig {
    ConnectionConfig {
        id: "mongo-it".to_owned(),
        name: "mongo integration".to_owned(),
        engine: Engine::Mongo,
        host: String::new(),
        port: 0,
        username: String::new(),
        password: None,
        database: None,
        ssl_mode: SslMode::Disabled,
        trust_server_certificate: false,
        production: false,
        file_path: None,
        connection_string: None,
        auth_source: None,
        replica_set: None,
        direct_connection: false,
        ssh: None,
        ssh_secret: None,
        ssl: None,
        color: None,
        local_port: None,
    }
}

fn env_url() -> Option<String> {
    std::env::var("TABULA_MONGO_URL").ok()
}

fn uri_config() -> Option<ConnectionConfig> {
    Some(ConnectionConfig {
        connection_string: Some(env_url()?),
        ..base_config()
    })
}

fn field_config() -> Option<ConnectionConfig> {
    let url = env_url()?;
    let rest = url.strip_prefix("mongodb://")?;
    let (credentials, location) = rest.rsplit_once('@')?;
    let (username, password) = credentials.split_once(':')?;
    let (authority, query) = location.split_once('/').unwrap_or((location, ""));
    let (host, port) = authority.split_once(':').unwrap_or((authority, "27017"));
    let auth_source = query
        .split('&')
        .find_map(|pair| pair.trim_start_matches('?').strip_prefix("authSource="))
        .map(str::to_owned);
    Some(ConnectionConfig {
        host: host.to_owned(),
        port: port.parse().ok()?,
        username: username.to_owned(),
        password: Some(password.to_owned()),
        auth_source,
        direct_connection: true,
        ..base_config()
    })
}

fn unique(prefix: &str) -> String {
    let counter = COUNTER.fetch_add(1, Ordering::SeqCst);
    format!("{prefix}_{}_{counter}", std::process::id())
}

fn options(database: &str, max_rows: usize) -> QueryOptions {
    QueryOptions {
        database: Some(database.to_owned()),
        max_rows,
        ..QueryOptions::default()
    }
}

fn driver() -> Option<MongoDriver> {
    Some(MongoDriver::new(uri_config()?).unwrap())
}

async fn run(driver: &MongoDriver, database: &str, text: &str) -> Vec<ResultSet> {
    driver
        .execute_query(text, &options(database, 1000))
        .await
        .unwrap_or_else(|error| panic!("{text}: {error}"))
}

async fn run_one(driver: &MongoDriver, database: &str, text: &str) -> ResultSet {
    run(driver, database, text).await.remove(0)
}

async fn cleanup(driver: &MongoDriver, database: &str) {
    let _ = driver
        .execute_query("db.dropDatabase()", &options(database, 10))
        .await;
}

fn object(database: &str, name: &str) -> ObjectRef {
    ObjectRef {
        database: database.to_owned(),
        schema: None,
        name: name.to_owned(),
    }
}

fn column(set: &ResultSet, name: &str) -> usize {
    set.columns
        .iter()
        .position(|c| c.name == name)
        .unwrap_or_else(|| panic!("missing column {name}"))
}

#[tokio::test]
async fn connects_by_uri_and_by_fields() {
    let (Some(uri), Some(fields)) = (uri_config(), field_config()) else {
        return;
    };
    for config in [uri, fields] {
        let info = MongoDriver::new(config)
            .unwrap()
            .test_connection()
            .await
            .unwrap();
        assert_eq!(info.product, "MongoDB");
        assert!(info.version.starts_with('7'), "{}", info.version);
    }
}

#[tokio::test]
async fn password_is_injected_into_uri_without_one() {
    let Some(mut config) = field_config() else {
        return;
    };
    config.connection_string = Some("mongodb://root@127.0.0.1:27018/?authSource=admin".to_owned());
    config.host.clear();
    let driver = MongoDriver::new(config.clone()).unwrap();
    driver.test_connection().await.unwrap();
    driver.get_databases().await.unwrap();
    config.password = Some("wrong".to_owned());
    let denied = MongoDriver::new(config).unwrap();
    assert!(denied.get_databases().await.is_err());
}

#[tokio::test]
async fn bad_credentials_and_unreachable_hosts_fail() {
    let Some(mut config) = field_config() else {
        return;
    };
    config.password = Some("nope".to_owned());
    let driver = MongoDriver::new(config).unwrap();
    assert!(driver.get_databases().await.is_err());
    let mut dead = base_config();
    dead.connection_string = Some("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=500".to_owned());
    let result = MongoDriver::new(dead).unwrap().test_connection().await;
    assert!(matches!(result, Err(AppError::Connection(_))));
}

#[tokio::test]
async fn lists_databases_collections_views_and_sampled_columns() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_meta");
    run(
        &driver,
        &db,
        "db.users.insertMany([{name: 'ann', age: 30, tags: ['a'], meta: {x: 1}}, {name: null, age: 31.5, extra: true}])",
    )
    .await;
    run(
        &driver,
        &db,
        "db.runCommand({create: 'adults', viewOn: 'users', pipeline: [{$match: {age: {$gt: 18}}}]})",
    )
    .await;

    let databases = driver.get_databases().await.unwrap();
    assert!(databases.iter().any(|d| d.name == db && !d.is_system));
    assert!(databases.iter().any(|d| d.name == "admin" && d.is_system));

    let tables = driver.get_tables(&db).await.unwrap();
    let kinds: Vec<_> = tables
        .iter()
        .map(|t| (t.id.name.as_str(), t.kind))
        .collect();
    assert_eq!(
        kinds,
        [("adults", ObjectKind::View), ("users", ObjectKind::Table)]
    );

    let columns = driver.get_columns(&object(&db, "users")).await.unwrap();
    let names: Vec<_> = columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["_id", "name", "age", "tags", "meta", "extra"]);
    assert!(columns[0].primary_key);
    assert_eq!(columns[0].data_type, "objectId");
    assert_eq!(columns[1].data_type, "string|null");
    assert!(columns[1].nullable);
    assert_eq!(columns[2].data_type, "int|double");
    assert_eq!(columns[3].kind, ColumnKind::Json);
    assert!(columns[5].nullable);
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn find_sort_skip_limit_and_projection() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_find");
    run(
        &driver,
        &db,
        "db.items.insertMany([{n: 1, k: 'a'}, {n: 3, k: 'b'}, {n: 2, k: 'c'}, {n: 4, k: 'd'}])",
    )
    .await;
    let set = run_one(
        &driver,
        &db,
        "db.items.find({n: {$gte: 2}}, {k: 1, _id: 0}).sort({n: -1}).skip(1).limit(2)",
    )
    .await;
    assert_eq!(set.columns.len(), 1);
    assert_eq!(
        set.rows,
        vec![vec![Value::Text("b".into())], vec![Value::Text("c".into())]]
    );
    assert_eq!(
        set.documents.as_ref().unwrap(),
        &vec![json!({"k": "b"}), json!({"k": "c"})]
    );

    let count = run_one(&driver, &db, "db.items.find({n: {$lt: 4}}).count()").await;
    assert_eq!(count.rows[0][0], Value::Int(3));
    let one = run_one(&driver, &db, "db.items.findOne({k: 'd'})").await;
    assert_eq!(one.rows.len(), 1);
    assert_eq!(one.rows[0][column(&one, "n")], Value::Int(4));
    let regex = run_one(&driver, &db, "db.items.find({k: /^[ab]$/i}).sort({n: 1})").await;
    assert_eq!(regex.rows.len(), 2);
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn aggregate_count_distinct_and_command_forms() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_agg");
    run(
        &driver,
        &db,
        "db.sales.insertMany([{r: 'e', v: 10}, {r: 'e', v: 5}, {r: 'w', v: 7}])",
    )
    .await;
    let set = run_one(
        &driver,
        &db,
        "db.sales.aggregate([{$group: {_id: '$r', total: {$sum: '$v'}}}, {$sort: {_id: 1}}])",
    )
    .await;
    assert_eq!(
        set.rows,
        vec![
            vec![Value::Text("e".into()), Value::Int(15)],
            vec![Value::Text("w".into()), Value::Int(7)]
        ]
    );
    let count = run_one(&driver, &db, "db.sales.countDocuments({r: 'e'})").await;
    assert_eq!(count.rows[0][0], Value::Int(2));
    let estimated = run_one(&driver, &db, "db.sales.estimatedDocumentCount()").await;
    assert_eq!(estimated.rows[0][0], Value::Int(3));
    let distinct = run_one(&driver, &db, "db.sales.distinct('r')").await;
    assert_eq!(distinct.rows.len(), 2);
    let names = run_one(&driver, &db, "db.getCollectionNames()").await;
    assert_eq!(names.rows[0][0], Value::Text("sales".into()));
    let ping = run_one(&driver, &db, "db.runCommand({ping: 1})").await;
    assert_eq!(ping.rows[0][column(&ping, "ok")], Value::Float(1.0));
    let indexes = run_one(&driver, &db, "db.sales.getIndexes()").await;
    assert_eq!(
        indexes.rows[0][column(&indexes, "name")],
        Value::Text("_id_".into())
    );
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn writes_report_counts() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_write");
    let affected = |sets: &[ResultSet]| sets[0].rows_affected;
    assert_eq!(
        affected(&run(&driver, &db, "db.w.insertOne({a: 1, g: 'x'})").await),
        Some(1)
    );
    assert_eq!(
        affected(
            &run(
                &driver,
                &db,
                "db.w.insertMany([{a: 2, g: 'x'}, {a: 3, g: 'y'}, {a: 4, g: 'y'}])"
            )
            .await
        ),
        Some(3)
    );
    assert_eq!(
        affected(&run(&driver, &db, "db.w.updateMany({g: 'y'}, {$set: {z: 1}})").await),
        Some(2)
    );
    assert_eq!(
        affected(&run(&driver, &db, "db.w.updateMany({g: 'y'}, {$set: {z: 1}})").await),
        Some(0)
    );
    assert_eq!(
        affected(&run(&driver, &db, "db.w.updateOne({a: 1}, {$set: {a: 10}})").await),
        Some(1)
    );
    assert_eq!(
        affected(
            &run(
                &driver,
                &db,
                "db.w.updateOne({a: 99}, {$set: {a: 1}}, {upsert: true})"
            )
            .await
        ),
        Some(1)
    );
    assert_eq!(
        affected(&run(&driver, &db, "db.w.replaceOne({a: 2}, {a: 20, g: 'r'})").await),
        Some(1)
    );
    assert_eq!(
        affected(&run(&driver, &db, "db.w.updateMany({a: 3}, [{$set: {p: '$a'}}])").await),
        Some(1)
    );
    assert_eq!(
        affected(&run(&driver, &db, "db.w.deleteOne({g: 'y'})").await),
        Some(1)
    );
    assert_eq!(
        affected(&run(&driver, &db, "db.w.deleteMany({g: 'x'})").await),
        Some(1)
    );
    let left = run_one(&driver, &db, "db.w.countDocuments({})").await;
    assert_eq!(left.rows[0][0], Value::Int(3));
    assert_eq!(
        affected(&run(&driver, &db, "db.w.deleteMany({})").await),
        Some(3)
    );
    let dropped = run(&driver, &db, "db.w.drop()").await;
    assert_eq!(dropped[0].rows.len(), 1);
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn object_ids_and_dates_round_trip() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_types");
    run(
        &driver,
        &db,
        "db.t.insertOne({_id: ObjectId('507f1f77bcf86cd799439011'), at: ISODate('2024-02-29T13:05:09Z'), big: NumberLong('9007199254740993'), price: NumberDecimal('12.50'), id: UUID('123e4567-e89b-12d3-a456-426614174000'), raw: /ab+c/i})",
    )
    .await;
    let by_id = run_one(
        &driver,
        &db,
        "db.t.find({_id: ObjectId('507f1f77bcf86cd799439011')})",
    )
    .await;
    assert_eq!(by_id.rows.len(), 1);
    assert_eq!(
        by_id.rows[0][0],
        Value::Text("507f1f77bcf86cd799439011".into())
    );
    let Value::DateTimeTz(at) = &by_id.rows[0][column(&by_id, "at")] else {
        panic!("expected date");
    };
    assert_eq!(at.to_rfc3339(), "2024-02-29T13:05:09+00:00");
    assert_eq!(
        by_id.rows[0][column(&by_id, "big")],
        Value::Int(9_007_199_254_740_993)
    );
    assert_eq!(
        by_id.rows[0][column(&by_id, "price")],
        Value::Text("12.50".into())
    );
    assert!(matches!(
        by_id.rows[0][column(&by_id, "id")],
        Value::Bytes(_)
    ));
    let document = &by_id.documents.as_ref().unwrap()[0];
    assert_eq!(document["_id"], json!({"$oid": "507f1f77bcf86cd799439011"}));
    assert_eq!(document["at"], json!({"$date": "2024-02-29T13:05:09Z"}));
    let by_date = run_one(
        &driver,
        &db,
        "db.t.find({at: {$gte: new Date('2024-02-29T00:00:00Z'), $lt: ISODate('2024-03-01')}})",
    )
    .await;
    assert_eq!(by_date.rows.len(), 1);
    let none = run_one(
        &driver,
        &db,
        "db.t.find({at: {$gt: ISODate('2025-01-01')}})",
    )
    .await;
    assert_eq!(none.rows.len(), 0);
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn max_rows_sets_has_more() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_more");
    let docs: Vec<String> = (0..25).map(|i| format!("{{i: {i}}}")).collect();
    run(
        &driver,
        &db,
        &format!("db.m.insertMany([{}])", docs.join(",")),
    )
    .await;
    let capped = driver
        .execute_query("db.m.find({}).sort({i: 1})", &options(&db, 10))
        .await
        .unwrap();
    assert_eq!(capped[0].rows.len(), 10);
    assert!(capped[0].has_more);
    assert_eq!(capped[0].documents.as_ref().unwrap().len(), 10);
    let exact = driver
        .execute_query("db.m.find({}).limit(10)", &options(&db, 10))
        .await
        .unwrap();
    assert!(!exact[0].has_more);
    let aggregated = driver
        .execute_query("db.m.aggregate([{$sort: {i: 1}}])", &options(&db, 5))
        .await
        .unwrap();
    assert!(aggregated[0].has_more);
    assert_eq!(aggregated[0].rows.len(), 5);
    let all = driver
        .execute_query("db.m.find({})", &options(&db, 25))
        .await
        .unwrap();
    assert!(!all[0].has_more);
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn use_and_multiple_statements_give_one_result_each() {
    let Some(driver) = driver() else { return };
    let first = unique("tabula_it_use_a");
    let second = unique("tabula_it_use_b");
    let sets = run(
        &driver,
        &first,
        &format!(
            "use {second}\ndb.c.insertOne({{a: 1}}); db.c.find({{}})\ndb.c.countDocuments({{}})"
        ),
    )
    .await;
    assert_eq!(sets.len(), 4);
    assert_eq!(sets[1].rows_affected, Some(1));
    assert_eq!(sets[2].rows.len(), 1);
    assert_eq!(sets[3].rows[0][0], Value::Int(1));
    let names: Vec<_> = driver
        .get_databases()
        .await
        .unwrap()
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert!(names.contains(&second));
    assert!(!names.contains(&first));
    cleanup(&driver, &second).await;
}

#[tokio::test]
async fn syntax_errors_carry_line_and_column() {
    let Some(driver) = driver() else { return };
    let error = driver
        .execute_query("db.a.find({})\ndb.a.find({x: })", &options("t", 10))
        .await
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "line 2, column 15: unexpected character '}'"
    );
    let server = driver
        .execute_query("db.a.aggregate([{$bogus: 1}])", &options("t", 10))
        .await
        .unwrap_err();
    assert!(matches!(server, AppError::Query(_)));
}

#[tokio::test]
async fn slow_pipeline_is_killed_within_two_seconds() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_cancel");
    let docs: Vec<String> = (0..2000).map(|i| format!("{{n: {i}}}")).collect();
    run(
        &driver,
        &db,
        &format!("db.big.insertMany([{}])", docs.join(",")),
    )
    .await;
    let slow = "db.big.aggregate([{$lookup: {from: 'big', as: 'a', let: {x: '$n'}, pipeline: [{$match: {$expr: {$lte: ['$n', {$add: ['$$x', 100000]}]}}}, {$lookup: {from: 'big', as: 'b', let: {y: '$n'}, pipeline: [{$match: {$expr: {$gte: [{$add: ['$n', '$$y']}, '$$x']}}}]}}, {$count: 'k'}]}}])";
    let query_id = unique("q_cancel");
    let token = CancellationToken::new();
    let opts = QueryOptions {
        database: Some(db.clone()),
        max_rows: 10,
        query_id: query_id.clone(),
        cancel: token.clone(),
        ..QueryOptions::default()
    };
    let canceller = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(700)).await;
        token.cancel();
    });
    let started = Instant::now();
    let result = driver.execute_query(slow, &opts).await;
    let elapsed = started.elapsed();
    canceller.await.unwrap();
    assert!(matches!(result, Err(AppError::Cancelled(_))), "{result:?}");
    assert!(elapsed < Duration::from_millis(2500), "took {elapsed:?}");

    let probe = format!("db.runCommand({{currentOp: 1, 'command.comment': '{query_id}'}})");
    let mut remaining = usize::MAX;
    for _ in 0..10 {
        let set = run_one(&driver, "admin", &probe).await;
        let doc = &set.documents.as_ref().unwrap()[0];
        remaining = doc["inprog"].as_array().map_or(0, Vec::len);
        if remaining == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    assert_eq!(remaining, 0, "the server operation is still running");

    let after = run_one(&driver, &db, "db.big.countDocuments({})").await;
    assert_eq!(after.rows[0][0], Value::Int(2000));
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn cancel_before_start_and_without_query_id() {
    let Some(driver) = driver() else { return };
    let token = CancellationToken::new();
    token.cancel();
    let opts = QueryOptions {
        max_rows: 10,
        cancel: token,
        ..QueryOptions::default()
    };
    let result = driver.execute_query("db.a.find({})", &opts).await;
    assert!(matches!(result, Err(AppError::Cancelled(_))));
}

#[tokio::test]
async fn structure_lists_indexes_columns_and_ddl() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_struct");
    run(
        &driver,
        &db,
        "db.runCommand({create: 'people', validator: {$jsonSchema: {bsonType: 'object', required: ['email']}}})",
    )
    .await;
    run(
        &driver,
        &db,
        "db.people.insertMany([{email: 'a@x', age: 1}, {email: 'b@x', age: 2}])",
    )
    .await;
    run(
        &driver,
        &db,
        "db.people.createIndex({email: 1}, {unique: true})",
    )
    .await;
    run(&driver, &db, "db.people.createIndex({age: -1, email: 1})").await;
    let structure = driver.get_structure(&object(&db, "people")).await.unwrap();
    assert_eq!(structure.kind, ObjectKind::Table);
    let names: Vec<_> = structure.indexes.iter().map(|i| i.name.as_str()).collect();
    assert!(
        names.contains(&"_id_") && names.contains(&"email_1") && names.contains(&"age_-1_email_1")
    );
    let id = structure.indexes.iter().find(|i| i.name == "_id_").unwrap();
    assert!(id.primary && id.unique);
    let email = structure
        .indexes
        .iter()
        .find(|i| i.name == "email_1")
        .unwrap();
    assert!(email.unique && !email.primary);
    assert_eq!(email.columns, ["email"]);
    let compound = structure
        .indexes
        .iter()
        .find(|i| i.name == "age_-1_email_1")
        .unwrap();
    assert_eq!(compound.columns, ["age", "email"]);
    assert!(!compound.unique);
    assert_eq!(structure.columns[0].name, "_id");
    assert_eq!(structure.foreign_keys.len(), 0);
    let ddl = structure.ddl.unwrap();
    assert!(
        ddl.contains("validator") && ddl.contains("$jsonSchema"),
        "{ddl}"
    );

    let dropped = run_one(&driver, &db, "db.people.dropIndex('email_1')").await;
    assert_eq!(dropped.rows.len(), 1);
    let after = driver.get_structure(&object(&db, "people")).await.unwrap();
    assert!(after.indexes.iter().all(|i| i.name != "email_1"));

    run(
        &driver,
        &db,
        "db.runCommand({create: 'only_view', viewOn: 'people', pipeline: []})",
    )
    .await;
    let view = driver
        .get_structure(&object(&db, "only_view"))
        .await
        .unwrap();
    assert_eq!(view.kind, ObjectKind::View);
    assert_eq!(view.indexes.len(), 0);
    assert!(matches!(
        driver.get_structure(&object(&db, "ghost")).await,
        Err(AppError::NotFound(_))
    ));
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn fetch_documents_applies_filter_projection_sort_and_paging() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_docs");
    let docs: Vec<String> = (0..12)
        .map(|i| {
            format!(
                "{{n: {i}, parity: '{}', secret: 'x'}}",
                if i % 2 == 0 { "even" } else { "odd" }
            )
        })
        .collect();
    run(
        &driver,
        &db,
        &format!("db.d.insertMany([{}])", docs.join(",")),
    )
    .await;
    let target = object(&db, "d");

    let spec = DocumentQuery {
        filter: Some("{parity: 'even', n: {$gte: 2}}".into()),
        projection: Some("{n: 1, _id: 0}".into()),
        sort: Some("{n: -1}".into()),
    };
    let page = Page {
        offset: 0,
        limit: 3,
    };
    let first = driver.fetch_documents(&target, &spec, page).await.unwrap();
    assert!(first.has_more);
    assert_eq!(
        first.rows,
        vec![
            vec![Value::Int(10)],
            vec![Value::Int(8)],
            vec![Value::Int(6)]
        ]
    );
    assert_eq!(first.columns.len(), 1);
    let second = driver
        .fetch_documents(
            &target,
            &spec,
            Page {
                offset: 3,
                limit: 3,
            },
        )
        .await
        .unwrap();
    assert_eq!(second.rows, vec![vec![Value::Int(4)], vec![Value::Int(2)]]);
    assert!(!second.has_more);

    let default_order = driver
        .fetch_rows(
            &target,
            Page {
                offset: 0,
                limit: 5,
            },
            &RowQuery::default(),
        )
        .await
        .unwrap();
    assert_eq!(default_order.rows.len(), 5);
    assert!(default_order.has_more);
    assert_eq!(default_order.columns[0].name, "_id");
    assert_eq!(default_order.documents.as_ref().unwrap().len(), 5);

    let blank = DocumentQuery {
        filter: Some("  ".into()),
        ..DocumentQuery::default()
    };
    let all = driver
        .fetch_documents(
            &target,
            &blank,
            Page {
                offset: 0,
                limit: 100,
            },
        )
        .await
        .unwrap();
    assert_eq!(all.rows.len(), 12);

    let broken = DocumentQuery {
        filter: Some("{n: }".into()),
        ..DocumentQuery::default()
    };
    let error = driver
        .fetch_documents(&target, &broken, page)
        .await
        .unwrap_err();
    assert!(
        error.to_string().starts_with("filter: line 1, column 5"),
        "{error}"
    );
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn search_objects_finds_collections_across_databases_with_limit() {
    let Some(driver) = driver() else { return };
    let first = unique("tabula_it_search_a");
    let second = unique("tabula_it_search_b");
    run(&driver, &first, "db.Invoices_2024.insertOne({a: 1})").await;
    run(&driver, &second, "db.invoice_lines.insertOne({a: 1})").await;
    run(&driver, &second, "db.unrelated.insertOne({a: 1})").await;
    let found = driver.search_objects("invoice", 50).await.unwrap();
    let names: Vec<_> = found
        .iter()
        .filter(|o| o.id.database == first || o.id.database == second)
        .map(|o| o.id.name.as_str())
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names.contains(&"Invoices_2024") && names.contains(&"invoice_lines"));
    assert_eq!(driver.search_objects("invoice", 1).await.unwrap().len(), 1);
    assert_eq!(
        driver.search_objects("zzz_no_such", 5).await.unwrap().len(),
        0
    );
    cleanup(&driver, &first).await;
    cleanup(&driver, &second).await;
}

#[tokio::test]
async fn driver_guard_and_capabilities() {
    let Some(driver) = driver() else { return };
    let caps = driver.capabilities();
    assert_eq!(caps.query_language, QueryLanguage::Mongo);
    assert!(caps.filter_bar && caps.structure);
    let warnings = driver.analyze("db.a.deleteMany({})", false);
    assert_eq!(warnings[0].kind, GuardKind::DeleteWithoutWhere);
    assert_eq!(driver.analyze("db.a.find({})", true).len(), 0);
    assert_eq!(
        driver.analyze("db.a.insertOne({x: 1})", true)[0].kind,
        GuardKind::ProductionWrite
    );
}

#[tokio::test]
async fn drop_database_removes_it() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_drop");
    run(&driver, &db, "db.a.insertOne({x: 1})").await;
    let before = driver.get_databases().await.unwrap();
    assert!(before.iter().any(|d| d.name == db));
    run(&driver, &db, "db.dropDatabase()").await;
    let after = driver.get_databases().await.unwrap();
    assert!(after.iter().all(|d| d.name != db));
}

#[allow(clippy::needless_pass_by_value)]
fn mongo_change_set(db: &str, changes: serde_json::Value) -> tabula_lib::db::edit::ChangeSet {
    serde_json::from_value(json!({
        "object": {"database": db, "schema": null, "name": "docs"},
        "keyColumns": ["_id"],
        "changes": changes,
    }))
    .unwrap()
}

fn docs_object(db: &str) -> ObjectRef {
    ObjectRef {
        database: db.to_owned(),
        schema: None,
        name: "docs".to_owned(),
    }
}

async fn raw_collection(db: &str) -> mongodb::Collection<mongodb::bson::Document> {
    let client = mongodb::Client::with_uri_str(env_url().unwrap())
        .await
        .unwrap();
    client.database(db).collection("docs")
}

fn typed_document() -> mongodb::bson::Document {
    use mongodb::bson::{Binary, Bson, Decimal128, doc, spec::BinarySubtype};
    doc! {
        "_id": 1_i32,
        "name": "n",
        "long": 7_i64,
        "big": 9_007_199_254_740_993_i64,
        "dbl": 2.0_f64,
        "dec": Bson::Decimal128("1.10".parse::<Decimal128>().unwrap()),
        "int": 5_i32,
        "date": mongodb::bson::DateTime::from_millis(1_704_164_645_000),
        "bin": Binary { subtype: BinarySubtype::Generic, bytes: vec![1, 2, 3] },
        "nested": { "arr": [Bson::Int64(1), Bson::Double(2.5)] },
    }
}

async fn edit_text(driver: &MongoDriver, db: &str, change: impl Fn(String) -> String) {
    let original = driver.document_text(&docs_object(db), "1").await.unwrap();
    let edited = change(original.clone());
    assert_ne!(original, edited);
    let changes = mongo_change_set(
        db,
        json!([{
            "kind": "replace",
            "key": [{"column": "_id", "value": 1}],
            "original": original,
            "document": edited,
        }]),
    );
    let preview = driver.preview_changes(&changes).await.unwrap();
    assert!(
        preview.iter().any(|line| line.contains("updateOne")),
        "{preview:?}"
    );
    assert!(!preview.iter().any(|line| line.contains("replaceOne")));
    driver.apply_changes(&changes).await.unwrap();
}

#[tokio::test]
async fn edit_keeps_untouched_bson_types_exactly() {
    use mongodb::bson::Bson;
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_types");
    let collection = raw_collection(&db).await;
    collection.insert_one(typed_document()).await.unwrap();

    edit_text(&driver, &db, |text| {
        text.replace("\"name\": \"n\"", "\"name\": \"renamed\"")
    })
    .await;
    let after = collection
        .find_one(mongodb::bson::doc! {"_id": 1})
        .await
        .unwrap()
        .unwrap();
    let mut expected = typed_document();
    expected.insert("name", "renamed");
    assert_eq!(after, expected);
    assert!(matches!(after.get("long"), Some(Bson::Int64(7))));
    assert!(matches!(after.get("dbl"), Some(Bson::Double(v)) if (*v - 2.0).abs() < f64::EPSILON));

    edit_text(&driver, &db, |text| {
        text.replace("\"long\": 7", "\"long\": 8")
            .replace("\"dbl\": 2.0", "\"dbl\": 3")
    })
    .await;
    let after = collection
        .find_one(mongodb::bson::doc! {"_id": 1})
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(after.get("long"), Some(Bson::Int64(8))));
    assert!(matches!(after.get("dbl"), Some(Bson::Double(v)) if (*v - 3.0).abs() < f64::EPSILON));
    assert_eq!(after.get("big"), expected.get("big"));
    assert_eq!(after.get("nested"), expected.get("nested"));
    assert_eq!(after.get("dec"), expected.get("dec"));
    cleanup(&driver, &db).await;
}

#[tokio::test]
async fn edit_inserts_deletes_and_detects_stale_documents() {
    let Some(driver) = driver() else { return };
    let db = unique("tabula_it_edit");
    let collection = raw_collection(&db).await;
    collection
        .insert_many(vec![
            mongodb::bson::doc! {"_id": 1, "name": "a"},
            mongodb::bson::doc! {"_id": 2, "name": "b"},
            mongodb::bson::doc! {"_id": 3, "name": "c"},
        ])
        .await
        .unwrap();
    let original = driver.document_text(&docs_object(&db), "1").await.unwrap();
    let changes = mongo_change_set(
        &db,
        json!([
            {"kind": "replace", "key": [{"column": "_id", "value": 1}], "original": original,
             "document": original.replace("\"a\"", "\"A\"")},
            {"kind": "insertDocument", "document": "{\"_id\": 4, \"n\": 2.0, \"big\": {\"$numberLong\": \"9007199254740993\"}}"},
            {"kind": "delete", "key": [{"column": "_id", "value": 3}]},
        ]),
    );
    let preview = driver.preview_changes(&changes).await.unwrap();
    assert!(preview.iter().any(|line| line.contains("insertOne")));
    assert!(preview.iter().any(|line| line.contains("deleteOne")));
    let denied = tabula_lib::commands::edit::apply_guarded(&driver, &changes, true, false).await;
    assert!(matches!(denied, Err(AppError::Guard(_))));
    assert_eq!(driver.apply_changes(&changes).await.unwrap().applied, 3);
    let inserted = collection
        .find_one(mongodb::bson::doc! {"_id": 4})
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        inserted.get("n"),
        Some(mongodb::bson::Bson::Double(_))
    ));
    assert!(matches!(
        inserted.get("big"),
        Some(mongodb::bson::Bson::Int64(9_007_199_254_740_993))
    ));

    collection
        .update_one(
            mongodb::bson::doc! {"_id": 1},
            mongodb::bson::doc! {"$set": {"name": "someone else"}},
        )
        .await
        .unwrap();
    let error = driver.apply_changes(&changes).await.unwrap_err();
    assert!(
        error.to_string().contains("changed by someone else"),
        "{error}"
    );

    let wrong_key = serde_json::from_value(json!({
        "object": {"database": db, "schema": null, "name": "docs"},
        "keyColumns": ["name"],
        "changes": [{"kind": "delete", "key": [{"column": "name", "value": "A"}]}],
    }))
    .unwrap();
    assert!(driver.apply_changes(&wrong_key).await.is_err());
    cleanup(&driver, &db).await;
}

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use mysql_async::Opts;
use tabula_lib::db::driver::DatabaseDriver;
use tabula_lib::db::mysql::MySqlDriver;
use tabula_lib::db::rowquery::{FilterOp, RowFilter, RowQuery, SortKey};
use tabula_lib::db::types::{
    ColumnKind, ConnectionConfig, Engine, ObjectKind, ObjectRef, Page, QueryOptions, SslMode,
    TableStructure,
};
use tabula_lib::db::value::Value;
use tabula_lib::error::AppError;
use tokio_util::sync::CancellationToken;

#[path = "edit_common/mod.rs"]
mod edit_common;

static TABLE_COUNTER: AtomicU32 = AtomicU32::new(0);

struct Fixture {
    config: ConnectionConfig,
    database: String,
}

fn fixture() -> Option<Fixture> {
    let url = std::env::var("TABULA_MYSQL_URL").ok()?;
    let opts = Opts::from_url(&url).ok()?;
    let database = opts.db_name()?.to_owned();
    let config = ConnectionConfig {
        id: "test".to_owned(),
        name: "test".to_owned(),
        engine: Engine::Mysql,
        host: opts.ip_or_hostname().to_owned(),
        port: opts.tcp_port(),
        username: opts.user()?.to_owned(),
        password: opts.pass().map(str::to_owned),
        database: Some(database.clone()),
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
    };
    Some(Fixture { config, database })
}

fn unique_table() -> String {
    let counter = TABLE_COUNTER.fetch_add(1, Ordering::SeqCst);
    format!("tabula_it_{}_{counter}", std::process::id())
}

fn options(database: &str, max_rows: usize) -> QueryOptions {
    QueryOptions {
        database: Some(database.to_owned()),
        max_rows,
        ..QueryOptions::default()
    }
}

fn object(database: &str, name: &str) -> ObjectRef {
    ObjectRef {
        database: database.to_owned(),
        schema: None,
        name: name.to_owned(),
    }
}

#[tokio::test]
async fn test_connection_returns_server_info() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let info = driver.test_connection().await.unwrap();
    assert!(info.product == "MySQL" || info.product == "MariaDB");
    assert_ne!(info.version, "");
    driver.close().await;
}

#[tokio::test]
async fn wrong_password_is_a_connection_error() {
    let Some(fixture) = fixture() else { return };
    let mut config = fixture.config;
    config.password = Some("definitely-not-the-password".to_owned());
    let driver = MySqlDriver::new(config).unwrap();
    let error = driver.test_connection().await.unwrap_err();
    assert!(matches!(error, AppError::Connection(_)));
    driver.close().await;
}

#[tokio::test]
async fn lists_databases_and_flags_system_schemas() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let databases = driver.get_databases().await.unwrap();
    let information_schema = databases
        .iter()
        .find(|database| database.name == "information_schema")
        .unwrap();
    assert!(information_schema.is_system);
    let own = databases
        .iter()
        .find(|database| database.name == fixture.database)
        .unwrap();
    assert!(!own.is_system);
    driver.close().await;
}

#[tokio::test]
async fn metadata_lists_table_and_primary_key() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let table = unique_table();
    let opts = options(&fixture.database, 100);
    driver
        .execute_query(
            &format!(
                "CREATE TABLE `{table}` (id INT UNSIGNED NOT NULL PRIMARY KEY, flag TINYINT(1) NULL, label VARCHAR(40) NOT NULL)"
            ),
            &opts,
        )
        .await
        .unwrap();

    let objects = driver.get_tables(&fixture.database).await.unwrap();
    let listed = objects.iter().find(|entry| entry.id.name == table).unwrap();
    assert_eq!(listed.kind, ObjectKind::Table);
    assert_eq!(listed.id.schema, None);

    let columns = driver
        .get_columns(&object(&fixture.database, &table))
        .await
        .unwrap();
    assert_eq!(columns.len(), 3);
    assert_eq!(columns[0].name, "id");
    assert!(columns[0].data_type.starts_with("int"));
    assert!(columns[0].data_type.ends_with("unsigned"));
    assert_eq!(columns[0].kind, ColumnKind::Integer);
    assert!(columns[0].primary_key);
    assert!(!columns[0].nullable);
    assert_eq!(columns[1].kind, ColumnKind::Bool);
    assert!(columns[1].nullable);
    assert!(!columns[1].primary_key);
    assert_eq!(columns[2].kind, ColumnKind::Text);

    driver
        .execute_query(&format!("DROP TABLE `{table}`"), &opts)
        .await
        .unwrap();
    driver.close().await;
}

#[tokio::test]
async fn multi_statement_returns_one_result_set_each() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let table = unique_table();
    let opts = options(&fixture.database, 100);
    driver
        .execute_query(
            &format!("CREATE TABLE `{table}` (id INT PRIMARY KEY, label VARCHAR(10))"),
            &opts,
        )
        .await
        .unwrap();
    driver
        .execute_query(
            &format!("INSERT INTO `{table}` VALUES (1, 'a'), (2, 'b')"),
            &opts,
        )
        .await
        .unwrap();

    let sets = driver
        .execute_query(
            &format!("SELECT 1; UPDATE `{table}` SET label = 'z'"),
            &opts,
        )
        .await
        .unwrap();
    assert_eq!(sets.len(), 2);
    assert_eq!(sets[0].rows, vec![vec![Value::Int(1)]]);
    assert_eq!(sets[1].rows_affected, Some(2));
    assert!(sets[1].columns.is_empty());

    driver
        .execute_query(&format!("DROP TABLE `{table}`"), &opts)
        .await
        .unwrap();
    driver.close().await;
}

#[tokio::test]
async fn max_rows_truncates_and_keeps_connection_usable() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let table = unique_table();
    let opts = options(&fixture.database, 10);
    driver
        .execute_query(
            &format!("CREATE TABLE `{table}` (id INT PRIMARY KEY)"),
            &opts,
        )
        .await
        .unwrap();
    let values = (1..=20)
        .map(|n| format!("({n})"))
        .collect::<Vec<_>>()
        .join(",");
    driver
        .execute_query(&format!("INSERT INTO `{table}` VALUES {values}"), &opts)
        .await
        .unwrap();

    let sets = driver
        .execute_query(&format!("SELECT id FROM `{table}` ORDER BY id"), &opts)
        .await
        .unwrap();
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].rows.len(), 10);
    assert!(sets[0].has_more);

    let again = driver.execute_query("SELECT 1", &opts).await.unwrap();
    assert_eq!(again[0].rows.len(), 1);

    driver
        .execute_query(&format!("DROP TABLE `{table}`"), &opts)
        .await
        .unwrap();
    driver.close().await;
}

#[tokio::test]
async fn fetch_rows_pages_with_has_more() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let table = unique_table();
    let opts = options(&fixture.database, 100);
    driver
        .execute_query(
            &format!("CREATE TABLE `{table}` (id INT PRIMARY KEY)"),
            &opts,
        )
        .await
        .unwrap();
    let values = (1..=25)
        .map(|n| format!("({n})"))
        .collect::<Vec<_>>()
        .join(",");
    driver
        .execute_query(&format!("INSERT INTO `{table}` VALUES {values}"), &opts)
        .await
        .unwrap();
    let target = object(&fixture.database, &table);

    let first = driver
        .fetch_rows(
            &target,
            Page {
                offset: 0,
                limit: 10,
            },
            &RowQuery::default(),
        )
        .await
        .unwrap();
    assert_eq!(first.rows.len(), 10);
    assert!(first.has_more);

    let last = driver
        .fetch_rows(
            &target,
            Page {
                offset: 20,
                limit: 10,
            },
            &RowQuery::default(),
        )
        .await
        .unwrap();
    assert_eq!(last.rows.len(), 5);
    assert!(!last.has_more);

    driver
        .execute_query(&format!("DROP TABLE `{table}`"), &opts)
        .await
        .unwrap();
    driver.close().await;
}

#[tokio::test]
async fn sql_errors_map_to_query_errors() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let error = driver
        .execute_query("SELEC 1", &options(&fixture.database, 10))
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Query(_)));
    driver.close().await;
}

fn cancellable(database: &str, token: &CancellationToken) -> QueryOptions {
    QueryOptions {
        cancel: token.clone(),
        ..options(database, 100)
    }
}

#[tokio::test]
async fn cancel_interrupts_sleep_and_pool_stays_healthy() {
    let Some(fixture) = fixture() else { return };
    let driver = Arc::new(MySqlDriver::new(fixture.config).unwrap());
    let token = CancellationToken::new();
    let opts = cancellable(&fixture.database, &token);
    let runner = Arc::clone(&driver);
    let started = Instant::now();
    let handle = tokio::spawn(async move { runner.execute_query("SELECT SLEEP(30)", &opts).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    token.cancel();
    let result = handle.await.unwrap();
    assert!(matches!(result, Err(AppError::Cancelled(_))));
    assert!(started.elapsed() < Duration::from_secs(2));
    let sets = driver
        .execute_query("SELECT 1", &options(&fixture.database, 10))
        .await
        .unwrap();
    assert_eq!(sets[0].rows.len(), 1);
    driver.close().await;
}

#[tokio::test]
async fn pre_cancelled_token_returns_cancelled_immediately() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let token = CancellationToken::new();
    token.cancel();
    let started = Instant::now();
    let result = driver
        .execute_query("SELECT SLEEP(30)", &cancellable(&fixture.database, &token))
        .await;
    assert!(matches!(result, Err(AppError::Cancelled(_))));
    assert!(started.elapsed() < Duration::from_millis(500));
    driver.close().await;
}

#[tokio::test]
async fn cancel_works_when_pool_is_saturated() {
    let Some(fixture) = fixture() else { return };
    let driver = Arc::new(MySqlDriver::new(fixture.config).unwrap());
    let tokens: Vec<CancellationToken> = (0..5).map(|_| CancellationToken::new()).collect();
    let handles: Vec<_> = tokens
        .iter()
        .map(|token| {
            let runner = Arc::clone(&driver);
            let opts = cancellable(&fixture.database, token);
            tokio::spawn(async move { runner.execute_query("SELECT SLEEP(30)", &opts).await })
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(800)).await;
    let started = Instant::now();
    tokens[0].cancel();
    let first = handles.into_iter().next().unwrap().await.unwrap();
    assert!(matches!(first, Err(AppError::Cancelled(_))));
    assert!(started.elapsed() < Duration::from_secs(2));
    for token in &tokens[1..] {
        token.cancel();
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    driver.close().await;
}

#[tokio::test]
async fn search_finds_tables_views_and_escapes_wildcards() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let opts = options(&fixture.database, 100);
    let suffix = unique_table();
    let table = format!("{suffix}_ab_c");
    let decoy = format!("{suffix}_abxc");
    let view = format!("{suffix}_ab_c_view");
    for sql in [
        format!("CREATE TABLE `{table}` (id INT)"),
        format!("CREATE TABLE `{decoy}` (id INT)"),
        format!("CREATE VIEW `{view}` AS SELECT id FROM `{table}`"),
    ] {
        driver.execute_query(&sql, &opts).await.unwrap();
    }

    let found = driver
        .search_objects(&format!("{suffix}_AB_C"), 50)
        .await
        .unwrap();
    let kinds: Vec<(String, ObjectKind)> = found
        .iter()
        .map(|entry| (entry.id.name.clone(), entry.kind))
        .collect();
    assert_eq!(kinds[0], (table.clone(), ObjectKind::Table));
    assert!(kinds.contains(&(view.clone(), ObjectKind::View)));
    assert!(!kinds.iter().any(|(name, _)| *name == decoy));
    assert_eq!(found[0].id.database, fixture.database);
    assert_eq!(found[0].id.schema, None);

    let limited = driver.search_objects(&suffix, 1).await.unwrap();
    assert_eq!(limited.len(), 1);

    for sql in [
        format!("DROP VIEW `{view}`"),
        format!("DROP TABLE `{table}`"),
        format!("DROP TABLE `{decoy}`"),
    ] {
        driver.execute_query(&sql, &opts).await.unwrap();
    }
    driver.close().await;
}

fn assert_child_structure(structure: &TableStructure, child: &str, parent: &str) {
    assert_eq!(structure.kind, ObjectKind::Table);
    let columns: Vec<&str> = structure.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(columns, ["tenant", "seq", "parent_id", "code"]);
    let keys: Vec<&str> = structure
        .columns
        .iter()
        .filter(|c| c.primary_key)
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(keys, ["tenant", "seq"]);
    let primary = structure.indexes.iter().find(|i| i.primary).unwrap();
    assert!(primary.unique);
    assert_eq!(primary.columns, ["tenant", "seq"]);
    let unique = structure
        .indexes
        .iter()
        .find(|i| !i.primary && i.columns == ["code"])
        .unwrap();
    assert!(unique.unique);
    assert_eq!(structure.foreign_keys.len(), 1);
    let key = &structure.foreign_keys[0];
    assert_eq!(key.columns, ["tenant", "parent_id"]);
    assert_eq!(key.referenced.name, parent);
    assert_eq!(key.referenced_columns, ["tenant", "id"]);
    assert_eq!(key.on_delete.as_deref(), Some("CASCADE"));
    let ddl = structure.ddl.as_deref().unwrap();
    assert!(ddl.contains(child), "{ddl}");
}

fn assert_view_structure(structure: &TableStructure, view: &str) {
    assert_eq!(structure.kind, ObjectKind::View);
    let columns: Vec<&str> = structure.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(columns, ["tenant", "code"]);
    let ddl = structure.ddl.as_deref().unwrap();
    assert!(ddl.contains(view), "{ddl}");
}

async fn run_ddl(driver: &MySqlDriver, database: &str, sql: &str) {
    driver
        .execute_query(sql, &options(database, 10))
        .await
        .unwrap();
}

#[tokio::test]
async fn structure_reports_columns_indexes_foreign_keys_and_ddl() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let db = fixture.database;
    let drops = [
        "DROP VIEW IF EXISTS tabula_struct_view",
        "DROP TABLE IF EXISTS tabula_struct_child",
        "DROP TABLE IF EXISTS tabula_struct_parent",
    ];
    for sql in drops {
        run_ddl(&driver, &db, sql).await;
    }
    run_ddl(
        &driver,
        &db,
        "CREATE TABLE tabula_struct_parent (id int NOT NULL, tenant int NOT NULL, \
         PRIMARY KEY (tenant, id))",
    )
    .await;
    run_ddl(
        &driver,
        &db,
        "CREATE TABLE tabula_struct_child (tenant int NOT NULL, seq int NOT NULL, \
         parent_id int NOT NULL, code varchar(20) NOT NULL, PRIMARY KEY (tenant, seq), \
         UNIQUE KEY tabula_struct_child_code (code), \
         CONSTRAINT tabula_struct_child_fk FOREIGN KEY (tenant, parent_id) \
         REFERENCES tabula_struct_parent (tenant, id) ON DELETE CASCADE)",
    )
    .await;
    run_ddl(
        &driver,
        &db,
        "CREATE VIEW tabula_struct_view AS SELECT tenant, code FROM tabula_struct_child",
    )
    .await;
    let child = driver
        .get_structure(&object(&db, "tabula_struct_child"))
        .await;
    let view = driver
        .get_structure(&object(&db, "tabula_struct_view"))
        .await;
    let missing = driver
        .get_structure(&object(&db, "tabula_struct_gone"))
        .await;
    for sql in drops {
        run_ddl(&driver, &db, sql).await;
    }
    assert_child_structure(
        &child.unwrap(),
        "tabula_struct_child",
        "tabula_struct_parent",
    );
    assert_view_structure(&view.unwrap(), "tabula_struct_view");
    assert!(matches!(missing, Err(AppError::NotFound(_))));
}

#[tokio::test]
async fn filter_sort_page_and_count_on_a_seeded_table() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let table = unique_table();
    let opts = options(&fixture.database, 100);
    driver
        .execute_query(
            &format!("CREATE TABLE `{table}` (id INT PRIMARY KEY, name VARCHAR(40), score INT, note VARCHAR(10))"),
            &opts,
        )
        .await
        .unwrap();
    let values = (1..=30)
        .map(|n| {
            let note = if n % 3 == 0 {
                "NULL".to_owned()
            } else {
                "'n'".to_owned()
            };
            format!("({n}, 'item{n}', {}, {note})", n % 5)
        })
        .collect::<Vec<_>>()
        .join(",");
    driver
        .execute_query(&format!("INSERT INTO `{table}` VALUES {values}"), &opts)
        .await
        .unwrap();
    let target = object(&fixture.database, &table);

    let query = RowQuery {
        filters: vec![
            RowFilter {
                column: "score".to_owned(),
                op: FilterOp::Ge,
                values: vec![serde_json::json!(3)],
            },
            RowFilter {
                column: "note".to_owned(),
                op: FilterOp::IsNotNull,
                values: Vec::new(),
            },
        ],
        raw_where: Some("id < 25".to_owned()),
        sort: vec![SortKey {
            column: "id".to_owned(),
            descending: true,
        }],
    };
    let first = driver
        .fetch_rows(&target, page(0, 4), &query)
        .await
        .unwrap();
    assert_eq!(ids(&first), vec![23, 19, 14, 13]);
    assert!(first.has_more);
    let second = driver
        .fetch_rows(&target, page(4, 4), &query)
        .await
        .unwrap();
    assert_eq!(ids(&second), vec![8, 4]);
    assert!(!second.has_more);
    assert_eq!(driver.count_rows(&target, &query).await.unwrap(), 6);
    assert_eq!(
        driver
            .count_rows(&target, &RowQuery::default())
            .await
            .unwrap(),
        30
    );

    check_operators(&driver, &target).await;
    driver
        .execute_query(&format!("DROP TABLE `{table}`"), &opts)
        .await
        .unwrap();
    driver.close().await;
}

async fn check_operators(driver: &dyn DatabaseDriver, target: &ObjectRef) {
    let membership = RowQuery {
        filters: vec![
            RowFilter {
                column: "id".to_owned(),
                op: FilterOp::In,
                values: vec![
                    serde_json::json!(2),
                    serde_json::json!(4),
                    serde_json::json!(99),
                ],
            },
            RowFilter {
                column: "name".to_owned(),
                op: FilterOp::NotLike,
                values: vec![serde_json::json!("item4")],
            },
        ],
        ..RowQuery::default()
    };
    assert_eq!(driver.count_rows(target, &membership).await.unwrap(), 1);

    let between = RowQuery {
        filters: vec![RowFilter {
            column: "id".to_owned(),
            op: FilterOp::Between,
            values: vec![serde_json::json!(10), serde_json::json!(12)],
        }],
        sort: vec![
            SortKey {
                column: "score".to_owned(),
                descending: false,
            },
            SortKey {
                column: "id".to_owned(),
                descending: true,
            },
        ],
        ..RowQuery::default()
    };
    let rows = driver
        .fetch_rows(target, page(0, 10), &between)
        .await
        .unwrap();
    assert_eq!(ids(&rows), vec![10, 11, 12]);

    let quoted = RowQuery {
        filters: vec![RowFilter {
            column: "name".to_owned(),
            op: FilterOp::Eq,
            values: vec![serde_json::json!("it'em\\1")],
        }],
        ..RowQuery::default()
    };
    assert_eq!(driver.count_rows(target, &quoted).await.unwrap(), 0);

    let injected = RowQuery {
        raw_where: Some("1=1; DROP TABLE nothing".to_owned()),
        ..RowQuery::default()
    };
    let error = driver
        .fetch_rows(target, page(0, 5), &injected)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("read-only"), "{error}");
    let unknown = RowQuery {
        sort: vec![SortKey {
            column: "ghost".to_owned(),
            descending: false,
        }],
        ..RowQuery::default()
    };
    assert!(
        driver
            .fetch_rows(target, page(0, 5), &unknown)
            .await
            .is_err()
    );
    let unknown_filter = RowQuery {
        filters: vec![RowFilter {
            column: "ghost".to_owned(),
            op: FilterOp::IsNull,
            values: Vec::new(),
        }],
        ..RowQuery::default()
    };
    assert!(driver.count_rows(target, &unknown_filter).await.is_err());
}

fn page(offset: u64, limit: u32) -> Page {
    Page { offset, limit }
}

fn ids(set: &tabula_lib::db::types::ResultSet) -> Vec<i64> {
    set.rows
        .iter()
        .map(|row| serde_json::to_value(&row[0]).unwrap().as_i64().unwrap())
        .collect()
}
async fn visible_rows(driver: &MySqlDriver, database: &str, table: &str) -> usize {
    let sql = format!("SELECT id FROM {table}");
    let sets = driver
        .execute_query(&sql, &options(database, 100))
        .await
        .unwrap();
    sets[0].rows.len()
}

fn in_transaction(database: &str, id: &str, token: &CancellationToken) -> QueryOptions {
    QueryOptions {
        transaction_id: Some(id.to_owned()),
        cancel: token.clone(),
        ..options(database, 100)
    }
}

async fn transactional_table(driver: &MySqlDriver, database: &str) -> String {
    let table = unique_table();
    driver
        .execute_query(
            &format!("CREATE TABLE {table} (id INT PRIMARY KEY) ENGINE=InnoDB"),
            &options(database, 10),
        )
        .await
        .unwrap();
    table
}

#[tokio::test]
async fn manual_transaction_is_isolated_until_commit() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let db = fixture.database;
    let table = transactional_table(&driver, &db).await;
    let token = CancellationToken::new();
    let id = driver.begin_session(Some(&db)).await.unwrap();
    driver
        .execute_query(
            &format!("INSERT INTO {table} VALUES (1)"),
            &in_transaction(&db, &id, &token),
        )
        .await
        .unwrap();
    assert_eq!(driver.session_info(&id).unwrap().statements, 1);
    assert_eq!(visible_rows(&driver, &db, &table).await, 0);
    driver.end_session(&id, true).await.unwrap();
    assert!(driver.session_info(&id).is_none());
    assert_eq!(visible_rows(&driver, &db, &table).await, 1);
    let id = driver.begin_session(Some(&db)).await.unwrap();
    driver
        .execute_query(
            &format!("INSERT INTO {table} VALUES (2)"),
            &in_transaction(&db, &id, &token),
        )
        .await
        .unwrap();
    driver.end_session(&id, false).await.unwrap();
    assert_eq!(visible_rows(&driver, &db, &table).await, 1);
    let ended = driver
        .execute_query("SELECT 1", &in_transaction(&db, &id, &token))
        .await;
    assert!(matches!(ended, Err(AppError::Query(_))));
    driver
        .execute_query(&format!("DROP TABLE {table}"), &options(&db, 10))
        .await
        .unwrap();
    driver.close().await;
}

#[tokio::test]
async fn cancel_inside_transaction_keeps_it_usable() {
    let Some(fixture) = fixture() else { return };
    let driver = Arc::new(MySqlDriver::new(fixture.config).unwrap());
    let db = fixture.database;
    let table = transactional_table(&driver, &db).await;
    let id = driver.begin_session(Some(&db)).await.unwrap();
    driver
        .execute_query(
            &format!("INSERT INTO {table} VALUES (1)"),
            &in_transaction(&db, &id, &CancellationToken::new()),
        )
        .await
        .unwrap();
    let token = CancellationToken::new();
    let opts = in_transaction(&db, &id, &token);
    let runner = Arc::clone(&driver);
    let handle = tokio::spawn(async move { runner.execute_query("SELECT SLEEP(30)", &opts).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    token.cancel();
    assert!(matches!(handle.await.unwrap(), Err(AppError::Cancelled(_))));
    assert!(driver.session_info(&id).is_some());
    let sets = driver
        .execute_query(
            &format!("SELECT id FROM {table}"),
            &in_transaction(&db, &id, &CancellationToken::new()),
        )
        .await
        .unwrap();
    assert_eq!(sets[0].rows.len(), 1);
    driver.end_session(&id, false).await.unwrap();
    assert_eq!(visible_rows(&driver, &db, &table).await, 0);
    driver
        .execute_query(&format!("DROP TABLE {table}"), &options(&db, 10))
        .await
        .unwrap();
    driver.close().await;
}

#[tokio::test]
async fn closing_the_driver_rolls_back_open_transactions() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config.clone()).unwrap();
    let db = fixture.database;
    let table = transactional_table(&driver, &db).await;
    let id = driver.begin_session(Some(&db)).await.unwrap();
    driver
        .execute_query(
            &format!("INSERT INTO {table} VALUES (1)"),
            &in_transaction(&db, &id, &CancellationToken::new()),
        )
        .await
        .unwrap();
    driver.close().await;
    assert!(driver.session_info(&id).is_none());
    let fresh = MySqlDriver::new(fixture.config).unwrap();
    assert_eq!(visible_rows(&fresh, &db, &table).await, 0);
    fresh
        .execute_query(&format!("DROP TABLE {table}"), &options(&db, 10))
        .await
        .unwrap();
    fresh.close().await;
}

#[tokio::test]
async fn deadlock_victim_session_is_closed_and_survivor_stays_open() {
    let Some(fixture) = fixture() else { return };
    let driver = Arc::new(MySqlDriver::new(fixture.config).unwrap());
    let db = fixture.database;
    let table = transactional_table(&driver, &db).await;
    driver
        .execute_query(
            &format!("INSERT INTO {table} VALUES (1), (2)"),
            &options(&db, 10),
        )
        .await
        .unwrap();
    let a = driver.begin_session(Some(&db)).await.unwrap();
    let b = driver.begin_session(Some(&db)).await.unwrap();
    let token = CancellationToken::new();
    let update = |id: &str, row: u32| {
        let sql = format!("UPDATE {table} SET id = id WHERE id = {row}");
        let opts = in_transaction(&db, id, &token);
        let runner = Arc::clone(&driver);
        async move { runner.execute_query(&sql, &opts).await }
    };
    update(&a, 1).await.unwrap();
    update(&b, 2).await.unwrap();
    let first = tokio::spawn(update(&a, 2));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let second = tokio::spawn(update(&b, 1));
    let results = [first.await.unwrap(), second.await.unwrap()];
    assert_eq!(results.iter().filter(|result| result.is_err()).count(), 1);
    let (victim, survivor) = if results[0].is_err() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    assert!(driver.session_info(victim).is_none());
    assert!(driver.session_info(survivor).is_some());
    let refused = driver
        .execute_query("SELECT 1", &in_transaction(&db, victim, &token))
        .await;
    assert!(refused.is_err());
    driver.end_session(survivor, false).await.unwrap();
    driver
        .execute_query(&format!("DROP TABLE {table}"), &options(&db, 10))
        .await
        .unwrap();
    driver.close().await;
}

#[tokio::test]
async fn typed_control_and_implicit_commit_statements_are_rejected() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let db = fixture.database;
    let table = transactional_table(&driver, &db).await;
    let id = driver.begin_session(Some(&db)).await.unwrap();
    let token = CancellationToken::new();
    for (sql, needle) in [
        ("COMMIT", "Commit and Rollback buttons"),
        ("ROLLBACK", "Commit and Rollback buttons"),
        ("BEGIN", "Commit and Rollback buttons"),
        ("SET autocommit = 1", "Commit and Rollback buttons"),
        ("CREATE TABLE tabula_never (a INT)", "implicitly"),
        ("TRUNCATE TABLE tabula_never", "implicitly"),
    ] {
        let batch = format!("INSERT INTO {table} VALUES (9); {sql}");
        let rejected = driver
            .execute_query(&batch, &in_transaction(&db, &id, &token))
            .await;
        assert!(rejected.unwrap_err().to_string().contains(needle), "{sql}");
    }
    assert!(driver.session_info(&id).is_some());
    driver.end_session(&id, true).await.unwrap();
    assert_eq!(visible_rows(&driver, &db, &table).await, 0);
    driver
        .execute_query(&format!("DROP TABLE {table}"), &options(&db, 10))
        .await
        .unwrap();
    driver.close().await;
}

#[tokio::test]
async fn rollback_to_savepoint_keeps_the_transaction() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config).unwrap();
    let db = fixture.database;
    let table = transactional_table(&driver, &db).await;
    let id = driver.begin_session(Some(&db)).await.unwrap();
    let token = CancellationToken::new();
    let run = |sql: String| {
        let opts = in_transaction(&db, &id, &token);
        let driver = &driver;
        async move { driver.execute_query(&sql, &opts).await }
    };
    run(format!("INSERT INTO {table} VALUES (1)"))
        .await
        .unwrap();
    run("SAVEPOINT s1".to_owned()).await.unwrap();
    assert!(
        run(format!("INSERT INTO {table} VALUES (1)"))
            .await
            .is_err()
    );
    assert!(driver.session_info(&id).is_some());
    run("ROLLBACK TO SAVEPOINT s1".to_owned()).await.unwrap();
    run(format!("INSERT INTO {table} VALUES (2)"))
        .await
        .unwrap();
    driver.end_session(&id, false).await.unwrap();
    assert_eq!(visible_rows(&driver, &db, &table).await, 0);
    driver
        .execute_query(&format!("DROP TABLE {table}"), &options(&db, 10))
        .await
        .unwrap();
    driver.close().await;
}

#[tokio::test]
async fn edit_change_sets_apply_atomically() {
    let Some(fixture) = fixture() else { return };
    let driver = MySqlDriver::new(fixture.config.clone()).unwrap();
    for (suffix, pk) in [("with_pk", " PRIMARY KEY"), ("no_pk", "")] {
        let table = format!("{}_{suffix}", unique_table());
        let target = edit_common::Target {
            driver: &driver,
            object: object(&fixture.database, &table),
            qualified: format!("`{}`.`{table}`", fixture.database),
            create_sql: format!(
                "CREATE TABLE `{}`.`{table}` (id INT NOT NULL{pk}, name VARCHAR(50) NULL, n INT NULL)",
                fixture.database
            ),
            drop_sql: format!("DROP TABLE `{}`.`{table}`", fixture.database),
        };
        if pk.is_empty() {
            edit_common::no_key_rejected(&target).await;
        } else {
            edit_common::sql_scenario(&target).await;
        }
    }
}

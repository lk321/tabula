use std::time::{Duration, Instant};

use tabula_lib::db::driver::DatabaseDriver;
use tabula_lib::db::rowquery::{FilterOp, RowFilter, RowQuery, SortKey};
use tabula_lib::db::sqlite::SqliteDriver;
use tabula_lib::db::types::{
    ColumnKind, ConnectionConfig, Engine, GuardKind, ObjectKind, ObjectRef, Page, QueryOptions,
    SslMode, TableStructure,
};
use tabula_lib::db::value::Value;
use tabula_lib::error::AppError;
use tabula_lib::guard;
use tokio_util::sync::CancellationToken;

#[path = "edit_common/mod.rs"]
mod edit_common;

fn config(path: &std::path::Path) -> ConnectionConfig {
    ConnectionConfig {
        id: "sqlite-it".to_owned(),
        name: "sqlite integration".to_owned(),
        engine: Engine::Sqlite,
        host: String::new(),
        port: 0,
        username: String::new(),
        password: None,
        database: None,
        ssl_mode: SslMode::Disabled,
        trust_server_certificate: false,
        production: false,
        file_path: Some(path.to_string_lossy().into_owned()),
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

fn driver() -> (tempfile::TempDir, SqliteDriver) {
    let dir = tempfile::tempdir().unwrap();
    let driver = SqliteDriver::new(&config(&dir.path().join("app.db"))).unwrap();
    (dir, driver)
}

fn options(max_rows: usize) -> QueryOptions {
    QueryOptions {
        max_rows,
        ..QueryOptions::default()
    }
}

fn main_ref(name: &str) -> ObjectRef {
    ObjectRef {
        database: "main".to_owned(),
        schema: None,
        name: name.to_owned(),
    }
}

#[tokio::test]
async fn creates_the_file_and_reports_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fresh.db");
    let driver = SqliteDriver::new(&config(&path)).unwrap();
    let info = driver.test_connection().await.unwrap();
    assert_eq!(info.product, "SQLite");
    assert!(info.version.contains('.'));
    driver
        .execute_query("CREATE TABLE t(a)", &options(10))
        .await
        .unwrap();
    assert!(path.exists());
    drop(driver);
    let reopened = SqliteDriver::new(&config(&path)).unwrap();
    let sets = reopened
        .execute_query(
            "SELECT count(*) FROM sqlite_schema WHERE name = 't'",
            &options(10),
        )
        .await
        .unwrap();
    assert_eq!(sets[0].rows[0][0], Value::Int(1));
}

#[tokio::test]
async fn missing_file_path_is_rejected() {
    let mut bad = config(std::path::Path::new("x"));
    bad.file_path = None;
    assert!(matches!(
        SqliteDriver::new(&bad),
        Err(AppError::Connection(_))
    ));
}

#[tokio::test]
async fn lists_databases_tables_views_and_columns() {
    let (_dir, driver) = driver();
    driver
        .execute_query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY, tenant INTEGER NOT NULL, \
             name TEXT, score REAL, avatar BLOB, born DATE, active BOOLEAN); \
             CREATE VIEW active_users AS SELECT id, name FROM users;",
            &options(10),
        )
        .await
        .unwrap();
    let databases = driver.get_databases().await.unwrap();
    assert_eq!(databases.len(), 1);
    assert_eq!(databases[0].name, "main");
    assert!(!databases[0].is_system);

    let objects = driver.get_tables("main").await.unwrap();
    let table = objects.iter().find(|o| o.id.name == "users").unwrap();
    assert_eq!(table.kind, ObjectKind::Table);
    assert_eq!(table.id.database, "main");
    let view = objects
        .iter()
        .find(|o| o.id.name == "active_users")
        .unwrap();
    assert_eq!(view.kind, ObjectKind::View);
    assert!(objects.iter().all(|o| !o.id.name.starts_with("sqlite_")));

    let columns = driver.get_columns(&main_ref("users")).await.unwrap();
    let by_name = |name: &str| columns.iter().find(|c| c.name == name).unwrap();
    assert_eq!(columns[0].name, "id");
    assert!(by_name("id").primary_key);
    assert!(!by_name("name").primary_key);
    assert!(!by_name("tenant").nullable && by_name("name").nullable);
    assert_eq!(by_name("id").kind, ColumnKind::Integer);
    assert_eq!(by_name("name").kind, ColumnKind::Text);
    assert_eq!(by_name("score").kind, ColumnKind::Float);
    assert_eq!(by_name("avatar").kind, ColumnKind::Binary);
    assert_eq!(by_name("born").kind, ColumnKind::Date);
    assert_eq!(by_name("active").kind, ColumnKind::Bool);

    let missing = driver.get_columns(&main_ref("nope")).await;
    assert!(matches!(missing, Err(AppError::NotFound(_))));
}

#[tokio::test]
async fn multi_statement_batch_yields_one_result_set_per_statement() {
    let (_dir, driver) = driver();
    let sets = driver
        .execute_query(
            "CREATE TABLE t (id INTEGER PRIMARY KEY, label TEXT); \
             INSERT INTO t (label) VALUES ('a'), ('b'), ('c'); \
             SELECT id, label FROM t ORDER BY id; \
             UPDATE t SET label = 'z' WHERE id > 1; \
             SELECT count(*) AS n FROM t -- trailing comment",
            &options(100),
        )
        .await
        .unwrap();
    assert_eq!(sets.len(), 5);
    assert_eq!(sets[0].rows_affected, Some(0));
    assert_eq!(sets[1].rows_affected, Some(3));
    assert_eq!(sets[2].columns.len(), 2);
    assert_eq!(sets[2].rows.len(), 3);
    assert_eq!(
        sets[2].rows[0],
        vec![Value::Int(1), Value::Text("a".to_owned())]
    );
    assert_eq!(sets[3].rows_affected, Some(2));
    assert_eq!(sets[4].rows[0][0], Value::Int(3));
    assert_eq!(sets[4].columns[0].name, "n");
}

#[tokio::test]
async fn syntax_error_is_a_query_error() {
    let (_dir, driver) = driver();
    let error = driver
        .execute_query("SELEC 1", &options(10))
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Query(_)), "{error:?}");
}

#[tokio::test]
async fn converts_every_storage_class() {
    let (_dir, driver) = driver();
    let sets = driver
        .execute_query(
            "SELECT 42, -7, 9223372036854775807, 1.5, 'héllo', x'DEAD01', NULL",
            &options(10),
        )
        .await
        .unwrap();
    let row = &sets[0].rows[0];
    assert_eq!(row[0], Value::Int(42));
    assert_eq!(row[1], Value::Int(-7));
    assert_eq!(row[2], Value::Int(i64::MAX));
    assert_eq!(row[3], Value::Float(1.5));
    assert_eq!(row[4], Value::Text("héllo".to_owned()));
    assert_eq!(row[5], Value::Bytes(vec![0xde, 0xad, 0x01]));
    assert_eq!(row[6], Value::Null);
    let json = serde_json::to_value(row).unwrap();
    assert_eq!(json[2], serde_json::json!("9223372036854775807"));
    assert_eq!(json[5], serde_json::json!("0xDEAD01"));
}

#[tokio::test]
async fn cancel_interrupts_a_long_recursive_query_and_the_next_query_works() {
    let (_dir, driver) = driver();
    let token = CancellationToken::new();
    let canceller = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        canceller.cancel();
    });
    let started = Instant::now();
    let error = driver
        .execute_query(
            "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 4000000000) \
             SELECT count(*) FROM c",
            &QueryOptions {
                max_rows: 10,
                cancel: token,
                ..QueryOptions::default()
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Cancelled(_)), "{error:?}");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    let sets = driver
        .execute_query("SELECT 1", &options(10))
        .await
        .unwrap();
    assert_eq!(sets[0].rows[0][0], Value::Int(1));
}

#[tokio::test]
async fn pre_cancelled_token_does_not_run() {
    let (_dir, driver) = driver();
    let token = CancellationToken::new();
    token.cancel();
    let error = driver
        .execute_query(
            "CREATE TABLE never (a)",
            &QueryOptions {
                max_rows: 10,
                cancel: token,
                ..QueryOptions::default()
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Cancelled(_)));
    let sets = driver
        .execute_query(
            "SELECT count(*) FROM sqlite_schema WHERE name = 'never'",
            &options(10),
        )
        .await
        .unwrap();
    assert_eq!(sets[0].rows[0][0], Value::Int(0));
}

#[tokio::test]
async fn fetch_rows_pages_with_has_more() {
    let (_dir, driver) = driver();
    driver
        .execute_query(
            "CREATE TABLE \"we\"\"ird\" (id INTEGER PRIMARY KEY); \
             WITH RECURSIVE s(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM s WHERE n < 25) \
             INSERT INTO \"we\"\"ird\" SELECT n FROM s",
            &options(10),
        )
        .await
        .unwrap();
    let object = main_ref("we\"ird");
    let first = driver
        .fetch_rows(
            &object,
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
            &object,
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
    assert_eq!(last.rows[0][0], Value::Int(21));
}

#[tokio::test]
async fn max_rows_truncates_and_flags_more() {
    let (_dir, driver) = driver();
    let sets = driver
        .execute_query(
            "WITH RECURSIVE s(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM s WHERE n < 50) \
             SELECT n FROM s",
            &options(5),
        )
        .await
        .unwrap();
    assert_eq!(sets[0].rows.len(), 5);
    assert!(sets[0].has_more);
}

#[tokio::test]
async fn search_escapes_wildcards_and_ranks_exact_matches() {
    let (_dir, driver) = driver();
    driver
        .execute_query(
            "CREATE TABLE orders (a); CREATE TABLE order_items (a); CREATE TABLE ordersXitems (a); \
             CREATE VIEW order_view AS SELECT 1 AS a; CREATE TABLE unrelated (a)",
            &options(10),
        )
        .await
        .unwrap();
    let found = driver.search_objects("order", 10).await.unwrap();
    let names: Vec<&str> = found.iter().map(|o| o.id.name.as_str()).collect();
    assert_eq!(names[0], "orders");
    assert_eq!(names.len(), 4);
    assert!(!names.contains(&"unrelated"));

    let underscore = driver.search_objects("order_", 10).await.unwrap();
    let names: Vec<&str> = underscore.iter().map(|o| o.id.name.as_str()).collect();
    assert!(names.contains(&"order_items") && names.contains(&"order_view"));
    assert!(!names.contains(&"ordersXitems"));

    assert!(driver.search_objects("100%", 10).await.unwrap().is_empty());
    assert_eq!(driver.search_objects("order", 2).await.unwrap().len(), 2);
}

#[tokio::test]
async fn guard_uses_the_sqlite_dialect() {
    let (_dir, driver) = driver();
    let warnings = guard::analyze("DELETE FROM users", driver.dialect(), false);
    assert!(
        warnings
            .iter()
            .any(|w| w.kind == GuardKind::DeleteWithoutWhere),
        "{warnings:?}"
    );
    let guarded = guard::analyze("DELETE FROM users WHERE id = 1", driver.dialect(), false);
    assert_eq!(guarded.len(), 0);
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

#[tokio::test]
async fn structure_reports_columns_indexes_foreign_keys_and_ddl() {
    let (_dir, driver) = driver();
    for sql in [
        "CREATE TABLE tabula_struct_parent (id int NOT NULL, tenant int NOT NULL, \
         PRIMARY KEY (tenant, id))",
        "CREATE TABLE tabula_struct_child (tenant int NOT NULL, seq int NOT NULL, \
         parent_id int NOT NULL, code varchar(20) NOT NULL, PRIMARY KEY (tenant, seq), \
         FOREIGN KEY (tenant, parent_id) REFERENCES tabula_struct_parent (tenant, id) \
         ON DELETE CASCADE)",
        "CREATE UNIQUE INDEX tabula_struct_child_code ON tabula_struct_child (code)",
        "CREATE VIEW tabula_struct_view AS SELECT tenant, code FROM tabula_struct_child",
    ] {
        driver.execute_query(sql, &options(10)).await.unwrap();
    }
    let child = driver
        .get_structure(&main_ref("tabula_struct_child"))
        .await
        .unwrap();
    let view = driver
        .get_structure(&main_ref("tabula_struct_view"))
        .await
        .unwrap();
    assert_child_structure(&child, "tabula_struct_child", "tabula_struct_parent");
    assert_view_structure(&view, "tabula_struct_view");
    let ddl = child.ddl.as_deref().unwrap();
    assert!(
        ddl.contains("CREATE UNIQUE INDEX tabula_struct_child_code"),
        "{ddl}"
    );
    let missing = driver.get_structure(&main_ref("tabula_struct_gone")).await;
    assert!(matches!(missing, Err(AppError::NotFound(_))));
}

#[tokio::test]
async fn structure_synthesizes_primary_key_for_rowid_tables() {
    let (_dir, driver) = driver();
    driver
        .execute_query(
            "CREATE TABLE tabula_struct_rowid (id integer PRIMARY KEY, label text)",
            &options(10),
        )
        .await
        .unwrap();
    let structure = driver
        .get_structure(&main_ref("tabula_struct_rowid"))
        .await
        .unwrap();
    assert_eq!(structure.indexes.len(), 1);
    assert!(structure.indexes[0].primary);
    assert_eq!(structure.indexes[0].columns, ["id"]);
}

#[tokio::test]
async fn filter_sort_page_and_count_on_a_seeded_table() {
    let (_dir, driver) = driver();
    driver
        .execute_query(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, score INTEGER, note TEXT); \
             WITH RECURSIVE s(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM s WHERE n < 30) \
             INSERT INTO items SELECT n, 'item' || n, n % 5, CASE WHEN n % 3 = 0 THEN NULL ELSE 'n' END FROM s",
            &options(10),
        )
        .await
        .unwrap();
    let target = main_ref("items");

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
fn tx_options(id: &str, token: &CancellationToken) -> QueryOptions {
    QueryOptions {
        transaction_id: Some(id.to_owned()),
        cancel: token.clone(),
        ..options(100)
    }
}

async fn visible_rows(driver: &SqliteDriver) -> usize {
    let sets = driver
        .execute_query("SELECT id FROM tx_items", &options(100))
        .await
        .unwrap();
    sets[0].rows.len()
}

async fn insert_in(driver: &SqliteDriver, id: &str, value: u32) {
    driver
        .execute_query(
            &format!("INSERT INTO tx_items VALUES ({value})"),
            &tx_options(id, &CancellationToken::new()),
        )
        .await
        .unwrap();
}

async fn tx_driver() -> (tempfile::TempDir, SqliteDriver) {
    let (dir, driver) = driver();
    driver
        .execute_query(
            "CREATE TABLE tx_items (id INTEGER PRIMARY KEY)",
            &options(10),
        )
        .await
        .unwrap();
    (dir, driver)
}

#[tokio::test]
async fn manual_transaction_commits_and_rolls_back() {
    let (_dir, driver) = tx_driver().await;
    let id = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &id, 1).await;
    assert_eq!(driver.session_info(&id).unwrap().statements, 1);
    driver.end_session(&id, true).await.unwrap();
    assert!(driver.session_info(&id).is_none());
    assert_eq!(visible_rows(&driver).await, 1);
    let id = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &id, 2).await;
    driver.end_session(&id, false).await.unwrap();
    assert_eq!(visible_rows(&driver).await, 1);
}

#[tokio::test]
async fn second_writer_gets_a_clear_locked_error() {
    let (_dir, driver) = tx_driver().await;
    let id = driver.begin_session(None).await.unwrap();
    let second = driver.begin_session(None).await.unwrap_err();
    assert!(second.to_string().contains("locked by an open transaction"));
    let plain = driver
        .execute_query("INSERT INTO tx_items VALUES (9)", &options(10))
        .await
        .unwrap_err();
    assert!(plain.to_string().contains("locked by an open transaction"));
    driver.end_session(&id, false).await.unwrap();
    assert_eq!(visible_rows(&driver).await, 0);
    let free = driver.begin_session(None).await.unwrap();
    driver.end_session(&free, false).await.unwrap();
}

#[tokio::test]
async fn cancel_inside_transaction_keeps_it_usable() {
    let (_dir, driver) = tx_driver().await;
    let driver = std::sync::Arc::new(driver);
    let id = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &id, 1).await;
    let token = CancellationToken::new();
    let opts = tx_options(&id, &token);
    let runner = std::sync::Arc::clone(&driver);
    let endless =
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c) SELECT count(*) FROM c";
    let handle = tokio::spawn(async move { runner.execute_query(endless, &opts).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    token.cancel();
    assert!(matches!(handle.await.unwrap(), Err(AppError::Cancelled(_))));
    assert!(driver.session_info(&id).is_some());
    insert_in(&driver, &id, 2).await;
    driver.end_session(&id, false).await.unwrap();
    assert_eq!(visible_rows(&driver).await, 0);
}

#[tokio::test]
async fn closing_the_driver_rolls_back_and_releases_the_lock() {
    let (_dir, driver) = tx_driver().await;
    let id = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &id, 1).await;
    driver.close().await;
    assert!(driver.session_info(&id).is_none());
    assert_eq!(visible_rows(&driver).await, 0);
}

#[tokio::test]
async fn interrupted_write_ends_the_session_and_never_autocommits() {
    let (_dir, driver) = tx_driver().await;
    let driver = std::sync::Arc::new(driver);
    let id = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &id, 1).await;
    let token = CancellationToken::new();
    let opts = tx_options(&id, &token);
    let runner = std::sync::Arc::clone(&driver);
    let endless = "WITH RECURSIVE c(x) AS (SELECT 1000 UNION ALL SELECT x + 1 FROM c) INSERT INTO tx_items SELECT x FROM c";
    let handle = tokio::spawn(async move { runner.execute_query(endless, &opts).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    token.cancel();
    assert!(handle.await.unwrap().is_err());
    assert!(driver.session_info(&id).is_none());
    let refused = driver
        .execute_query(
            "INSERT INTO tx_items VALUES (7)",
            &tx_options(&id, &CancellationToken::new()),
        )
        .await;
    assert!(refused.is_err());
    assert_eq!(visible_rows(&driver).await, 0);
    let free = driver.begin_session(None).await.unwrap();
    driver.end_session(&free, false).await.unwrap();
}

#[tokio::test]
async fn typed_transaction_control_is_rejected_and_nothing_runs() {
    let (_dir, driver) = tx_driver().await;
    let id = driver.begin_session(None).await.unwrap();
    for sql in ["COMMIT", "ROLLBACK", "BEGIN", "END"] {
        let batch = format!("INSERT INTO tx_items VALUES (9); {sql}");
        let rejected = driver
            .execute_query(&batch, &tx_options(&id, &CancellationToken::new()))
            .await;
        assert!(
            rejected
                .unwrap_err()
                .to_string()
                .contains("Commit and Rollback buttons")
        );
    }
    assert!(driver.session_info(&id).is_some());
    driver.end_session(&id, true).await.unwrap();
    assert_eq!(visible_rows(&driver).await, 0);
}

#[tokio::test]
async fn rollback_to_savepoint_keeps_the_transaction() {
    let (_dir, driver) = tx_driver().await;
    let id = driver.begin_session(None).await.unwrap();
    let run = |sql: &'static str| {
        let opts = tx_options(&id, &CancellationToken::new());
        let driver = &driver;
        async move { driver.execute_query(sql, &opts).await }
    };
    run("INSERT INTO tx_items VALUES (1)").await.unwrap();
    run("SAVEPOINT s1").await.unwrap();
    assert!(run("INSERT INTO tx_items VALUES (1)").await.is_err());
    assert!(driver.session_info(&id).is_some());
    run("ROLLBACK TO SAVEPOINT s1").await.unwrap();
    run("INSERT INTO tx_items VALUES (2)").await.unwrap();
    driver.end_session(&id, true).await.unwrap();
    assert_eq!(visible_rows(&driver).await, 2);
}

#[tokio::test]
async fn edit_change_sets_apply_atomically() {
    let (_dir, driver) = driver();
    for (suffix, pk) in [("with_pk", " PRIMARY KEY"), ("no_pk", "")] {
        let table = format!("edit_{suffix}");
        let object = ObjectRef {
            database: "main".to_owned(),
            schema: None,
            name: table.clone(),
        };
        let target = edit_common::Target {
            driver: &driver,
            object,
            qualified: format!("\"main\".\"{table}\""),
            create_sql: format!("CREATE TABLE {table} (id INTEGER{pk}, name TEXT, n INTEGER)"),
            drop_sql: format!("DROP TABLE {table}"),
        };
        if pk.is_empty() {
            edit_common::no_key_rejected(&target).await;
        } else {
            edit_common::sql_scenario(&target).await;
        }
    }
}

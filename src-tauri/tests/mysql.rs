use std::sync::atomic::{AtomicU32, Ordering};

use mysql_async::Opts;
use tabula_lib::db::driver::DatabaseDriver;
use tabula_lib::db::mysql::MySqlDriver;
use tabula_lib::db::types::{
    ColumnKind, ConnectionConfig, Engine, ObjectKind, ObjectRef, Page, QueryOptions, SslMode,
};
use tabula_lib::db::value::Value;
use tabula_lib::error::AppError;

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

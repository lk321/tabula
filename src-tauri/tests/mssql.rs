use std::time::{SystemTime, UNIX_EPOCH};

use tabula_lib::db::driver::DatabaseDriver;
use tabula_lib::db::mssql::MssqlDriver;
use tabula_lib::db::types::{
    ColumnKind, ConnectionConfig, Engine, ObjectKind, ObjectRef, Page, QueryOptions, SslMode,
};
use tabula_lib::db::value::Value;
use tabula_lib::error::AppError;

fn parse_ado(url: &str) -> ConnectionConfig {
    let mut config = ConnectionConfig {
        id: "mssql-it".to_owned(),
        name: "mssql integration".to_owned(),
        engine: Engine::Mssql,
        host: "127.0.0.1".to_owned(),
        port: 1433,
        username: "sa".to_owned(),
        password: None,
        database: None,
        ssl_mode: SslMode::Preferred,
        trust_server_certificate: false,
    };
    for pair in url.split(';').filter(|pair| !pair.trim().is_empty()) {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "server" | "data source" | "address" => {
                let server = value.trim_start_matches("tcp:");
                match server.split_once(',') {
                    Some((host, port)) => {
                        host.clone_into(&mut config.host);
                        config.port = port.parse().expect("numeric port");
                    }
                    None => server.clone_into(&mut config.host),
                }
            }
            "user" | "uid" | "user id" | "username" => value.clone_into(&mut config.username),
            "password" | "pwd" => config.password = Some(value.to_owned()),
            "database" | "initial catalog" => config.database = Some(value.to_owned()),
            "trustservercertificate" => {
                config.trust_server_certificate =
                    matches!(value.to_ascii_lowercase().as_str(), "true" | "yes");
            }
            _ => {}
        }
    }
    config
}

fn env_config() -> Option<ConnectionConfig> {
    std::env::var("TABULA_MSSQL_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .map(|url| parse_ado(&url))
}

fn unique_name(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    format!("{prefix}_{}_{nanos}", std::process::id())
}

fn tempdb(max_rows: usize) -> QueryOptions {
    QueryOptions {
        database: Some("tempdb".to_owned()),
        max_rows,
    }
}

fn table_ref(name: &str) -> ObjectRef {
    ObjectRef {
        database: "tempdb".to_owned(),
        schema: Some("dbo".to_owned()),
        name: name.to_owned(),
    }
}

#[tokio::test]
async fn e1_test_connection_returns_server_info() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let info = driver.test_connection().await.unwrap();
    assert_eq!(info.product, "SQL Server");
    assert!(info.version.contains('.'), "version: {}", info.version);
}

#[tokio::test]
async fn e2_wrong_password_is_a_connection_error() {
    let Some(mut config) = env_config() else {
        return;
    };
    let wrong = "definitely-not-the-password";
    config.password = Some(wrong.to_owned());
    let driver = MssqlDriver::new(config).unwrap();
    let error = driver.test_connection().await.unwrap_err();
    assert!(matches!(error, AppError::Connection(_)), "{error:?}");
    assert!(!error.to_string().contains(wrong));
}

#[tokio::test]
async fn databases_include_system_flag() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let databases = driver.get_databases().await.unwrap();
    let master = databases.iter().find(|db| db.name == "master").unwrap();
    assert!(master.is_system);
    let tempdb = databases.iter().find(|db| db.name == "tempdb").unwrap();
    assert!(tempdb.is_system);
}

#[tokio::test]
async fn e5_explorer_lists_tables_and_primary_keys() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let table = unique_name("tabula_meta");
    driver
        .execute_query(
            &format!(
                "CREATE TABLE [dbo].[{table}] (id int NOT NULL, tenant bigint NOT NULL, \
                 label nvarchar(50) NULL, body nvarchar(max) NULL, amount decimal(18,2) NULL, \
                 seen datetime2(7) NULL, at_tz datetimeoffset NULL, ref_id uniqueidentifier NULL, \
                 CONSTRAINT [pk_{table}] PRIMARY KEY (tenant, id))"
            ),
            &tempdb(10),
        )
        .await
        .unwrap();
    let objects = driver.get_tables("tempdb").await;
    let columns = driver.get_columns(&table_ref(&table)).await;
    let missing = driver.get_columns(&table_ref("tabula_no_such_table")).await;
    driver
        .execute_query(&format!("DROP TABLE [dbo].[{table}]"), &tempdb(10))
        .await
        .unwrap();

    let objects = objects.unwrap();
    let listed = objects.iter().find(|o| o.id.name == table).unwrap();
    assert_eq!(listed.kind, ObjectKind::Table);
    assert_eq!(listed.id.schema.as_deref(), Some("dbo"));
    assert_eq!(listed.id.database, "tempdb");

    let columns = columns.unwrap();
    let by_name = |name: &str| columns.iter().find(|c| c.name == name).unwrap();
    assert!(by_name("id").primary_key && by_name("tenant").primary_key);
    assert!(!by_name("label").primary_key);
    assert!(!by_name("id").nullable && by_name("label").nullable);
    assert_eq!(by_name("id").data_type, "int");
    assert_eq!(by_name("label").data_type, "nvarchar(50)");
    assert_eq!(by_name("body").data_type, "nvarchar(max)");
    assert_eq!(by_name("amount").data_type, "decimal(18,2)");
    assert_eq!(by_name("seen").data_type, "datetime2(7)");
    assert_eq!(by_name("at_tz").kind, ColumnKind::DateTimeTz);
    assert_eq!(by_name("ref_id").kind, ColumnKind::Uuid);
    assert_eq!(by_name("amount").kind, ColumnKind::Decimal);
    assert_eq!(columns[0].name, "id");

    assert!(matches!(missing, Err(AppError::NotFound(_))));
}

#[tokio::test]
async fn e6_dml_reports_rows_affected_and_select_returns_rows() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let table = unique_name("tabula_dml");
    let options = tempdb(100);
    driver
        .execute_query(
            &format!("CREATE TABLE [dbo].[{table}] (id int NOT NULL PRIMARY KEY, label nvarchar(20) NULL)"),
            &options,
        )
        .await
        .unwrap();
    let insert = driver
        .execute_query(
            &format!(
                "INSERT INTO [dbo].[{table}] (id, label) VALUES (1, N'a'), (2, N'b'), (3, NULL)"
            ),
            &options,
        )
        .await;
    let update = driver
        .execute_query(
            &format!("UPDATE [dbo].[{table}] SET label = N'z'"),
            &options,
        )
        .await;
    let select = driver
        .execute_query(
            &format!("SELECT id, label FROM [dbo].[{table}] ORDER BY id"),
            &options,
        )
        .await;
    let scalar = driver.execute_query("SELECT 1", &options).await;
    let multi = driver
        .execute_query(
            &format!("SELECT 1 AS a; SELECT id FROM [dbo].[{table}]"),
            &options,
        )
        .await;
    let broken = driver.execute_query("SELEC 1", &options).await;
    driver
        .execute_query(&format!("DROP TABLE [dbo].[{table}]"), &options)
        .await
        .unwrap();

    let insert = insert.unwrap();
    assert_eq!(insert.len(), 1);
    assert_eq!(insert[0].rows_affected, Some(3));
    assert!(insert[0].columns.is_empty() && insert[0].rows.is_empty());

    let update = update.unwrap();
    assert_eq!(update.len(), 1);
    assert_eq!(update[0].rows_affected, Some(3));

    let select = select.unwrap();
    assert_eq!(select.len(), 1);
    assert_eq!(select[0].rows_affected, None);
    assert_eq!(select[0].columns[0].kind, ColumnKind::Integer);
    assert_eq!(select[0].columns[1].kind, ColumnKind::Text);
    assert_eq!(
        select[0].rows[0],
        vec![Value::Int(1), Value::Text("z".to_owned())]
    );

    let scalar = scalar.unwrap();
    assert_eq!(scalar.len(), 1);
    assert_eq!(scalar[0].rows, vec![vec![Value::Int(1)]]);
    assert_eq!(scalar[0].rows_affected, None);

    assert_eq!(multi.unwrap().len(), 2);
    assert!(matches!(broken, Err(AppError::Query(_))));
}

#[tokio::test]
async fn e7_caps_rows_and_pages_with_has_more() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let table = unique_name("tabula_page");
    let heap = unique_name("tabula_heap");
    driver
        .execute_query(
            &format!(
                "CREATE TABLE [dbo].[{table}] (id int NOT NULL PRIMARY KEY, label nvarchar(20) NULL); \
                 CREATE TABLE [dbo].[{heap}] (n int NOT NULL); \
                 WITH numbers AS (SELECT TOP 20 ROW_NUMBER() OVER (ORDER BY (SELECT NULL)) AS i \
                   FROM sys.all_objects) \
                 INSERT INTO [dbo].[{table}] (id, label) SELECT i, CONCAT(N'row', i) FROM numbers; \
                 INSERT INTO [dbo].[{heap}] (n) SELECT id FROM [dbo].[{table}]"
            ),
            &tempdb(10),
        )
        .await
        .unwrap();
    let capped = driver
        .execute_query(
            &format!("SELECT * FROM [dbo].[{table}] ORDER BY id"),
            &tempdb(10),
        )
        .await;
    let exact = driver
        .execute_query(&format!("SELECT * FROM [dbo].[{table}]"), &tempdb(20))
        .await;
    let first = driver
        .fetch_rows(
            &table_ref(&table),
            Page {
                offset: 0,
                limit: 10,
            },
        )
        .await;
    let second = driver
        .fetch_rows(
            &table_ref(&table),
            Page {
                offset: 10,
                limit: 10,
            },
        )
        .await;
    let tail = driver
        .fetch_rows(
            &table_ref(&table),
            Page {
                offset: 15,
                limit: 10,
            },
        )
        .await;
    let unkeyed = driver
        .fetch_rows(
            &table_ref(&heap),
            Page {
                offset: 0,
                limit: 5,
            },
        )
        .await;
    let cleanup = driver
        .execute_query(
            &format!("DROP TABLE [dbo].[{table}]; DROP TABLE [dbo].[{heap}]"),
            &tempdb(10),
        )
        .await;
    cleanup.unwrap();

    let capped = capped.unwrap();
    assert_eq!(capped.len(), 1);
    assert_eq!(capped[0].rows.len(), 10);
    assert!(capped[0].has_more);

    let exact = exact.unwrap();
    assert_eq!(exact[0].rows.len(), 20);
    assert!(!exact[0].has_more);

    let first = first.unwrap();
    assert_eq!(first.rows.len(), 10);
    assert!(first.has_more);
    assert_eq!(first.rows[0][0], Value::Int(1));
    assert_eq!(first.rows[9][0], Value::Int(10));

    let second = second.unwrap();
    assert_eq!(second.rows.len(), 10);
    assert!(!second.has_more);
    assert_eq!(second.rows[0][0], Value::Int(11));

    let tail = tail.unwrap();
    assert_eq!(tail.rows.len(), 5);
    assert!(!tail.has_more);

    let unkeyed = unkeyed.unwrap();
    assert_eq!(unkeyed.rows.len(), 5);
    assert!(unkeyed.has_more);
}

#[tokio::test]
async fn query_options_select_the_database() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let in_tempdb = driver
        .execute_query("SELECT DB_NAME()", &tempdb(1))
        .await
        .unwrap();
    assert_eq!(in_tempdb[0].rows[0][0], Value::Text("tempdb".to_owned()));
    let in_master = driver
        .execute_query(
            "SELECT DB_NAME()",
            &QueryOptions {
                database: Some("master".to_owned()),
                max_rows: 1,
            },
        )
        .await
        .unwrap();
    assert_eq!(in_master[0].rows[0][0], Value::Text("master".to_owned()));
}

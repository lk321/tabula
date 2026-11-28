use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tabula_lib::db::driver::DatabaseDriver;
use tabula_lib::db::mssql::MssqlDriver;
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
        ..QueryOptions::default()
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
            &RowQuery::default(),
        )
        .await;
    let second = driver
        .fetch_rows(
            &table_ref(&table),
            Page {
                offset: 10,
                limit: 10,
            },
            &RowQuery::default(),
        )
        .await;
    let tail = driver
        .fetch_rows(
            &table_ref(&table),
            Page {
                offset: 15,
                limit: 10,
            },
            &RowQuery::default(),
        )
        .await;
    let unkeyed = driver
        .fetch_rows(
            &table_ref(&heap),
            Page {
                offset: 0,
                limit: 5,
            },
            &RowQuery::default(),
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
                ..QueryOptions::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(in_master[0].rows[0][0], Value::Text("master".to_owned()));
}

fn master() -> QueryOptions {
    QueryOptions {
        database: Some("master".to_owned()),
        max_rows: 100,
        ..QueryOptions::default()
    }
}

async fn scalar_int(driver: &MssqlDriver, sql: &str) -> Option<i64> {
    let sets = driver.execute_query(sql, &master()).await.unwrap();
    match sets.first()?.rows.first()?.first()? {
        Value::Int(value) => Some(*value),
        _ => None,
    }
}

async fn spid_of(driver: &MssqlDriver) -> i64 {
    scalar_int(driver, "SELECT CAST(@@SPID AS bigint)")
        .await
        .unwrap()
}

async fn plant_marker(driver: &MssqlDriver) {
    driver
        .execute_query("CREATE TABLE #session_marker (id int)", &master())
        .await
        .unwrap();
}

async fn marker_survives(driver: &MssqlDriver) -> bool {
    scalar_int(
        driver,
        "SELECT CAST(CASE WHEN OBJECT_ID('tempdb..#session_marker') IS NULL THEN 0 ELSE 1 END AS bigint)",
    )
    .await
    == Some(1)
}

async fn running_spid(observer: &MssqlDriver, marker: &str) -> Option<i64> {
    let sql = format!(
        "SELECT TOP 1 CAST(r.session_id AS bigint) FROM sys.dm_exec_requests r \
         CROSS APPLY sys.dm_exec_sql_text(r.sql_handle) t \
         WHERE r.session_id <> @@SPID AND t.text LIKE N'%{marker}%'"
    );
    scalar_int(observer, &sql).await
}

async fn session_login(observer: &MssqlDriver, spid: i64) -> Option<String> {
    let sql = format!(
        "SELECT CONVERT(nvarchar(40), login_time, 126) FROM sys.dm_exec_sessions \
         WHERE session_id = {spid}"
    );
    let sets = observer.execute_query(&sql, &master()).await.unwrap();
    match sets.first()?.rows.first()?.first()? {
        Value::Text(text) => Some(text.clone()),
        _ => None,
    }
}

#[tokio::test]
async fn e2_cancel_abandons_the_batch_and_never_reuses_the_connection() {
    let Some(config) = env_config() else { return };
    let driver = Arc::new(MssqlDriver::new(config.clone()).unwrap());
    let observer = MssqlDriver::new(config).unwrap();
    plant_marker(&driver).await;
    let before = spid_of(&driver).await;
    assert!(marker_survives(&driver).await);
    let marker = unique_name("cancelmark");
    let token = CancellationToken::new();
    let options = QueryOptions {
        cancel: token.clone(),
        ..master()
    };
    let sql = format!("WAITFOR DELAY '00:00:30'; SELECT N'{marker}'");
    let runner = {
        let driver = Arc::clone(&driver);
        tokio::spawn(async move { driver.execute_query(&sql, &options).await })
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    let login = session_login(&observer, before).await;
    assert!(login.is_some());
    let running = running_spid(&observer, &marker).await;
    assert_eq!(
        running,
        Some(before),
        "the batch must run on the pooled session"
    );

    let cancelled_at = Instant::now();
    token.cancel();
    let outcome = runner.await.unwrap();
    assert!(
        matches!(outcome, Err(AppError::Cancelled(_))),
        "{outcome:?}"
    );
    assert!(
        cancelled_at.elapsed() < Duration::from_secs(2),
        "cancel took {:?}",
        cancelled_at.elapsed()
    );

    assert!(
        !marker_survives(&driver).await,
        "the cancelled session must not be reused"
    );

    let mut gone = false;
    for _ in 0..20 {
        if session_login(&observer, before).await != login {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(
        gone,
        "the original session {before} is still alive on the server"
    );
}

#[tokio::test]
async fn pre_cancelled_token_returns_cancelled_without_running() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let token = CancellationToken::new();
    token.cancel();
    let options = QueryOptions {
        cancel: token,
        ..master()
    };
    let started = Instant::now();
    let outcome = driver
        .execute_query("WAITFOR DELAY '00:00:30'", &options)
        .await;
    assert!(matches!(outcome, Err(AppError::Cancelled(_))));
    assert!(started.elapsed() < Duration::from_millis(500));
    assert_eq!(
        scalar_int(&driver, "SELECT CAST(1 AS bigint)").await,
        Some(1)
    );
}

#[tokio::test]
async fn dropped_execution_poisons_the_connection() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    plant_marker(&driver).await;
    assert!(marker_survives(&driver).await);
    let abandoned = tokio::time::timeout(
        Duration::from_millis(300),
        driver.execute_query("WAITFOR DELAY '00:00:10'", &master()),
    )
    .await;
    assert!(abandoned.is_err());
    assert!(!marker_survives(&driver).await);
}

#[tokio::test]
async fn search_finds_tables_and_views_across_databases() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config.clone()).unwrap();
    let scoped = MssqlDriver::new(config).unwrap();
    let database = unique_name("df_search");
    let stem = unique_name("srch");
    let decoy = stem.replace('_', "X");
    let in_db = QueryOptions {
        database: Some(database.clone()),
        ..master()
    };
    driver
        .execute_query(&format!("CREATE DATABASE [{database}]"), &master())
        .await
        .unwrap();
    for sql in [
        format!("CREATE TABLE dbo.[{stem}] (id int)"),
        format!("CREATE TABLE dbo.[t_{stem}] (id int)"),
        format!("CREATE TABLE dbo.[{decoy}] (id int)"),
        format!("CREATE VIEW dbo.[v_{stem}] AS SELECT 1 AS x"),
    ] {
        scoped.execute_query(&sql, &in_db).await.unwrap();
    }

    let all = driver.search_objects(&stem, 50).await;
    let first = driver.search_objects(&stem, 1).await;
    let none = driver.search_objects("zz_no_such_object_zz", 50).await;
    let wildcard = driver.search_objects("%", 50).await;

    driver
        .execute_query(
            &format!(
                "ALTER DATABASE [{database}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; \
                 DROP DATABASE [{database}]"
            ),
            &master(),
        )
        .await
        .unwrap();

    let all = all.unwrap();
    let ours: Vec<_> = all.iter().filter(|o| o.id.database == database).collect();
    let names: Vec<&str> = ours.iter().map(|o| o.id.name.as_str()).collect();
    assert_eq!(
        names,
        [stem.clone(), format!("t_{stem}"), format!("v_{stem}")]
    );
    assert!(ours.iter().all(|o| o.id.schema.as_deref() == Some("dbo")));
    assert_eq!(ours[1].kind, ObjectKind::Table);
    assert_eq!(ours[2].kind, ObjectKind::View);
    assert!(!names.contains(&decoy.as_str()));

    let first = first.unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].id.name, stem);

    assert!(none.unwrap().is_empty());
    assert!(wildcard.unwrap().iter().all(|o| o.id.name.contains('%')));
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

async fn run_ddl(driver: &MssqlDriver, sql: &str) {
    driver.execute_query(sql, &tempdb(10)).await.unwrap();
}

#[tokio::test]
async fn structure_reports_columns_indexes_foreign_keys_and_ddl() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let drops = [
        "DROP VIEW IF EXISTS dbo.tabula_struct_view",
        "DROP TABLE IF EXISTS dbo.tabula_struct_child",
        "DROP TABLE IF EXISTS dbo.tabula_struct_parent",
    ];
    for sql in drops {
        run_ddl(&driver, sql).await;
    }
    run_ddl(
        &driver,
        "CREATE TABLE dbo.tabula_struct_parent (id int NOT NULL, tenant int NOT NULL, \
         CONSTRAINT pk_tabula_struct_parent PRIMARY KEY (tenant, id))",
    )
    .await;
    run_ddl(
        &driver,
        "CREATE TABLE dbo.tabula_struct_child (tenant int NOT NULL, seq int NOT NULL, \
         parent_id int NOT NULL, code varchar(20) NOT NULL, \
         CONSTRAINT pk_tabula_struct_child PRIMARY KEY (tenant, seq), \
         CONSTRAINT fk_tabula_struct_child FOREIGN KEY (tenant, parent_id) \
         REFERENCES dbo.tabula_struct_parent (tenant, id) ON DELETE CASCADE)",
    )
    .await;
    run_ddl(
        &driver,
        "CREATE UNIQUE INDEX tabula_struct_child_code ON dbo.tabula_struct_child (code)",
    )
    .await;
    run_ddl(
        &driver,
        "CREATE VIEW dbo.tabula_struct_view AS SELECT tenant, code FROM dbo.tabula_struct_child",
    )
    .await;
    let child = driver
        .get_structure(&table_ref("tabula_struct_child"))
        .await;
    let view = driver.get_structure(&table_ref("tabula_struct_view")).await;
    for sql in drops {
        run_ddl(&driver, sql).await;
    }
    let child = child.unwrap();
    assert_child_structure(&child, "tabula_struct_child", "tabula_struct_parent");
    assert_view_structure(&view.unwrap(), "tabula_struct_view");
    let ddl = child.ddl.as_deref().unwrap();
    assert!(ddl.contains("varchar(20) NOT NULL"), "{ddl}");
    assert!(ddl.contains("PRIMARY KEY ([tenant], [seq])"), "{ddl}");
}

#[tokio::test]
async fn filter_sort_page_and_count_on_a_seeded_table() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let table = unique_name("tabula_filter");
    driver
        .execute_query(
            &format!(
                "CREATE TABLE [dbo].[{table}] (id INT PRIMARY KEY, name NVARCHAR(40), score INT, note NVARCHAR(10)); \
                 WITH s(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM s WHERE n < 30) \
                 INSERT INTO [dbo].[{table}] SELECT n, 'item' + CAST(n AS NVARCHAR(10)), n % 5, \
                 CASE WHEN n % 3 = 0 THEN NULL ELSE 'n' END FROM s"
            ),
            &tempdb(10),
        )
        .await
        .unwrap();
    let target = table_ref(&table);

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
        .execute_query(&format!("DROP TABLE [dbo].[{table}]"), &tempdb(10))
        .await
        .unwrap();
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
        ..tempdb(100)
    }
}

async fn visible_rows(driver: &MssqlDriver, table: &str) -> usize {
    let sql = format!("SELECT id FROM dbo.{table} WITH (READPAST)");
    let sets = driver.execute_query(&sql, &tempdb(100)).await.unwrap();
    sets[0].rows.len()
}

async fn insert_in(driver: &MssqlDriver, id: &str, table: &str, value: u32) {
    driver
        .execute_query(
            &format!("INSERT INTO dbo.{table} VALUES ({value})"),
            &tx_options(id, &CancellationToken::new()),
        )
        .await
        .unwrap();
}

async fn make_table(driver: &MssqlDriver) -> String {
    let table = unique_name("tx");
    driver
        .execute_query(
            &format!("CREATE TABLE dbo.{table} (id INT PRIMARY KEY)"),
            &tempdb(10),
        )
        .await
        .unwrap();
    table
}

async fn drop_table(driver: &MssqlDriver, table: &str) {
    driver
        .execute_query(&format!("DROP TABLE dbo.{table}"), &tempdb(10))
        .await
        .unwrap();
}

#[tokio::test]
async fn manual_transaction_is_isolated_until_commit_and_rollback_discards() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config.clone()).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(Some("tempdb")).await.unwrap();
    insert_in(&driver, &id, &table, 1).await;
    assert_eq!(driver.session_info(&id).unwrap().statements, 1);
    assert_eq!(visible_rows(&driver, &table).await, 0);
    driver.end_session(&id, true).await.unwrap();
    assert!(driver.session_info(&id).is_none());
    assert_eq!(visible_rows(&driver, &table).await, 1);
    let id = driver.begin_session(Some("tempdb")).await.unwrap();
    insert_in(&driver, &id, &table, 2).await;
    driver.end_session(&id, false).await.unwrap();
    assert_eq!(visible_rows(&driver, &table).await, 1);
    let ended = driver
        .execute_query("SELECT 1", &tx_options(&id, &CancellationToken::new()))
        .await;
    assert!(matches!(ended, Err(AppError::Query(_))));
    drop_table(&driver, &table).await;
    driver.close().await;
}

#[tokio::test]
async fn cancel_inside_transaction_then_rollback_leaves_connection_usable() {
    let Some(config) = env_config() else { return };
    let driver = Arc::new(MssqlDriver::new(config.clone()).unwrap());
    let table = make_table(&driver).await;
    let id = driver.begin_session(Some("tempdb")).await.unwrap();
    insert_in(&driver, &id, &table, 1).await;
    let token = CancellationToken::new();
    let opts = tx_options(&id, &token);
    let runner = Arc::clone(&driver);
    let handle = tokio::spawn(async move {
        runner
            .execute_query("WAITFOR DELAY '00:00:30'", &opts)
            .await
    });
    tokio::time::sleep(Duration::from_millis(700)).await;
    token.cancel();
    assert!(matches!(handle.await.unwrap(), Err(AppError::Cancelled(_))));
    assert!(driver.session_info(&id).is_none());
    driver.end_session(&id, false).await.ok();
    assert!(driver.session_info(&id).is_none());
    assert_eq!(visible_rows(&driver, &table).await, 0);
    let again = driver.begin_session(Some("tempdb")).await.unwrap();
    insert_in(&driver, &again, &table, 5).await;
    driver.end_session(&again, true).await.unwrap();
    assert_eq!(visible_rows(&driver, &table).await, 1);
    drop_table(&driver, &table).await;
    driver.close().await;
}

#[tokio::test]
async fn closing_the_driver_rolls_back_open_transactions() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config.clone()).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(Some("tempdb")).await.unwrap();
    insert_in(&driver, &id, &table, 1).await;
    driver.close().await;
    assert!(driver.session_info(&id).is_none());
    let fresh = MssqlDriver::new(config.clone()).unwrap();
    assert_eq!(visible_rows(&fresh, &table).await, 0);
    drop_table(&fresh, &table).await;
    fresh.close().await;
}

#[tokio::test]
async fn xact_abort_error_closes_the_session() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(Some("tempdb")).await.unwrap();
    insert_in(&driver, &id, &table, 1).await;
    let failed = driver
        .execute_query(
            &format!("SET XACT_ABORT ON; INSERT INTO dbo.{table} VALUES (1)"),
            &tx_options(&id, &CancellationToken::new()),
        )
        .await;
    assert!(failed.is_err());
    assert!(driver.session_info(&id).is_none());
    let refused = driver
        .execute_query("SELECT 1", &tx_options(&id, &CancellationToken::new()))
        .await;
    assert!(refused.is_err());
    assert_eq!(visible_rows(&driver, &table).await, 0);
    drop_table(&driver, &table).await;
    driver.close().await;
}

#[tokio::test]
async fn typed_transaction_control_is_rejected_and_nothing_runs() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(Some("tempdb")).await.unwrap();
    for sql in [
        "COMMIT",
        "ROLLBACK TRAN",
        "BEGIN TRAN",
        "COMMIT TRANSACTION",
    ] {
        let batch = format!("INSERT INTO dbo.{table} VALUES (9)\n{sql}");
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
    assert_eq!(visible_rows(&driver, &table).await, 0);
    drop_table(&driver, &table).await;
    driver.close().await;
}

#[tokio::test]
async fn save_tran_and_rollback_to_it_keep_the_transaction() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(Some("tempdb")).await.unwrap();
    let run = |sql: String| {
        let opts = tx_options(&id, &CancellationToken::new());
        let driver = &driver;
        async move { driver.execute_query(&sql, &opts).await }
    };
    run(format!("INSERT INTO dbo.{table} VALUES (1)"))
        .await
        .unwrap();
    run("SAVE TRAN s1".to_owned()).await.unwrap();
    assert!(
        run(format!("INSERT INTO dbo.{table} VALUES (1)"))
            .await
            .is_err()
    );
    assert!(driver.session_info(&id).is_some());
    run("ROLLBACK TRAN s1".to_owned()).await.unwrap();
    run(format!("INSERT INTO dbo.{table} VALUES (2)"))
        .await
        .unwrap();
    driver.end_session(&id, true).await.unwrap();
    assert_eq!(visible_rows(&driver, &table).await, 2);
    drop_table(&driver, &table).await;
    driver.close().await;
}

#[tokio::test]
async fn edit_change_sets_apply_atomically() {
    let Some(config) = env_config() else { return };
    let driver = MssqlDriver::new(config).unwrap();
    for (suffix, pk) in [("with_pk", " PRIMARY KEY"), ("no_pk", "")] {
        let table = unique_name(&format!("tabula_edit_{suffix}"));
        let target = edit_common::Target {
            driver: &driver,
            object: ObjectRef {
                database: "tempdb".to_owned(),
                schema: Some("dbo".to_owned()),
                name: table.clone(),
            },
            qualified: format!("[tempdb].[dbo].[{table}]"),
            create_sql: format!(
                "CREATE TABLE [dbo].[{table}] (id int NOT NULL{pk}, name nvarchar(50) NULL, n int NULL)"
            ),
            drop_sql: format!("DROP TABLE [dbo].[{table}]"),
        };
        if pk.is_empty() {
            edit_common::no_key_rejected(&target).await;
        } else {
            edit_common::sql_scenario(&target).await;
        }
    }
}

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use tabula_lib::db::driver::DatabaseDriver;
use tabula_lib::db::postgres::PostgresDriver;
use tabula_lib::db::rowquery::{FilterOp, RowFilter, RowQuery, SortKey};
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

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn env_config() -> Option<ConnectionConfig> {
    let url = std::env::var("TABULA_PG_URL").ok()?;
    let rest = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))?;
    let (credentials, location) = rest.rsplit_once('@')?;
    let (username, password) = credentials.split_once(':').unwrap_or((credentials, ""));
    let (authority, database) = location.split_once('/').unwrap_or((location, ""));
    let (host, port) = authority.split_once(':').unwrap_or((authority, "5432"));
    Some(ConnectionConfig {
        id: "pg-it".to_owned(),
        name: "postgres integration".to_owned(),
        engine: Engine::Postgres,
        host: host.to_owned(),
        port: port.parse().ok()?,
        username: username.to_owned(),
        password: Some(password.to_owned()).filter(|p| !p.is_empty()),
        database: Some(database.to_owned()).filter(|d| !d.is_empty()),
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
    })
}

fn unique(prefix: &str) -> String {
    let counter = COUNTER.fetch_add(1, Ordering::SeqCst);
    format!("{prefix}_{}_{counter}", std::process::id())
}

fn options(max_rows: usize) -> QueryOptions {
    QueryOptions {
        max_rows,
        ..QueryOptions::default()
    }
}

fn table_ref(database: &str, schema: &str, name: &str) -> ObjectRef {
    ObjectRef {
        database: database.to_owned(),
        schema: Some(schema.to_owned()),
        name: name.to_owned(),
    }
}

fn database_of(config: &ConnectionConfig) -> String {
    config
        .database
        .clone()
        .unwrap_or_else(|| "postgres".to_owned())
}

#[tokio::test]
async fn test_connection_returns_server_info() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let info = driver.test_connection().await.unwrap();
    assert_eq!(info.product, "PostgreSQL");
    assert!(info.version.contains('.'), "version: {}", info.version);
}

#[tokio::test]
async fn wrong_password_is_a_connection_error() {
    let Some(mut config) = env_config() else {
        return;
    };
    let wrong = "definitely-not-the-password";
    config.password = Some(wrong.to_owned());
    let driver = PostgresDriver::new(&config).unwrap();
    let error = driver.test_connection().await.unwrap_err();
    assert!(matches!(error, AppError::Connection(_)), "{error:?}");
    assert!(!error.to_string().contains(wrong));
}

#[tokio::test]
async fn databases_flag_postgres_as_system_and_hide_templates() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let databases = driver.get_databases().await.unwrap();
    let postgres = databases.iter().find(|db| db.name == "postgres").unwrap();
    assert!(postgres.is_system);
    assert!(databases.iter().all(|db| !db.name.starts_with("template")));
    let own = databases
        .iter()
        .find(|db| db.name == database_of(&config))
        .unwrap();
    assert!(!own.is_system || own.name == "postgres");
}

#[tokio::test]
async fn explorer_lists_schema_qualified_objects_and_columns() {
    let Some(config) = env_config() else { return };
    let database = database_of(&config);
    let driver = PostgresDriver::new(&config).unwrap();
    let schema = unique("tabula_meta");
    driver
        .execute_query(
            &format!(
                "CREATE SCHEMA \"{schema}\"; \
                 CREATE TABLE \"{schema}\".accounts (id int NOT NULL, tenant bigint NOT NULL, \
                    label varchar(50), amount numeric(10,2), seen timestamptz, ref_id uuid, \
                    PRIMARY KEY (tenant, id)); \
                 CREATE VIEW \"{schema}\".account_labels AS SELECT id, label FROM \"{schema}\".accounts; \
                 CREATE FUNCTION \"{schema}\".double_it(x int) RETURNS int LANGUAGE sql AS 'SELECT x * 2'; \
                 CREATE PROCEDURE \"{schema}\".noop() LANGUAGE sql AS 'SELECT 1'"
            ),
            &options(10),
        )
        .await
        .unwrap();
    let objects = driver.get_tables(&database).await;
    let columns = driver
        .get_columns(&table_ref(&database, &schema, "accounts"))
        .await;
    let missing = driver
        .get_columns(&table_ref(&database, &schema, "no_such_table"))
        .await;
    driver
        .execute_query(&format!("DROP SCHEMA \"{schema}\" CASCADE"), &options(10))
        .await
        .unwrap();

    let objects = objects.unwrap();
    let in_schema: Vec<_> = objects
        .iter()
        .filter(|o| o.id.schema.as_deref() == Some(schema.as_str()))
        .collect();
    let kind_of = |name: &str| in_schema.iter().find(|o| o.id.name == name).unwrap().kind;
    assert_eq!(kind_of("accounts"), ObjectKind::Table);
    assert_eq!(kind_of("account_labels"), ObjectKind::View);
    assert_eq!(kind_of("double_it"), ObjectKind::Function);
    assert_eq!(kind_of("noop"), ObjectKind::Procedure);
    assert!(objects.iter().all(|o| !matches!(
        o.id.schema.as_deref(),
        Some("pg_catalog" | "information_schema")
    )));

    let columns = columns.unwrap();
    let by_name = |name: &str| columns.iter().find(|c| c.name == name).unwrap();
    assert_eq!(columns[0].name, "id");
    assert!(by_name("id").primary_key && by_name("tenant").primary_key);
    assert!(!by_name("label").primary_key);
    assert!(!by_name("id").nullable && by_name("label").nullable);
    assert_eq!(by_name("label").data_type, "character varying(50)");
    assert_eq!(by_name("amount").data_type, "numeric(10,2)");
    assert_eq!(by_name("amount").kind, ColumnKind::Decimal);
    assert_eq!(by_name("seen").kind, ColumnKind::DateTimeTz);
    assert_eq!(by_name("ref_id").kind, ColumnKind::Uuid);
    assert_eq!(by_name("tenant").kind, ColumnKind::Integer);
    assert!(matches!(missing, Err(AppError::NotFound(_))));
}

#[tokio::test]
async fn multi_statement_batch_yields_result_sets_and_affected_rows() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let table = unique("tabula_batch");
    let sets = driver
        .execute_query(
            &format!(
                "CREATE TABLE {table} (id int PRIMARY KEY, note text); \
                 INSERT INTO {table} VALUES (1, 'a;b'), (2, NULL), (3, 'c'); \
                 SELECT id, note FROM {table} ORDER BY id; \
                 UPDATE {table} SET note = 'z' WHERE id > 1; \
                 SELECT count(*) AS n FROM {table}; \
                 DROP TABLE {table}"
            ),
            &options(100),
        )
        .await
        .unwrap();
    assert_eq!(sets.len(), 6);
    assert_eq!(sets[1].rows_affected, Some(3));
    assert_eq!(sets[2].columns.len(), 2);
    assert_eq!(sets[2].rows.len(), 3);
    assert_eq!(sets[2].rows[0][1], Value::Text("a;b".to_owned()));
    assert_eq!(sets[2].rows[1][1], Value::Null);
    assert_eq!(sets[3].rows_affected, Some(2));
    assert_eq!(sets[4].columns[0].name, "n");
    assert_eq!(sets[4].rows[0][0], Value::Int(3));
}

#[tokio::test]
async fn syntax_error_is_a_query_error_and_connection_stays_usable() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let error = driver
        .execute_query("SELEC 1", &options(10))
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Query(_)), "{error:?}");
    let sets = driver
        .execute_query("SELECT 1", &options(10))
        .await
        .unwrap();
    assert_eq!(sets[0].rows[0][0], Value::Int(1));
}

#[tokio::test]
async fn converts_every_listed_type() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let sets = driver
        .execute_query(
            "SELECT 7::int2, 42::int4, 9223372036854775807::int8, \
             12345678901234567890.0001::numeric, true, false, 1.5::float4, 2.5::float8, \
             'héllo'::text, 'abc'::varchar, '\\xdead01'::bytea, \
             '00000000-0000-0000-0000-000000000001'::uuid, \
             '{\"a\": [1, 2]}'::json, '{\"a\": [1, 2]}'::jsonb, \
             DATE '2024-02-29', TIME '13:05:09', TIMESTAMP '2024-02-29 13:05:09.00012', \
             TIMESTAMPTZ '2024-02-29 13:05:09+02', ARRAY[1, 2, 3], ARRAY['a', 'b'], NULL::int",
            &options(10),
        )
        .await
        .unwrap();
    let row = &sets[0].rows[0];
    assert_eq!(row[0], Value::Int(7));
    assert_eq!(row[1], Value::Int(42));
    assert_eq!(row[2], Value::Int(i64::MAX));
    assert_eq!(
        row[3],
        Value::Decimal("12345678901234567890.0001".parse().unwrap())
    );
    assert_eq!(row[4], Value::Bool(true));
    assert_eq!(row[5], Value::Bool(false));
    assert_eq!(row[6], Value::Float(1.5));
    assert_eq!(row[7], Value::Float(2.5));
    assert_eq!(row[8], Value::Text("héllo".to_owned()));
    assert_eq!(row[9], Value::Text("abc".to_owned()));
    assert_eq!(row[10], Value::Bytes(vec![0xde, 0xad, 0x01]));
    assert!(matches!(row[11], Value::Uuid(_)));
    assert!(matches!(&row[12], Value::Text(text) if text.contains("\"a\"")));
    assert!(matches!(&row[13], Value::Text(text) if text.contains("\"a\"")));
    assert!(matches!(row[14], Value::Date(_)));
    assert!(matches!(row[15], Value::Time(_)));
    assert!(matches!(row[16], Value::DateTime(_)));
    assert!(matches!(row[17], Value::DateTimeTz(_)));
    assert_eq!(row[18], Value::Text("{1,2,3}".to_owned()));
    assert_eq!(row[19], Value::Text("{a,b}".to_owned()));
    assert_eq!(row[20], Value::Null);

    let json = serde_json::to_value(row).unwrap();
    assert_eq!(json[2], serde_json::json!("9223372036854775807"));
    assert_eq!(json[3], serde_json::json!("12345678901234567890.0001"));
    assert_eq!(json[10], serde_json::json!("0xDEAD01"));
    assert_eq!(json[14], serde_json::json!("2024-02-29"));

    let kinds: Vec<ColumnKind> = sets[0].columns.iter().map(|c| c.kind).collect();
    assert_eq!(kinds[0], ColumnKind::Integer);
    assert_eq!(kinds[3], ColumnKind::Decimal);
    assert_eq!(kinds[4], ColumnKind::Bool);
    assert_eq!(kinds[10], ColumnKind::Binary);
    assert_eq!(kinds[12], ColumnKind::Json);
    assert_eq!(kinds[17], ColumnKind::DateTimeTz);
    assert_eq!(kinds[18], ColumnKind::Other);
    assert_eq!(sets[0].columns[18].data_type, "int4[]");
}

#[tokio::test]
async fn cancel_stops_pg_sleep_within_two_seconds_and_next_query_works() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    driver.test_connection().await.unwrap();
    let token = CancellationToken::new();
    let canceller = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        canceller.cancel();
    });
    let started = Instant::now();
    let error = driver
        .execute_query(
            "SELECT pg_sleep(30)",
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
        started.elapsed() < Duration::from_secs(2),
        "cancel took {:?}",
        started.elapsed()
    );
    let sets = driver
        .execute_query("SELECT 1", &options(10))
        .await
        .unwrap();
    assert_eq!(sets[0].rows[0][0], Value::Int(1));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let leftovers = driver
        .execute_query(
            "SELECT count(*) FROM pg_stat_activity WHERE query LIKE 'SELECT pg_sleep(30)%' \
             AND state = 'active' AND pid <> pg_backend_pid()",
            &options(10),
        )
        .await
        .unwrap();
    assert_eq!(leftovers[0].rows[0][0], Value::Int(0));
}

#[tokio::test]
async fn pre_cancelled_token_does_not_run() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let token = CancellationToken::new();
    token.cancel();
    let error = driver
        .execute_query(
            "SELECT 1",
            &QueryOptions {
                max_rows: 10,
                cancel: token,
                ..QueryOptions::default()
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Cancelled(_)));
}

#[tokio::test]
async fn fetch_rows_pages_with_has_more() {
    let Some(config) = env_config() else { return };
    let database = database_of(&config);
    let driver = PostgresDriver::new(&config).unwrap();
    let schema = unique("tabula_page");
    driver
        .execute_query(
            &format!(
                "CREATE SCHEMA \"{schema}\"; \
                 CREATE TABLE \"{schema}\".\"we\"\"ird\" AS SELECT g AS id FROM generate_series(1, 25) g"
            ),
            &options(10),
        )
        .await
        .unwrap();
    let object = ObjectRef {
        database,
        schema: Some(schema.clone()),
        name: "we\"ird".to_owned(),
    };
    let first = driver
        .fetch_rows(
            &object,
            Page {
                offset: 0,
                limit: 10,
            },
            &RowQuery::default(),
        )
        .await;
    let last = driver
        .fetch_rows(
            &object,
            Page {
                offset: 20,
                limit: 10,
            },
            &RowQuery::default(),
        )
        .await;
    driver
        .execute_query(&format!("DROP SCHEMA \"{schema}\" CASCADE"), &options(10))
        .await
        .unwrap();
    let first = first.unwrap();
    assert_eq!(first.rows.len(), 10);
    assert!(first.has_more);
    let last = last.unwrap();
    assert_eq!(last.rows.len(), 5);
    assert!(!last.has_more);
    assert_eq!(last.rows[0][0], Value::Int(21));
}

#[tokio::test]
async fn search_escapes_wildcards_and_ranks_exact_matches() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let schema = unique("tabula_search");
    driver
        .execute_query(
            &format!(
                "CREATE SCHEMA \"{schema}\"; \
                 CREATE TABLE \"{schema}\".zq_orders (a int); \
                 CREATE TABLE \"{schema}\".zq_orders_items (a int); \
                 CREATE TABLE \"{schema}\".\"ZQ_ordersXitems\" (a int); \
                 CREATE VIEW \"{schema}\".zq_orders_view AS SELECT 1 AS a; \
                 CREATE FUNCTION \"{schema}\".zq_orders_fn() RETURNS int LANGUAGE sql AS 'SELECT 1'"
            ),
            &options(10),
        )
        .await
        .unwrap();
    let found = driver.search_objects("ZQ_ORDERS", 20).await;
    let underscore = driver.search_objects("zq_orders_", 20).await;
    let wildcard = driver.search_objects("zq%orders", 20).await;
    let limited = driver.search_objects("zq_orders", 2).await;
    driver
        .execute_query(&format!("DROP SCHEMA \"{schema}\" CASCADE"), &options(10))
        .await
        .unwrap();

    let found = found.unwrap();
    assert_eq!(found[0].id.name, "zq_orders");
    assert_eq!(found[0].id.schema.as_deref(), Some(schema.as_str()));
    assert_eq!(found.len(), 5);
    let names: Vec<String> = underscore.unwrap().into_iter().map(|o| o.id.name).collect();
    assert!(names.contains(&"zq_orders_items".to_owned()));
    assert!(names.contains(&"zq_orders_fn".to_owned()));
    assert!(!names.contains(&"ZQ_ordersXitems".to_owned()));
    assert!(wildcard.unwrap().is_empty());
    assert_eq!(limited.unwrap().len(), 2);
}

#[tokio::test]
async fn other_database_gets_its_own_pool() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let sets = driver
        .execute_query(
            "SELECT current_database()",
            &QueryOptions {
                database: Some("postgres".to_owned()),
                max_rows: 10,
                ..QueryOptions::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(sets[0].rows[0][0], Value::Text("postgres".to_owned()));
    let default = driver
        .execute_query("SELECT current_database()", &options(10))
        .await
        .unwrap();
    assert_eq!(default[0].rows[0][0], Value::Text(database_of(&config)));
    assert!(driver.get_tables("postgres").await.is_ok());
}

#[tokio::test]
async fn guard_uses_the_postgres_dialect() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let warnings = guard::analyze("DELETE FROM users", driver.dialect(), false);
    assert!(
        warnings
            .iter()
            .any(|w| w.kind == GuardKind::DeleteWithoutWhere),
        "{warnings:?}"
    );
}

#[tokio::test]
async fn guard_dialect_does_not_need_a_server() {
    let mut config = env_config().unwrap_or_else(|| ConnectionConfig {
        id: "pg".to_owned(),
        name: "pg".to_owned(),
        engine: Engine::Postgres,
        host: "127.0.0.1".to_owned(),
        port: 1,
        username: "postgres".to_owned(),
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
    });
    config.port = 1;
    let driver = PostgresDriver::new(&config).unwrap();
    let warnings = guard::analyze(
        "DELETE FROM \"users\" RETURNING id; UPDATE t SET a = 1",
        driver.dialect(),
        false,
    );
    let kinds: Vec<GuardKind> = warnings.iter().map(|w| w.kind).collect();
    assert!(kinds.contains(&GuardKind::DeleteWithoutWhere), "{kinds:?}");
    assert!(kinds.contains(&GuardKind::UpdateWithoutWhere), "{kinds:?}");
    let refused = driver.test_connection().await.unwrap_err();
    assert!(matches!(refused, AppError::Connection(_)), "{refused:?}");
}

#[tokio::test]
async fn huge_result_is_capped_at_max_rows_with_has_more() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let started = Instant::now();
    let sets = driver
        .execute_query("SELECT * FROM generate_series(1, 2000000)", &options(1000))
        .await
        .unwrap();
    assert_eq!(sets[0].rows.len(), 1000);
    assert!(sets[0].has_more);
    assert!(started.elapsed() < Duration::from_secs(10));
    let sets = driver
        .execute_query("SELECT 1", &options(1000))
        .await
        .unwrap();
    assert_eq!(sets[0].rows[0][0], Value::Int(1));
}

#[tokio::test]
async fn cancel_works_while_draining_a_huge_result() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let token = CancellationToken::new();
    let canceller = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        canceller.cancel();
    });
    let started = Instant::now();
    let error = driver
        .execute_query(
            "SELECT * FROM generate_series(1, 2000000000)",
            &QueryOptions {
                max_rows: 10,
                cancel: token,
                ..QueryOptions::default()
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Cancelled(_)), "{error:?}");
    assert!(started.elapsed() < Duration::from_secs(2));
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

async fn run_ddl(driver: &PostgresDriver, sql: &str) {
    driver.execute_query(sql, &options(10)).await.unwrap();
}

#[tokio::test]
async fn structure_reports_columns_indexes_foreign_keys_and_ddl() {
    let Some(config) = env_config() else { return };
    let database = database_of(&config);
    let driver = PostgresDriver::new(&config).unwrap();
    let drops = [
        "DROP VIEW IF EXISTS public.tabula_struct_view",
        "DROP TABLE IF EXISTS public.tabula_struct_child",
        "DROP TABLE IF EXISTS public.tabula_struct_parent",
    ];
    for sql in drops {
        run_ddl(&driver, sql).await;
    }
    run_ddl(
        &driver,
        "CREATE TABLE public.tabula_struct_parent (id int NOT NULL, tenant int NOT NULL, \
         PRIMARY KEY (tenant, id))",
    )
    .await;
    run_ddl(
        &driver,
        "CREATE TABLE public.tabula_struct_child (tenant int NOT NULL, seq int NOT NULL, \
         parent_id int NOT NULL, code varchar(20) NOT NULL DEFAULT 'x', \
         PRIMARY KEY (tenant, seq), \
         CONSTRAINT tabula_struct_child_fk FOREIGN KEY (tenant, parent_id) \
         REFERENCES public.tabula_struct_parent (tenant, id) ON DELETE CASCADE)",
    )
    .await;
    run_ddl(
        &driver,
        "CREATE UNIQUE INDEX tabula_struct_child_code ON public.tabula_struct_child (code)",
    )
    .await;
    run_ddl(
        &driver,
        "CREATE VIEW public.tabula_struct_view AS \
         SELECT tenant, code FROM public.tabula_struct_child",
    )
    .await;
    let child = driver
        .get_structure(&table_ref(&database, "public", "tabula_struct_child"))
        .await;
    let view = driver
        .get_structure(&table_ref(&database, "public", "tabula_struct_view"))
        .await;
    for sql in drops {
        run_ddl(&driver, sql).await;
    }
    let child = child.unwrap();
    assert_child_structure(&child, "tabula_struct_child", "tabula_struct_parent");
    assert_view_structure(&view.unwrap(), "tabula_struct_view");
    let ddl = child.ddl.as_deref().unwrap();
    assert!(ddl.contains("DEFAULT 'x'::character varying"), "{ddl}");
    assert!(ddl.contains("CREATE UNIQUE INDEX"), "{ddl}");
}

#[tokio::test]
async fn filter_sort_page_and_count_on_a_seeded_table() {
    let Some(config) = env_config() else { return };
    let database = database_of(&config);
    let driver = PostgresDriver::new(&config).unwrap();
    let schema = unique("tabula_filter");
    driver
        .execute_query(
            &format!(
                "CREATE SCHEMA \"{schema}\"; \
                 CREATE TABLE \"{schema}\".items AS SELECT g AS id, 'item' || g AS name, g % 5 AS score, \
                 CASE WHEN g % 3 = 0 THEN NULL ELSE 'n' END AS note FROM generate_series(1, 30) g"
            ),
            &options(10),
        )
        .await
        .unwrap();
    let target = table_ref(&database, &schema, "items");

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
        .execute_query(&format!("DROP SCHEMA \"{schema}\" CASCADE"), &options(10))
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
        ..options(100)
    }
}

async fn visible_rows(driver: &PostgresDriver, table: &str) -> usize {
    let sql = format!("SELECT id FROM {table}");
    let sets = driver.execute_query(&sql, &options(100)).await.unwrap();
    sets[0].rows.len()
}

async fn insert_in(driver: &PostgresDriver, id: &str, table: &str, value: u32) {
    driver
        .execute_query(
            &format!("INSERT INTO {table} VALUES ({value})"),
            &tx_options(id, &CancellationToken::new()),
        )
        .await
        .unwrap();
}

async fn make_table(driver: &PostgresDriver) -> String {
    let table = unique("tx");
    driver
        .execute_query(
            &format!("CREATE TABLE {table} (id INT PRIMARY KEY)"),
            &options(10),
        )
        .await
        .unwrap();
    table
}

async fn drop_table(driver: &PostgresDriver, table: &str) {
    driver
        .execute_query(&format!("DROP TABLE {table}"), &options(10))
        .await
        .unwrap();
}

#[tokio::test]
async fn manual_transaction_is_isolated_until_commit_and_rollback_discards() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &id, &table, 1).await;
    assert_eq!(driver.session_info(&id).unwrap().statements, 1);
    assert_eq!(visible_rows(&driver, &table).await, 0);
    driver.end_session(&id, true).await.unwrap();
    assert!(driver.session_info(&id).is_none());
    assert_eq!(visible_rows(&driver, &table).await, 1);
    let id = driver.begin_session(None).await.unwrap();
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
    let driver = Arc::new(PostgresDriver::new(&config).unwrap());
    let table = make_table(&driver).await;
    let id = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &id, &table, 1).await;
    let token = CancellationToken::new();
    let opts = tx_options(&id, &token);
    let runner = Arc::clone(&driver);
    let handle =
        tokio::spawn(async move { runner.execute_query("SELECT pg_sleep(31)", &opts).await });
    tokio::time::sleep(Duration::from_millis(700)).await;
    token.cancel();
    assert!(matches!(handle.await.unwrap(), Err(AppError::Cancelled(_))));
    assert_eq!(
        driver.session_info(&id).unwrap().state,
        tabula_lib::db::types::TransactionState::Aborted
    );
    driver.end_session(&id, false).await.ok();
    assert!(driver.session_info(&id).is_none());
    assert_eq!(visible_rows(&driver, &table).await, 0);
    let again = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &again, &table, 5).await;
    driver.end_session(&again, true).await.unwrap();
    assert_eq!(visible_rows(&driver, &table).await, 1);
    drop_table(&driver, &table).await;
    driver.close().await;
}

#[tokio::test]
async fn closing_the_driver_rolls_back_open_transactions() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &id, &table, 1).await;
    driver.close().await;
    assert!(driver.session_info(&id).is_none());
    let fresh = PostgresDriver::new(&config).unwrap();
    assert_eq!(visible_rows(&fresh, &table).await, 0);
    drop_table(&fresh, &table).await;
    fresh.close().await;
}

#[tokio::test]
async fn failed_statement_aborts_the_transaction_until_rollback() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(None).await.unwrap();
    insert_in(&driver, &id, &table, 1).await;
    let failed = driver
        .execute_query("SELEC 1", &tx_options(&id, &CancellationToken::new()))
        .await;
    assert!(matches!(failed, Err(AppError::Query(_))));
    assert_eq!(
        driver.session_info(&id).unwrap().state,
        tabula_lib::db::types::TransactionState::Aborted
    );
    let blocked = driver
        .execute_query("SELECT 1", &tx_options(&id, &CancellationToken::new()))
        .await;
    assert!(matches!(blocked, Err(AppError::Query(_))));
    driver.end_session(&id, false).await.unwrap();
    assert_eq!(visible_rows(&driver, &table).await, 0);
    drop_table(&driver, &table).await;
    driver.close().await;
}

#[tokio::test]
async fn typed_transaction_control_is_rejected_and_nothing_runs() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(None).await.unwrap();
    for sql in ["COMMIT", "ROLLBACK", "BEGIN", "END"] {
        let batch = format!("INSERT INTO {table} VALUES (9); {sql}");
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
async fn rollback_to_savepoint_recovers_an_aborted_transaction() {
    let Some(config) = env_config() else { return };
    let driver = PostgresDriver::new(&config).unwrap();
    let table = make_table(&driver).await;
    let id = driver.begin_session(None).await.unwrap();
    let run = |sql: String| {
        let opts = tx_options(&id, &CancellationToken::new());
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
    assert_eq!(
        driver.session_info(&id).unwrap().state,
        tabula_lib::db::types::TransactionState::Aborted
    );
    run("ROLLBACK TO SAVEPOINT s1".to_owned()).await.unwrap();
    assert_eq!(
        driver.session_info(&id).unwrap().state,
        tabula_lib::db::types::TransactionState::Open
    );
    run(format!("INSERT INTO {table} VALUES (2)"))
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
    let database = config.database.clone().unwrap();
    let driver = PostgresDriver::new(&config).unwrap();
    for (suffix, pk) in [("with_pk", " PRIMARY KEY"), ("no_pk", "")] {
        let table = unique(&format!("tabula_edit_{suffix}"));
        let target = edit_common::Target {
            driver: &driver,
            object: table_ref(&database, "public", &table),
            qualified: format!("\"public\".\"{table}\""),
            create_sql: format!(
                "CREATE TABLE \"public\".\"{table}\" (id INT NOT NULL{pk}, name VARCHAR(50), n INT)"
            ),
            drop_sql: format!("DROP TABLE \"public\".\"{table}\""),
        };
        if pk.is_empty() {
            edit_common::no_key_rejected(&target).await;
        } else {
            edit_common::sql_scenario(&target).await;
        }
    }
}

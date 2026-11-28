use serde_json::{Value as Json, json};
use tabula_lib::commands::edit::apply_guarded;
use tabula_lib::db::driver::DatabaseDriver;
use tabula_lib::db::edit::ChangeSet;
use tabula_lib::db::rowquery::{RowQuery, SortKey};
use tabula_lib::db::types::{ObjectRef, Page, QueryOptions};
use tabula_lib::error::AppError;

pub struct Target<'a> {
    pub driver: &'a dyn DatabaseDriver,
    pub object: ObjectRef,
    pub qualified: String,
    pub create_sql: String,
    pub drop_sql: String,
}

fn options(target: &Target<'_>) -> QueryOptions {
    QueryOptions {
        database: Some(target.object.database.clone()),
        max_rows: 1000,
        ..QueryOptions::default()
    }
}

async fn exec(target: &Target<'_>, sql: &str) {
    target
        .driver
        .execute_query(sql, &options(target))
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
}

async fn rows(target: &Target<'_>) -> Json {
    let query = RowQuery {
        sort: vec![SortKey {
            column: "id".to_owned(),
            descending: false,
        }],
        ..RowQuery::default()
    };
    let page = Page {
        offset: 0,
        limit: 100,
    };
    let set = target
        .driver
        .fetch_rows(&target.object, page, &query)
        .await
        .unwrap();
    serde_json::to_value(&set.rows).unwrap()
}

#[allow(clippy::needless_pass_by_value)]
fn change_set(target: &Target<'_>, key: &[&str], changes: Json) -> ChangeSet {
    serde_json::from_value(json!({
        "object": {
            "database": target.object.database,
            "schema": target.object.schema,
            "name": target.object.name,
        },
        "keyColumns": key,
        "changes": changes,
    }))
    .unwrap()
}

fn key(id: i64) -> Json {
    json!([{"column": "id", "value": id}])
}

pub async fn sql_scenario(target: &Target<'_>) {
    exec(target, &target.create_sql).await;
    exec(
        target,
        &format!(
            "INSERT INTO {} (id, name, n) VALUES (1, 'a', 10), (2, 'b', 20), (3, 'c', 30)",
            target.qualified
        ),
    )
    .await;
    run_scenario(target).await;
    exec(target, &target.drop_sql).await;
}

async fn run_scenario(target: &Target<'_>) {
    let good = change_set(
        target,
        &["id"],
        json!([
            {"kind": "update", "key": key(1), "set": [{"column": "name", "value": "O'Re\\illy"}]},
            {"kind": "update", "key": key(2), "set": [{"column": "n", "value": 99}, {"column": "name", "value": null}]},
            {"kind": "insert", "values": [{"column": "id", "value": 4}, {"column": "name", "value": "d"}, {"column": "n", "value": "40"}]},
            {"kind": "delete", "key": key(3)},
        ]),
    );
    let preview = target.driver.preview_changes(&good).await.unwrap();
    assert_eq!(preview.len(), 4);
    assert!(preview[0].starts_with("UPDATE "), "{preview:?}");
    assert!(preview[3].starts_with("DELETE FROM "), "{preview:?}");

    let denied = apply_guarded(target.driver, &good, true, false)
        .await
        .unwrap_err();
    assert!(matches!(denied, AppError::Guard(_)), "{denied:?}");
    assert_eq!(
        rows(target).await,
        json!([[1, "a", 10], [2, "b", 20], [3, "c", 30]])
    );

    let applied = apply_guarded(target.driver, &good, true, true)
        .await
        .unwrap();
    assert_eq!(applied.applied, 4);
    assert_eq!(
        rows(target).await,
        json!([[1, "O'Re\\illy", 10], [2, null, 99], [4, "d", 40]])
    );

    let before = rows(target).await;
    let stale = change_set(
        target,
        &["id"],
        json!([
            {"kind": "insert", "values": [{"column": "id", "value": 5}, {"column": "name", "value": "e"}, {"column": "n", "value": 50}]},
            {"kind": "update", "key": key(1), "set": [{"column": "n", "value": 11}]},
            {"kind": "update", "key": key(2), "set": [{"column": "name", "value": "zz"}]},
        ]),
    );
    exec(
        target,
        &format!("DELETE FROM {} WHERE id = 2", target.qualified),
    )
    .await;
    let error = apply_guarded(target.driver, &stale, false, false)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("Row 3"), "{error}");
    assert!(error.to_string().contains("nothing was applied"), "{error}");
    let after = rows(target).await;
    assert_eq!(after, json!([[1, "O'Re\\illy", 10], [4, "d", 40]]));
    assert_ne!(before, after);

    let wrong_key = change_set(
        target,
        &["name"],
        json!([{"kind": "delete", "key": [{"column": "name", "value": "d"}]}]),
    );
    assert!(target.driver.preview_changes(&wrong_key).await.is_err());
    assert!(
        apply_guarded(target.driver, &wrong_key, false, false)
            .await
            .is_err()
    );
    assert_eq!(after, rows(target).await);

    let failing = change_set(
        target,
        &["id"],
        json!([
            {"kind": "delete", "key": key(4)},
            {"kind": "insert", "values": [{"column": "id", "value": 1}]},
        ]),
    );
    assert!(
        apply_guarded(target.driver, &failing, false, false)
            .await
            .is_err()
    );
    assert_eq!(after, rows(target).await);
}

pub async fn no_key_rejected(target: &Target<'_>) {
    exec(target, &target.create_sql).await;
    let changes = change_set(target, &["id"], json!([{"kind": "delete", "key": key(1)}]));
    let result = apply_guarded(target.driver, &changes, false, false).await;
    exec(target, &target.drop_sql).await;
    assert!(result.is_err());
}

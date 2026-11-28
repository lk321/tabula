use mysql_async::Conn;
use mysql_async::prelude::Queryable;

use super::{MySqlDriver, query_error};
use crate::db::edit::{ApplyResult, ChangeSet, Statement, applied_count, stale_error};
use crate::error::AppResult;

fn matched_rows(conn: &Conn) -> u64 {
    let info = conn.info();
    info.split("Rows matched:")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| conn.affected_rows())
}

async fn run(conn: &mut Conn, statements: &[Statement]) -> AppResult<()> {
    for statement in statements {
        conn.query_drop(&statement.text)
            .await
            .map_err(query_error)?;
        if statement.expect_one && matched_rows(conn) != 1 {
            return Err(stale_error(statement.change));
        }
    }
    conn.query_drop("COMMIT").await.map_err(query_error)
}

pub async fn apply(
    driver: &MySqlDriver,
    _change_set: &ChangeSet,
    statements: Vec<Statement>,
) -> AppResult<ApplyResult> {
    let mut conn = driver.connection().await?;
    conn.query_drop("START TRANSACTION")
        .await
        .map_err(query_error)?;
    match run(&mut conn, &statements).await {
        Ok(()) => Ok(applied_count(&statements)),
        Err(error) => {
            let _ = conn.query_drop("ROLLBACK").await;
            Err(error)
        }
    }
}

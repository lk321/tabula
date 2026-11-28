use rusqlite::Connection;

use super::{SqliteDriver, query_error};
use crate::db::edit::{ApplyResult, ChangeSet, Statement, applied_count, stale_error};
use crate::error::AppResult;

fn run(conn: &Connection, statements: &[Statement]) -> AppResult<()> {
    for statement in statements {
        let changed = conn.execute(&statement.text, []).map_err(query_error)?;
        if statement.expect_one && changed != 1 {
            return Err(stale_error(statement.change));
        }
    }
    conn.execute_batch("COMMIT").map_err(query_error)
}

pub async fn apply(
    driver: &SqliteDriver,
    _change_set: &ChangeSet,
    statements: Vec<Statement>,
) -> AppResult<ApplyResult> {
    driver
        .with_conn(move |conn| {
            conn.execute_batch("BEGIN IMMEDIATE").map_err(query_error)?;
            match run(conn, &statements) {
                Ok(()) => Ok(applied_count(&statements)),
                Err(error) => {
                    let _ = conn.execute_batch("ROLLBACK");
                    Err(error)
                }
            }
        })
        .await
}

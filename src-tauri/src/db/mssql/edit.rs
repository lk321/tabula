use super::MssqlDriver;
use super::pool::MssqlClient;
use super::query::{last_row_count, query_error};
use crate::db::edit::{ApplyResult, ChangeSet, Statement, applied_count, stale_error};
use crate::error::AppResult;

async fn execute(client: &mut MssqlClient, sql: &str) -> AppResult<()> {
    client
        .simple_query(sql)
        .await
        .map_err(query_error)?
        .into_results()
        .await
        .map_err(query_error)?;
    Ok(())
}

async fn run(client: &mut MssqlClient, statements: &[Statement]) -> AppResult<()> {
    for statement in statements {
        execute(client, &statement.text).await?;
        if statement.expect_one && last_row_count(client).await.map_err(query_error)? != 1 {
            return Err(stale_error(statement.change));
        }
    }
    execute(client, "COMMIT TRANSACTION").await
}

pub async fn apply(
    driver: &MssqlDriver,
    _change_set: &ChangeSet,
    statements: Vec<Statement>,
) -> AppResult<ApplyResult> {
    let mut conn = driver.checkout().await?;
    conn.exclusive(async |client| {
        execute(client, "SET XACT_ABORT ON; BEGIN TRANSACTION").await?;
        let outcome = run(client, &statements).await;
        if outcome.is_err() {
            let _ = execute(client, "IF @@TRANCOUNT > 0 ROLLBACK TRANSACTION").await;
        }
        let _ = execute(client, "SET XACT_ABORT OFF").await;
        outcome.map(|()| applied_count(&statements))
    })
    .await
}

use tokio_postgres::{Client, SimpleQueryMessage};

use super::{PostgresDriver, query_error};
use crate::db::edit::{ApplyResult, ChangeSet, Statement, applied_count, stale_error};
use crate::error::AppResult;

async fn run(client: &Client, statements: &[Statement]) -> AppResult<()> {
    for statement in statements {
        let messages = client
            .simple_query(&statement.text)
            .await
            .map_err(|error| query_error(&error))?;
        let changed = messages
            .iter()
            .find_map(|message| match message {
                SimpleQueryMessage::CommandComplete(count) => Some(*count),
                _ => None,
            })
            .unwrap_or(0);
        if statement.expect_one && changed != 1 {
            return Err(stale_error(statement.change));
        }
    }
    client
        .batch_execute("COMMIT")
        .await
        .map_err(|error| query_error(&error))
}

pub async fn apply(
    driver: &PostgresDriver,
    change_set: &ChangeSet,
    statements: Vec<Statement>,
) -> AppResult<ApplyResult> {
    let mut conn = driver.checkout(&change_set.object.database).await?;
    conn.exclusive(async |client| {
        client
            .batch_execute("BEGIN")
            .await
            .map_err(|error| query_error(&error))?;
        match run(client, &statements).await {
            Ok(()) => Ok(applied_count(&statements)),
            Err(error) => {
                let _ = client.batch_execute("ROLLBACK").await;
                Err(error)
            }
        }
    })
    .await
}

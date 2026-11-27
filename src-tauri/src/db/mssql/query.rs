use futures_util::TryStreamExt;
use tiberius::error::Error;
use tiberius::{Column, ColumnType, QueryItem, Row};

use super::convert::{column_type_name, convert_cell, kind_for_column_type};
use super::pool::MssqlClient;
use crate::db::types::{ResultColumn, ResultSet};
use crate::db::value::Value;
use crate::error::AppError;

const ROW_COUNT_SQL: &str = "SELECT CAST(@@ROWCOUNT AS bigint)";

pub fn query_error(error: Error) -> AppError {
    match error {
        Error::Server(token) => AppError::query(token.message()),
        other => AppError::query(other),
    }
}

struct PendingSet {
    types: Vec<ColumnType>,
    columns: Vec<ResultColumn>,
    rows: Vec<Vec<Value>>,
}

impl PendingSet {
    fn new(columns: &[Column]) -> Self {
        Self {
            types: columns.iter().map(Column::column_type).collect(),
            columns: columns
                .iter()
                .map(|column| ResultColumn {
                    name: column.name().to_owned(),
                    data_type: column_type_name(column.column_type()).to_owned(),
                    kind: kind_for_column_type(column.column_type()),
                })
                .collect(),
            rows: Vec::new(),
        }
    }

    fn push(&mut self, row: Row, max_rows: usize) {
        if self.rows.len() <= max_rows {
            let converted = self
                .types
                .iter()
                .zip(row)
                .map(|(column_type, data)| convert_cell(*column_type, data))
                .collect();
            self.rows.push(converted);
        }
    }

    fn finish(self, max_rows: usize) -> ResultSet {
        ResultSet::with_rows(self.columns, self.rows, max_rows)
    }
}

pub async fn run_batch(
    client: &mut MssqlClient,
    sql: &str,
    max_rows: usize,
) -> Result<Vec<ResultSet>, Error> {
    let mut stream = client.simple_query(sql).await?;
    let mut sets = Vec::new();
    let mut current: Option<PendingSet> = None;
    while let Some(item) = stream.try_next().await? {
        match item {
            QueryItem::Metadata(metadata) => {
                if let Some(done) = current.replace(PendingSet::new(metadata.columns())) {
                    sets.push(done.finish(max_rows));
                }
            }
            QueryItem::Row(row) => {
                if let Some(pending) = current.as_mut() {
                    pending.push(row, max_rows);
                }
            }
        }
    }
    if let Some(done) = current {
        sets.push(done.finish(max_rows));
    }
    Ok(sets)
}

pub async fn use_database(client: &mut MssqlClient, sql: String) -> Result<(), Error> {
    client.simple_query(sql).await?.into_results().await?;
    Ok(())
}

pub async fn last_row_count(client: &mut MssqlClient) -> Result<u64, Error> {
    let rows = client
        .simple_query(ROW_COUNT_SQL)
        .await?
        .into_first_result()
        .await?;
    let count = rows
        .first()
        .and_then(|row| row.try_get::<i64, _>(0).ok().flatten())
        .unwrap_or(0);
    Ok(u64::try_from(count).unwrap_or(0))
}

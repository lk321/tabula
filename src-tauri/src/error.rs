use std::fmt::Display;

use serde::Serialize;

#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum AppError {
    #[error("connection failed: {0}")]
    Connection(String),
    #[error("{0}")]
    Query(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("storage error: {0}")]
    Storage(String),
    #[error("{0}")]
    Cancelled(String),
    #[error("{0}")]
    Guard(String),
}

impl AppError {
    pub fn connection(err: impl Display) -> Self {
        Self::Connection(err.to_string())
    }

    pub fn query(err: impl Display) -> Self {
        Self::Query(err.to_string())
    }

    pub fn not_found(what: impl Display) -> Self {
        Self::NotFound(what.to_string())
    }

    pub fn storage(err: impl Display) -> Self {
        Self::Storage(err.to_string())
    }

    pub fn cancelled() -> Self {
        Self::Cancelled("Query cancelled".to_owned())
    }

    pub fn guard(reason: impl Display) -> Self {
        Self::Guard(reason.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_kind_and_message() {
        let json = serde_json::to_value(AppError::not_found("connection 42")).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"kind": "notFound", "message": "connection 42"})
        );
    }
}

use std::fmt::Display;

use serde::Serialize;
use serde::ser::SerializeMap;

#[derive(Debug, thiserror::Error)]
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
    #[error("unknown SSH host key for {host}:{port}")]
    HostKeyUnknown {
        host: String,
        port: u16,
        fingerprint: String,
    },
    #[error("SSH host key for {host}:{port} has changed")]
    HostKeyChanged {
        host: String,
        port: u16,
        fingerprint: String,
    },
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

    fn kind(&self) -> &'static str {
        match self {
            Self::Connection(_) => "connection",
            Self::Query(_) => "query",
            Self::NotFound(_) => "notFound",
            Self::Storage(_) => "storage",
            Self::Cancelled(_) => "cancelled",
            Self::Guard(_) => "guard",
            Self::HostKeyUnknown { .. } => "hostKeyUnknown",
            Self::HostKeyChanged { .. } => "hostKeyChanged",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("kind", self.kind())?;
        match self {
            Self::Connection(message)
            | Self::Query(message)
            | Self::NotFound(message)
            | Self::Storage(message)
            | Self::Cancelled(message)
            | Self::Guard(message) => map.serialize_entry("message", message)?,
            Self::HostKeyUnknown {
                host,
                port,
                fingerprint,
            }
            | Self::HostKeyChanged {
                host,
                port,
                fingerprint,
            } => {
                map.serialize_entry("message", &self.to_string())?;
                map.serialize_entry("host", host)?;
                map.serialize_entry("port", port)?;
                map.serialize_entry("fingerprint", fingerprint)?;
            }
        }
        map.end()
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

    #[test]
    fn host_key_errors_carry_structured_fields() {
        let error = AppError::HostKeyUnknown {
            host: "bastion".to_owned(),
            port: 22,
            fingerprint: "SHA256:abc".to_owned(),
        };
        let json = serde_json::to_value(error).unwrap();
        assert_eq!(json["kind"], "hostKeyUnknown");
        assert_eq!(json["host"], "bastion");
        assert_eq!(json["port"], 22);
        assert_eq!(json["fingerprint"], "SHA256:abc");
        assert_eq!(json["message"], "unknown SSH host key for bastion:22");
        let changed = AppError::HostKeyChanged {
            host: "h".to_owned(),
            port: 2222,
            fingerprint: "SHA256:x".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(changed).unwrap()["kind"],
            "hostKeyChanged"
        );
    }
}

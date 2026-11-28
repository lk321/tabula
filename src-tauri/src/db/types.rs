use std::fmt;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use super::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Mysql,
    Mssql,
    Postgres,
    Sqlite,
    Mongo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SslMode {
    Disabled,
    Preferred,
    Required,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionConfig {
    pub id: String,
    pub name: String,
    pub engine: Engine,
    pub host: String,
    pub port: u16,
    pub username: String,
    #[serde(default, skip_serializing)]
    pub password: Option<String>,
    pub database: Option<String>,
    pub ssl_mode: SslMode,
    pub trust_server_certificate: bool,
    #[serde(default)]
    pub production: bool,
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub connection_string: Option<String>,
    #[serde(default)]
    pub auth_source: Option<String>,
    #[serde(default)]
    pub replica_set: Option<String>,
    #[serde(default)]
    pub direct_connection: bool,
}

impl fmt::Debug for ConnectionConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionConfig")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("engine", &self.engine)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("database", &self.database)
            .field("ssl_mode", &self.ssl_mode)
            .field("trust_server_certificate", &self.trust_server_certificate)
            .field("production", &self.production)
            .field("file_path", &self.file_path)
            .field(
                "connection_string",
                &self.connection_string.as_ref().map(|_| "<redacted>"),
            )
            .field("auth_source", &self.auth_source)
            .field("replica_set", &self.replica_set)
            .field("direct_connection", &self.direct_connection)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub product: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseInfo {
    pub name: String,
    pub is_system: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectKind {
    Table,
    View,
    Procedure,
    Function,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectRef {
    pub database: String,
    pub schema: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DbObject {
    #[serde(flatten)]
    pub id: ObjectRef,
    pub kind: ObjectKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ColumnKind {
    Bool,
    Integer,
    Float,
    Decimal,
    Text,
    Json,
    Binary,
    Date,
    Time,
    DateTime,
    DateTimeTz,
    Uuid,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnInfo {
    pub name: String,
    pub data_type: String,
    pub kind: ColumnKind,
    pub nullable: bool,
    pub primary_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexInfo {
    pub name: String,
    pub columns: Vec<String>,
    pub unique: bool,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForeignKeyInfo {
    pub name: String,
    pub columns: Vec<String>,
    pub referenced: ObjectRef,
    pub referenced_columns: Vec<String>,
    pub on_update: Option<String>,
    pub on_delete: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStructure {
    pub object: ObjectRef,
    pub kind: ObjectKind,
    pub columns: Vec<ColumnInfo>,
    pub indexes: Vec<IndexInfo>,
    pub foreign_keys: Vec<ForeignKeyInfo>,
    pub ddl: Option<String>,
}

pub fn normalize_fk_action(raw: &str) -> Option<String> {
    let action = raw.trim().replace('_', " ").to_ascii_uppercase();
    (!action.is_empty()).then_some(action)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultColumn {
    pub name: String,
    pub data_type: String,
    pub kind: ColumnKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultSet {
    pub columns: Vec<ResultColumn>,
    pub rows: Vec<Vec<Value>>,
    pub rows_affected: Option<u64>,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub documents: Option<Vec<serde_json::Value>>,
}

impl ResultSet {
    pub fn with_rows(columns: Vec<ResultColumn>, mut rows: Vec<Vec<Value>>, limit: usize) -> Self {
        let has_more = rows.len() > limit;
        rows.truncate(limit);
        Self {
            columns,
            rows,
            rows_affected: None,
            has_more,
            documents: None,
        }
    }

    pub fn affected(rows_affected: u64) -> Self {
        Self {
            columns: Vec::new(),
            rows: Vec::new(),
            rows_affected: Some(rows_affected),
            has_more: false,
            documents: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryOutcome {
    pub results: Vec<ResultSet>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryOptions {
    pub database: Option<String>,
    pub max_rows: usize,
    #[serde(default)]
    pub query_id: String,
    #[serde(default)]
    pub confirmed: bool,
    #[serde(skip)]
    pub cancel: CancellationToken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GuardKind {
    DeleteWithoutWhere,
    UpdateWithoutWhere,
    Drop,
    Truncate,
    Alter,
    ProductionWrite,
    Unanalyzable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuardWarning {
    pub kind: GuardKind,
    pub statement: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub offset: u64,
    pub limit: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum QueryLanguage {
    Sql,
    Mongo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub query_language: QueryLanguage,
    pub filter_bar: bool,
    pub structure: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentQuery {
    #[serde(default)]
    pub filter: Option<String>,
    #[serde(default)]
    pub projection: Option<String>,
    #[serde(default)]
    pub sort: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_rows_truncates_and_flags_more() {
        let rows = (0..5).map(|i| vec![Value::Int(i)]).collect();
        let set = ResultSet::with_rows(Vec::new(), rows, 3);
        assert_eq!(set.rows.len(), 3);
        assert!(set.has_more);
        assert!(!ResultSet::with_rows(Vec::new(), vec![vec![Value::Null]], 3).has_more);
    }

    #[test]
    fn normalizes_fk_actions() {
        assert_eq!(normalize_fk_action("SET_NULL").as_deref(), Some("SET NULL"));
        assert_eq!(normalize_fk_action("cascade").as_deref(), Some("CASCADE"));
        assert_eq!(normalize_fk_action(" "), None);
    }

    #[test]
    fn legacy_config_without_production_loads() {
        let config: ConnectionConfig = serde_json::from_value(serde_json::json!({
            "id": "1", "name": "old", "engine": "mssql", "host": "db", "port": 1433,
            "username": "sa", "database": null, "sslMode": "required",
            "trustServerCertificate": true
        }))
        .unwrap();
        assert!(!config.production);
        assert!(config.file_path.is_none());
    }

    #[test]
    fn sqlite_config_carries_file_path() {
        let config: ConnectionConfig = serde_json::from_value(serde_json::json!({
            "id": "1", "name": "local", "engine": "sqlite", "host": "", "port": 0,
            "username": "", "database": null, "sslMode": "disabled",
            "trustServerCertificate": false, "filePath": "/tmp/app.db"
        }))
        .unwrap();
        assert_eq!(config.engine, Engine::Sqlite);
        assert_eq!(config.file_path.as_deref(), Some("/tmp/app.db"));
        assert_eq!(
            serde_json::to_value(Engine::Postgres).unwrap(),
            serde_json::json!("postgres")
        );
    }

    #[test]
    fn query_options_accept_ipc_payload() {
        let options: QueryOptions = serde_json::from_value(serde_json::json!({
            "database": "app", "maxRows": 10, "queryId": "q1", "confirmed": true
        }))
        .unwrap();
        assert_eq!(options.query_id, "q1");
        assert!(options.confirmed);
        assert!(!options.cancel.is_cancelled());
    }

    #[test]
    fn legacy_config_has_no_mongo_fields() {
        let config: ConnectionConfig = serde_json::from_value(serde_json::json!({
            "id": "1", "name": "old", "engine": "mysql", "host": "db", "port": 3306,
            "username": "root", "database": null, "sslMode": "preferred",
            "trustServerCertificate": false
        }))
        .unwrap();
        assert!(config.connection_string.is_none());
        assert!(config.auth_source.is_none());
        assert!(config.replica_set.is_none());
        assert!(!config.direct_connection);
    }

    #[test]
    fn mongo_config_round_trips() {
        let config: ConnectionConfig = serde_json::from_value(serde_json::json!({
            "id": "1", "name": "m", "engine": "mongo", "host": "h", "port": 27017,
            "username": "", "database": null, "sslMode": "disabled",
            "trustServerCertificate": false, "connectionString": "mongodb://h",
            "authSource": "admin", "replicaSet": "rs0", "directConnection": true
        }))
        .unwrap();
        assert_eq!(config.engine, Engine::Mongo);
        assert_eq!(config.replica_set.as_deref(), Some("rs0"));
        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json["connectionString"], "mongodb://h");
        assert_eq!(json["directConnection"], true);
    }

    #[test]
    fn capabilities_serialize_camel_case() {
        let caps = Capabilities {
            query_language: QueryLanguage::Mongo,
            filter_bar: true,
            structure: false,
        };
        assert_eq!(
            serde_json::to_value(caps).unwrap(),
            serde_json::json!({"queryLanguage": "mongo", "filterBar": true, "structure": false})
        );
    }

    #[test]
    fn password_never_serialized() {
        let config: ConnectionConfig = serde_json::from_value(serde_json::json!({
            "id": "1", "name": "local", "engine": "mysql", "host": "localhost", "port": 3306,
            "username": "root", "password": "secret", "database": null,
            "sslMode": "preferred", "trustServerCertificate": false
        }))
        .unwrap();
        assert_eq!(config.password.as_deref(), Some("secret"));
        assert!(
            serde_json::to_value(&config)
                .unwrap()
                .get("password")
                .is_none()
        );
    }
}

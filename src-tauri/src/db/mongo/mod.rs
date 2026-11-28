mod convert;
mod edit;
mod exec;
mod guard;
mod metadata;
pub mod shell;

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::TryStreamExt;
use mongodb::Client;
use mongodb::bson::{Bson, Document, doc};
use mongodb::options::{ClientOptions, Credential, ServerAddress, Tls, TlsOptions};
use sqlparser::dialect::{Dialect, GenericDialect};
use tokio::sync::OnceCell;

use self::convert::result_from_docs;
use self::exec::Context;
use crate::db::driver::DatabaseDriver;
use crate::db::edit::{ApplyResult, ChangeSet};
use crate::db::rowquery::RowQuery;
use crate::db::types::{
    Capabilities, ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, DocumentQuery,
    GuardWarning, ObjectRef, Page, QueryLanguage, QueryOptions, ResultSet, ServerInfo, SslMode,
    TableStructure,
};
use crate::error::{AppError, AppResult};

const TIMEOUT: Duration = Duration::from_secs(10);
const KILL_TIMEOUT: Duration = Duration::from_millis(1500);
const FALLBACK_DATABASE: &str = "test";

struct Connected {
    client: Client,
    default_database: String,
}

pub struct MongoDriver {
    config: ConnectionConfig,
    connected: OnceCell<Connected>,
}

fn field_options(config: &ConnectionConfig) -> ClientOptions {
    let mut options = ClientOptions::default();
    options.hosts = vec![ServerAddress::Tcp {
        host: config.host.clone(),
        port: Some(config.port),
    }];
    if !config.username.is_empty() {
        let mut credential = Credential::default();
        credential.username = Some(config.username.clone());
        credential.password.clone_from(&config.password);
        credential.source.clone_from(&config.auth_source);
        options.credential = Some(credential);
    }
    options.repl_set_name.clone_from(&config.replica_set);
    options.direct_connection = config.direct_connection.then_some(true);
    options
}

fn tls_options(config: &ConnectionConfig) -> AppResult<Option<TlsOptions>> {
    let files = config.ssl.as_ref();
    let has_files = files.is_some_and(|f| f.ca_path.is_some() || f.cert_path.is_some());
    if config.ssl_mode != SslMode::Required && !has_files {
        return Ok(None);
    }
    let mut tls = TlsOptions::default();
    tls.allow_invalid_certificates = config.trust_server_certificate.then_some(true);
    if let Some(files) = files {
        tls.ca_file_path = files.ca_path.as_ref().map(PathBuf::from);
        if let Some(cert) = &files.cert_path {
            if files.key_path.as_ref().is_some_and(|key| key != cert) {
                return Err(AppError::connection(
                    "MongoDB needs the client certificate and its private key in one PEM file",
                ));
            }
            tls.cert_key_file_path = Some(PathBuf::from(cert));
        }
    }
    Ok(Some(tls))
}

fn route_through_tunnel(
    options: &mut ClientOptions,
    uri: Option<&str>,
    local_port: Option<u16>,
) -> AppResult<()> {
    let Some(port) = local_port else {
        return Ok(());
    };
    if uri.is_some_and(|uri| uri.starts_with("mongodb+srv://")) {
        return Err(AppError::connection(
            "mongodb+srv:// connection strings cannot be used over an SSH tunnel",
        ));
    }
    options.hosts = vec![ServerAddress::Tcp {
        host: "127.0.0.1".to_owned(),
        port: Some(port),
    }];
    options.repl_set_name = None;
    options.direct_connection = Some(true);
    Ok(())
}

async fn uri_options(uri: &str, config: &ConnectionConfig) -> AppResult<ClientOptions> {
    let mut options = ClientOptions::parse(uri)
        .await
        .map_err(AppError::connection)?;
    if let Some(credential) = options.credential.as_mut()
        && credential.username.is_some()
        && credential.password.is_none()
    {
        credential.password.clone_from(&config.password);
    }
    if credential_missing_source(&options)
        && let Some(source) = &config.auth_source
        && let Some(credential) = options.credential.as_mut()
    {
        credential.source = Some(source.clone());
    }
    Ok(options)
}

fn credential_missing_source(options: &ClientOptions) -> bool {
    options
        .credential
        .as_ref()
        .is_some_and(|credential| credential.source.is_none())
}

async fn connect(config: &ConnectionConfig) -> AppResult<Connected> {
    let uri = config
        .connection_string
        .as_deref()
        .map(str::trim)
        .filter(|uri| !uri.is_empty());
    let mut options = match uri {
        Some(uri) => uri_options(uri, config).await?,
        None => field_options(config),
    };
    if let Some(tls) = tls_options(config)? {
        options.tls = Some(Tls::Enabled(tls));
    }
    route_through_tunnel(&mut options, uri, config.local_port)?;
    options.app_name = Some("Tabula".to_owned());
    options.server_selection_timeout = Some(TIMEOUT);
    options.connect_timeout = Some(TIMEOUT);
    let default_database = options
        .default_database
        .clone()
        .or_else(|| config.database.clone().filter(|name| !name.is_empty()))
        .unwrap_or_else(|| FALLBACK_DATABASE.to_owned());
    let client = Client::with_options(options).map_err(AppError::connection)?;
    Ok(Connected {
        client,
        default_database,
    })
}

impl MongoDriver {
    pub fn new(config: ConnectionConfig) -> AppResult<Self> {
        Ok(Self {
            config,
            connected: OnceCell::new(),
        })
    }

    async fn connection(&self) -> AppResult<&Connected> {
        self.connected
            .get_or_try_init(|| connect(&self.config))
            .await
    }

    async fn client(&self) -> AppResult<&Client> {
        Ok(&self.connection().await?.client)
    }

    async fn kill_tagged(client: &Client, comment: &Bson) {
        let admin = client.database("admin");
        let pipeline = vec![
            doc! {"$currentOp": {"allUsers": true}},
            doc! {"$match": {"command.comment": comment.clone()}},
        ];
        let Ok(mut cursor) = admin.aggregate(pipeline).await else {
            return;
        };
        while let Ok(Some(op)) = cursor.try_next().await {
            if let Some(id) = op.get("opid") {
                let _ = admin
                    .run_command(doc! {"killOp": 1, "op": id.clone()})
                    .await;
            }
        }
    }
}

fn comment_for(options: &QueryOptions) -> Option<Bson> {
    (!options.query_id.is_empty()).then(|| Bson::String(options.query_id.clone()))
}

fn parse_spec_document(label: &str, text: Option<&String>) -> AppResult<Option<Document>> {
    let Some(text) = text.map(|t| t.trim()).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    shell::parse_document(text)
        .map(Some)
        .map_err(|error| match error {
            AppError::Query(message) => AppError::query(format!("{label}: {message}")),
            other => other,
        })
}

#[async_trait]
impl DatabaseDriver for MongoDriver {
    async fn test_connection(&self) -> AppResult<ServerInfo> {
        let client = self.client().await?;
        let info = client
            .database("admin")
            .run_command(doc! {"buildInfo": 1})
            .await
            .map_err(AppError::connection)?;
        Ok(ServerInfo {
            product: "MongoDB".to_owned(),
            version: info.get_str("version").unwrap_or_default().to_owned(),
        })
    }

    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        metadata::list_databases(self.client().await?).await
    }

    async fn get_tables(&self, database: &str) -> AppResult<Vec<DbObject>> {
        metadata::list_objects(self.client().await?, database).await
    }

    async fn get_columns(&self, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
        metadata::list_columns(self.client().await?, object).await
    }

    async fn get_structure(&self, object: &ObjectRef) -> AppResult<TableStructure> {
        metadata::load_structure(self.client().await?, object).await
    }

    async fn execute_query(&self, text: &str, options: &QueryOptions) -> AppResult<Vec<ResultSet>> {
        if options.cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let statements = shell::parse_script(text)?;
        let connection = self.connection().await?;
        let database = options
            .database
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| connection.default_database.clone());
        let comment = comment_for(options);
        let context = Context {
            client: &connection.client,
            comment: comment.clone(),
            max_rows: options.max_rows.max(1),
        };
        tokio::select! {
            biased;
            result = context.run_script(database, statements) => result,
            () = options.cancel.cancelled() => {
                if let Some(comment) = &comment {
                    let _ = tokio::time::timeout(
                        KILL_TIMEOUT,
                        Self::kill_tagged(&connection.client, comment),
                    )
                    .await;
                }
                Err(AppError::cancelled())
            }
        }
    }

    async fn fetch_rows(
        &self,
        object: &ObjectRef,
        page: Page,
        _query: &RowQuery,
    ) -> AppResult<ResultSet> {
        self.fetch_documents(object, &DocumentQuery::default(), page)
            .await
    }

    async fn preview_changes(&self, change_set: &ChangeSet) -> AppResult<Vec<String>> {
        edit::preview(self, change_set).await
    }

    async fn apply_changes(&self, change_set: &ChangeSet) -> AppResult<ApplyResult> {
        edit::apply(self, change_set).await
    }

    async fn document_text(&self, object: &ObjectRef, id_json: &str) -> AppResult<String> {
        edit::document_text(self, object, id_json).await
    }

    async fn fetch_documents(
        &self,
        object: &ObjectRef,
        spec: &DocumentQuery,
        page: Page,
    ) -> AppResult<ResultSet> {
        let filter = parse_spec_document("filter", spec.filter.as_ref())?.unwrap_or_default();
        let projection = parse_spec_document("projection", spec.projection.as_ref())?;
        let sort =
            parse_spec_document("sort", spec.sort.as_ref())?.unwrap_or_else(|| doc! {"_id": 1});
        let client = self.client().await?;
        let context = Context {
            client,
            comment: None,
            max_rows: usize::try_from(page.limit).unwrap_or(usize::MAX),
        };
        let coll = client
            .database(&object.database)
            .collection::<Document>(&object.name);
        let fetch = context.max_rows.saturating_add(1);
        let docs = context
            .fetch(&coll, filter, projection, Some(sort), page.offset, fetch)
            .await?;
        Ok(result_from_docs(docs, context.max_rows))
    }

    async fn search_objects(&self, term: &str, limit: u32) -> AppResult<Vec<DbObject>> {
        metadata::search_objects(self.client().await?, term, limit).await
    }

    fn dialect(&self) -> &'static dyn Dialect {
        &GenericDialect {}
    }

    fn analyze(&self, text: &str, production: bool) -> Vec<GuardWarning> {
        guard::analyze(text, production)
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            query_language: QueryLanguage::Mongo,
            filter_bar: true,
            structure: true,
            transactions: false,
        }
    }

    async fn close(&self) {
        if let Some(connection) = self.connected.get() {
            let _ = tokio::time::timeout(KILL_TIMEOUT, connection.client.clone().shutdown()).await;
        }
    }
}

#[cfg(test)]
mod tunnel_tests {
    use super::*;

    fn config(extra: &serde_json::Value) -> ConnectionConfig {
        let mut base = serde_json::json!({
            "id": "m", "name": "m", "engine": "mongo", "host": "db.internal", "port": 27017,
            "username": "", "database": null, "sslMode": "disabled", "trustServerCertificate": false
        });
        if let (Some(target), Some(source)) = (base.as_object_mut(), extra.as_object()) {
            for (key, value) in source {
                target.insert(key.clone(), value.clone());
            }
        }
        serde_json::from_value(base).unwrap()
    }

    #[test]
    fn tunnel_rewrites_hosts_and_forces_direct_connection() {
        let cfg = config(&serde_json::json!({ "replicaSet": "rs0" }));
        let mut options = field_options(&cfg);
        route_through_tunnel(&mut options, None, Some(40123)).unwrap();
        assert_eq!(
            options.hosts,
            vec![ServerAddress::Tcp {
                host: "127.0.0.1".to_owned(),
                port: Some(40123)
            }]
        );
        assert_eq!(options.direct_connection, Some(true));
        assert!(options.repl_set_name.is_none());
    }

    #[test]
    fn no_tunnel_keeps_hosts() {
        let cfg = config(&serde_json::json!({}));
        let mut options = field_options(&cfg);
        route_through_tunnel(&mut options, None, None).unwrap();
        assert_eq!(
            options.hosts,
            vec![ServerAddress::Tcp {
                host: "db.internal".to_owned(),
                port: Some(27017)
            }]
        );
    }

    #[test]
    fn srv_uri_is_rejected_over_tunnel() {
        let cfg = config(&serde_json::json!({}));
        let mut options = field_options(&cfg);
        let result =
            route_through_tunnel(&mut options, Some("mongodb+srv://x.example.com"), Some(1));
        assert!(result.is_err());
    }

    #[test]
    fn tls_follows_ssl_mode_and_files() {
        assert!(
            tls_options(&config(&serde_json::json!({})))
                .unwrap()
                .is_none()
        );
        assert!(
            tls_options(&config(&serde_json::json!({ "sslMode": "required" })))
                .unwrap()
                .is_some()
        );
        let with_files = config(
            &serde_json::json!({ "ssl": { "caPath": "/ca.pem", "certPath": "/client.pem" } }),
        );
        let tls = tls_options(&with_files).unwrap().unwrap();
        assert_eq!(tls.ca_file_path, Some(PathBuf::from("/ca.pem")));
        assert_eq!(tls.cert_key_file_path, Some(PathBuf::from("/client.pem")));
        let split =
            config(&serde_json::json!({ "ssl": { "certPath": "/c.pem", "keyPath": "/k.pem" } }));
        assert!(tls_options(&split).is_err());
    }
}

mod convert;
mod edit;
mod metadata;
mod structure;

use async_trait::async_trait;
use mysql_async::prelude::Queryable;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

use mysql_async::{
    ClientIdentity, Conn, Opts, OptsBuilder, Pool, PoolConstraints, PoolOpts, SslOpts,
};
use std::time::Duration;

use self::convert::{convert_value, result_column};
use crate::db::driver::{DatabaseDriver, Session, SessionId, SessionMap, session_ended};
use crate::db::edit::{ApplyResult, ChangeSet, plan_sql, texts};
use crate::db::rowquery::{Flavor, RowQuery, SqlSpec, count_from, count_sql, select_sql};
use crate::db::session_guard::{SessionFlavor, check_session_sql};
use crate::db::types::{
    ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject, ObjectRef, Page, QueryOptions, ResultSet,
    ServerInfo, SslFiles, SslMode, TableStructure, TransactionInfo,
};
use crate::error::{AppError, AppResult};

pub struct MySqlDriver {
    pool: Pool,
    opts: Opts,
    sessions: SessionMap<Conn>,
    rollback_on_timeout: tokio::sync::OnceCell<bool>,
}

impl MySqlDriver {
    pub fn new(config: ConnectionConfig) -> AppResult<Self> {
        let constraints = PoolConstraints::new(0, 5)
            .ok_or_else(|| AppError::connection("invalid pool constraints"))?;
        let ssl_opts = ssl_opts(
            config.ssl_mode,
            config.trust_server_certificate,
            config.ssl.as_ref(),
        )?;
        let resolved = config
            .local_port
            .map(|_| vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]);
        let opts: Opts = OptsBuilder::default()
            .ip_or_hostname(config.host)
            .resolved_ips(resolved)
            .tcp_port(config.local_port.unwrap_or(config.port))
            .user(Some(config.username))
            .pass(config.password)
            .db_name(config.database)
            .ssl_opts(ssl_opts)
            .pool_opts(PoolOpts::default().with_constraints(constraints))
            .into();
        Ok(Self {
            pool: Pool::new(opts.clone()),
            opts,
            sessions: SessionMap::default(),
            rollback_on_timeout: tokio::sync::OnceCell::new(),
        })
    }

    async fn rollback_on_timeout(&self) -> bool {
        *self
            .rollback_on_timeout
            .get_or_init(|| async {
                let Ok(mut conn) = self.pool.get_conn().await else {
                    return false;
                };
                let flag: Option<i64> = conn
                    .query_first("SELECT @@innodb_rollback_on_timeout")
                    .await
                    .ok()
                    .flatten();
                flag == Some(1)
            })
            .await
    }

    async fn execute_in_session(
        &self,
        session: &Session<Conn>,
        sql: &str,
        options: &QueryOptions,
    ) -> (AppResult<Vec<ResultSet>>, bool) {
        let mut conn = tokio::select! {
            conn = session.lock_active() => match conn {
                Ok(conn) => conn,
                Err(error) => return (Err(error), false),
            },
            () = options.cancel.cancelled() => return (Err(AppError::cancelled()), false),
        };
        let connection_id = conn.id();
        let (result, unsettled) = {
            let batch = run_batch(&mut conn, sql, options);
            tokio::pin!(batch);
            tokio::select! {
                result = &mut batch => (result, false),
                () = options.cancel.cancelled() => {
                    let killed = kill_query(&self.opts, connection_id).await;
                    let settled =
                        killed && tokio::time::timeout(KILL_GRACE, &mut batch).await.is_ok();
                    (Err(AppError::cancelled()), !settled)
                }
            }
        };
        let lost = match &result {
            Err(error) => rolled_back_by_error(error, self.rollback_on_timeout().await),
            Ok(_) => false,
        };
        if unsettled || lost {
            session.mark_ended();
            if !unsettled {
                let _ = conn.query_drop("SET autocommit = 1").await;
            }
            return (result, true);
        }
        (result, false)
    }

    async fn connection(&self) -> AppResult<Conn> {
        self.pool.get_conn().await.map_err(AppError::connection)
    }
}

#[async_trait]
impl DatabaseDriver for MySqlDriver {
    async fn test_connection(&self) -> AppResult<ServerInfo> {
        let mut conn = self.connection().await?;
        let version: Option<String> = conn
            .query_first("SELECT VERSION()")
            .await
            .map_err(query_error)?;
        let version = version.unwrap_or_default();
        let product = if version.contains("MariaDB") {
            "MariaDB"
        } else {
            "MySQL"
        };
        Ok(ServerInfo {
            product: product.to_owned(),
            version,
        })
    }

    async fn get_databases(&self) -> AppResult<Vec<DatabaseInfo>> {
        let mut conn = self.connection().await?;
        metadata::list_databases(&mut conn).await
    }

    async fn get_tables(&self, database: &str) -> AppResult<Vec<DbObject>> {
        let mut conn = self.connection().await?;
        metadata::list_objects(&mut conn, database).await
    }

    async fn get_columns(&self, object: &ObjectRef) -> AppResult<Vec<ColumnInfo>> {
        let mut conn = self.connection().await?;
        metadata::list_columns(&mut conn, object).await
    }

    async fn get_structure(&self, object: &ObjectRef) -> AppResult<TableStructure> {
        let mut conn = self.connection().await?;
        structure::load_structure(&mut conn, object).await
    }

    async fn execute_query(&self, sql: &str, options: &QueryOptions) -> AppResult<Vec<ResultSet>> {
        if options.cancel.is_cancelled() {
            return Err(AppError::cancelled());
        }
        if let Some(id) = &options.transaction_id {
            check_session_sql(sql, self.dialect(), SessionFlavor::MySql)?;
            let session = self.sessions.get(id)?;
            let (result, broken) = self.execute_in_session(&session, sql, options).await;
            if broken {
                self.sessions.remove(id);
            } else {
                session.record(&result, false);
            }
            return result;
        }
        let mut conn = tokio::select! {
            conn = self.connection() => conn?,
            () = options.cancel.cancelled() => return Err(AppError::cancelled()),
        };
        let connection_id = conn.id();
        let batch = run_batch(&mut conn, sql, options);
        tokio::pin!(batch);
        tokio::select! {
            result = &mut batch => result,
            () = options.cancel.cancelled() => {
                if kill_query(&self.opts, connection_id).await {
                    let _ = tokio::time::timeout(KILL_GRACE, &mut batch).await;
                }
                Err(AppError::cancelled())
            }
        }
    }

    async fn search_objects(&self, term: &str, limit: u32) -> AppResult<Vec<DbObject>> {
        let mut conn = self.connection().await?;
        metadata::search_objects(&mut conn, term, limit).await
    }

    fn dialect(&self) -> &'static dyn sqlparser::dialect::Dialect {
        &sqlparser::dialect::MySqlDialect {}
    }

    async fn fetch_rows(
        &self,
        object: &ObjectRef,
        page: Page,
        query: &RowQuery,
    ) -> AppResult<ResultSet> {
        let columns = self.query_columns(object, query).await?;
        let spec = sql_spec(object, &columns);
        let sql = select_sql(&spec, page, query)?;
        let mut conn = self.connection().await?;
        let limit = usize::try_from(page.limit).unwrap_or(usize::MAX);
        let sets = run_query(&mut conn, &sql, limit).await?;
        sets.into_iter()
            .next()
            .ok_or_else(|| AppError::query("the query returned no result set"))
    }

    async fn preview_changes(&self, change_set: &ChangeSet) -> AppResult<Vec<String>> {
        let plan = plan_sql(self, Flavor::MySql, "", change_set).await?;
        Ok(texts(&plan))
    }

    async fn apply_changes(&self, change_set: &ChangeSet) -> AppResult<ApplyResult> {
        let plan = plan_sql(self, Flavor::MySql, "", change_set).await?;
        edit::apply(self, change_set, plan).await
    }

    async fn count_rows(&self, object: &ObjectRef, query: &RowQuery) -> AppResult<u64> {
        let columns = self.query_columns(object, query).await?;
        let sql = count_sql(&sql_spec(object, &columns), query)?;
        let mut conn = self.connection().await?;
        let sets = run_query(&mut conn, &sql, 1).await?;
        count_from(sets.first().and_then(|set| set.rows.first()?.first()))
    }

    async fn begin_session(&self, database: Option<&str>) -> AppResult<SessionId> {
        let mut conn = self.connection().await?;
        if let Some(database) = database {
            conn.query_drop(format!("USE {}", quote_ident(database)))
                .await
                .map_err(query_error)?;
        }
        conn.query_drop("SET autocommit = 0")
            .await
            .map_err(query_error)?;
        conn.query_drop("START TRANSACTION")
            .await
            .map_err(query_error)?;
        Ok(self.sessions.insert(conn))
    }

    async fn end_session(&self, id: &SessionId, commit: bool) -> AppResult<()> {
        let session = self.sessions.remove(id).ok_or_else(session_ended)?;
        let mut conn = session.lock_for_end().await;
        let statement = if commit { "COMMIT" } else { "ROLLBACK" };
        let result = conn.query_drop(statement).await.map_err(query_error);
        let _ = conn.query_drop("SET autocommit = 1").await;
        result
    }

    fn session_info(&self, id: &SessionId) -> Option<TransactionInfo> {
        self.sessions.info(id)
    }

    async fn close(&self) {
        for session in self.sessions.drain() {
            if let Ok(mut conn) = tokio::time::timeout(KILL_TIMEOUT, session.lock_for_end()).await {
                let _ = conn.query_drop("ROLLBACK").await;
                let _ = conn.query_drop("SET autocommit = 1").await;
            }
        }
        let _ = self.pool.clone().disconnect().await;
    }
}

fn rolled_back_by_error(error: &AppError, rollback_on_timeout: bool) -> bool {
    let text = error.to_string();
    text.contains("ERROR 1213:") || (rollback_on_timeout && text.contains("ERROR 1205:"))
}

const KILL_GRACE: Duration = Duration::from_secs(5);

async fn run_batch(
    conn: &mut Conn,
    sql: &str,
    options: &QueryOptions,
) -> AppResult<Vec<ResultSet>> {
    if let Some(database) = &options.database {
        conn.query_drop(format!("USE {}", quote_ident(database)))
            .await
            .map_err(query_error)?;
    }
    run_query(conn, sql, options.max_rows).await
}

const KILL_TIMEOUT: Duration = Duration::from_secs(2);

async fn kill_query(opts: &Opts, connection_id: u32) -> bool {
    tokio::time::timeout(KILL_TIMEOUT, kill_query_now(opts, connection_id))
        .await
        .unwrap_or(false)
}

async fn kill_query_now(opts: &Opts, connection_id: u32) -> bool {
    let Ok(mut side) = Conn::new(opts.clone()).await else {
        return false;
    };
    let done = side
        .query_drop(format!("KILL QUERY {connection_id}"))
        .await
        .is_ok();
    let _ = side.disconnect().await;
    done
}

fn readable(kind: &str, path: &str) -> AppResult<PathBuf> {
    std::fs::metadata(path)
        .map_err(|error| AppError::connection(format!("{kind} {path}: {error}")))?;
    Ok(PathBuf::from(path))
}

fn set(path: Option<&String>) -> Option<&str> {
    path.map(String::as_str).filter(|value| !value.is_empty())
}

fn ssl_opts(
    mode: SslMode,
    trust_server_certificate: bool,
    files: Option<&SslFiles>,
) -> AppResult<Option<SslOpts>> {
    if mode == SslMode::Disabled {
        return Ok(None);
    }
    let ca = files.and_then(|files| set(files.ca_path.as_ref()));
    let cert = files.and_then(|files| set(files.cert_path.as_ref()));
    let key = files.and_then(|files| set(files.key_path.as_ref()));
    let lenient = match mode {
        SslMode::Required => trust_server_certificate,
        _ => ca.is_none() || trust_server_certificate,
    };
    let mut opts = SslOpts::default();
    if lenient {
        opts = opts
            .with_danger_accept_invalid_certs(true)
            .with_danger_skip_domain_validation(true);
    }
    if let Some(ca) = ca {
        opts = opts.with_root_certs(vec![readable("CA certificate", ca)?.into()]);
    }
    match (cert, key) {
        (Some(cert), Some(key)) => {
            let identity = ClientIdentity::new(
                readable("client certificate", cert)?.into(),
                readable("client key", key)?.into(),
            );
            opts = opts.with_client_identity(Some(identity));
        }
        (None, None) => {}
        _ => {
            return Err(AppError::connection(
                "client certificate and client key must both be set",
            ));
        }
    }
    Ok(Some(opts))
}

fn query_error(err: mysql_async::Error) -> AppError {
    match err {
        mysql_async::Error::Server(server) => {
            AppError::query(format!("ERROR {}: {}", server.code, server.message))
        }
        other => AppError::query(other),
    }
}

fn quote_ident(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn sql_spec<'a>(object: &'a ObjectRef, columns: &'a [ColumnInfo]) -> SqlSpec<'a> {
    SqlSpec {
        flavor: Flavor::MySql,
        object,
        columns,
        default_schema: "",
        default_order: &[],
    }
}

async fn run_query(conn: &mut Conn, sql: &str, max_rows: usize) -> AppResult<Vec<ResultSet>> {
    let mut result = conn.query_iter(sql).await.map_err(query_error)?;
    let mut sets = Vec::new();
    while let Some(columns) = result.columns() {
        if columns.is_empty() {
            let affected = result.affected_rows();
            result.next().await.map_err(query_error)?;
            sets.push(ResultSet::affected(affected));
            continue;
        }
        let mut rows = Vec::new();
        while let Some(row) = result.next().await.map_err(query_error)? {
            if rows.len() <= max_rows {
                let values = row
                    .unwrap()
                    .into_iter()
                    .zip(columns.iter())
                    .map(|(value, column)| convert_value(value, column))
                    .collect();
                rows.push(values);
            }
        }
        let result_columns = columns.iter().map(result_column).collect();
        sets.push(ResultSet::with_rows(result_columns, rows, max_rows));
    }
    result.next().await.map_err(query_error)?;
    Ok(sets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(database: &str, name: &str) -> ObjectRef {
        ObjectRef {
            database: database.to_owned(),
            schema: None,
            name: name.to_owned(),
        }
    }

    #[test]
    fn quote_ident_doubles_backticks() {
        assert_eq!(quote_ident("we`ird"), "`we``ird`");
        assert_eq!(quote_ident("plain"), "`plain`");
    }

    #[test]
    fn page_sql_fetches_one_extra_row() {
        let page = Page {
            offset: 100,
            limit: 50,
        };
        let target = object("shop", "or`ders");
        assert_eq!(
            select_sql(&sql_spec(&target, &[]), page, &RowQuery::default()).unwrap(),
            "SELECT * FROM `shop`.`or``ders` LIMIT 51 OFFSET 100"
        );
    }

    fn files(ca: Option<&str>, cert: Option<&str>, key: Option<&str>) -> SslFiles {
        SslFiles {
            ca_path: ca.map(str::to_owned),
            cert_path: cert.map(str::to_owned),
            key_path: key.map(str::to_owned),
        }
    }

    fn temp_file(dir: &tempfile::TempDir, name: &str) -> String {
        let path = dir.path().join(name);
        std::fs::write(&path, "pem").unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn ssl_modes_follow_contract() {
        assert!(ssl_opts(SslMode::Disabled, false, None).unwrap().is_none());
        assert!(ssl_opts(SslMode::Preferred, false, None).unwrap().is_some());
        assert!(ssl_opts(SslMode::Required, false, None).unwrap().is_some());
        assert!(ssl_opts(SslMode::Required, true, None).unwrap().is_some());
    }

    #[test]
    fn ca_and_client_identity_are_applied() {
        let dir = tempfile::tempdir().unwrap();
        let ca = temp_file(&dir, "ca.pem");
        let cert = temp_file(&dir, "cert.pem");
        let key = temp_file(&dir, "key.pem");
        let given = files(Some(&ca), Some(&cert), Some(&key));
        let opts = ssl_opts(SslMode::Required, false, Some(&given))
            .unwrap()
            .unwrap();
        assert_eq!(opts.root_certs().len(), 1);
        assert!(opts.client_identity().is_some());
        assert!(!opts.skip_domain_validation());
    }

    #[test]
    fn preferred_with_ca_verifies_unless_trusted() {
        let dir = tempfile::tempdir().unwrap();
        let ca = temp_file(&dir, "ca.pem");
        let given = files(Some(&ca), None, None);
        let strict = ssl_opts(SslMode::Preferred, false, Some(&given))
            .unwrap()
            .unwrap();
        assert!(!strict.skip_domain_validation());
        let lenient = ssl_opts(SslMode::Preferred, true, Some(&given))
            .unwrap()
            .unwrap();
        assert!(lenient.skip_domain_validation());
    }

    #[test]
    fn unreadable_files_are_connection_errors() {
        let missing = files(Some("/nonexistent/ca.pem"), None, None);
        let error = ssl_opts(SslMode::Required, false, Some(&missing)).unwrap_err();
        assert!(matches!(error, AppError::Connection(_)));
        assert!(error.to_string().contains("/nonexistent/ca.pem"));
    }

    #[test]
    fn client_certificate_requires_its_key() {
        let dir = tempfile::tempdir().unwrap();
        let cert = temp_file(&dir, "cert.pem");
        let lone = files(None, Some(&cert), None);
        assert!(ssl_opts(SslMode::Required, false, Some(&lone)).is_err());
    }

    #[test]
    fn disabled_mode_ignores_files() {
        let missing = files(Some("/nonexistent/ca.pem"), None, None);
        assert!(
            ssl_opts(SslMode::Disabled, false, Some(&missing))
                .unwrap()
                .is_none()
        );
    }
}

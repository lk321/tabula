use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bb8::{ManageConnection, Pool};
use tiberius::error::Error;
use tiberius::{AuthMethod, Client, Config, EncryptionLevel, SqlBrowser};
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

use crate::db::types::{ConnectionConfig, SslMode};
use crate::error::{AppError, AppResult};

pub type MssqlClient = Client<Compat<TcpStream>>;

const SPID_SQL: &str = "SELECT @@SPID";
const MAX_POOL_SIZE: u32 = 5;
const CHECKOUT_TIMEOUT: Duration = Duration::from_secs(20);
const APPLICATION_NAME: &str = "Tabula";

pub fn describe(error: &Error) -> String {
    match error {
        Error::Server(token) => token.message().to_owned(),
        other => other.to_string(),
    }
}

#[derive(Default)]
pub struct Failures {
    last: Mutex<Option<String>>,
    pub notify: Notify,
}

impl Failures {
    fn record(&self, message: String) {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(message);
        self.notify.notify_waiters();
    }

    pub fn last(&self) -> String {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_else(|| "connection attempt failed".to_owned())
    }
}

pub struct MssqlConn {
    client: MssqlClient,
    spid: i16,
    poisoned: bool,
}

impl MssqlConn {
    async fn adopt(mut client: MssqlClient) -> Result<Self, Error> {
        let row = client
            .simple_query(SPID_SQL)
            .await?
            .into_row()
            .await?
            .ok_or_else(|| Error::Protocol("@@SPID returned no row".into()))?;
        let spid = row
            .try_get::<i16, _>(0)?
            .ok_or_else(|| Error::Protocol("@@SPID returned NULL".into()))?;
        Ok(Self {
            client,
            spid,
            poisoned: false,
        })
    }

    pub fn poison(&mut self) {
        self.poisoned = true;
    }

    pub fn spid(&self) -> i16 {
        self.spid
    }

    pub async fn exclusive<T>(&mut self, op: impl AsyncFnOnce(&mut MssqlClient) -> T) -> T {
        self.poisoned = true;
        let output = op(&mut self.client).await;
        self.poisoned = false;
        output
    }
}

impl Deref for MssqlConn {
    type Target = MssqlClient;

    fn deref(&self) -> &MssqlClient {
        &self.client
    }
}

impl DerefMut for MssqlConn {
    fn deref_mut(&mut self) -> &mut MssqlClient {
        &mut self.client
    }
}

pub struct TiberiusManager {
    config: Config,
    failures: Arc<Failures>,
    tunnel_port: Option<u16>,
}

impl TiberiusManager {
    pub fn new(config: Config, tunnel_port: Option<u16>) -> Self {
        Self {
            config,
            failures: Arc::new(Failures::default()),
            tunnel_port,
        }
    }

    async fn open(&self) -> Result<MssqlClient, Error> {
        if let Some(port) = self.tunnel_port {
            let tcp = TcpStream::connect(("127.0.0.1", port)).await?;
            return handshake(self.config.clone(), tcp).await;
        }
        let tcp = TcpStream::connect_named(&self.config).await?;
        match handshake(self.config.clone(), tcp).await {
            Err(Error::Routing { host, port }) => {
                let mut routed = self.config.clone();
                routed.host(host);
                routed.port(port);
                let tcp = TcpStream::connect(routed.get_addr()).await?;
                handshake(routed, tcp).await
            }
            other => other,
        }
    }
}

async fn handshake(config: Config, tcp: TcpStream) -> Result<MssqlClient, Error> {
    tcp.set_nodelay(true)?;
    Box::pin(Client::connect(config, tcp.compat_write())).await
}

impl ManageConnection for TiberiusManager {
    type Connection = MssqlConn;
    type Error = Error;

    async fn connect(&self) -> Result<Self::Connection, Self::Error> {
        let result = match self.open().await {
            Ok(client) => MssqlConn::adopt(client).await,
            Err(error) => Err(error),
        };
        if let Err(error) = &result {
            self.failures.record(describe(error));
        }
        result
    }

    async fn is_valid(&self, conn: &mut Self::Connection) -> Result<(), Self::Error> {
        conn.simple_query("SELECT 1").await?.into_results().await?;
        Ok(())
    }

    fn has_broken(&self, conn: &mut Self::Connection) -> bool {
        conn.poisoned
    }
}

pub fn build_config(connection: &ConnectionConfig) -> AppResult<Config> {
    let mut config = Config::new();
    if let Some((host, instance)) = connection.host.split_once('\\') {
        config.host(host);
        config.instance_name(instance);
    } else {
        config.host(&connection.host);
        config.port(connection.port);
    }
    config.authentication(AuthMethod::sql_server(
        &connection.username,
        connection.password.as_deref().unwrap_or_default(),
    ));
    if let Some(database) = connection.database.as_deref().filter(|d| !d.is_empty()) {
        config.database(database);
    }
    config.application_name(APPLICATION_NAME);
    config.encryption(match connection.ssl_mode {
        SslMode::Disabled => EncryptionLevel::NotSupported,
        SslMode::Preferred => EncryptionLevel::Off,
        SslMode::Required => EncryptionLevel::Required,
    });
    if connection.trust_server_certificate {
        config.trust_cert();
    } else if let Some(ca_path) = connection
        .ssl
        .as_ref()
        .and_then(|files| files.ca_path.as_deref())
        .filter(|path| !path.is_empty())
    {
        std::fs::metadata(ca_path)
            .map_err(|error| AppError::connection(format!("CA certificate {ca_path}: {error}")))?;
        config.trust_cert_ca(ca_path);
    }
    Ok(config)
}

pub fn build_pool(
    config: Config,
    tunnel_port: Option<u16>,
) -> (Pool<TiberiusManager>, Arc<Failures>) {
    let manager = TiberiusManager::new(config, tunnel_port);
    let failures = Arc::clone(&manager.failures);
    let pool = Pool::builder()
        .max_size(MAX_POOL_SIZE)
        .min_idle(0)
        .idle_timeout(None)
        .max_lifetime(None)
        .retry_connection(false)
        .connection_timeout(CHECKOUT_TIMEOUT)
        .build_unchecked(manager);
    (pool, failures)
}

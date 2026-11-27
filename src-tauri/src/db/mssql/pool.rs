use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bb8::{ManageConnection, Pool};
use tiberius::error::Error;
use tiberius::{AuthMethod, Client, Config, EncryptionLevel, SqlBrowser};
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

use crate::db::types::{ConnectionConfig, SslMode};

pub type MssqlClient = Client<Compat<TcpStream>>;

const MAX_POOL_SIZE: u32 = 5;
const CHECKOUT_TIMEOUT: Duration = Duration::from_secs(20);
const APPLICATION_NAME: &str = "DataForge";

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

pub struct TiberiusManager {
    config: Config,
    failures: Arc<Failures>,
}

impl TiberiusManager {
    async fn open(&self) -> Result<MssqlClient, Error> {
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
    type Connection = MssqlClient;
    type Error = Error;

    async fn connect(&self) -> Result<Self::Connection, Self::Error> {
        let result = self.open().await;
        if let Err(error) = &result {
            self.failures.record(describe(error));
        }
        result
    }

    async fn is_valid(&self, conn: &mut Self::Connection) -> Result<(), Self::Error> {
        conn.simple_query("SELECT 1").await?.into_results().await?;
        Ok(())
    }

    fn has_broken(&self, _conn: &mut Self::Connection) -> bool {
        false
    }
}

pub fn build_config(connection: &ConnectionConfig) -> Config {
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
    }
    config
}

pub fn build_pool(config: Config) -> (Pool<TiberiusManager>, Arc<Failures>) {
    let failures = Arc::new(Failures::default());
    let manager = TiberiusManager {
        config,
        failures: Arc::clone(&failures),
    };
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

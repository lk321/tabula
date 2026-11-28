use std::error::Error as StdError;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bb8::{ManageConnection, Pool, PooledConnection, RunError};
use tokio::sync::Notify;
use tokio_postgres::{CancelToken, Client, Config};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::error::{AppError, AppResult};

const MAX_POOL_SIZE: u32 = 5;
const CHECKOUT_TIMEOUT: Duration = Duration::from_secs(20);

pub type Checkout = PooledConnection<'static, PgManager>;

pub fn describe(error: &tokio_postgres::Error) -> String {
    if let Some(db) = error.as_db_error() {
        return db.message().to_owned();
    }
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    message
}

#[derive(Default)]
pub struct Failures {
    last: Mutex<Option<String>>,
    notify: Notify,
}

impl Failures {
    fn record(&self, message: String) {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(message);
        self.notify.notify_waiters();
    }

    fn last(&self) -> String {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_else(|| "connection attempt failed".to_owned())
    }
}

pub struct PgConn {
    client: Client,
    cancel: CancelToken,
    tls: MakeRustlsConnect,
    poisoned: bool,
}

impl PgConn {
    pub async fn exclusive<T>(&mut self, op: impl AsyncFnOnce(&Client) -> T) -> T {
        self.poisoned = true;
        let output = op(&self.client).await;
        self.poisoned = false;
        output
    }

    pub fn poison(&mut self) {
        self.poisoned = true;
    }

    pub fn canceller(&self) -> Canceller {
        Canceller {
            token: self.cancel.clone(),
            tls: self.tls.clone(),
        }
    }
}

impl Deref for PgConn {
    type Target = Client;

    fn deref(&self) -> &Client {
        &self.client
    }
}

impl DerefMut for PgConn {
    fn deref_mut(&mut self) -> &mut Client {
        &mut self.client
    }
}

pub struct Canceller {
    token: CancelToken,
    tls: MakeRustlsConnect,
}

impl Canceller {
    pub async fn cancel(self) {
        let _ = self.token.cancel_query(self.tls).await;
    }
}

pub struct PgManager {
    config: Config,
    tls: MakeRustlsConnect,
    failures: Arc<Failures>,
}

impl ManageConnection for PgManager {
    type Connection = PgConn;
    type Error = tokio_postgres::Error;

    async fn connect(&self) -> Result<Self::Connection, Self::Error> {
        match self.config.connect(self.tls.clone()).await {
            Ok((client, connection)) => {
                tokio::spawn(async move {
                    let _ = connection.await;
                });
                Ok(PgConn {
                    cancel: client.cancel_token(),
                    client,
                    tls: self.tls.clone(),
                    poisoned: false,
                })
            }
            Err(error) => {
                self.failures.record(describe(&error));
                Err(error)
            }
        }
    }

    async fn is_valid(&self, conn: &mut Self::Connection) -> Result<(), Self::Error> {
        conn.simple_query("SELECT 1").await?;
        Ok(())
    }

    fn has_broken(&self, conn: &mut Self::Connection) -> bool {
        conn.poisoned || conn.client.is_closed()
    }
}

#[derive(Clone)]
pub struct PoolHandle {
    pool: Pool<PgManager>,
    failures: Arc<Failures>,
}

impl PoolHandle {
    pub fn new(config: Config, tls: MakeRustlsConnect) -> Self {
        let failures = Arc::new(Failures::default());
        let manager = PgManager {
            config,
            tls,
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
        Self { pool, failures }
    }

    pub async fn checkout(&self) -> AppResult<Checkout> {
        tokio::select! {
            conn = self.pool.get_owned() => conn.map_err(|error| match error {
                RunError::User(error) => AppError::connection(describe(&error)),
                RunError::TimedOut => AppError::connection(self.failures.last()),
            }),
            () = self.failures.notify.notified() => {
                Err(AppError::connection(self.failures.last()))
            }
        }
    }
}

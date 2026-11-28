use std::future::Future;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use russh::client::{self, Config, Handle, Handler};
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::AgentClient;
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate, load_secret_key};
use russh::{Disconnect, Error as SshError};
use tokio::io::copy_bidirectional;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;

use super::known_hosts::{HostCheck, KnownHosts};
use crate::db::types::{SshAuth, SshConfig};
use crate::error::{AppError, AppResult};

const KEEPALIVE: Duration = Duration::from_secs(15);
const KEEPALIVE_MISSES: usize = 3;
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    pub connect: Duration,
    pub auth: Duration,
    pub channel: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(15),
            auth: Duration::from_secs(15),
            channel: Duration::from_secs(10),
        }
    }
}

type SharedOutcome = Arc<Mutex<Option<AppError>>>;

struct HostKeyHandler {
    hosts: Arc<KnownHosts>,
    host: String,
    port: u16,
    outcome: SharedOutcome,
}

impl HostKeyHandler {
    fn reject(&self, error: AppError) -> bool {
        *self.outcome.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
        false
    }

    fn decide(&self, fingerprint: String) -> bool {
        match self.hosts.check(&self.host, self.port, &fingerprint) {
            Ok(HostCheck::Trusted) => true,
            Ok(HostCheck::Unknown) => {
                self.hosts
                    .remember_pending(&self.host, self.port, &fingerprint);
                self.reject(AppError::HostKeyUnknown {
                    host: self.host.clone(),
                    port: self.port,
                    fingerprint,
                })
            }
            Ok(HostCheck::Changed) => self.reject(AppError::HostKeyChanged {
                host: self.host.clone(),
                port: self.port,
                fingerprint,
            }),
            Err(error) => self.reject(error),
        }
    }
}

impl Handler for HostKeyHandler {
    type Error = SshError;

    fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> impl Future<Output = Result<bool, Self::Error>> + Send {
        let fingerprint = server_public_key
            .public_key()
            .fingerprint(HashAlg::Sha256)
            .to_string();
        let trusted = self.decide(fingerprint);
        async move { Ok(trusted) }
    }
}

pub struct Tunnel {
    local_port: u16,
    cancel: CancellationToken,
    task: JoinHandle<()>,
}

impl Tunnel {
    pub async fn open(
        ssh: &SshConfig,
        secret: Option<&str>,
        target_host: &str,
        target_port: u16,
        hosts: Arc<KnownHosts>,
    ) -> AppResult<Self> {
        Self::open_with(
            ssh,
            secret,
            target_host,
            target_port,
            hosts,
            Timeouts::default(),
        )
        .await
    }

    pub async fn open_with(
        ssh: &SshConfig,
        secret: Option<&str>,
        target_host: &str,
        target_port: u16,
        hosts: Arc<KnownHosts>,
        timeouts: Timeouts,
    ) -> AppResult<Self> {
        let handle = connect_authenticated(ssh, secret, hosts, timeouts).await?;
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|error| AppError::connection(format!("SSH tunnel listener: {error}")))?;
        let local_port = listener
            .local_addr()
            .map_err(|error| AppError::connection(format!("SSH tunnel listener: {error}")))?
            .port();
        let cancel = CancellationToken::new();
        let task = tokio::spawn(serve(
            listener,
            Arc::new(handle),
            target_host.to_owned(),
            target_port,
            timeouts.channel,
            cancel.clone(),
        ));
        Ok(Self {
            local_port,
            cancel,
            task,
        })
    }

    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    pub async fn close(mut self) {
        self.cancel.cancel();
        let _ = (&mut self.task).await;
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

async fn connect_authenticated(
    ssh: &SshConfig,
    secret: Option<&str>,
    hosts: Arc<KnownHosts>,
    timeouts: Timeouts,
) -> AppResult<Handle<HostKeyHandler>> {
    let outcome: SharedOutcome = Arc::new(Mutex::new(None));
    let handler = HostKeyHandler {
        hosts,
        host: ssh.host.clone(),
        port: ssh.port,
        outcome: Arc::clone(&outcome),
    };
    let config = Arc::new(Config {
        keepalive_interval: Some(KEEPALIVE),
        keepalive_max: KEEPALIVE_MISSES,
        inactivity_timeout: None,
        nodelay: true,
        ..Config::default()
    });
    let connecting = client::connect(config, (ssh.host.as_str(), ssh.port), handler);
    let connected = tokio::time::timeout(timeouts.connect, connecting).await;
    let rejection = outcome
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(error) = rejection {
        return Err(error);
    }
    let mut handle = match connected {
        Ok(Ok(handle)) => handle,
        Ok(Err(error)) => {
            return Err(AppError::connection(format!(
                "SSH connection to {}:{} failed: {error}",
                ssh.host, ssh.port
            )));
        }
        Err(_) => {
            return Err(AppError::connection(format!(
                "SSH connection to {}:{} timed out",
                ssh.host, ssh.port
            )));
        }
    };
    let authenticating = authenticate(&mut handle, ssh, secret);
    match tokio::time::timeout(timeouts.auth, authenticating).await {
        Ok(result) => result?,
        Err(_) => {
            return Err(AppError::connection(format!(
                "SSH authentication to {}:{} timed out",
                ssh.host, ssh.port
            )));
        }
    }
    Ok(handle)
}

fn rejected(ssh: &SshConfig) -> AppError {
    AppError::connection(format!(
        "SSH authentication rejected for {}@{}",
        ssh.username, ssh.host
    ))
}

async fn authenticate(
    handle: &mut Handle<HostKeyHandler>,
    ssh: &SshConfig,
    secret: Option<&str>,
) -> AppResult<()> {
    let failure = |error: SshError| AppError::connection(format!("SSH authentication: {error}"));
    let accepted = match ssh.auth {
        SshAuth::Password => handle
            .authenticate_password(&ssh.username, secret.unwrap_or_default())
            .await
            .map_err(failure)?
            .success(),
        SshAuth::Key => {
            let path = ssh
                .key_path
                .as_deref()
                .filter(|path| !path.is_empty())
                .ok_or_else(|| AppError::connection("SSH private key file is not set"))?;
            let passphrase = secret.filter(|value| !value.is_empty());
            let key = load_secret_key(path, passphrase).map_err(|error| {
                AppError::connection(format!("SSH private key {path}: {error}"))
            })?;
            let hash = handle
                .best_supported_rsa_hash()
                .await
                .map_err(failure)?
                .flatten();
            handle
                .authenticate_publickey(
                    &ssh.username,
                    PrivateKeyWithHashAlg::new(Arc::new(key), hash),
                )
                .await
                .map_err(failure)?
                .success()
        }
        SshAuth::Agent => authenticate_with_agent(handle, &ssh.username).await?,
    };
    if accepted { Ok(()) } else { Err(rejected(ssh)) }
}

#[cfg(unix)]
async fn authenticate_with_agent(
    handle: &mut Handle<HostKeyHandler>,
    username: &str,
) -> AppResult<bool> {
    let failure =
        |error: &dyn std::fmt::Display| AppError::connection(format!("SSH agent: {error}"));
    let mut agent = AgentClient::connect_env().await.map_err(|e| failure(&e))?;
    let identities = agent.request_identities().await.map_err(|e| failure(&e))?;
    let hash = handle
        .best_supported_rsa_hash()
        .await
        .map_err(|e| failure(&e))?
        .flatten();
    for identity in identities {
        let AgentIdentity::PublicKey { key, .. } = identity else {
            continue;
        };
        let attempt = handle
            .authenticate_publickey_with(username, key, hash, &mut agent)
            .await;
        if attempt.is_ok_and(|result| result.success()) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(not(unix))]
async fn authenticate_with_agent(
    _handle: &mut Handle<HostKeyHandler>,
    _username: &str,
) -> AppResult<bool> {
    Err(AppError::connection(
        "SSH agent authentication is not supported on this platform",
    ))
}

async fn serve(
    listener: TcpListener,
    handle: Arc<Handle<HostKeyHandler>>,
    target_host: String,
    target_port: u16,
    channel_timeout: Duration,
    cancel: CancellationToken,
) {
    let mut forwards = JoinSet::new();
    loop {
        tokio::select! {
            () = cancel.cancelled() => break,
            accepted = listener.accept() => {
                let Ok((socket, peer)) = accepted else {
                    tokio::time::sleep(ACCEPT_BACKOFF).await;
                    continue;
                };
                while forwards.try_join_next().is_some() {}
                forwards.spawn(forward(
                    Arc::clone(&handle),
                    socket,
                    peer,
                    target_host.clone(),
                    target_port,
                    channel_timeout,
                ));
            }
        }
    }
    drop(listener);
    forwards.shutdown().await;
    let _ = handle
        .disconnect(Disconnect::ByApplication, "tunnel closed", "en")
        .await;
}

async fn forward(
    handle: Arc<Handle<HostKeyHandler>>,
    mut socket: TcpStream,
    peer: SocketAddr,
    target_host: String,
    target_port: u16,
    channel_timeout: Duration,
) {
    let opening = handle.channel_open_direct_tcpip(
        target_host,
        u32::from(target_port),
        peer.ip().to_string(),
        u32::from(peer.port()),
    );
    let opened = tokio::time::timeout(channel_timeout, opening).await;
    if let Ok(Ok(channel)) = opened {
        let mut remote = channel.into_stream();
        let _ = copy_bidirectional(&mut socket, &mut remote).await;
    }
}

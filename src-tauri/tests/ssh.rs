use std::path::Path;

use tabula_lib::db::driver::create_driver;
use tabula_lib::db::types::{ConnectionConfig, Engine, SshAuth, SshConfig, SslMode};
use tabula_lib::error::AppError;
use tabula_lib::history::HistoryStore;
use tabula_lib::saved_queries::SavedQueryStore;
use tabula_lib::session::SessionStore;
use tabula_lib::ssh::KnownHosts;
use tabula_lib::state::AppState;
use tabula_lib::storage::ConnectionStore;
use tokio::net::TcpStream;
use tokio::sync::{Mutex, MutexGuard};

const KEY_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/ssh/test_ed25519"
);
const SSH_HOST: &str = "127.0.0.1";
const SSH_PORT: u16 = 2222;

static SERIAL: Mutex<()> = Mutex::const_new(());

async fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().await
}

fn enabled() -> bool {
    std::env::var("TABULA_SSH_TEST").is_ok_and(|value| value == "1")
}

struct Credentials {
    username: String,
    password: String,
    database: String,
}

fn credentials(variable: &str) -> Option<Credentials> {
    let url = std::env::var(variable).ok()?;
    let rest = url.split_once("://")?.1;
    let (credentials, location) = rest.rsplit_once('@')?;
    let (username, password) = credentials.split_once(':')?;
    let database = location.split_once('/')?.1;
    Some(Credentials {
        username: username.to_owned(),
        password: password.to_owned(),
        database: database.to_owned(),
    })
}

fn ssh(auth: SshAuth) -> SshConfig {
    SshConfig {
        host: SSH_HOST.to_owned(),
        port: SSH_PORT,
        username: "tabula".to_owned(),
        auth,
        key_path: (auth == SshAuth::Key).then(|| KEY_PATH.to_owned()),
    }
}

fn connection(engine: Engine, auth: SshAuth) -> Option<ConnectionConfig> {
    let (variable, host, port) = match engine {
        Engine::Mysql => ("TABULA_MYSQL_URL", "mysql", 3306),
        Engine::Postgres => ("TABULA_PG_URL", "postgres", 5432),
        Engine::Mongo => return mongo_connection(auth),
        _ => return None,
    };
    let creds = credentials(variable)?;
    Some(ConnectionConfig {
        id: format!("ssh-{host}"),
        name: format!("ssh {host}"),
        engine,
        host: host.to_owned(),
        port,
        username: creds.username,
        password: Some(creds.password),
        database: Some(creds.database),
        ssl_mode: SslMode::Disabled,
        trust_server_certificate: false,
        production: false,
        file_path: None,
        ssh: Some(ssh(auth)),
        ssh_secret: (auth == SshAuth::Password).then(|| "tabula".to_owned()),
        ssl: None,
        color: None,
        local_port: None,
        connection_string: None,
        auth_source: None,
        replica_set: None,
        direct_connection: false,
    })
}

fn state(dir: &Path) -> AppState {
    AppState::new(
        ConnectionStore::new(dir.to_path_buf()),
        SavedQueryStore::new(dir.to_path_buf()),
        HistoryStore::new(dir.join("history")),
        SessionStore::new(dir.to_path_buf()),
        KnownHosts::new(dir.to_path_buf()),
        "tabula-ssh-test".to_owned(),
    )
}

fn mongo_connection(auth: SshAuth) -> Option<ConnectionConfig> {
    let url = std::env::var("TABULA_MONGO_URL").ok()?;
    let rest = url.split_once("://")?.1;
    let (credentials, _) = rest.rsplit_once('@')?;
    let (username, password) = credentials.split_once(':')?;
    let host = std::env::var("TABULA_MONGO_SSH_HOST").unwrap_or_else(|_| "mongo".to_owned());
    let mut config = connection(Engine::Postgres, auth)?;
    "ssh-mongo".clone_into(&mut config.id);
    "ssh mongo".clone_into(&mut config.name);
    config.engine = Engine::Mongo;
    config.host = host;
    config.port = 27017;
    username.clone_into(&mut config.username);
    config.password = Some(password.to_owned());
    config.database = None;
    config.auth_source = Some("admin".to_owned());
    Some(config)
}

async fn trusted_state(dir: &Path) -> AppState {
    let state = state(dir);
    let mut probe = connection(Engine::Postgres, SshAuth::Key).unwrap();
    let error = state.open_tunnel(&mut probe).await.err().unwrap();
    let AppError::HostKeyUnknown {
        host,
        port,
        fingerprint,
    } = error
    else {
        panic!("expected hostKeyUnknown, got {error:?}");
    };
    state.known_hosts.trust(&host, port, &fingerprint).unwrap();
    state
}

async fn accepts(port: u16) -> bool {
    TcpStream::connect(("127.0.0.1", port)).await.is_ok()
}

async fn round_trip(engine: Engine, auth: SshAuth) {
    let dir = tempfile::tempdir().unwrap();
    let state = trusted_state(dir.path()).await;
    let mut config = connection(engine, auth).unwrap();
    let tunnel = state.open_tunnel(&mut config).await.unwrap().unwrap();
    let local = config.local_port.unwrap();
    assert_eq!(local, tunnel.local_port());
    let driver = create_driver(config).unwrap();
    let info = driver.test_connection().await.unwrap();
    assert_ne!(info.version, "");
    driver.close().await;
    tunnel.close().await;
    assert!(!accepts(local).await);
}

#[tokio::test]
async fn mysql_through_tunnel_with_password() {
    if !enabled() || connection(Engine::Mysql, SshAuth::Password).is_none() {
        return;
    }
    let _serial = serial().await;
    round_trip(Engine::Mysql, SshAuth::Password).await;
}

#[tokio::test]
async fn mysql_through_tunnel_with_key() {
    if !enabled() || connection(Engine::Mysql, SshAuth::Key).is_none() {
        return;
    }
    let _serial = serial().await;
    round_trip(Engine::Mysql, SshAuth::Key).await;
}

#[tokio::test]
async fn postgres_through_tunnel_with_password() {
    if !enabled() || connection(Engine::Postgres, SshAuth::Password).is_none() {
        return;
    }
    let _serial = serial().await;
    round_trip(Engine::Postgres, SshAuth::Password).await;
}

#[tokio::test]
async fn postgres_through_tunnel_with_key() {
    if !enabled() || connection(Engine::Postgres, SshAuth::Key).is_none() {
        return;
    }
    let _serial = serial().await;
    round_trip(Engine::Postgres, SshAuth::Key).await;
}

#[tokio::test]
async fn unknown_host_reports_fingerprint_and_never_authenticates() {
    if !enabled() || connection(Engine::Postgres, SshAuth::Key).is_none() {
        return;
    }
    let _serial = serial().await;
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let mut config = connection(Engine::Postgres, SshAuth::Password).unwrap();
    config.ssh_secret = Some("wrong-password-must-not-be-sent".to_owned());
    let error = state.open_tunnel(&mut config).await.err().unwrap();
    let AppError::HostKeyUnknown {
        host,
        port,
        fingerprint,
    } = error
    else {
        panic!("expected hostKeyUnknown, got {error:?}");
    };
    assert_eq!(host, SSH_HOST);
    assert_eq!(port, SSH_PORT);
    assert!(fingerprint.starts_with("SHA256:"));
    assert!(config.local_port.is_none());
    assert_eq!(state.known_hosts.list().unwrap(), Vec::new());
}

#[tokio::test]
async fn trust_with_a_different_fingerprint_is_rejected() {
    if !enabled() || connection(Engine::Postgres, SshAuth::Key).is_none() {
        return;
    }
    let _serial = serial().await;
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let mut config = connection(Engine::Postgres, SshAuth::Key).unwrap();
    let AppError::HostKeyUnknown { fingerprint, .. } =
        state.open_tunnel(&mut config).await.err().unwrap()
    else {
        panic!("expected hostKeyUnknown");
    };
    let forged = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    assert_ne!(forged, fingerprint);
    assert!(state.known_hosts.trust(SSH_HOST, SSH_PORT, forged).is_err());
    assert_eq!(state.known_hosts.list().unwrap(), Vec::new());
    let error = state.open_tunnel(&mut config).await.err().unwrap();
    assert!(matches!(error, AppError::HostKeyUnknown { .. }));
    state
        .known_hosts
        .trust(SSH_HOST, SSH_PORT, &fingerprint)
        .unwrap();
    let tunnel = state.open_tunnel(&mut config).await.unwrap().unwrap();
    tunnel.close().await;
}

#[tokio::test]
async fn changed_host_key_never_connects() {
    if !enabled() || connection(Engine::Postgres, SshAuth::Key).is_none() {
        return;
    }
    let _serial = serial().await;
    let dir = tempfile::tempdir().unwrap();
    let state = trusted_state(dir.path()).await;
    let stored = state.known_hosts.list().unwrap();
    assert_eq!(stored.len(), 1);
    let tampered = format!("{{\"{SSH_HOST}:{SSH_PORT}\": \"SHA256:tampered\"}}");
    std::fs::write(dir.path().join("known_hosts.json"), tampered).unwrap();
    let mut config = connection(Engine::Postgres, SshAuth::Key).unwrap();
    let error = state.open_tunnel(&mut config).await.err().unwrap();
    let AppError::HostKeyChanged { fingerprint, .. } = error else {
        panic!("expected hostKeyChanged, got {error:?}");
    };
    assert_eq!(fingerprint, stored[0].fingerprint);
    assert!(config.local_port.is_none());
    assert!(
        state
            .known_hosts
            .trust(SSH_HOST, SSH_PORT, &fingerprint)
            .is_err()
    );
    let again = state.open_tunnel(&mut config).await.err().unwrap();
    assert!(matches!(again, AppError::HostKeyChanged { .. }));
}

#[tokio::test]
async fn removing_a_known_host_resets_trust() {
    if !enabled() || connection(Engine::Postgres, SshAuth::Key).is_none() {
        return;
    }
    let _serial = serial().await;
    let dir = tempfile::tempdir().unwrap();
    let state = trusted_state(dir.path()).await;
    state.known_hosts.remove(SSH_HOST, SSH_PORT).unwrap();
    let mut config = connection(Engine::Postgres, SshAuth::Key).unwrap();
    let error = state.open_tunnel(&mut config).await.err().unwrap();
    assert!(matches!(error, AppError::HostKeyUnknown { .. }));
}

#[tokio::test]
async fn wrong_password_is_a_connection_error() {
    if !enabled() || connection(Engine::Postgres, SshAuth::Key).is_none() {
        return;
    }
    let _serial = serial().await;
    let dir = tempfile::tempdir().unwrap();
    let state = trusted_state(dir.path()).await;
    let mut config = connection(Engine::Postgres, SshAuth::Password).unwrap();
    config.ssh_secret = Some("nope".to_owned());
    let error = state.open_tunnel(&mut config).await.err().unwrap();
    assert!(matches!(error, AppError::Connection(_)));
}

#[tokio::test]
async fn evict_closes_the_tunnel() {
    if !enabled() || connection(Engine::Postgres, SshAuth::Key).is_none() {
        return;
    }
    let _serial = serial().await;
    let dir = tempfile::tempdir().unwrap();
    let state = trusted_state(dir.path()).await;
    let config = connection(Engine::Postgres, SshAuth::Key).unwrap();
    let id = state.store.lock().await.upsert(config).unwrap().id;
    state.driver(&id).await.unwrap();
    let port = state.local_port(&id).await.unwrap();
    assert!(accepts(port).await);
    state.evict(&id).await;
    assert!(!accepts(port).await);
    assert!(state.local_port(&id).await.is_none());
}

#[tokio::test]
async fn mongo_through_tunnel_with_key() {
    if !enabled() || mongo_connection(SshAuth::Key).is_none() {
        return;
    }
    let _guard = serial().await;
    round_trip(Engine::Mongo, SshAuth::Key).await;
}

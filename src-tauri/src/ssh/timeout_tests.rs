use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::net::TcpListener;

use super::{KnownHosts, Timeouts, Tunnel};
use crate::db::types::{SshAuth, SshConfig};
use crate::error::AppError;

fn short() -> Timeouts {
    Timeouts {
        connect: Duration::from_millis(300),
        auth: Duration::from_millis(300),
        channel: Duration::from_millis(300),
    }
}

#[tokio::test]
async fn silent_server_times_out_within_the_bound() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepter = tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let ssh = SshConfig {
        host: "127.0.0.1".to_owned(),
        port,
        username: "u".to_owned(),
        auth: SshAuth::Password,
        key_path: None,
    };
    let hosts = Arc::new(KnownHosts::new(dir.path().to_path_buf()));
    let started = Instant::now();
    let error = Tunnel::open_with(&ssh, Some("p"), "db", 5432, hosts, short())
        .await
        .err()
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(matches!(error, AppError::Connection(_)));
    assert!(error.to_string().contains("timed out"));
    accepter.abort();
}

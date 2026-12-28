//! The simulator's entrance over TLS, as an operator's tool calls it.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use probe_tls::ClientTlsMaterial;
use probe_tls::issue::{Issued, LeafKind, new_ca, new_leaf};
use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;
use uuid::Uuid;

use crate::common::Simulator;

const SECRET: &str = "robot-sim-drill-secret-at-least-32-bytes";

/// The simulator's entrance over TLS, trusting the site that issued its certificate,
/// with a fleet token of a simulation role.
pub struct Entrance {
    addr: String,
    ca: Issued,
    token: String,
    runtime: tokio::runtime::Runtime,
}

impl Entrance {
    /// Starts the simulator on the `roster.toml` in `dir`, its entrance served over TLS by
    /// a site issued here.
    pub fn serve(dir: PathBuf) -> (Simulator, Self) {
        let ca = new_ca("robot-sim-drill", 1).unwrap();
        let server = new_leaf(
            &ca.cert_pem,
            &ca.key_pem,
            LeafKind::Server,
            &["localhost".to_owned()],
            1,
        )
        .unwrap();
        std::fs::write(dir.join("server.crt"), &server.cert_pem).unwrap();
        std::fs::write(dir.join("server.key"), &server.key_pem).unwrap();
        let port = probe_fleet_interface_conduit::test_port::loopback_test_port();
        let child = Command::new(env!("CARGO_BIN_EXE_robot-sim-serve"))
            .arg("--roster")
            .arg(dir.join("roster.toml"))
            .env("ROBOT_SIM_HTTP_ADDR", format!("127.0.0.1:{port}"))
            .env("JWT_SECRET", SECRET)
            .env("PROBE_TLS_CERT", dir.join("server.crt"))
            .env("PROBE_TLS_KEY", dir.join("server.key"))
            .env_remove("PROBE_TLS_CLIENT_CA")
            .env_remove("PROBE_TLS_CA")
            .env_remove("PROBE_TLS_CLIENT_CERT")
            .env_remove("PROBE_TLS_CLIENT_KEY")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start robot-sim-serve");
        let entrance = Self {
            addr: format!("127.0.0.1:{port}"),
            ca,
            token: token(),
            runtime: tokio::runtime::Runtime::new().unwrap(),
        };
        (Simulator { child, dir }, entrance)
    }

    /// One request; the status and body, or why no response came.
    pub fn call(&self, method: &str, path: &str, body: &str) -> Result<(u16, String), String> {
        self.runtime.block_on(async {
            let config = probe_tls::rustls_client_config(&ClientTlsMaterial {
                ca_pem: self.ca.cert_pem.clone().into_bytes(),
                identity: None,
            })
            .unwrap();
            // HTTP/1.1 only: the request below is written by hand.
            let mut config = (*config).clone();
            config.alpn_protocols = vec![b"http/1.1".to_vec()];
            let tcp = tokio::net::TcpStream::connect(&self.addr)
                .await
                .map_err(|e| format!("connect: {e}"))?;
            let mut tls = TlsConnector::from(Arc::new(config))
                .connect(ServerName::try_from("localhost").unwrap(), tcp)
                .await
                .map_err(|e| format!("handshake: {e}"))?;
            let request = format!(
                "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
                 Authorization: Bearer {}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\n\r\n{body}",
                self.token,
                body.len()
            );
            tls.write_all(request.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            let mut raw = Vec::new();
            // A peer that closes without close_notify still sent what it sent.
            let _ = tls.read_to_end(&mut raw).await;
            let split = raw
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .ok_or_else(|| format!("no response: {}", String::from_utf8_lossy(&raw)))?;
            let head = String::from_utf8_lossy(&raw[..split]).into_owned();
            let status = head
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| format!("no status: {head}"))?;
            Ok((
                status,
                String::from_utf8_lossy(&raw[split + 4..]).into_owned(),
            ))
        })
    }

    /// Waits for the entrance to answer, as it starts once every robot has.
    pub fn await_up(&self, simulator: &mut Simulator) {
        let deadline = Instant::now() + Duration::from_mins(1);
        loop {
            assert!(
                simulator.child.try_wait().expect("child").is_none(),
                "robot-sim-serve exited"
            );
            if let Ok((200, _)) = self.call("GET", "/world/doors", "") {
                return;
            }
            assert!(Instant::now() <= deadline, "the entrance never answered");
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

/// A fleet token for a Developer, signed with [`SECRET`].
fn token() -> String {
    let exp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 600;
    jsonwebtoken::encode(
        &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
        &json!({
            "sub": Uuid::new_v4(),
            "role": "Developer",
            "token_type": "fleet_access",
            "exp": exp,
        }),
        &jsonwebtoken::EncodingKey::from_secret(SECRET.as_bytes()),
    )
    .unwrap()
}

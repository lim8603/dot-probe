//! Seeing and withdrawing a reserved world swap over HTTP (ADR-039 Amendment 4).
//!
//! While a swap is reserved no new work starts, so the operator has to see what
//! the swap waits for and be able to call it off. Reading takes any access token;
//! withdrawing changes what the whole site runs on, so it takes Administrator.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;
use uuid::Uuid;

use probe_fleet_server::fleet_core::SwapBlockers;
use probe_fleet_server::runtime::WorldStatus;
use probe_fleet_server::serve::{FleetUpdate, ReplaySources, ServerCommand, ws_router};
use probe_fleet_server::ws_auth::WsAuth;

const SECRET: &[u8] = b"an-integration-test-secret-of-32-bytes-plus";

#[derive(Serialize)]
struct Claims {
    sub: Uuid,
    role: String,
    token_type: &'static str,
    exp: i64,
    iat: i64,
}

fn token_with_role(role: &str) -> String {
    let iat = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_secs(),
    )
    .expect("timestamp fits i64");
    encode(
        &Header::new(Algorithm::HS256),
        &Claims {
            sub: Uuid::new_v4(),
            role: role.to_owned(),
            token_type: "access",
            exp: iat + 900,
            iat,
        },
        &EncodingKey::from_secret(SECRET),
    )
    .expect("encode")
}

/// Serve the router with a stand-in tick task holding one reserved swap that
/// waits for one mission.
async fn serve_world() -> u16 {
    let (updates, _) = broadcast::channel::<FleetUpdate>(16);
    let (commands, mut rx) = tokio::sync::mpsc::channel(8);
    let mission = Uuid::new_v4();
    let reserved = Arc::new(AtomicBool::new(true));
    tokio::spawn(async move {
        while let Some(command) = rx.recv().await {
            match command {
                ServerCommand::WorldStatus { reply } => {
                    let on = reserved.load(Ordering::SeqCst);
                    let _ = reply.send(WorldStatus {
                        current: Some("h1".to_owned()),
                        reserved: on,
                        reserved_hash: on.then(|| "h2".to_owned()),
                        layout: None,
                        reserved_layout: None,
                        blockers: SwapBlockers {
                            missions: if on { vec![mission] } else { Vec::new() },
                            charging: Vec::new(),
                            parking: Vec::new(),
                        },
                    });
                }
                ServerCommand::WithdrawWorld { reply } => {
                    let was = reserved.swap(false, Ordering::SeqCst);
                    let _ = reply.send(was.then(|| Some("h2".to_owned())));
                }
                _ => {}
            }
        }
    });
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        commands,
        probe_fleet_server::ledger::Intake::Volatile,
        probe_fleet_server::serve::RunInfo::default(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let port = listener.local_addr().expect("local addr").port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    port
}

/// One request over a raw socket; returns (status, body).
async fn call(port: u16, method: &str, path: &str, role: &str) -> (u16, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Length: 0\r\nAuthorization: Bearer {}\r\n\r\n",
        token_with_role(role)
    );
    socket.write_all(request.as_bytes()).await.expect("write");
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).await.expect("read");
    let text = String::from_utf8_lossy(&raw).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("status line");
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_owned())
        .unwrap_or_default();
    (status, body)
}

#[tokio::test]
async fn any_access_token_sees_what_the_swap_waits_for() {
    let port = serve_world().await;
    let (status, body) = call(port, "GET", "/world", "Operator").await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(json["current_hash"], "h1");
    assert_eq!(json["reserved"], true);
    assert_eq!(json["reserved_hash"], "h2");
    assert_eq!(json["blocking_missions"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn withdrawing_takes_administrator() {
    let port = serve_world().await;
    for role in ["Operator", "Manager"] {
        let (status, body) = call(port, "POST", "/world/withdraw", role).await;
        assert_eq!(status, 403, "{role}: {body}");
    }
    let (status, body) = call(port, "POST", "/world/withdraw", "Administrator").await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"reserved\":false"), "{body}");

    // Nothing left to withdraw.
    let (status, body) = call(port, "POST", "/world/withdraw", "Administrator").await;
    assert_eq!(status, 409, "{body}");
}

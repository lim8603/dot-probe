//! Who may submit which console order over `POST /orders`.
//!
//! A software update changes what runs on a robot's host, so it takes the same
//! rung as the Solution Server's host install (Administrator and above); the
//! field orders (transport, move, job template) stay open to every role.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;
use uuid::Uuid;

use probe_fleet_server::fleet_core::ProcessOutcome;
use probe_fleet_server::ids::OrderId;
use probe_fleet_server::ledger::Intake;
use probe_fleet_server::serve::{FleetUpdate, ReplaySources, ServerCommand, ws_router};
use probe_fleet_server::ws_auth::WsAuth;

const SECRET: &[u8] = b"an-integration-test-secret-of-32-bytes-plus";

const SOFTWARE_UPDATE: &str =
    r#"{"kind":"software_update","release_id":"rel-1","robots":["SIM-01"]}"#;
const TRANSPORT: &str =
    r#"{"kind":"transport","origin":"A","destination":"B","payload_type":"box"}"#;
const MOVE: &str = r#"{"kind":"move","destination":"B"}"#;
const JOB_TEMPLATE: &str = r#"{"kind":"job_template","template_id":"tpl-1"}"#;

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

/// Serve the router with a stand-in tick task that accepts every order it is
/// handed, so a `200` means the request cleared the gate.
async fn serve_orders() -> u16 {
    serve_orders_through(Intake::Volatile, Arc::new(AtomicUsize::new(0))).await
}

/// [`serve_orders`] writing through `intake`; `handed_on` counts the orders
/// that reached the tick task.
async fn serve_orders_through(intake: Intake, handed_on: Arc<AtomicUsize>) -> u16 {
    let (updates, _) = broadcast::channel::<FleetUpdate>(16);
    let (commands, mut rx) = tokio::sync::mpsc::channel(8);
    tokio::spawn(async move {
        while let Some(command) = rx.recv().await {
            if let ServerCommand::SubmitOrder { reply, .. } = command {
                handed_on.fetch_add(1, Ordering::SeqCst);
                let _ = reply.send(ProcessOutcome::Accepted {
                    order_id: OrderId::new(),
                    mission_ids: Vec::new(),
                });
            }
        }
    });
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        commands,
        intake,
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

/// One `POST /orders` with a JSON body over a raw socket; returns (status, body).
async fn post_order(port: u16, json: &str, role: &str) -> (u16, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let request = format!(
        "POST /orders HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\
         Authorization: Bearer {}\r\n\r\n{json}",
        json.len(),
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
async fn a_software_update_below_administrator_is_forbidden() {
    let port = serve_orders().await;
    for role in ["Operator", "Manager"] {
        let (status, body) = post_order(port, SOFTWARE_UPDATE, role).await;
        assert_eq!(status, 403, "{role} may not update software: {body}");
    }
}

#[tokio::test]
async fn a_software_update_from_administrator_and_above_is_admitted() {
    let port = serve_orders().await;
    for role in ["Administrator", "Developer"] {
        let (status, body) = post_order(port, SOFTWARE_UPDATE, role).await;
        assert_eq!(status, 200, "{role} may update software: {body}");
        assert!(body.contains("\"accepted\":true"), "{body}");
    }
}

#[tokio::test]
async fn field_orders_stay_open_to_an_operator() {
    let port = serve_orders().await;
    for json in [TRANSPORT, MOVE, JOB_TEMPLATE] {
        let (status, body) = post_order(port, json, "Operator").await;
        assert_eq!(status, 200, "operator may submit {json}: {body}");
        assert!(body.contains("\"accepted\":true"), "{body}");
    }
}

/// Without a ledger the order is refused and never reaches the tick: the
/// console keeps it and the operator resubmits (ADR-077).
#[tokio::test]
async fn without_a_ledger_an_order_is_refused_and_not_handed_on() {
    let handed_on = Arc::new(AtomicUsize::new(0));
    let port = serve_orders_through(Intake::Unavailable, Arc::clone(&handed_on)).await;
    for json in [TRANSPORT, MOVE, JOB_TEMPLATE] {
        let (status, body) = post_order(port, json, "Operator").await;
        assert_eq!(status, 200, "{json}: {body}");
        assert!(body.contains(r#""accepted":false"#), "{body}");
        assert!(body.contains(r#""rejection":"FleetNotReady""#), "{body}");
    }
    assert_eq!(handed_on.load(Ordering::SeqCst), 0);
}

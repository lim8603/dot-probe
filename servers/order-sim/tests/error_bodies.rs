//! Every error the console surface answers is the JSON error body (ADR-076), the
//! ones the HTTP framework words itself included.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::Arc;

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use probe_order_sim_server::SimSnapshot;
use probe_order_sim_server::http::{
    Control, ControlOutcome, OrderWithdrawer, RunControl, SnapshotSource, TokenVerifier,
    WithdrawFailure, router,
};

const SECRET: &[u8] = b"shared-with-solution-and-fleet";

/// A simulator no solution has started, whose fleet cannot be reached for the
/// order `lost` and does not take any other.
struct Idle;

impl SnapshotSource for Idle {
    fn snapshot(&self) -> SimSnapshot {
        unreachable!("no refused request reads the state")
    }
}

impl RunControl for Idle {
    fn apply(&self, _control: Control) -> ControlOutcome {
        ControlOutcome::NotStartedByASolution
    }
}

#[async_trait::async_trait]
impl OrderWithdrawer for Idle {
    async fn withdraw(&self, external_id: &str) -> Result<bool, WithdrawFailure> {
        match external_id {
            "lost" => Err(WithdrawFailure::Unreachable("connect refused".to_owned())),
            "refused" => Err(WithdrawFailure::Refused(
                "order ledger unavailable".to_owned(),
            )),
            _ => Ok(false),
        }
    }
}

async fn serve_console() -> u16 {
    let idle = Arc::new(Idle);
    let app = router(
        Arc::clone(&idle) as Arc<dyn SnapshotSource>,
        Arc::clone(&idle) as Arc<dyn OrderWithdrawer>,
        idle,
        Arc::new(TokenVerifier::from_secret(SECRET)),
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

fn token(role: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after epoch")
        .as_secs();
    jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &serde_json::json!({
            "sub": "00000000-0000-0000-0000-000000000001",
            "role": role,
            "token_type": "fleet_access",
            "exp": now + 300,
        }),
        &jsonwebtoken::EncodingKey::from_secret(SECRET),
    )
    .expect("encode")
}

/// The status, `reason_code` and CORS header of an error, its body checked to be
/// the JSON error body.
async fn refused(port: u16, request_line: &str, role: Option<&str>) -> (u16, Option<String>, bool) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let auth = role.map_or(String::new(), |role| {
        format!("Authorization: Bearer {}\r\n", token(role))
    });
    let request = format!(
        "{request_line} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Length: 0\r\n{auth}\r\n"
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
    let (head, body) = text.split_once("\r\n\r\n").expect("a head and a body");
    let head = head.to_ascii_lowercase();
    assert!(
        head.contains("content-type: application/json"),
        "{request_line} answers {status} as plain text: {body}"
    );
    let parsed: Value = serde_json::from_str(body).expect("a json body");
    assert!(
        parsed["error"].as_str().is_some_and(|e| !e.is_empty()),
        "{request_line}: no `error` in {body}"
    );
    (
        status,
        parsed["reason_code"].as_str().map(str::to_owned),
        head.contains("access-control-allow-origin: *"),
    )
}

#[tokio::test]
async fn a_handlers_refusal_is_the_error_body_with_its_code() {
    let port = serve_console().await;
    for (line, role, status, code) in [
        ("GET /state", None, 401, Some("order_sim.token_refused")),
        (
            "GET /state",
            Some("Operator"),
            403,
            Some("order_sim.role_required"),
        ),
        (
            "POST /control/start",
            Some("Developer"),
            409,
            Some("order_sim.not_started"),
        ),
        (
            "POST /orders/held/cancel",
            Some("Developer"),
            409,
            Some("order_sim.withdrawal_not_taken"),
        ),
        (
            "POST /orders/lost/cancel",
            Some("Developer"),
            502,
            Some("order_sim.fleet_unreachable"),
        ),
        (
            "POST /orders/refused/cancel",
            Some("Developer"),
            502,
            Some("order_sim.withdrawal_refused"),
        ),
        ("POST /control/pause", Some("Developer"), 404, None),
    ] {
        let got = refused(port, line, role).await;
        assert_eq!(got, (status, code.map(str::to_owned), true), "{line}");
    }
}

/// A route or method this server does not have is the same body.
#[tokio::test]
async fn the_frameworks_own_refusals_are_the_error_body_too() {
    let port = serve_console().await;
    for (line, status) in [("GET /nowhere", 404), ("DELETE /state", 405)] {
        let (got, code, _) = refused(port, line, Some("Developer")).await;
        assert_eq!((got, code), (status, None), "{line}");
    }
}

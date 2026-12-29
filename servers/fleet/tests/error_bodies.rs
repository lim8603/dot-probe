//! Every error the REST surface answers is the JSON error body (ADR-076), the
//! ones the HTTP framework words itself included. And a browser on another origin may
//! send every request the API document describes.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::sync::Arc;

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;

use probe_fleet_server::ledger::Intake;
use probe_fleet_server::serve::{ReplaySources, ServerCommand, ws_router};
use probe_fleet_server::ws_auth::WsAuth;

use common::auth::{SECRET, token_as};

/// Serve the router with a stand-in tick task: it holds no reserved world and
/// answers nothing else.
async fn serve_rest() -> u16 {
    let (updates, _) = broadcast::channel::<Arc<str>>(16);
    let (commands, mut rx) = tokio::sync::mpsc::channel(8);
    tokio::spawn(async move {
        while let Some(command) = rx.recv().await {
            if let ServerCommand::WithdrawWorld { reply } = command {
                let _ = reply.send(None);
            }
        }
    });
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        commands,
        Intake::Volatile,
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

/// One request over a raw socket; returns (status, head, body).
async fn ask(
    port: u16,
    request_line: &str,
    role: Option<&str>,
    body: &str,
) -> (u16, String, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let auth = role.map_or(String::new(), |role| {
        format!("Authorization: Bearer {}\r\n", token_as(role))
    });
    let request = format!(
        "{request_line} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n{auth}\r\n{body}",
        body.len(),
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
    (status, head.to_ascii_lowercase(), body.to_owned())
}

/// The status, `reason_code` and CORS header of an error, its body checked to be
/// the JSON error body.
async fn refused(
    port: u16,
    request_line: &str,
    role: Option<&str>,
    body: &str,
) -> (u16, Option<String>, bool) {
    let (status, head, text) = ask(port, request_line, role, body).await;
    assert!(
        head.contains("content-type: application/json"),
        "{request_line} answers {status} as plain text: {text}"
    );
    let parsed: Value = serde_json::from_str(&text).expect("a json body");
    assert!(
        parsed["error"].as_str().is_some_and(|e| !e.is_empty()),
        "{request_line}: no `error` in {text}"
    );
    (
        status,
        parsed["reason_code"].as_str().map(str::to_owned),
        head.contains("access-control-allow-origin: *"),
    )
}

/// The refusals the handlers word, each under its status, coded where a person
/// can act on it, and still readable across origins.
#[tokio::test]
async fn a_handlers_refusal_is_the_error_body_with_its_code() {
    let port = serve_rest().await;
    let redirect = "POST /missions/00000000-0000-0000-0000-000000000001/redirect";
    for (line, role, body, status, code) in [
        ("GET /status", None, "", 401, Some("fleet.token_refused")),
        (
            "POST /estop/release",
            Some("Operator"),
            "",
            403,
            Some("fleet.administrator_required"),
        ),
        (
            "POST /world/withdraw",
            Some("Administrator"),
            "",
            409,
            Some("fleet.no_world_swap_reserved"),
        ),
        (
            "GET /rewind/manifest",
            Some("Operator"),
            "",
            503,
            Some("fleet.recording_off"),
        ),
        (
            "GET /timeline/summary",
            Some("Operator"),
            "",
            503,
            Some("fleet.history_off"),
        ),
        (
            "GET /orders/endings",
            Some("Operator"),
            "",
            503,
            Some("fleet.ledger_not_reached"),
        ),
        // The stand-in tick drops every other reply, as a stopping loop does.
        (
            "GET /missions/held",
            Some("Operator"),
            "",
            503,
            Some("fleet.not_answering"),
        ),
        (redirect, Some("Operator"), r#"{"place":""}"#, 400, None),
        ("POST /orders", Some("Operator"), "{", 400, None),
    ] {
        let got = refused(port, line, role, body).await;
        assert_eq!(got, (status, code.map(str::to_owned), true), "{line}");
    }
}

/// What the framework refuses before a handler runs is the same body: a path or
/// query that does not parse, a route or method that is not served, and `/ws`
/// asked without an upgrade.
#[tokio::test]
async fn the_frameworks_own_refusals_are_the_error_body_too() {
    let port = serve_rest().await;
    for (line, status) in [
        ("GET /robots/not-a-uuid/drive-limits", 400),
        ("GET /orders/endings?days=soon", 400),
        ("GET /nowhere", 404),
        ("DELETE /status", 405),
        ("GET /ws", 400),
    ] {
        let got = refused(port, line, Some("Operator"), "").await;
        assert_eq!(got, (status, None, true), "{line}");
    }
}

/// A browser asks before it sends a request with a bearer header or a JSON body from another
/// origin, and sends nothing the answer does not allow. So every path the API document lists
/// allows its methods, and `content-type` where one of them takes a body.
#[tokio::test]
async fn a_browser_may_send_every_request_the_document_describes() {
    let port = serve_rest().await;
    let document =
        serde_json::to_value(<probe_fleet_server::openapi::ApiDoc as utoipa::OpenApi>::openapi())
            .expect("the document");
    let mut refused = Vec::new();
    for (path, operations) in document["paths"].as_object().expect("paths") {
        let asked = path.replace("{id}", "00000000-0000-0000-0000-000000000001");
        assert!(!asked.contains('{'), "{path}: a parameter to fill in");
        let (_, head, _) = ask(port, &format!("OPTIONS {asked}"), None, "").await;
        let allows = |header: &str, value: &str| {
            let lines = head.lines().filter_map(|line| line.split_once(": "));
            let mut of_it = lines.filter(|(name, _)| *name == header);
            of_it.any(|(_, listed)| listed.split(", ").any(|one| one == value))
        };
        for (method, operation) in operations.as_object().expect("operations") {
            if !allows("access-control-allow-methods", method)
                || !allows("access-control-allow-headers", "authorization")
                || operation.get("requestBody").is_some()
                    && !allows("access-control-allow-headers", "content-type")
            {
                refused.push(format!("{method} {path}"));
            }
        }
    }
    assert!(refused.is_empty(), "a browser may not send {refused:?}");
}

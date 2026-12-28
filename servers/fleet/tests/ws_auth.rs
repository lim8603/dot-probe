//! `/ws` handshake authentication over a real socket (ADR-029).
//!
//! The unit tests in `ws_auth` cover token verification in isolation; these
//! drive an actual TCP listener with an actual WebSocket client, which is the
//! only way to prove two things a router-level assertion cannot:
//!
//! - **The subprotocol echo is accepted.** A client that offers subprotocols
//!   fails the connection itself when the server selects none: the server can
//!   look perfectly correct while every browser refuses to connect.
//! - **The expiry close actually arrives**, with the private code the client
//!   distinguishes from an ordinary drop.
//!
//! The console's E2E suite intercepts `/ws` with Playwright's `routeWebSocket`,
//! so no browser test ever reaches this handshake; that is why the coverage has
//! to live here.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::http::{self, StatusCode};
use uuid::Uuid;

use probe_fleet_server::serve::{FleetUpdate, ReplaySources, ws_router};
use probe_fleet_server::ws_auth::{CLOSE_TOKEN_EXPIRED, WS_SUBPROTOCOL, WsAuth};

const SECRET: &[u8] = b"an-integration-test-secret-of-32-bytes-plus";

#[derive(Serialize)]
struct Claims {
    sub: Uuid,
    role: String,
    token_type: &'static str,
    exp: i64,
    iat: i64,
}

fn now() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_secs(),
    )
    .expect("timestamp fits i64")
}

fn token(token_type: &'static str, ttl_secs: i64) -> String {
    let iat = now();
    encode(
        &Header::new(Algorithm::HS256),
        &Claims {
            sub: Uuid::new_v4(),
            role: "Operator".to_owned(),
            token_type,
            exp: iat + ttl_secs,
            iat,
        },
        &EncodingKey::from_secret(SECRET),
    )
    .expect("encode")
}

/// Serve `/ws` on an ephemeral port; returns the port and a fanout sender the
/// test can push frames through.
async fn serve_ws() -> (u16, broadcast::Sender<Arc<str>>) {
    let (updates, _) = broadcast::channel::<Arc<str>>(16);
    // `/orders` is unexercised here; hand it a live-but-unread command channel.
    let (commands, _rx) = tokio::sync::mpsc::channel(1);
    let app = ws_router(
        updates.clone(),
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
    (port, updates)
}

/// An empty fleet's frame at `sim_time_ms`, serialized as the loop serializes it.
fn frame_at(sim_time_ms: u64) -> Arc<str> {
    let update = FleetUpdate {
        sim_time_ms,
        wall_time_ms: 0,
        robots: vec![],
        events: vec![],
        missions: vec![],
        orders: vec![],
        zones: vec![],
        chargers: vec![],
        estop: None,
        alarms: vec![],
    };
    serde_json::to_string(&update).expect("encode").into()
}

/// Build the handshake request a browser would send, with the offered
/// subprotocol list under our control.
fn handshake(port: u16, protocols: Option<&str>) -> http::Request<()> {
    let mut request = format!("ws://127.0.0.1:{port}/ws")
        .into_client_request()
        .expect("client request");
    // `into_client_request` fills the standard handshake headers; a fresh key
    // per request keeps them independent.
    request.headers_mut().insert(
        http::header::SEC_WEBSOCKET_KEY,
        generate_key().parse().expect("key header"),
    );
    if let Some(protocols) = protocols {
        request.headers_mut().insert(
            http::header::SEC_WEBSOCKET_PROTOCOL,
            protocols.parse().expect("protocol header"),
        );
    }
    request
}

fn offered(token: &str) -> String {
    format!("{WS_SUBPROTOCOL}, bearer.{token}")
}

/// The status a refused handshake came back with, or `None` if it succeeded.
async fn refused_status(port: u16, protocols: Option<&str>) -> Option<StatusCode> {
    match tokio_tungstenite::connect_async(handshake(port, protocols)).await {
        Ok(_) => None,
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => Some(response.status()),
        Err(e) => panic!("unexpected transport error: {e}"),
    }
}

/// A valid access token opens the socket, and the server selects the
/// subprotocol — without the echo a browser drops the connection on its own.
#[tokio::test]
async fn a_valid_access_token_opens_the_socket_and_echoes_the_subprotocol() {
    let (port, updates) = serve_ws().await;
    let (stream, response) = tokio_tungstenite::connect_async(handshake(
        port,
        Some(&offered(&token("fleet_access", 900))),
    ))
    .await
    .expect("handshake accepted");

    assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);
    assert_eq!(
        response
            .headers()
            .get(http::header::SEC_WEBSOCKET_PROTOCOL)
            .and_then(|v| v.to_str().ok()),
        Some(WS_SUBPROTOCOL),
        "the server must select the subprotocol the client offered"
    );

    // And the authenticated socket actually carries the fanout.
    let mut stream = stream;
    updates.send(frame_at(42)).expect("a subscriber exists");
    let frame = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("a frame within 2s")
        .expect("stream open")
        .expect("frame ok");
    let text = frame.into_text().expect("a text frame");
    assert!(
        text.contains("\"sim_time_ms\":42"),
        "the authenticated socket should carry the fanout, got: {text}"
    );
}

/// A client that falls behind the fanout skips to the frames still held rather
/// than lose its socket: each frame is the whole fleet, so a reconnect and its
/// bootstrap would buy nothing.
#[tokio::test]
async fn a_client_that_falls_behind_skips_ahead_and_stays_open() {
    let (port, updates) = serve_ws().await;
    let (mut stream, _) = tokio_tungstenite::connect_async(handshake(
        port,
        Some(&offered(&token("fleet_access", 900))),
    ))
    .await
    .expect("handshake accepted");
    // Sent without yielding: on this one-thread runtime the socket's task reads
    // none of them until the test waits, ten past the channel's sixteen.
    for tick in 0..26 {
        updates.send(frame_at(tick)).expect("a subscriber exists");
    }
    let frame = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("a frame within 2s")
        .expect("stream open")
        .expect("frame ok");
    let text = frame.into_text().expect("a text frame");
    assert!(
        text.contains("\"sim_time_ms\":10"),
        "the oldest frame still held comes first, got: {text}"
    );
}

/// A client that offers no subprotocol, or the subprotocol without a bearer
/// token, is refused: an open fanout on a JWT-protected product is the hole this
/// closes.
#[tokio::test]
async fn an_unauthenticated_handshake_is_refused() {
    let (port, _updates) = serve_ws().await;
    assert_eq!(
        refused_status(port, None).await,
        Some(StatusCode::UNAUTHORIZED)
    );
    assert_eq!(
        refused_status(port, Some(WS_SUBPROTOCOL)).await,
        Some(StatusCode::UNAUTHORIZED)
    );
}

/// Garbage, a foreign signature, and a refresh token are all refused the same
/// way — the client learns nothing about which.
#[tokio::test]
async fn a_bad_credential_is_refused() {
    let (port, _updates) = serve_ws().await;

    assert_eq!(
        refused_status(port, Some(&offered("not-a-jwt"))).await,
        Some(StatusCode::UNAUTHORIZED)
    );

    let foreign = encode(
        &Header::new(Algorithm::HS256),
        &Claims {
            sub: Uuid::new_v4(),
            role: "Administrator".to_owned(),
            token_type: "fleet_access",
            exp: now() + 900,
            iat: now(),
        },
        &EncodingKey::from_secret(b"a-completely-different-secret-key-value"),
    )
    .expect("encode");
    assert_eq!(
        refused_status(port, Some(&offered(&foreign))).await,
        Some(StatusCode::UNAUTHORIZED)
    );

    // A refresh token is a credential for minting, not for reading the fleet.
    assert_eq!(
        refused_status(port, Some(&offered(&token("refresh", 900)))).await,
        Some(StatusCode::UNAUTHORIZED)
    );

    // Solution's own access token stays with Solution; the fleet takes its own.
    assert_eq!(
        refused_status(port, Some(&offered(&token("access", 900)))).await,
        Some(StatusCode::UNAUTHORIZED)
    );
}

/// The socket must not outlive the credential that opened it, and it has to say
/// *why* it closed: the client answers 4401 by refreshing, and anything else by
/// reconnecting with the token it already has.
#[tokio::test]
async fn the_socket_closes_with_4401_when_the_token_expires() {
    let (port, _updates) = serve_ws().await;
    // Inside the 60s validation leeway, so the handshake passes and only the
    // server-side lifetime is under test.
    let (mut stream, _) = tokio_tungstenite::connect_async(handshake(
        port,
        Some(&offered(&token("fleet_access", 1))),
    ))
    .await
    .expect("handshake accepted");

    let close = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(message) = stream.next().await {
            if let Ok(tokio_tungstenite::tungstenite::Message::Close(frame)) = message {
                return frame;
            }
        }
        None
    })
    .await
    .expect("a close within 5s")
    .expect("a close frame with a reason");

    assert_eq!(u16::from(close.code), CLOSE_TOKEN_EXPIRED);
}

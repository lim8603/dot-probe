//! `GET /status` carries how far the order-event stream is behind the ledger
//! (ADR-077 ⑤): the count of committed events not yet on the stream and the age
//! of the oldest. No database is needed — the relay's measurement is set
//! directly.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::Arc;
use std::time::Duration;

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use probe_fleet_server::ledger::Intake;
use probe_fleet_server::ledger_stream::StreamLag;
use probe_fleet_server::serve::{ReplaySources, RunInfo, ws_router};
use probe_fleet_server::ws_auth::WsAuth;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{broadcast, mpsc};
use uuid::Uuid;

const SECRET: &[u8] = b"an-integration-test-secret-of-32-bytes-plus";

#[derive(serde::Serialize)]
struct Claims {
    sub: Uuid,
    role: String,
    token_type: &'static str,
    exp: i64,
    iat: i64,
}

fn token() -> String {
    let iat = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap();
    encode(
        &Header::new(Algorithm::HS256),
        &Claims {
            sub: Uuid::new_v4(),
            role: "viewer".to_owned(),
            token_type: "fleet_access",
            exp: iat + 900,
            iat,
        },
        &EncodingKey::from_secret(SECRET),
    )
    .unwrap()
}

/// Serves the REST surface with `stream_lag` as the run's relay measurement.
async fn serve(stream_lag: Option<Arc<StreamLag>>) -> u16 {
    let (updates, _) = broadcast::channel(4);
    let (commands, _commands) = mpsc::channel(4);
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        commands,
        Intake::Volatile,
        RunInfo {
            stream_lag,
            ..RunInfo::default()
        },
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    port
}

async fn status(port: u16) -> serde_json::Value {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let request = format!(
        "GET /status HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Authorization: Bearer {}\r\n\r\n",
        token()
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n").expect("a response");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    serde_json::from_str(body).expect("a JSON body")
}

/// A relay behind the ledger shows its backlog on `/status`, and one that has
/// caught up shows none. One that has not measured yet shows neither: nothing is
/// known, which is not "caught up".
#[tokio::test]
async fn status_shows_how_far_the_order_stream_is_behind() {
    let unmeasured = status(serve(Some(Arc::new(StreamLag::default()))).await).await;
    assert!(unmeasured["unsent_order_events"].is_null(), "{unmeasured}");
    assert!(unmeasured["oldest_unsent_order_event_age_ms"].is_null());

    let caught_up = status(serve(Some(Arc::new(StreamLag::measured(0, None)))).await).await;
    assert_eq!(caught_up["unsent_order_events"], 0);
    assert!(caught_up["oldest_unsent_order_event_age_ms"].is_null());

    let lag = StreamLag::measured(3, Some(Duration::from_millis(2_500)));
    let behind = status(serve(Some(Arc::new(lag))).await).await;
    assert_eq!(behind["unsent_order_events"], 3);
    assert_eq!(behind["oldest_unsent_order_event_age_ms"], 2_500);
}

/// A fleet that copies nothing to a stream says so rather than reporting zero.
#[tokio::test]
async fn status_names_no_backlog_when_nothing_is_copied() {
    let port = serve(None).await;
    let body = status(port).await;
    assert!(body["unsent_order_events"].is_null(), "{body}");
    assert!(body["oldest_unsent_order_event_age_ms"].is_null(), "{body}");
}

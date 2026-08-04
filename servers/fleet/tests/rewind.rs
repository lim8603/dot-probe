//! `GET /rewind` over a real socket (ADR-003 Live Rewind, #119).
//!
//! Drives the same router the runner serves, backed by a preloaded
//! `MemoryStream`, and asserts the three surface behaviours the console
//! depends on: the bearer gate, the 503 when no stream is configured, and a
//! window read that returns frames + events oldest-first as JSON.
#![cfg(feature = "serve")]

use std::sync::Arc;

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;
use uuid::Uuid;

use probe_event_stream::{EventStream, MemoryStream, StreamEvent};
use probe_fleet_server::serve::{FleetUpdate, ws_router};
use probe_fleet_server::wire::REWIND_FRAME_KIND;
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

fn access_token() -> String {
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
            role: "Operator".to_owned(),
            token_type: "access",
            exp: iat + 900,
            iat,
        },
        &EncodingKey::from_secret(SECRET),
    )
    .expect("encode")
}

/// Serve the router on an ephemeral port with the given stream and segment
/// directory.
async fn serve_router(
    stream: Option<Arc<dyn EventStream>>,
    rewind_dir: Option<std::path::PathBuf>,
) -> u16 {
    let (updates, _) = broadcast::channel::<FleetUpdate>(16);
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        stream,
        rewind_dir,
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

/// One HTTP/1.1 request over a raw socket; returns the full response text.
async fn http_raw(port: u16, method: &str, path_query: &str, bearer: Option<&str>) -> String {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let auth = bearer.map_or_else(String::new, |t| format!("Authorization: Bearer {t}\r\n"));
    let request = format!(
        "{method} {path_query} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n{auth}\r\n"
    );
    socket.write_all(request.as_bytes()).await.expect("write");
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).await.expect("read");
    String::from_utf8_lossy(&raw).into_owned()
}

/// One HTTP/1.1 GET over a raw socket; returns (status, body).
async fn http_get(port: u16, path_query: &str, bearer: Option<&str>) -> (u16, String) {
    let text = http_raw(port, "GET", path_query, bearer).await;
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

/// A stream preloaded like a short run: two frames around one event.
async fn preloaded_stream() -> Arc<dyn EventStream> {
    let stream = MemoryStream::new();
    stream
        .publish(&[
            StreamEvent::new(100, REWIND_FRAME_KIND, r#"{"sim_time_ms":100,"robots":[]}"#),
            StreamEvent::new(150, "MissionStarted", r#"{"type":"MissionStarted"}"#),
            StreamEvent::new(200, REWIND_FRAME_KIND, r#"{"sim_time_ms":200,"robots":[]}"#),
        ])
        .await
        .expect("preload");
    Arc::new(stream)
}

/// The read path: an authenticated window read returns the entries oldest
/// first, and the window bounds actually bound.
#[tokio::test]
async fn an_authenticated_window_read_returns_entries() {
    let port = serve_router(Some(preloaded_stream().await), None).await;
    let token = access_token();

    let (status, body) = http_get(port, "/rewind?from_ms=0&to_ms=1000", Some(&token)).await;
    assert_eq!(status, 200, "body: {body}");
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json body");
    let entries = parsed["entries"].as_array().expect("entries array");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["sim_time_ms"], 100);
    assert_eq!(entries[0]["kind"], REWIND_FRAME_KIND);
    assert_eq!(entries[1]["kind"], "MissionStarted");

    // The frame payload round-trips as parseable FleetUpdate JSON.
    let payload: serde_json::Value =
        serde_json::from_str(entries[2]["payload"].as_str().expect("payload string"))
            .expect("frame payload json");
    assert_eq!(payload["sim_time_ms"], 200);

    // A narrower window keeps only what falls inside it.
    let (status, body) = http_get(port, "/rewind?from_ms=150&to_ms=160", Some(&token)).await;
    assert_eq!(status, 200);
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json body");
    assert_eq!(parsed["entries"].as_array().expect("entries").len(), 1);
}

/// Same gate as `/ws`: no token, garbage, or a refresh token are all 401.
#[tokio::test]
async fn the_bearer_gate_refuses_bad_credentials() {
    let port = serve_router(Some(preloaded_stream().await), None).await;

    let (status, _) = http_get(port, "/rewind?from_ms=0&to_ms=1000", None).await;
    assert_eq!(status, 401);

    let (status, _) = http_get(port, "/rewind?from_ms=0&to_ms=1000", Some("not-a-jwt")).await;
    assert_eq!(status, 401);

    let refresh = {
        let iat = 1_700_000_000;
        encode(
            &Header::new(Algorithm::HS256),
            &Claims {
                sub: Uuid::new_v4(),
                role: "Operator".to_owned(),
                token_type: "refresh",
                exp: iat + 999_999_999,
                iat,
            },
            &EncodingKey::from_secret(SECRET),
        )
        .expect("encode")
    };
    let (status, _) = http_get(port, "/rewind?from_ms=0&to_ms=1000", Some(&refresh)).await;
    assert_eq!(status, 401);
}

/// Without a configured stream the surface says so — 503, not an empty 200
/// that would read as "nothing happened".
#[tokio::test]
async fn no_stream_answers_service_unavailable() {
    let port = serve_router(None, None).await;
    let (status, _) = http_get(port, "/rewind?from_ms=0&to_ms=1000", Some(&access_token())).await;
    assert_eq!(status, 503);
}

/// Fresh scratch dir holding two sealed segments (sim 100.0–100.5 s /
/// 102–103 s) — cleaned at the start, panic-safe (A10). Sim times are spaced
/// in whole seconds because `span_secs` is the window unit.
fn segment_dir(tag: &str) -> std::path::PathBuf {
    use probe_fleet_server::recorder::{RecorderConfig, SegmentRecorder};
    let dir = std::env::temp_dir().join(format!("probe-rewind-http-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = SegmentRecorder::new(RecorderConfig {
        dir: dir.clone(),
        segment_ms: 1_000,
        retention_ms: u64::MAX,
    })
    .expect("recorder");
    rec.append(
        &[
            StreamEvent::new(
                100_000,
                REWIND_FRAME_KIND,
                r#"{"sim_time_ms":100000,"robots":[]}"#,
            ),
            StreamEvent::new(100_500, "MissionStarted", r#"{"type":"MissionStarted"}"#),
        ],
        1_000,
    )
    .expect("segment 1");
    // Wall crosses the rotation boundary — the first segment seals.
    rec.append(
        &[
            StreamEvent::new(
                102_000,
                REWIND_FRAME_KIND,
                r#"{"sim_time_ms":102000,"robots":[]}"#,
            ),
            StreamEvent::new(
                103_000,
                REWIND_FRAME_KIND,
                r#"{"sim_time_ms":103000,"robots":[]}"#,
            ),
        ],
        2_100,
    )
    .expect("segment 2");
    rec.close_segment().expect("seal");
    dir
}

/// `GET /rewind/manifest` over the socket: both sealed segments with their
/// ranges, one run, and the live-tail flag mirroring the stream config.
#[tokio::test]
async fn the_manifest_lists_sealed_segments() {
    let port = serve_router(
        Some(preloaded_stream().await),
        Some(segment_dir("manifest")),
    )
    .await;

    let (status, body) = http_get(port, "/rewind/manifest", Some(&access_token())).await;
    assert_eq!(status, 200, "body: {body}");
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json body");
    let segments = parsed["segments"].as_array().expect("segments");
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[0]["sim_from_ms"], 100_000);
    assert_eq!(segments[0]["sim_to_ms"], 100_500);
    assert_eq!(segments[1]["sim_from_ms"], 102_000);
    assert_eq!(segments[1]["sim_to_ms"], 103_000);
    assert_eq!(segments[0]["run"], 0);
    assert_eq!(segments[1]["run"], 0);
    assert_eq!(segments[0]["seekable"], true);
    assert_eq!(parsed["has_live_tail"], true);
    assert!(parsed["max_span_secs"].as_u64().expect("max span") > 0);
}

/// `GET /rewind/window`: a head inside the sealed history returns only that
/// span; a head past it stitches the live tail (the event stream) on — the
/// closed/open seam of ADR-042.
#[tokio::test]
async fn a_window_reads_sealed_history_and_stitches_the_live_tail() {
    // Stream = the run's live tail, continuing past the sealed sim 103 s.
    let stream = MemoryStream::new();
    stream
        .publish(&[
            StreamEvent::new(
                103_500,
                REWIND_FRAME_KIND,
                r#"{"sim_time_ms":103500,"robots":[]}"#,
            ),
            StreamEvent::new(
                110_000,
                REWIND_FRAME_KIND,
                r#"{"sim_time_ms":110000,"robots":[]}"#,
            ),
        ])
        .await
        .expect("preload tail");
    let port = serve_router(Some(Arc::new(stream)), Some(segment_dir("window"))).await;
    let token = access_token();

    // Head inside sealed history: [100.4 s, 102.4 s] — the joint is crossed,
    // the head bound holds, and the tail (from 103.5 s) stays out.
    let (status, body) = http_get(
        port,
        "/rewind/window?at_ms=100400&span_secs=2",
        Some(&token),
    )
    .await;
    assert_eq!(status, 200, "body: {body}");
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json");
    let sims: Vec<u64> = parsed["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|e| e["sim_time_ms"].as_u64().expect("sim"))
        .collect();
    assert_eq!(
        sims,
        vec![100_500, 102_000],
        "before-head and tail stay out"
    );
    assert_eq!(parsed["truncated"], false);

    // Head reaching past the sealed end: [102.5 s, 104.5 s] — sealed 103 s,
    // then the stream tail's 103.5 s; its 110 s is past the window.
    let (status, body) = http_get(
        port,
        "/rewind/window?at_ms=102500&span_secs=2",
        Some(&token),
    )
    .await;
    assert_eq!(status, 200, "body: {body}");
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json");
    let sims: Vec<u64> = parsed["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|e| e["sim_time_ms"].as_u64().expect("sim"))
        .collect();
    assert_eq!(
        sims,
        vec![103_000, 103_500],
        "sealed end then the live tail"
    );
}

/// Recording not configured = the replay surface says so on both routes.
#[tokio::test]
async fn no_recording_answers_service_unavailable_on_replay_routes() {
    let port = serve_router(Some(preloaded_stream().await), None).await;
    let token = access_token();
    let (status, _) = http_get(port, "/rewind/manifest", Some(&token)).await;
    assert_eq!(status, 503);
    let (status, _) = http_get(port, "/rewind/window?at_ms=0", Some(&token)).await;
    assert_eq!(status, 503);
    // And the bearer gate holds on the new routes too.
    let (status, _) = http_get(port, "/rewind/manifest", None).await;
    assert_eq!(status, 401);
}

/// The console fetches `/rewind` cross-origin (vite / Solution host ≠ fleet
/// host), so the response must carry CORS headers and the `Authorization`
/// preflight must be answered — the WS handshake dodges CORS, this does not.
#[tokio::test]
async fn cross_origin_fetch_is_allowed() {
    let port = serve_router(Some(preloaded_stream().await), None).await;

    let get = http_raw(
        port,
        "GET",
        "/rewind?from_ms=0&to_ms=1000",
        Some(&access_token()),
    )
    .await;
    assert!(
        get.to_ascii_lowercase()
            .contains("access-control-allow-origin: *"),
        "GET must carry allow-origin: {get}"
    );

    let preflight = http_raw(port, "OPTIONS", "/rewind", None).await;
    let lower = preflight.to_ascii_lowercase();
    assert!(lower.contains("204"), "preflight status: {preflight}");
    assert!(lower.contains("access-control-allow-origin: *"));
    assert!(lower.contains("access-control-allow-headers: authorization"));
}

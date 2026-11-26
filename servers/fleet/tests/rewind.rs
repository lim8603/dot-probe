//! The replay surface over a real socket (ADR-042 — `GET /rewind/manifest` +
//! `GET /rewind/window`).
//!
//! Drives the same router the runner serves, backed by real sealed MCAP
//! segments plus a preloaded `MemoryStream` live tail, and asserts the
//! surface behaviours the console player depends on: the bearer gate, the
//! 503 when recording is not configured, the manifest's shape, and a window
//! read that seeks sealed history and stitches the live tail.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::Arc;

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;
use uuid::Uuid;

use probe_event_stream::{EventStream, MemoryStream, StreamEvent};
use probe_fleet_server::serve::{ReplaySources, ws_router};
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
            token_type: "fleet_access",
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
    serve_full(stream, rewind_dir, None, None).await
}

/// Like [`serve_router`] for a run that started at stream time `since_wall_ms`.
async fn serve_run(
    stream: Arc<dyn EventStream>,
    rewind_dir: std::path::PathBuf,
    since_wall_ms: u64,
) -> u16 {
    serve_with(
        Some(stream),
        Some(rewind_dir),
        None,
        None,
        This {
            since_wall_ms,
            ..This::default()
        },
    )
    .await
}

/// Like [`serve_router`] but also wires the ops-history index db (ADR-056) and,
/// optionally, the runtime-mutable retention config.
async fn serve_full(
    stream: Option<Arc<dyn EventStream>>,
    rewind_dir: Option<std::path::PathBuf>,
    timeline_db: Option<std::path::PathBuf>,
    retention: Option<Arc<probe_fleet_server::retention_config::RetentionConfig>>,
) -> u16 {
    serve_with(stream, rewind_dir, timeline_db, retention, This::default()).await
}

/// Where the served run stands: when it started on the stream, the number of
/// its first sealed segment, and the furthest sim time it has ticked to. The
/// default is a run that owns every segment and has reached nothing past them.
#[derive(Default)]
struct This {
    since_wall_ms: u64,
    first_segment_seq: u64,
    reached_ms: u64,
}

async fn serve_with(
    stream: Option<Arc<dyn EventStream>>,
    rewind_dir: Option<std::path::PathBuf>,
    timeline_db: Option<std::path::PathBuf>,
    retention: Option<Arc<probe_fleet_server::retention_config::RetentionConfig>>,
    this: This,
) -> u16 {
    let (updates, _) = broadcast::channel::<Arc<str>>(16);
    // `/orders` is unexercised here; hand it a live-but-unread command channel.
    let (commands, _rx) = tokio::sync::mpsc::channel(1);
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources {
            stream,
            live_since_wall_ms: this.since_wall_ms,
            segments: rewind_dir,
            first_segment_seq: this.first_segment_seq,
            timeline_db,
            retention,
        },
        commands,
        probe_fleet_server::ledger::Intake::Volatile,
        probe_fleet_server::serve::RunInfo {
            reached_ms: Arc::new(std::sync::atomic::AtomicU64::new(this.reached_ms)),
            ..probe_fleet_server::serve::RunInfo::default()
        },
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

/// The unbounded whole-history read is not served: `GET /rewind` answers 404
/// rather than a bounded window.
#[tokio::test]
async fn the_legacy_whole_history_read_is_gone() {
    let port = serve_router(Some(preloaded_stream().await), Some(segment_dir("legacy"))).await;
    let (status, _) = http_get(
        port,
        "/rewind?from_ms=0&to_ms=9007199254740991",
        Some(&access_token()),
    )
    .await;
    assert_eq!(status, 404);
}

/// Same gate as `/ws`: no token, garbage, or a refresh token are all 401.
#[tokio::test]
async fn the_bearer_gate_refuses_bad_credentials() {
    let port = serve_router(Some(preloaded_stream().await), None).await;

    let (status, _) = http_get(port, "/rewind/window?at_ms=0", None).await;
    assert_eq!(status, 401);

    let (status, _) = http_get(port, "/rewind/window?at_ms=0", Some("not-a-jwt")).await;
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
    let (status, _) = http_get(port, "/rewind/window?at_ms=0", Some(&refresh)).await;
    assert_eq!(status, 401);
}

/// Fresh scratch dir holding two sealed segments (sim 100.0–100.5 s /
/// 102–103 s), cleared first so a panicked earlier run leaves nothing behind.
/// Sim times are spaced in whole seconds because `span_secs` is the window unit.
fn segment_dir(tag: &str) -> std::path::PathBuf {
    use probe_fleet_server::recorder::{Now, RecorderConfig, SegmentRecorder};
    let dir = std::env::temp_dir().join(format!("probe-rewind-http-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = SegmentRecorder::new(RecorderConfig {
        dir: dir.clone(),
        segment_ms: 1_000,
        retention_ms: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX)),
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
        Now {
            wall_ms: 1_000,
            mono_ms: 1_000,
        },
    )
    .expect("segment 1");
    // Time crosses the rotation boundary — the first segment seals.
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
        Now {
            wall_ms: 2_100,
            mono_ms: 2_100,
        },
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

    // A frame payload round-trips as parseable FleetUpdate JSON — what the
    // player actually feeds its display surfaces.
    let payload: serde_json::Value = serde_json::from_str(
        parsed["entries"][0]["payload"]
            .as_str()
            .expect("payload string"),
    )
    .expect("frame payload json");
    assert_eq!(payload["sim_time_ms"], 103_000);
}

/// The event stream outlives a restart, so the live tail reads only what this
/// run appended — an earlier run's entries repeat its sim times — and leaves
/// the ledger's order-event copies out of the window.
#[tokio::test]
async fn the_live_tail_reads_this_run_only_and_no_ledger_copies() {
    let stream = MemoryStream::new();
    stream
        .publish(&[StreamEvent::new(
            103_500,
            REWIND_FRAME_KIND,
            r#"{"run":"previous"}"#,
        )])
        .await
        .expect("previous run");
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let run_started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis()
        .try_into()
        .expect("ms");
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    stream
        .publish(&[
            StreamEvent::new(103_600, REWIND_FRAME_KIND, r#"{"run":"this"}"#),
            StreamEvent::new(103_700, "OrderStatus", "{}").with_seq(9),
        ])
        .await
        .expect("this run");
    let port = serve_run(Arc::new(stream), segment_dir("since"), run_started).await;

    let (status, body) = http_get(
        port,
        "/rewind/window?at_ms=102500&span_secs=2",
        Some(&access_token()),
    )
    .await;
    assert_eq!(status, 200, "body: {body}");
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json");
    let entries: Vec<(u64, String)> = parsed["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|e| {
            (
                e["sim_time_ms"].as_u64().expect("sim"),
                e["payload"].as_str().expect("payload").to_owned(),
            )
        })
        .collect();
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert_eq!(entries[0].0, 103_000, "sealed end");
    assert_eq!(entries[1], (103_600, r#"{"run":"this"}"#.to_owned()));
}

/// Right after a restart this run has sealed nothing yet while the previous
/// run's segments cover the sim times it ticks through: a window there is this
/// run's live tail alone, and the previous run answers only past what this run
/// has reached.
#[tokio::test]
async fn a_window_after_a_restart_is_this_runs_until_past_what_it_reached() {
    let stream = MemoryStream::new();
    stream
        .publish(&[
            StreamEvent::new(102_600, REWIND_FRAME_KIND, r#"{"run":"this"}"#),
            StreamEvent::new(103_100, REWIND_FRAME_KIND, r#"{"run":"this"}"#),
        ])
        .await
        .expect("this run's tail");
    let stream: Arc<dyn EventStream> = Arc::new(stream);
    let previous = segment_dir("restart");
    let window = |port: u16, at_ms: u64| async move {
        let (status, body) = http_get(
            port,
            &format!("/rewind/window?at_ms={at_ms}&span_secs=2"),
            Some(&access_token()),
        )
        .await;
        assert_eq!(status, 200, "body: {body}");
        let parsed: serde_json::Value = serde_json::from_str(&body).expect("json");
        parsed["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .map(|e| {
                (
                    e["sim_time_ms"].as_u64().expect("sim"),
                    e["payload"].as_str().expect("payload").contains("this"),
                )
            })
            .collect::<Vec<_>>()
    };

    // The previous run sealed segments 1 and 2; this run's first is 3.
    let reached = serve_with(
        Some(Arc::clone(&stream)),
        Some(previous.clone()),
        None,
        None,
        This {
            first_segment_seq: 3,
            reached_ms: 103_200,
            ..This::default()
        },
    )
    .await;
    assert_eq!(
        window(reached, 102_500).await,
        [(102_600, true), (103_100, true)],
        "this run's tail, none of the previous run's 103 s"
    );
    assert_eq!(
        window(reached, 100_000).await,
        Vec::<(u64, bool)>::new(),
        "a sim time this run has reached is not the previous run's"
    );

    let not_yet = serve_with(
        Some(stream),
        Some(previous),
        None,
        None,
        This {
            first_segment_seq: 3,
            reached_ms: 101_000,
            ..This::default()
        },
    )
    .await;
    assert_eq!(
        window(not_yet, 102_500).await,
        [(103_000, false)],
        "past what this run reached: the previous run, with no live tail"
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

/// The console fetches the replay reads cross-origin (vite / Solution host ≠
/// fleet host), so the responses must carry CORS headers and the
/// `Authorization` preflight must be answered — the WS handshake dodges CORS,
/// these do not.
#[tokio::test]
async fn cross_origin_fetch_is_allowed() {
    let port = serve_router(Some(preloaded_stream().await), Some(segment_dir("cors"))).await;

    let get = http_raw(port, "GET", "/rewind/manifest", Some(&access_token())).await;
    assert!(
        get.to_ascii_lowercase()
            .contains("access-control-allow-origin: *"),
        "GET must carry allow-origin: {get}"
    );

    let preflight = http_raw(port, "OPTIONS", "/rewind/window", None).await;
    let lower = preflight.to_ascii_lowercase();
    assert!(lower.contains("204"), "preflight status: {preflight}");
    assert!(lower.contains("access-control-allow-origin: *"));
    assert!(lower.contains("access-control-allow-headers: authorization"));
}

// ── Ops-history timeline endpoints (ADR-056) ──────────────────────────────────

/// Build a populated ops-history index in a fresh temp dir; returns its path.
/// Rows are stamped at "now" so they land in today's server-local window.
fn timeline_db_with_rows() -> std::path::PathBuf {
    let now = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("epoch")
            .as_millis(),
    )
    .expect("fits u64");
    timeline_db_at(now)
}

/// The index of [`timeline_db_with_rows`], its rows 3, 2 and 1 s before `now`:
/// a Critical alarm, a Warning alarm and a mission event.
fn timeline_db_at(now: u64) -> std::path::PathBuf {
    use probe_fleet_server::timeline_index::{IndexRow, TimelineIndex};
    let dir = std::env::temp_dir().join(format!("probe-timeline-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let path = dir.join("ops_history.sqlite");
    let row = |off: u64, category: &str, grade: Option<&str>| IndexRow {
        wall_ms: now - off,
        sim_ms: off,
        kind: "AlarmRaised".into(),
        category: category.into(),
        grade: grade.map(Into::into),
        robot_id: Some("R-1".into()),
        detail: Some("pre-connect".into()),
        code: None,
        params: None,
    };
    let idx = TimelineIndex::open(&path).expect("open index");
    idx.insert_batch(&[
        row(3_000, "Alarm", Some("Critical")),
        row(2_000, "Alarm", Some("Warning")),
        row(1_000, "Mission", None),
    ])
    .expect("insert");
    path
}

#[tokio::test]
async fn timeline_summary_needs_a_token_and_an_index() {
    // No index configured → 503, even with a valid token.
    let port = serve_full(None, None, None, None).await;
    let (status, _) = http_get(port, "/timeline/summary", Some(&access_token())).await;
    assert_eq!(status, 503, "no index configured");

    // No token → 401.
    let port = serve_full(None, None, Some(timeline_db_with_rows()), None).await;
    let (status, _) = http_get(port, "/timeline/summary", None).await;
    assert_eq!(status, 401, "bearer required");
}

#[tokio::test]
async fn timeline_summary_counts_todays_events_by_grade() {
    let port = serve_full(None, None, Some(timeline_db_with_rows()), None).await;
    let (status, body) = http_get(port, "/timeline/summary", Some(&access_token())).await;
    assert_eq!(status, 200, "body: {body}");
    // One Critical, one Warning alarm today, plus a Mission event.
    assert!(
        body.contains("\"Critical\""),
        "critical count present: {body}"
    );
    assert!(body.contains("\"Warning\""));
    assert!(body.contains("window_from_ms"));
}

#[tokio::test]
async fn timeline_list_pages_newest_first() {
    let port = serve_full(None, None, Some(timeline_db_with_rows()), None).await;
    let (status, body) = http_get(port, "/timeline/list?limit=2", Some(&access_token())).await;
    assert_eq!(status, 200, "body: {body}");
    assert!(body.contains("\"rows\""));
    // Rows are newest-first: the Mission event (offset 1_000, newest) then the
    // Warning alarm (offset 2_000). The Critical alarm (offset 3_000, oldest) is
    // the third row, so it falls onto the next page — its `next_cursor` is set.
    let mission = body.find("Mission").expect("newest present");
    let warning = body.find("Warning").expect("second present");
    assert!(
        mission < warning,
        "newest (Mission) precedes older (Warning)"
    );
    assert!(
        !body.contains("Critical"),
        "the oldest row is on the next page"
    );
    assert!(
        !body.contains("\"next_cursor\":null"),
        "a full page implies more: {body}"
    );
}

// ── Retention settings (ADR-056) ──────────────────────────────────────────────

/// An access token minted with an arbitrary role (the write gate reads it).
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
            token_type: "fleet_access",
            exp: iat + 900,
            iat,
        },
        &EncodingKey::from_secret(SECRET),
    )
    .expect("encode")
}

/// One HTTP/1.1 PUT with a JSON body over a raw socket; returns (status, body).
async fn http_put_json(
    port: u16,
    path_query: &str,
    json: &str,
    bearer: Option<&str>,
) -> (u16, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let auth = bearer.map_or_else(String::new, |t| format!("Authorization: Bearer {t}\r\n"));
    let request = format!(
        "PUT {path_query} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n{auth}\r\n{json}",
        json.len()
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

/// A fresh fleet-local retention config in a scratch dir (seeded 30d / 24h).
fn retention_for(tag: &str) -> Arc<probe_fleet_server::retention_config::RetentionConfig> {
    let dir = std::env::temp_dir().join(format!(
        "probe-rewind-retention-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    probe_fleet_server::retention_config::RetentionConfig::load_or_init(&dir, 30, 24)
}

#[tokio::test]
async fn retention_get_needs_token_and_config() {
    // No config wired → 503, even with a valid token.
    let port = serve_full(None, None, None, None).await;
    let (status, _) = http_get(port, "/config/retention", Some(&access_token())).await;
    assert_eq!(status, 503, "no retention config");

    // Config wired, no token → 401.
    let port = serve_full(None, None, None, Some(retention_for("get-401"))).await;
    let (status, _) = http_get(port, "/config/retention", None).await;
    assert_eq!(status, 401, "bearer required");
}

#[tokio::test]
async fn retention_get_returns_both_axes_and_boundary() {
    let port = serve_full(None, None, None, Some(retention_for("get-ok"))).await;
    // An Operator, the lowest role, may read.
    let (status, body) = http_get(port, "/config/retention", Some(&access_token())).await;
    assert_eq!(status, 200, "body: {body}");
    assert!(body.contains("\"ops_history_retention_days\":30"), "{body}");
    assert!(body.contains("\"rewind_retention_hours\":24"), "{body}");
    assert!(
        body.contains("\"boundary_kind\":\"calendar-day\""),
        "{body}"
    );
    assert!(body.contains("boundary_utc_offset_minutes"), "{body}");
}

#[tokio::test]
async fn retention_put_requires_administrator_and_persists() {
    let retention = retention_for("put-admin");
    let port = serve_full(None, None, None, Some(Arc::clone(&retention))).await;

    // Operator is below Administrator → 403, value unchanged.
    let (status, _) = http_put_json(
        port,
        "/config/retention",
        r#"{"ops_history_retention_days":7,"rewind_retention_hours":12}"#,
        Some(&token_with_role("Operator")),
    )
    .await;
    assert_eq!(status, 403, "operator may not change retention");
    assert_eq!(retention.ops_history_days(), 30, "unchanged after 403");

    // Administrator succeeds; the change is applied and echoed back.
    let (status, body) = http_put_json(
        port,
        "/config/retention",
        r#"{"ops_history_retention_days":7,"rewind_retention_hours":12}"#,
        Some(&token_with_role("Administrator")),
    )
    .await;
    assert_eq!(status, 200, "admin may change retention: {body}");
    assert!(body.contains("\"ops_history_retention_days\":7"), "{body}");
    assert_eq!(retention.ops_history_days(), 7, "applied to shared config");
    assert_eq!(retention.rewind_hours(), 12);
}

#[tokio::test]
async fn retention_put_rejects_zero() {
    let port = serve_full(None, None, None, Some(retention_for("put-zero"))).await;
    let (status, _) = http_put_json(
        port,
        "/config/retention",
        r#"{"ops_history_retention_days":0,"rewind_retention_hours":24}"#,
        Some(&token_with_role("Administrator")),
    )
    .await;
    assert_eq!(status, 400, "zero is rejected");
}

/// The console writes retention with a cross-origin `PUT` carrying a JSON body,
/// so the preflight must allow the method and both headers — the read-only
/// preflight the replay routes answer would block it.
#[tokio::test]
async fn retention_preflight_allows_a_cross_origin_json_put() {
    let port = serve_full(None, None, None, Some(retention_for("preflight"))).await;
    let preflight = http_raw(port, "OPTIONS", "/config/retention", None).await;
    let lower = preflight.to_ascii_lowercase();
    assert!(lower.contains("204"), "preflight status: {preflight}");
    assert!(
        lower.contains("access-control-allow-origin: *"),
        "{preflight}"
    );
    assert!(
        lower.contains("access-control-allow-methods: get, put, options"),
        "{preflight}"
    );
    assert!(
        lower.contains("access-control-allow-headers: authorization, content-type"),
        "{preflight}"
    );

    // The replay reads keep their read-only preflight.
    let replay = http_raw(port, "OPTIONS", "/rewind/window", None).await;
    assert!(
        replay
            .to_ascii_lowercase()
            .contains("access-control-allow-methods: get, options"),
        "{replay}"
    );
}

// ── The wall-clock track (ADR-042 #496) ─────────────────────────────────────

/// A window asked by wall clock names the run recording then and reads that
/// run at the sim time it had reached; where no run was recording it is empty,
/// and a request must name its start one way only.
#[tokio::test]
async fn a_wall_clock_window_names_its_run_and_reads_it() {
    // The segments are an earlier run's: this one's first number is 9.
    let port = serve_with(
        Some(preloaded_stream().await),
        Some(segment_dir("wall")),
        None,
        None,
        This {
            first_segment_seq: 9,
            ..This::default()
        },
    )
    .await;
    let window = |query: &'static str| async move {
        let (status, body) = http_get(
            port,
            &format!("/rewind/window?{query}"),
            Some(&access_token()),
        )
        .await;
        let parsed: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
        (status, parsed)
    };

    let (status, body) = window("at_wall_ms=2100&span_secs=2").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["run_id"], 1);
    assert_eq!(body["sim_from_ms"], 103_000);
    let sims: Vec<u64> = body["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|e| e["sim_time_ms"].as_u64().expect("sim"))
        .collect();
    assert_eq!(sims, [103_000], "the earlier run's, no live tail");

    let (status, body) = window("at_wall_ms=50000").await;
    assert_eq!(status, 200);
    assert!(body["entries"].as_array().expect("entries").is_empty());
    assert!(body["run_id"].is_null(), "no run was recording then");

    let (status, _) = window("at_ms=100000&at_wall_ms=2100").await;
    assert_eq!(status, 400, "both");
    let (status, _) = window("span_secs=2").await;
    assert_eq!(status, 400, "neither");
}

/// The manifest places each sealed segment on the wall clock and names its run.
#[tokio::test]
async fn the_manifest_places_segments_on_the_wall_clock() {
    let port = serve_router(None, Some(segment_dir("manifest-wall"))).await;
    let (status, body) = http_get(port, "/rewind/manifest", Some(&access_token())).await;
    assert_eq!(status, 200, "body: {body}");
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json");
    let segments = parsed["segments"].as_array().expect("segments");
    assert_eq!(
        (
            &segments[0]["run_id"],
            &segments[0]["wall_from_ms"],
            &segments[1]["wall_to_ms"]
        ),
        (
            &serde_json::json!(1),
            &serde_json::json!(1_000),
            &serde_json::json!(2_100)
        )
    );
    assert!(parsed["current_run"].is_null(), "no frame yet");
    assert!(parsed["retention_secs"].is_null(), "no retention served");
}

/// The marks along a wall-clock track: one read in buckets, each with its
/// count, its highest alarm grade and the event standing for it.
#[tokio::test]
async fn the_marks_bucket_a_wall_clock_track() {
    let now = 1_800_000_000_000;
    let port = serve_full(None, None, Some(timeline_db_at(now)), None).await;
    let from = now - 4_000;
    let (status, body) = http_get(
        port,
        &format!("/rewind/marks?from_wall_ms={from}&to_wall_ms={now}&buckets=2"),
        Some(&access_token()),
    )
    .await;
    assert_eq!(status, 200, "body: {body}");
    let parsed: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(parsed["bucket_ms"], 2_000);
    let buckets = parsed["buckets"].as_array().expect("buckets");
    assert_eq!(buckets.len(), 2, "{buckets:?}");
    assert_eq!(
        (
            &buckets[0]["index"],
            &buckets[0]["count"],
            &buckets[0]["top_grade"]
        ),
        (
            &serde_json::json!(0),
            &serde_json::json!(1),
            &serde_json::json!("Critical")
        )
    );
    assert_eq!(
        (
            &buckets[1]["index"],
            &buckets[1]["count"],
            &buckets[1]["top_grade"]
        ),
        (
            &serde_json::json!(1),
            &serde_json::json!(2),
            &serde_json::json!("Warning")
        )
    );
    assert_eq!(
        buckets[1]["event"]["grade"], "Warning",
        "the graded event stands for it"
    );

    let (status, _) = http_get(
        port,
        &format!("/rewind/marks?from_wall_ms={now}&to_wall_ms={from}"),
        Some(&access_token()),
    )
    .await;
    assert_eq!(status, 400, "a track that ends before it starts");
    let (status, _) = http_get(
        port,
        &format!("/rewind/marks?from_wall_ms={from}&to_wall_ms={now}"),
        None,
    )
    .await;
    assert_eq!(status, 401);
}

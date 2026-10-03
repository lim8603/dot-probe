//! The settings an administrator changes while the fleet runs (`/config/comms`,
//! the retention windows): saved to the fleet database before they apply, and
//! applied again by the next run, which is what lets a pair's standby take over
//! with them.
//!
//! The database half is gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL`
//! (a `_test` database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a
//! failure. The rows are global keys, so every database step lives in one test.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use probe_fleet_server::comms_config::CommsConfig;
use probe_fleet_server::fleet_settings::{self, StoredComms, StoredRetention};
use probe_fleet_server::ledger::{Intake, Ledger};
use probe_fleet_server::retention_config::RetentionConfig;
use probe_fleet_server::serve::{ReplaySources, RunInfo, ws_router};
use probe_fleet_server::ws_auth::WsAuth;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{broadcast, mpsc, watch};
use uuid::Uuid;

const SECRET: &[u8] = b"an-integration-test-secret-of-32-bytes-plus";

fn database_url() -> Option<String> {
    let Ok(url) = std::env::var("TEST_FLEET_DATABASE_URL") else {
        assert!(
            std::env::var("PROBE_REQUIRE_DB").is_err(),
            "PROBE_REQUIRE_DB is set but TEST_FLEET_DATABASE_URL is not — this test would \
             have skipped and reported green"
        );
        eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
        return None;
    };
    let database = url
        .rsplit('/')
        .next()
        .and_then(|tail| tail.split('?').next())
        .unwrap_or_default();
    assert!(
        database.ends_with("_test"),
        "TEST_FLEET_DATABASE_URL names `{database}`; the suite writes for real, so it must \
         end in `_test`"
    );
    Some(url)
}

#[derive(serde::Serialize)]
struct Claims {
    sub: Uuid,
    role: String,
    token_type: &'static str,
    exp: i64,
    iat: i64,
}

fn token(role: &str) -> String {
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
            role: role.to_owned(),
            token_type: "access",
            exp: iat + 900,
            iat,
        },
        &EncodingKey::from_secret(SECRET),
    )
    .unwrap()
}

/// Serves the REST surface over `intake` with `comms` as the run's threshold.
async fn serve(intake: Intake, comms: Arc<CommsConfig>) -> u16 {
    let (updates, _) = broadcast::channel(4);
    let (commands, _commands) = mpsc::channel(4);
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        commands,
        intake,
        RunInfo {
            comms,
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

async fn request(port: u16, method: &str, json: &str, bearer: Option<&str>) -> (u16, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let auth = bearer.map_or(String::new(), |b| format!("Authorization: Bearer {b}\r\n"));
    let request = format!(
        "{method} /config/comms HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n{auth}\r\n{json}",
        json.len(),
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap();
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_owned())
        .unwrap_or_default();
    (status, body)
}

fn threshold(body: &str) -> u64 {
    let start = body.find('{').expect("a JSON body");
    let end = body.rfind('}').expect("a JSON body");
    let json: serde_json::Value = serde_json::from_str(&body[start..=end]).unwrap();
    json["offline_after_secs"].as_u64().unwrap()
}

/// Anyone signed in reads the threshold and its range; only an administrator
/// changes it, and only within the range.
#[tokio::test]
async fn the_threshold_reads_for_anyone_and_changes_for_an_administrator() {
    let comms = Arc::new(CommsConfig::default());
    let port = serve(Intake::Volatile, Arc::clone(&comms)).await;

    let (status, _) = request(port, "GET", "", None).await;
    assert_eq!(status, 401);
    let (status, body) = request(port, "GET", "", Some(&token("Operator"))).await;
    assert_eq!(status, 200);
    assert_eq!(threshold(&body), 10);
    assert!(body.contains("\"min_offline_after_secs\":3"), "{body}");

    let (status, _) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":20}"#,
        Some(&token("Manager")),
    )
    .await;
    assert_eq!(status, 403);
    let (status, _) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":2}"#,
        Some(&token("Administrator")),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(comms.offline_after_secs(), 10, "refusals change nothing");

    let (status, body) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":20}"#,
        Some(&token("Administrator")),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(threshold(&body), 20);
    assert_eq!(comms.offline_after(), Duration::from_secs(20));
}

/// A fleet whose database is configured but not reached cannot keep the value,
/// so it does not take it.
#[tokio::test]
async fn an_unreached_database_refuses_the_change() {
    let comms = Arc::new(CommsConfig::default());
    let (_open, reached) = watch::channel(None);
    let port = serve(Intake::Connecting(reached), Arc::clone(&comms)).await;
    let (status, _) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":20}"#,
        Some(&token("Administrator")),
    )
    .await;
    assert_eq!(status, 503);
    assert_eq!(comms.offline_after_secs(), 10);
}

/// A change is saved, and the next run (the pair's standby taking over) applies
/// it. Retention never saved is written from the host's value, and a saved one
/// wins over the host's.
#[tokio::test]
async fn a_saved_change_is_applied_by_the_next_run() {
    let Some(url) = database_url() else {
        return;
    };
    let ledger = Ledger::connect(&url)
        .await
        .expect("connect + migrate test database");
    sqlx::query("DELETE FROM ledger.fleet_settings")
        .execute(ledger.pool())
        .await
        .unwrap();

    let comms = Arc::new(CommsConfig::default());
    let port = serve(Intake::Ledger(ledger.clone()), Arc::clone(&comms)).await;
    let (status, _) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":25}"#,
        Some(&token("Administrator")),
    )
    .await;
    assert_eq!(status, 200);
    let saved: Option<StoredComms> = fleet_settings::load(&ledger, fleet_settings::COMMS)
        .await
        .unwrap();
    assert_eq!(
        saved,
        Some(StoredComms {
            offline_after_secs: 25
        })
    );

    let dir = std::env::temp_dir().join(format!("probe-fleet-settings-{}", Uuid::new_v4()));
    let host_retention = RetentionConfig::load_or_init(&dir, 30, 24);
    let next_run = CommsConfig::default();
    fleet_settings::restore(&ledger, &next_run, Some(&host_retention)).await;
    assert_eq!(
        next_run.offline_after_secs(),
        25,
        "the next run judges by the saved value"
    );
    let seeded: Option<StoredRetention> = fleet_settings::load(&ledger, fleet_settings::RETENTION)
        .await
        .unwrap();
    assert_eq!(
        seeded,
        Some(StoredRetention {
            ops_history_retention_days: 30,
            rewind_retention_hours: 24,
        }),
        "retention never saved is shared from this host"
    );

    fleet_settings::save(
        &ledger,
        fleet_settings::RETENTION,
        &StoredRetention {
            ops_history_retention_days: 7,
            rewind_retention_hours: 6,
        },
    )
    .await
    .unwrap();
    let other_host = RetentionConfig::load_or_init(&dir.join("other"), 30, 24);
    fleet_settings::restore(&ledger, &CommsConfig::default(), Some(&other_host)).await;
    assert_eq!(other_host.ops_history_days(), 7);
    assert_eq!(other_host.rewind_hours(), 6);

    the_restore_waits_for_a_change_and_settles(&ledger, &dir).await;

    let _ = std::fs::remove_dir_all(&dir);
}

/// A restore runs after a change in flight, never between its save and its
/// apply; nothing is pruned before the saved retention is known; and a seed
/// never replaces a saved value. Expects retention 7 d / 6 h saved.
async fn the_restore_waits_for_a_change_and_settles(ledger: &Ledger, dir: &Path) {
    const DAY_MS: u64 = 24 * 60 * 60 * 1000;
    let change = fleet_settings::write_lock().await;
    let comms = Arc::new(CommsConfig::default());
    let host = RetentionConfig::load_or_init(&dir.join("late"), 30, 24);
    let restoring = tokio::spawn({
        let (ledger, comms, host) = (ledger.clone(), Arc::clone(&comms), Arc::clone(&host));
        async move { fleet_settings::restore(&ledger, &comms, Some(&host)).await }
    });
    fleet_settings::save(
        ledger,
        fleet_settings::COMMS,
        &StoredComms {
            offline_after_secs: 40,
        },
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        comms.offline_after_secs(),
        10,
        "the restore waits for the change"
    );
    assert_eq!(
        host.ops_ms_handle().load(Ordering::Relaxed),
        u64::MAX,
        "nothing is pruned before the saved value is known"
    );

    drop(change);
    assert!(restoring.await.unwrap(), "retention read and settled");
    assert_eq!(
        comms.offline_after_secs(),
        40,
        "the change's value, not the older one"
    );
    assert_eq!(host.ops_history_days(), 7);
    assert_eq!(host.ops_ms_handle().load(Ordering::Relaxed), 7 * DAY_MS);

    let kept = fleet_settings::save_if_absent(
        ledger,
        fleet_settings::RETENTION,
        &StoredRetention {
            ops_history_retention_days: 30,
            rewind_retention_hours: 24,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        kept,
        Some(StoredRetention {
            ops_history_retention_days: 7,
            rewind_retention_hours: 6,
        }),
        "a seed never replaces a saved value"
    );
}

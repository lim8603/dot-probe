//! The settings an administrator changes while the fleet runs (`/config/comms`,
//! `/config/sw-update`, `/config/drive-stall`, `/config/layout-rollout`,
//! `/config/clock-tolerance`, the retention windows): saved to the fleet database before they apply, and
//! applied again by the next run, which is what lets a pair's standby take over
//! with them.
//!
//! The database half is gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL`
//! (a `_test` database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a
//! failure. The rows are global keys, so every database step lives in one test.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use probe_fleet_server::clock_tolerance_config::ClockToleranceConfig;
use probe_fleet_server::comms_config::CommsConfig;
use probe_fleet_server::drive_stall_config::DriveStallConfig;
use probe_fleet_server::fleet_settings::{
    self, StoredClockTolerance, StoredComms, StoredDriveStall, StoredLayoutRollout,
    StoredRetention, StoredSwUpdate,
};
use probe_fleet_server::layout_rollout_config::LayoutRolloutConfig;
use probe_fleet_server::ledger::{Intake, Ledger};
use probe_fleet_server::retention_config::RetentionConfig;
use probe_fleet_server::serve::{ReplaySources, RunInfo, ws_router};
use probe_fleet_server::sw_update_config::SwUpdateConfig;
use probe_fleet_server::ws_auth::WsAuth;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{broadcast, mpsc, watch};
use uuid::Uuid;

use common::auth::{SECRET, token_as};
use common::db::database_url;

/// Serves the REST surface over `intake` with `comms` as the run's threshold.
async fn serve(intake: Intake, comms: Arc<CommsConfig>) -> u16 {
    serve_run(
        intake,
        RunInfo {
            comms,
            ..RunInfo::default()
        },
    )
    .await
}

/// Serves the REST surface over `intake` for `run`.
async fn serve_run(intake: Intake, run: RunInfo) -> u16 {
    let (updates, _) = broadcast::channel(4);
    let (commands, _commands) = mpsc::channel(4);
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        commands,
        intake,
        run,
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    port
}

async fn request(port: u16, method: &str, json: &str, bearer: Option<&str>) -> (u16, String) {
    request_at(port, "/config/comms", method, json, bearer).await
}

async fn request_at(
    port: u16,
    path: &str,
    method: &str,
    json: &str,
    bearer: Option<&str>,
) -> (u16, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let auth = bearer.map_or(String::new(), |b| format!("Authorization: Bearer {b}\r\n"));
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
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
    let (status, body) = request(port, "GET", "", Some(&token_as("Operator"))).await;
    assert_eq!(status, 200);
    assert_eq!(threshold(&body), 10);
    assert!(body.contains("\"min_offline_after_secs\":3"), "{body}");

    let (status, _) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":20}"#,
        Some(&token_as("Manager")),
    )
    .await;
    assert_eq!(status, 403);
    let (status, _) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":2}"#,
        Some(&token_as("Administrator")),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(comms.offline_after_secs(), 10, "refusals change nothing");

    let (status, body) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":20}"#,
        Some(&token_as("Administrator")),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(threshold(&body), 20);
    assert_eq!(comms.offline_after(), Duration::from_secs(20));
    assert!(
        body.contains("\"danger_after_mins\":5"),
        "left out, it stays: {body}"
    );

    let (status, _) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":20,"danger_after_mins":61}"#,
        Some(&token_as("Administrator")),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(comms.danger_after_mins(), 5, "refusals change nothing");
    let (status, body) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":20,"danger_after_mins":15}"#,
        Some(&token_as("Administrator")),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"danger_after_mins\":15"), "{body}");
    assert_eq!(comms.danger_after(), Duration::from_mins(15));
}

/// The restart claim window reads with its range beside the other comms
/// settings, changes within it, and stays as it is when left out.
#[tokio::test]
async fn the_restart_claim_window_reads_and_changes_with_the_comms_settings() {
    let comms = Arc::new(CommsConfig::default());
    let port = serve(Intake::Volatile, Arc::clone(&comms)).await;
    let admin = token_as("Administrator");
    let (status, body) = request(port, "GET", "", Some(&admin)).await;
    assert_eq!(status, 200);
    for field in [
        "\"restart_claim_secs\":120",
        "\"min_restart_claim_secs\":30",
        "\"max_restart_claim_secs\":1800",
        "\"default_restart_claim_secs\":120",
    ] {
        assert!(body.contains(field), "{field}: {body}");
    }

    for refused in [29, 1801] {
        let json = format!(r#"{{"offline_after_secs":20,"restart_claim_secs":{refused}}}"#);
        let (status, _) = request(port, "PUT", &json, Some(&admin)).await;
        assert_eq!(status, 400, "{refused}");
    }
    assert_eq!(comms.offline_after_secs(), 10, "refusals change nothing");

    let (status, body) = request(
        port,
        "PUT",
        r#"{"offline_after_secs":10,"restart_claim_secs":600}"#,
        Some(&admin),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"restart_claim_secs\":600"), "{body}");
    let (status, body) = request(port, "PUT", r#"{"offline_after_secs":20}"#, Some(&admin)).await;
    assert_eq!(status, 200, "{body}");
    assert!(
        body.contains("\"restart_claim_secs\":600"),
        "left out, it stays: {body}"
    );
}

/// Anyone signed in reads the software-update time limit and its range; only an
/// administrator changes it, and only within the range.
#[tokio::test]
async fn the_update_time_limit_reads_for_anyone_and_changes_for_an_administrator() {
    let sw_update = Arc::new(SwUpdateConfig::default());
    let port = serve_run(
        Intake::Volatile,
        RunInfo {
            sw_update: Arc::clone(&sw_update),
            ..RunInfo::default()
        },
    )
    .await;
    let at = |method, json, role: Option<&str>| {
        let bearer = role.map(token_as);
        async move { request_at(port, "/config/sw-update", method, json, bearer.as_deref()).await }
    };

    assert_eq!(at("GET", "", None).await.0, 401);
    let (status, body) = at("GET", "", Some("Operator")).await;
    assert_eq!(status, 200);
    assert!(body.contains("\"timeout_mins\":20"), "{body}");
    assert!(body.contains("\"min_timeout_mins\":5"), "{body}");

    assert_eq!(
        at("PUT", r#"{"timeout_mins":30}"#, Some("Manager")).await.0,
        403
    );
    assert_eq!(
        at("PUT", r#"{"timeout_mins":4}"#, Some("Administrator"))
            .await
            .0,
        400
    );
    assert_eq!(sw_update.timeout_mins(), 20, "refusals change nothing");

    let (status, body) = at("PUT", r#"{"timeout_mins":30}"#, Some("Administrator")).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"timeout_mins\":30"), "{body}");
    assert_eq!(sw_update.timeout_mins(), 30);
}

/// Anyone signed in reads the drive-stall limit and its range; only an
/// administrator changes it, and only within the range.
#[tokio::test]
async fn the_drive_stall_limit_reads_for_anyone_and_changes_for_an_administrator() {
    let drive_stall = Arc::new(DriveStallConfig::default());
    let port = serve_run(
        Intake::Volatile,
        RunInfo {
            drive_stall: Arc::clone(&drive_stall),
            ..RunInfo::default()
        },
    )
    .await;
    let at = |method, json, role: Option<&str>| {
        let bearer = role.map(token_as);
        async move { request_at(port, "/config/drive-stall", method, json, bearer.as_deref()).await }
    };

    assert_eq!(at("GET", "", None).await.0, 401);
    let (status, body) = at("GET", "", Some("Operator")).await;
    assert_eq!(status, 200);
    assert!(body.contains("\"timeout_s\":30"), "{body}");
    assert!(body.contains("\"min_timeout_s\":10"), "{body}");
    assert!(body.contains("\"max_timeout_s\":600"), "{body}");
    assert!(body.contains("\"default_timeout_s\":30"), "{body}");

    assert_eq!(
        at("PUT", r#"{"timeout_s":60}"#, Some("Manager")).await.0,
        403
    );
    assert_eq!(
        at("PUT", r#"{"timeout_s":9}"#, Some("Administrator"))
            .await
            .0,
        400
    );
    assert_eq!(
        at("PUT", r#"{"timeout_s":601}"#, Some("Administrator"))
            .await
            .0,
        400
    );
    assert_eq!(drive_stall.timeout_s(), 30, "refusals change nothing");

    let (status, body) = at("PUT", r#"{"timeout_s":60}"#, Some("Administrator")).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"timeout_s\":60"), "{body}");
    assert_eq!(drive_stall.timeout_s(), 60);
    assert_eq!(drive_stall.timeout_ms(), 60_000);
}

#[tokio::test]
async fn the_clock_tolerance_reads_for_anyone_and_changes_for_an_administrator() {
    let tolerance = Arc::new(ClockToleranceConfig::default());
    let port = serve_run(
        Intake::Volatile,
        RunInfo {
            clock_tolerance: Arc::clone(&tolerance),
            ..RunInfo::default()
        },
    )
    .await;
    let at = |method, json: String, role: Option<&str>| {
        let bearer = role.map(token_as);
        async move {
            request_at(
                port,
                "/config/clock-tolerance",
                method,
                &json,
                bearer.as_deref(),
            )
            .await
        }
    };

    assert_eq!(at("GET", String::new(), None).await.0, 401);
    let (status, body) = at("GET", String::new(), Some("Operator")).await;
    assert_eq!(status, 200);
    for field in [
        "\"warn_ms\":1000",
        "\"error_ms\":5000",
        "\"min_ms\":100",
        "\"max_ms\":3600000",
        "\"default_warn_ms\":1000",
        "\"default_error_ms\":5000",
    ] {
        assert!(body.contains(field), "{field} in {body}");
    }

    let both = |warn: u64, error: u64| format!(r#"{{"warn_ms":{warn},"error_ms":{error}}}"#);
    assert_eq!(at("PUT", both(500, 2_000), Some("Manager")).await.0, 403);
    for (warn, error) in [(99, 5_000), (1_000, 3_600_001), (5_001, 5_000)] {
        assert_eq!(
            at("PUT", both(warn, error), Some("Administrator")).await.0,
            400,
            "{warn} / {error}"
        );
    }
    let (status, body) = at("PUT", both(500, 2_000), Some("Administrator")).await;
    assert_eq!(status, 200, "{body}");
    let kept = tolerance.tolerance();
    assert_eq!((kept.warn_ms, kept.error_ms), (500, 2_000));
}

/// Anyone signed in reads how the robots fetch a reserved layout and the
/// ranges; only an administrator changes it, and only with both values in
/// range.
#[tokio::test]
async fn the_layout_rollout_reads_for_anyone_and_changes_for_an_administrator() {
    let rollout = Arc::new(LayoutRolloutConfig::default());
    let port = serve_run(
        Intake::Volatile,
        RunInfo {
            layout_rollout: Arc::clone(&rollout),
            ..RunInfo::default()
        },
    )
    .await;
    let at = |method, json: String, role: Option<&str>| {
        let bearer = role.map(token_as);
        async move {
            request_at(
                port,
                "/config/layout-rollout",
                method,
                &json,
                bearer.as_deref(),
            )
            .await
        }
    };

    assert_eq!(at("GET", String::new(), None).await.0, 401);
    let (status, body) = at("GET", String::new(), Some("Operator")).await;
    assert_eq!(status, 200);
    for field in [
        "\"take_limit_s\":120",
        "\"min_take_limit_s\":30",
        "\"max_take_limit_s\":900",
        "\"default_take_limit_s\":120",
        "\"fetches_at_once\":8",
        "\"min_fetches_at_once\":1",
        "\"max_fetches_at_once\":32",
        "\"default_fetches_at_once\":8",
    ] {
        assert!(body.contains(field), "{field} in {body}");
    }

    let both = |limit: u64, at_once: u64| {
        format!(r#"{{"take_limit_s":{limit},"fetches_at_once":{at_once}}}"#)
    };
    assert_eq!(at("PUT", both(60, 4), Some("Manager")).await.0, 403);
    for (limit, at_once) in [(29, 4), (901, 4), (60, 0), (60, 33)] {
        assert_eq!(
            at("PUT", both(limit, at_once), Some("Administrator"))
                .await
                .0,
            400,
            "{limit} s, {at_once} at once"
        );
    }
    assert_eq!(
        at(
            "PUT",
            r#"{"take_limit_s":60}"#.to_owned(),
            Some("Administrator")
        )
        .await
        .0,
        400,
        "both values or neither"
    );
    assert_eq!(
        (rollout.take_limit_s(), rollout.fetches_at_once()),
        (120, 8),
        "refusals change nothing"
    );

    let (status, body) = at("PUT", both(60, 4), Some("Administrator")).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"take_limit_s\":60"), "{body}");
    assert!(body.contains("\"fetches_at_once\":4"), "{body}");
    assert_eq!((rollout.take_limit_s(), rollout.fetches_at_once()), (60, 4));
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
        Some(&token_as("Administrator")),
    )
    .await;
    assert_eq!(status, 503);
    assert_eq!(comms.offline_after_secs(), 10);
}

/// A change is saved, and the next run (the pair's standby taking over) applies
/// it. Retention never saved is written from the host's value, and a saved one
/// wins over the host's.
#[tokio::test]
#[allow(
    clippy::too_many_lines,
    reason = "every setting shares the one table this test empties first; split, one test would wipe another's row"
)]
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
        Some(&token_as("Administrator")),
    )
    .await;
    assert_eq!(status, 200);
    let saved: Option<StoredComms> = fleet_settings::load(&ledger, fleet_settings::COMMS)
        .await
        .unwrap();
    assert_eq!(
        saved,
        Some(StoredComms {
            offline_after_secs: 25,
            danger_after_mins: 5,
            restart_claim_secs: None,
        }),
        "a window nobody set is not saved"
    );
    for json in [
        r#"{"offline_after_secs":25,"restart_claim_secs":600}"#,
        r#"{"offline_after_secs":25}"#,
    ] {
        let (status, body) = request(port, "PUT", json, Some(&token_as("Administrator"))).await;
        assert_eq!(status, 200, "{body}");
        let saved: Option<StoredComms> = fleet_settings::load(&ledger, fleet_settings::COMMS)
            .await
            .unwrap();
        assert_eq!(
            saved.and_then(|s| s.restart_claim_secs),
            Some(600),
            "saved, and kept when a change leaves it out"
        );
    }

    let sw_update = Arc::new(SwUpdateConfig::default());
    let port = serve_run(
        Intake::Ledger(ledger.clone()),
        RunInfo {
            sw_update,
            ..RunInfo::default()
        },
    )
    .await;
    let admin = token_as("Administrator");
    let (status, _) = request_at(
        port,
        "/config/sw-update",
        "PUT",
        r#"{"timeout_mins":45}"#,
        Some(&admin),
    )
    .await;
    assert_eq!(status, 200);
    let saved: Option<StoredSwUpdate> = fleet_settings::load(&ledger, fleet_settings::SW_UPDATE)
        .await
        .unwrap();
    assert_eq!(saved, Some(StoredSwUpdate { timeout_mins: 45 }));
    let next_sw_update = SwUpdateConfig::default();
    fleet_settings::restore_sw_update(&ledger, &next_sw_update).await;
    assert_eq!(
        next_sw_update.timeout_mins(),
        45,
        "the next run waits by the saved limit"
    );

    let drive_stall = Arc::new(DriveStallConfig::default());
    let port = serve_run(
        Intake::Ledger(ledger.clone()),
        RunInfo {
            drive_stall,
            ..RunInfo::default()
        },
    )
    .await;
    let (status, _) = request_at(
        port,
        "/config/drive-stall",
        "PUT",
        r#"{"timeout_s":90}"#,
        Some(&admin),
    )
    .await;
    assert_eq!(status, 200);
    let saved: Option<StoredDriveStall> =
        fleet_settings::load(&ledger, fleet_settings::DRIVE_STALL)
            .await
            .unwrap();
    assert_eq!(saved, Some(StoredDriveStall { timeout_s: 90 }));
    let next_drive_stall = DriveStallConfig::default();
    fleet_settings::restore_drive_stall(&ledger, &next_drive_stall).await;
    assert_eq!(
        next_drive_stall.timeout_s(),
        90,
        "the next run judges a stalled robot by the saved limit"
    );

    let port = serve_run(
        Intake::Ledger(ledger.clone()),
        RunInfo {
            layout_rollout: Arc::new(LayoutRolloutConfig::default()),
            ..RunInfo::default()
        },
    )
    .await;
    let (status, _) = request_at(
        port,
        "/config/layout-rollout",
        "PUT",
        r#"{"take_limit_s":300,"fetches_at_once":2}"#,
        Some(&admin),
    )
    .await;
    assert_eq!(status, 200);
    let saved: Option<StoredLayoutRollout> =
        fleet_settings::load(&ledger, fleet_settings::LAYOUT_ROLLOUT)
            .await
            .unwrap();
    assert_eq!(
        saved,
        Some(StoredLayoutRollout {
            take_limit_s: 300,
            fetches_at_once: 2,
        })
    );
    let next_rollout = LayoutRolloutConfig::default();
    fleet_settings::restore_layout_rollout(&ledger, &next_rollout).await;
    assert_eq!(
        (next_rollout.take_limit_s(), next_rollout.fetches_at_once()),
        (300, 2),
        "the next run rolls a layout out by the saved values"
    );

    let port = serve_run(Intake::Ledger(ledger.clone()), RunInfo::default()).await;
    let (status, _) = request_at(
        port,
        "/config/clock-tolerance",
        "PUT",
        r#"{"warn_ms":2000,"error_ms":20000}"#,
        Some(&admin),
    )
    .await;
    assert_eq!(status, 200);
    let saved: Option<StoredClockTolerance> =
        fleet_settings::load(&ledger, fleet_settings::CLOCK_TOLERANCE)
            .await
            .unwrap();
    assert_eq!(
        saved,
        Some(StoredClockTolerance {
            warn_ms: 2_000,
            error_ms: 20_000,
        })
    );
    let next_tolerance = ClockToleranceConfig::default();
    fleet_settings::restore_clock_tolerance(&ledger, &next_tolerance).await;
    let restored = next_tolerance.tolerance();
    assert_eq!(
        (restored.warn_ms, restored.error_ms),
        (2_000, 20_000),
        "the next run judges robot clocks by the saved thresholds"
    );

    let next_comms = CommsConfig::default();
    next_comms.set_restart_claim_ms(5_000);
    fleet_settings::restore(&ledger, &next_comms, None).await;
    assert_eq!(
        next_comms.restart_claim_secs(),
        600,
        "a saved window replaces the one the next run's host gave it"
    );
    fleet_settings::save(
        &ledger,
        fleet_settings::COMMS,
        &serde_json::json!({ "offline_after_secs": 25, "danger_after_mins": 5 }),
    )
    .await
    .unwrap();
    let next_comms = CommsConfig::default();
    next_comms.set_restart_claim_ms(5_000);
    fleet_settings::restore(&ledger, &next_comms, None).await;
    assert_eq!(
        next_comms.restart_claim_secs(),
        5,
        "a row saved without a window leaves the run the one it started with"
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
            danger_after_mins: 12,
            restart_claim_secs: None,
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
    assert_eq!(comms.danger_after_mins(), 12);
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

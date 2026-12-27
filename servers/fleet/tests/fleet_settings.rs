//! The settings an administrator changes while the fleet runs (`/config/comms`,
//! `/config/sw-update`, `/config/drive-stall`, `/config/layout-rollout`,
//! `/config/clock-tolerance`, `/config/intake`, `/config/network`, the
//! retention periods): saved to the fleet database before they apply, and applied
//! again by the next run, which is what lets a pair's standby take over with them.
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

use probe_fleet_server::FleetRuntime;
use probe_fleet_server::clock_tolerance_config::ClockToleranceConfig;
use probe_fleet_server::comms_config::{CommsConfig, LinkNotes};
use probe_fleet_server::drive_stall_config::DriveStallConfig;
use probe_fleet_server::fleet_settings::{
    self, StoredClockTolerance, StoredComms, StoredDriveStall, StoredLayoutRollout,
    StoredRetention, StoredSwUpdate,
};
use probe_fleet_server::intake_config::IntakeConfig;
use probe_fleet_server::layout_rollout_config::LayoutRolloutConfig;
use probe_fleet_server::ledger::{Intake, Ledger};
use probe_fleet_server::ledger_restore;
use probe_fleet_server::network_config::{NetworkConfig, NetworkLimits};
use probe_fleet_server::retention_config::RetentionConfig;
use probe_fleet_server::serve::{ReplaySources, RunInfo, ws_router};
use probe_fleet_server::sw_update_config::SwUpdateConfig;
use probe_fleet_server::ws_auth::WsAuth;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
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
    serve_with(intake, run, ReplaySources::default()).await
}

/// [`serve_run`] with what the replay and retention routes read.
async fn serve_with(intake: Intake, run: RunInfo, replay: ReplaySources) -> u16 {
    let (updates, _) = broadcast::channel(4);
    let (commands, _commands) = mpsc::channel(4);
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        replay,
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

/// A drive-stall limit as saved without a danger limit.
#[derive(serde::Serialize)]
struct WithoutDanger {
    timeout_s: u64,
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

    // A write that names no danger limit keeps the one in force.
    assert!(body.contains("\"danger_after_s\":180"), "{body}");
    assert!(body.contains("\"min_danger_after_s\":60"), "{body}");
    assert!(body.contains("\"max_danger_after_s\":3600"), "{body}");
    assert!(body.contains("\"default_danger_after_s\":180"), "{body}");
    for refused in [
        r#"{"timeout_s":60,"danger_after_s":59}"#,
        r#"{"timeout_s":60,"danger_after_s":3601}"#,
        r#"{"timeout_s":60,"danger_after_s":60}"#,
        r#"{"timeout_s":200}"#,
    ] {
        let (status, body) = at("PUT", refused, Some("Administrator")).await;
        assert_eq!(status, 400, "{refused}: {body}");
    }
    let (status, body) = at(
        "PUT",
        r#"{"timeout_s":200,"danger_after_s":600}"#,
        Some("Administrator"),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"danger_after_s\":600"), "{body}");
    let (_, body) = at("PUT", r#"{"timeout_s":90}"#, Some("Administrator")).await;
    assert!(body.contains("\"danger_after_s\":600"), "{body}");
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

/// The link settings travel with the comms ones: each may be set alone, a value out
/// of its range is refused by name, and so is a change that leaves the link-drop gap
/// longer than the offline threshold, whichever of the two it moves.
#[tokio::test]
async fn the_link_settings_are_set_and_refused_with_the_comms_settings() {
    let comms = Arc::new(CommsConfig::default());
    let port = serve(Intake::Volatile, Arc::clone(&comms)).await;
    let admin = token_as("Administrator");
    let put = async |json: &str| request(port, "PUT", json, Some(&admin)).await;

    let (status, body) = put(r#"{"offline_after_secs":10,"weak_wifi_dbm":-70}"#).await;
    assert_eq!(status, 200, "{body}");
    for said in [
        r#""weak_wifi_dbm":-70"#,
        r#""min_weak_wifi_dbm":-90"#,
        r#""max_weak_wifi_dbm":-50"#,
        r#""default_weak_wifi_dbm":-75"#,
        r#""weak_cellular_dbm":-110"#,
        r#""weak_after_secs":10"#,
        r#""link_drop_gap_secs":3"#,
    ] {
        assert!(body.contains(said), "{said}: {body}");
    }
    let (status, body) = put(
        r#"{"offline_after_secs":10,"weak_cellular_dbm":-105,"weak_after_secs":30,"link_drop_gap_secs":6}"#,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let set = LinkNotes {
        weak_wifi_dbm: -70,
        weak_cellular_dbm: -105,
        weak_after_secs: 30,
        link_drop_gap_secs: 6,
    };
    assert_eq!(comms.link_notes(), set, "what is left out stays");

    for (json, why) in [
        (
            r#"{"offline_after_secs":10,"weak_wifi_dbm":-20}"#,
            "weak_wifi_dbm must be between -90 and -50",
        ),
        (
            r#"{"offline_after_secs":10,"weak_cellular_dbm":-150}"#,
            "weak_cellular_dbm must be between -130 and -80",
        ),
        (
            r#"{"offline_after_secs":10,"weak_after_secs":0}"#,
            "weak_after_secs must be between 3 and 300",
        ),
        (
            r#"{"offline_after_secs":10,"link_drop_gap_secs":11}"#,
            "fleet.link_drop_gap_over_offline",
        ),
        // An older console sends the threshold alone: the kept gap would outlast it.
        (
            r#"{"offline_after_secs":5}"#,
            "fleet.link_drop_gap_over_offline",
        ),
    ] {
        let (status, body) = put(json).await;
        assert_eq!(status, 400, "{json}: {body}");
        assert!(body.contains(why), "{json}: {body}");
    }
    assert_eq!(comms.link_notes(), set, "refusals change nothing");
    assert_eq!(comms.offline_after_secs(), 10);
}

/// A row saved before the link settings existed reads as their defaults.
#[test]
fn a_comms_row_without_link_settings_reads_as_their_defaults() {
    let old = r#"{"offline_after_secs":25,"danger_after_mins":5,"restart_claim_secs":null,"new_place_wait_secs":90}"#;
    let read: StoredComms = serde_json::from_str(old).expect("an old row");
    assert_eq!(read.new_place_wait_secs, Some(90));
    assert_eq!(read.link, LinkNotes::default());
}

/// A fleet whose database is configured but not reached cannot keep the value,
/// so it does not take it.
/// The order retention outlives this run only in the fleet database: without that it is
/// refused, as the other settings are, and nothing of the request applies. The windows alone
/// are kept on this host too.
#[tokio::test]
async fn an_order_retention_with_no_database_to_keep_it_is_refused() {
    let dir = std::env::temp_dir().join(format!("probe-order-days-{}", Uuid::new_v4()));
    let windows = RetentionConfig::load_or_init(&dir, 30, 24);
    let run = RunInfo::default();
    let replay = ReplaySources {
        retention: Some(Arc::clone(&windows)),
        ..ReplaySources::default()
    };
    let port = serve_with(Intake::Unavailable, run.clone(), replay).await;
    let admin = token_as("Administrator");
    let put = async |json: &str| {
        let answer = request_at(port, "/config/retention", "PUT", json, Some(&admin)).await;
        answer.0
    };
    let both =
        r#"{"ops_history_retention_days":7,"rewind_retention_hours":6,"order_retention_days":30}"#;
    assert_eq!(put(both).await, 503);
    assert_eq!(run.order_retention.saved_days(), None);
    assert_eq!(windows.ops_history_days(), 30);
    let alone = r#"{"ops_history_retention_days":7,"rewind_retention_hours":6}"#;
    assert_eq!(put(alone).await, 200);
    assert_eq!(windows.ops_history_days(), 7);
    std::fs::remove_dir_all(&dir).unwrap();
}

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
            new_place_wait_secs: None,
            link: LinkNotes::default(),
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
    assert_eq!(
        saved,
        Some(StoredDriveStall {
            timeout_s: 90,
            danger_after_s: 180
        })
    );
    let next_drive_stall = DriveStallConfig::default();
    fleet_settings::restore_drive_stall(&ledger, &next_drive_stall).await;
    assert_eq!(
        next_drive_stall.timeout_s(),
        90,
        "the next run judges a stalled robot by the saved limit"
    );

    // A limit saved without a danger limit, as long as the default one or longer.
    for (timeout_s, danger_after_s) in [(120, 180), (600, 601)] {
        fleet_settings::save(
            &ledger,
            fleet_settings::DRIVE_STALL,
            &WithoutDanger { timeout_s },
        )
        .await
        .unwrap();
        let next_drive_stall = DriveStallConfig::default();
        fleet_settings::restore_drive_stall(&ledger, &next_drive_stall).await;
        assert_eq!(
            (
                next_drive_stall.timeout_s(),
                next_drive_stall.danger_after_s()
            ),
            (timeout_s, danger_after_s)
        );
    }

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
            order_retention_days: None,
        }),
        "retention never saved is shared from this host"
    );

    fleet_settings::save(
        &ledger,
        fleet_settings::RETENTION,
        &StoredRetention {
            ops_history_retention_days: 7,
            rewind_retention_hours: 6,
            order_retention_days: None,
        },
    )
    .await
    .unwrap();
    let other_host = RetentionConfig::load_or_init(&dir.join("other"), 30, 24);
    fleet_settings::restore(&ledger, &CommsConfig::default(), Some(&other_host)).await;
    assert_eq!(other_host.ops_history_days(), 7);
    assert_eq!(other_host.rewind_hours(), 6);

    the_restore_waits_for_a_change_and_settles(&ledger, &dir).await;
    a_restart_goes_by_the_saved_limits(&ledger, &dir).await;
    a_change_in_part_keeps_what_another_run_saved(&ledger, &dir).await;
    an_unread_setting_is_read_again(&url).await;

    let _ = std::fs::remove_dir_all(&dir);
    // The other suites' fleets would read them back.
    sqlx::query("DELETE FROM ledger.fleet_settings")
        .execute(ledger.pool())
        .await
        .unwrap();
}

/// Anyone signed in reads the live-order guard; only an administrator changes
/// it, within the range or to follow the robots, and never by leaving it out.
#[tokio::test]
async fn the_order_guard_reads_for_anyone_and_changes_for_an_administrator() {
    let guard = Arc::new(IntakeConfig::default());
    guard.note_robots(120);
    let port = serve_run(
        Intake::Volatile,
        RunInfo {
            intake_config: Arc::clone(&guard),
            ..RunInfo::default()
        },
    )
    .await;
    let at = |method, json, role: Option<&str>| {
        let bearer = role.map(token_as);
        async move { request_at(port, "/config/intake", method, json, bearer.as_deref()).await }
    };

    assert_eq!(at("GET", "", None).await.0, 401);
    let (status, body) = at("GET", "", Some("Operator")).await;
    assert_eq!(status, 200);
    for field in [
        "\"max_live_orders\":null",
        "\"applied_max_live_orders\":240",
        "\"default_max_live_orders\":240",
        "\"min_max_live_orders\":10",
        "\"max_max_live_orders\":5000",
    ] {
        assert!(body.contains(field), "{field}: {body}");
    }

    let to = r#"{"max_live_orders":300}"#;
    assert_eq!(at("PUT", to, None).await.0, 401);
    assert_eq!(at("PUT", to, Some("Manager")).await.0, 403);
    for refused in [
        r#"{"max_live_orders":9}"#,
        r#"{"max_live_orders":5001}"#,
        r#"{"max_live_orders":-1}"#,
        "{}",
    ] {
        let (status, body) = at("PUT", refused, Some("Administrator")).await;
        assert!((400..500).contains(&status), "{refused}: {status} {body}");
    }
    assert_eq!(
        (guard.limit(), guard.is_saved()),
        (240, false),
        "refusals change nothing"
    );

    let (status, body) = at("PUT", to, Some("Administrator")).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"max_live_orders\":300"), "{body}");
    assert!(body.contains("\"applied_max_live_orders\":300"), "{body}");
    assert_eq!(guard.limit(), 300);
    let follow = r#"{"max_live_orders":null}"#;
    let (status, body) = at("PUT", follow, Some("Administrator")).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"max_live_orders\":null"), "{body}");
    assert_eq!(guard.limit(), 240);
}

/// Anyone signed in reads the network limits and their ranges; only an
/// administrator changes them, each on its own.
#[tokio::test]
async fn the_network_limits_read_for_anyone_and_change_for_an_administrator() {
    let network = Arc::new(NetworkConfig::default());
    let port = serve_run(
        Intake::Volatile,
        RunInfo {
            network_config: Arc::clone(&network),
            ..RunInfo::default()
        },
    )
    .await;
    let at = |method, json, role: Option<&str>| {
        let bearer = role.map(token_as);
        async move { request_at(port, "/config/network", method, json, bearer.as_deref()).await }
    };

    assert_eq!(at("GET", "", None).await.0, 401);
    let (status, body) = at("GET", "", Some("Operator")).await;
    assert_eq!(status, 200);
    for field in [
        "\"off_graph_size_factor\":1.5",
        "\"min_off_graph_size_factor\":0.5",
        "\"max_off_graph_size_factor\":3.0",
        "\"default_off_graph_size_factor\":1.5",
        "\"off_graph_tolerance_m\":1.0",
        "\"min_off_graph_tolerance_m\":0.3",
        "\"max_off_graph_tolerance_m\":3.0",
        "\"default_off_graph_tolerance_m\":1.0",
        "\"world_swap_park_limit_m\":10.0",
        "\"min_world_swap_park_limit_m\":1.0",
        "\"max_world_swap_park_limit_m\":100.0",
        "\"default_world_swap_park_limit_m\":10.0",
    ] {
        assert!(body.contains(field), "{field}: {body}");
    }

    let factor = r#"{"off_graph_size_factor":2}"#;
    assert_eq!(at("PUT", factor, Some("Manager")).await.0, 403);
    for refused in [
        r#"{"off_graph_size_factor":0.4}"#,
        r#"{"off_graph_tolerance_m":3.1}"#,
        r#"{"off_graph_size_factor":2,"world_swap_park_limit_m":0}"#,
    ] {
        let (status, body) = at("PUT", refused, Some("Administrator")).await;
        assert_eq!(status, 400, "{refused}: {body}");
    }
    assert_eq!(network.limits(), NetworkLimits::default());

    for (json, now) in [
        (factor, (2.0, 1.0, 10.0)),
        (r#"{"off_graph_tolerance_m":0.5}"#, (2.0, 0.5, 10.0)),
        (r#"{"world_swap_park_limit_m":25}"#, (2.0, 0.5, 25.0)),
    ] {
        let (status, body) = at("PUT", json, Some("Administrator")).await;
        assert_eq!(status, 200, "{body}");
        let NetworkLimits {
            off_graph_size_factor,
            off_graph_tolerance_m,
            world_swap_park_limit_m,
        } = network.limits();
        let limits = (
            off_graph_size_factor,
            off_graph_tolerance_m,
            world_swap_park_limit_m,
        );
        assert_eq!(limits, now, "{json}");
    }
}

/// The new-place wait keeps to its range and stays as it is when left out.
#[tokio::test]
async fn the_new_place_wait_reads_and_changes_with_the_comms_settings() {
    let comms = Arc::new(CommsConfig::default());
    let port = serve(Intake::Volatile, Arc::clone(&comms)).await;
    let admin = token_as("Administrator");
    let (status, body) = request(port, "GET", "", Some(&admin)).await;
    assert_eq!(status, 200);
    for field in [
        "\"new_place_wait_secs\":60",
        "\"min_new_place_wait_secs\":30",
        "\"max_new_place_wait_secs\":600",
        "\"default_new_place_wait_secs\":60",
    ] {
        assert!(body.contains(field), "{field}: {body}");
    }
    for refused in [29, 601] {
        let json = format!(r#"{{"offline_after_secs":20,"new_place_wait_secs":{refused}}}"#);
        assert_eq!(request(port, "PUT", &json, Some(&admin)).await.0, 400);
    }
    assert_eq!(comms.offline_after_secs(), 10, "refusals change nothing");
    for json in [
        r#"{"offline_after_secs":10,"new_place_wait_secs":90}"#,
        r#"{"offline_after_secs":20}"#,
    ] {
        let (status, body) = request(port, "PUT", json, Some(&admin)).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(comms.new_place_wait(), Duration::from_secs(90), "{json}");
    }
}

/// A runtime no robot has joined, whose host gave it values of its own.
fn host_set_runtime() -> FleetRuntime {
    let mut runtime = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    );
    runtime.set_new_place_after(Duration::from_secs(3));
    runtime.set_max_live_orders(50);
    runtime.set_off_graph_tolerance(0.7, 1.2);
    runtime.set_park_limit_m(5.0);
    runtime.order_retention_config().set_host_days(30);
    runtime
}

/// What a run reads back with its orders: values saved from the console stand
/// over the host's, whichever the run learns first, and one never saved leaves
/// the host's. Expects no intake, network or order retention saved.
async fn a_restart_goes_by_the_saved_limits(ledger: &Ledger, dir: &Path) {
    let restarted = async || {
        let mut runtime = host_set_runtime();
        let ledger = ledger
            .clone()
            .with_retention(runtime.order_retention_config());
        let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
        runtime.restore(snapshot);
        (runtime, ledger)
    };
    let (unsaved, kept) = restarted().await;
    assert_eq!(unsaved.comms().new_place_wait_secs(), 3);
    assert_eq!(unsaved.intake_config().limit(), 50);
    assert_eq!(
        unsaved.network_config().limits(),
        NetworkLimits {
            off_graph_size_factor: 1.2,
            off_graph_tolerance_m: 0.7,
            world_swap_park_limit_m: 5.0,
        }
    );
    assert_eq!(kept.retention_days(), 30);

    let host = RetentionConfig::load_or_init(&dir.join("orders"), 30, 24);
    let run = RunInfo {
        order_retention: Arc::clone(&unsaved.order_retention_config()),
        intake_config: unsaved.intake_config(),
        network_config: unsaved.network_config(),
        comms: unsaved.comms(),
        ..RunInfo::default()
    };
    let port = serve_with(
        Intake::Ledger(ledger.clone()),
        run,
        ReplaySources {
            retention: Some(host),
            ..ReplaySources::default()
        },
    )
    .await;
    let admin = token_as("Administrator");
    let put = async |path: &str, json: &str| {
        let (status, body) = request_at(port, path, "PUT", json, Some(&admin)).await;
        assert_eq!(status, 200, "{path} {json}: {body}");
        body
    };
    put(
        "/config/comms",
        r#"{"offline_after_secs":10,"new_place_wait_secs":45}"#,
    )
    .await;
    put("/config/comms", r#"{"offline_after_secs":10}"#).await;
    put("/config/intake", r#"{"max_live_orders":700}"#).await;
    put("/config/network", r#"{"off_graph_tolerance_m":2.5}"#).await;
    put("/config/network", r#"{"world_swap_park_limit_m":40}"#).await;
    let windows = r#""ops_history_retention_days":7,"rewind_retention_hours":6"#;
    let refused = format!(r#"{{{windows},"order_retention_days":6}}"#);
    let (status, _) = request_at(port, "/config/retention", "PUT", &refused, Some(&admin)).await;
    assert_eq!(status, 400);
    assert_eq!(kept.retention_days(), 30, "a refusal changes nothing");
    let days = format!(r#"{{{windows},"order_retention_days":400}}"#);
    let body = put("/config/retention", &days).await;
    for field in [
        "\"order_retention_days\":400",
        "\"min_order_retention_days\":7",
        "\"max_order_retention_days\":3650",
        "\"default_order_retention_days\":90",
    ] {
        assert!(body.contains(field), "{field}: {body}");
    }
    assert_eq!(kept.retention_days(), 400, "the ledger goes by it at once");
    let body = put("/config/retention", &format!("{{{windows}}}")).await;
    assert!(body.contains("\"order_retention_days\":400"), "{body}");

    let (next, kept) = restarted().await;
    assert_eq!(next.comms().new_place_wait_secs(), 45);
    assert_eq!(next.intake_config().limit(), 700);
    assert_eq!(
        next.network_config().limits(),
        NetworkLimits {
            off_graph_size_factor: 1.2,
            off_graph_tolerance_m: 2.5,
            world_swap_park_limit_m: 40.0,
        },
        "the factor nobody saved stays the host's"
    );
    assert_eq!(kept.retention_days(), 400);

    put("/config/intake", r#"{"max_live_orders":null}"#).await;
    let (next, _) = restarted().await;
    assert_eq!(
        (next.intake_config().chosen(), next.intake_config().limit()),
        (None, 200),
        "to follow the robots is a choice kept over the host's number"
    );
}

/// A fleet that has not read what another run saved, as before its restore or where that could
/// not read it, takes a change of some of the values: the saved ones it leaves out stay
/// saved, and the fleet goes by them from then on.
async fn a_change_in_part_keeps_what_another_run_saved(ledger: &Ledger, dir: &Path) {
    use probe_fleet_server::network_config::StoredNetwork;
    let comms = StoredComms {
        offline_after_secs: 25,
        danger_after_mins: 15,
        restart_claim_secs: Some(600),
        new_place_wait_secs: Some(90),
        link: LinkNotes {
            weak_wifi_dbm: -68,
            weak_cellular_dbm: -100,
            weak_after_secs: 20,
            link_drop_gap_secs: 5,
        },
    };
    let network = StoredNetwork {
        off_graph_size_factor: Some(2.0),
        off_graph_tolerance_m: Some(2.5),
        world_swap_park_limit_m: None,
    };
    let windows = StoredRetention {
        ops_history_retention_days: 9,
        rewind_retention_hours: 9,
        order_retention_days: Some(400),
    };
    fleet_settings::save(ledger, fleet_settings::COMMS, &comms)
        .await
        .unwrap();
    fleet_settings::save(ledger, fleet_settings::NETWORK, &network)
        .await
        .unwrap();
    fleet_settings::save(ledger, fleet_settings::RETENTION, &windows)
        .await
        .unwrap();

    let run = RunInfo::default();
    let replay = ReplaySources {
        retention: Some(RetentionConfig::load_or_init(&dir.join("part"), 30, 24)),
        ..ReplaySources::default()
    };
    let port = serve_with(Intake::Ledger(ledger.clone()), run.clone(), replay).await;
    for (path, json) in [
        ("/config/comms", r#"{"offline_after_secs":20}"#),
        ("/config/network", r#"{"world_swap_park_limit_m":40}"#),
        (
            "/config/retention",
            r#"{"ops_history_retention_days":7,"rewind_retention_hours":6}"#,
        ),
    ] {
        let admin = token_as("Administrator");
        let (status, body) = request_at(port, path, "PUT", json, Some(&admin)).await;
        assert_eq!(status, 200, "{path}: {body}");
    }
    let saved = fleet_settings::load(ledger, fleet_settings::COMMS).await;
    let expected = StoredComms {
        offline_after_secs: 20,
        ..comms
    };
    assert_eq!(saved.unwrap(), Some(expected));
    assert_eq!(run.comms.danger_after_mins(), 15, "it goes by them too");
    assert_eq!(run.comms.new_place_wait_secs(), 90);
    assert_eq!(run.comms.saved_restart_claim_secs(), Some(600));
    assert_eq!(run.comms.link_notes(), comms.link);

    let saved = fleet_settings::load(ledger, fleet_settings::NETWORK).await;
    let expected = StoredNetwork {
        world_swap_park_limit_m: Some(40.0),
        ..network
    };
    assert_eq!(saved.unwrap(), Some(expected));
    assert!((run.network_config.limits().off_graph_tolerance_m - 2.5).abs() < 1e-9);

    let saved = fleet_settings::load::<StoredRetention>(ledger, fleet_settings::RETENTION).await;
    assert_eq!(saved.unwrap().unwrap().order_retention_days, Some(400));
    assert_eq!(run.order_retention.saved_days(), Some(400));

    // A host whose recording directory takes no file keeps them in the database all the same.
    let taken = dir.join("not-a-directory");
    std::fs::write(&taken, "").unwrap();
    let run = RunInfo::default();
    let replay = ReplaySources {
        retention: Some(RetentionConfig::load_or_init(&taken, 30, 24)),
        ..ReplaySources::default()
    };
    let port = serve_with(Intake::Ledger(ledger.clone()), run.clone(), replay).await;
    let json =
        r#"{"ops_history_retention_days":8,"rewind_retention_hours":6,"order_retention_days":30}"#;
    let admin = token_as("Administrator");
    let answer = request_at(port, "/config/retention", "PUT", json, Some(&admin)).await;
    assert_eq!(answer.0, 200, "{}", answer.1);
    assert_eq!(run.order_retention.saved_days(), Some(30));
    let saved = fleet_settings::load::<StoredRetention>(ledger, fleet_settings::RETENTION).await;
    let saved = saved.unwrap().unwrap();
    assert_eq!(saved.order_retention_days, Some(30));
    assert_eq!(saved.ops_history_retention_days, 8);
}

/// A setting that could not be read is asked for again: the run would judge by its own for as
/// long as it lasts.
async fn an_unread_setting_is_read_again(url: &str) {
    let closed = Ledger::connect(url).await.unwrap();
    closed.pool().close().await;
    let run = RunInfo::default();
    let read = [
        fleet_settings::restore(&closed, &run.comms, None).await,
        fleet_settings::restore_sw_update(&closed, &run.sw_update).await,
        fleet_settings::restore_drive_stall(&closed, &run.drive_stall).await,
        fleet_settings::restore_layout_rollout(&closed, &run.layout_rollout).await,
        fleet_settings::restore_clock_tolerance(&closed, &run.clock_tolerance).await,
    ];
    assert_eq!(read, [false; 5]);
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
            new_place_wait_secs: None,
            link: LinkNotes::default(),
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
            order_retention_days: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        kept,
        Some(StoredRetention {
            ops_history_retention_days: 7,
            rewind_retention_hours: 6,
            order_retention_days: None,
        }),
        "a seed never replaces a saved value"
    );
}

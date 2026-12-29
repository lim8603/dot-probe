//! The fleet's emergency stops: who may set, release and resume them over REST, and that a
//! restart and a standby taking over go on where the fleet database has them.
//!
//! The database half is gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL`
//! (a `_test` database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a
//! failure. The stops are the fleet's, so every database step lives in one test.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::sync::Arc;
use std::time::Duration;

use probe_fleet_server::estop_latch::{
    EstopLatch, LatchCause, Person, ResumeRefused, Stage, StopActorKind, StopScope, StoppedBy,
    await_stored, spawn_keeper,
};
use probe_fleet_server::ledger::{Intake, Ledger};
use probe_fleet_server::serve::{ReplaySources, RunInfo, ws_router};
use probe_fleet_server::ws_auth::WsAuth;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{broadcast, mpsc};
use uuid::Uuid;

use common::auth::{SECRET, token};
use common::db::database_url;

const A: Uuid = Uuid::from_u128(0xA);
const B: Uuid = Uuid::from_u128(0xB);

/// Serves the REST surface with `latch` as the run's latch.
async fn serve(latch: Arc<EstopLatch>) -> u16 {
    let (updates, _) = broadcast::channel(4);
    let (commands, _commands) = mpsc::channel(4);
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        commands,
        Intake::Volatile,
        RunInfo {
            estop_latch: latch,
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

/// The status and body of a `POST` of `body` to `path`.
async fn post(port: u16, path: &str, body: &str, bearer: Option<&str>) -> (u16, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let auth = bearer.map_or(String::new(), |b| format!("Authorization: Bearer {b}\r\n"));
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Length: {}\r\n{auth}\r\n{body}",
        body.len()
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).await.unwrap();
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let status = raw.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body = raw.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    (status, body.to_owned())
}

fn of(latch: &EstopLatch, robot: Uuid) -> &'static str {
    match latch.stage_of(robot) {
        Stage::Clear => "clear",
        Stage::Stopped(_) => "stopped",
        Stage::Released(_) => "released",
        Stage::Resumed(_) => "resumed",
    }
}

/// Anyone signed in stops one robot. Only an administrator releases a stop, one or all, and
/// resumes the robots of those released, and that not under a stop of the whole fleet.
#[tokio::test]
async fn who_may_stop_release_and_resume() {
    let latch = Arc::new(EstopLatch::default());
    latch.add_robot(A);
    latch.add_robot(B);
    let port = serve(Arc::clone(&latch)).await;
    let (admin, operator) = (Uuid::new_v4(), Uuid::new_v4());
    let admins = token(admin, "Administrator");
    let operators = token(operator, "Operator");
    let status = async |path: &str, body: &str, bearer: Option<&str>| {
        let (status, body) = post(port, path, body, bearer).await;
        let code = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|body| Some(body["reason_code"].as_str()?.to_owned()));
        (status, code.unwrap_or_default())
    };
    let refused = |status: u16, code: &str| (status, code.to_owned());
    let ok = refused(200, "");

    let nothing = refused(409, "fleet.no_estop_latched");
    assert_eq!(status("/estop/release", "", Some(&admins)).await, nothing);
    let nothing = refused(409, "fleet.no_estop_released");
    assert_eq!(status("/estop/resume", "{}", Some(&admins)).await, nothing);

    let one = format!("/robots/{A}/estop");
    assert_eq!(status(&one, "{}", None).await.0, 401);
    let stranger = format!("/robots/{}/estop", Uuid::new_v4());
    let unknown = refused(404, "fleet.unknown_robot");
    assert_eq!(status(&stranger, "{}", Some(&operators)).await, unknown);
    assert!(!latch.is_engaged());
    let (stopped, body) = post(port, &one, "{}", Some(&operators)).await;
    assert_eq!(stopped, 200);
    assert_eq!((of(&latch, A), of(&latch, B)), ("stopped", "clear"));
    let state = latch.state();
    let stop = &state.stops[0];
    assert_eq!(
        body,
        serde_json::json!({ "stop_id": stop.id }).to_string(),
        "what the release names it by"
    );
    assert_eq!(stop.cause, LatchCause::RobotStoppedByPerson);
    assert_eq!(stop.by.kind, StopActorKind::Person);
    assert_eq!(stop.by.sub, Some(operator.to_string()));
    assert_eq!(stop.by.role.as_deref(), Some("Operator"));
    assert_eq!(post(port, &one, "", Some(&operators)).await, (200, body));

    let all = latch.stop(StopScope::Fleet, LatchCause::Unknown, StoppedBy::unknown());
    let this = format!(r#"{{"stop_id":"{}"}}"#, all.0);
    for path in ["/estop/release", "/estop/resume"] {
        assert_eq!(status(path, &this, None).await.0, 401, "{path}");
        let (denied, _) = status(path, &this, Some(&operators)).await;
        assert_eq!(denied, 403, "{path}");
    }
    let (malformed, _) = status("/estop/release", r#"{"stop_id":1}"#, Some(&admins)).await;
    assert_eq!(malformed, 400);
    assert_eq!((of(&latch, A), of(&latch, B)), ("stopped", "stopped"));
    let still = refused(409, "fleet.estop_not_released");
    assert_eq!(status("/estop/resume", "{}", Some(&admins)).await, still);

    assert_eq!(status("/estop/release", &this, Some(&admins)).await, ok);
    assert_eq!((of(&latch, A), of(&latch, B)), ("stopped", "released"));
    let twice = status("/estop/release", &this, Some(&admins)).await;
    assert_eq!(twice, refused(409, "fleet.no_estop_latched"));
    assert_eq!(status("/estop/resume", "{}", Some(&admins)).await, ok);
    assert_eq!((of(&latch, A), of(&latch, B)), ("stopped", "resumed"));
    assert_eq!(status("/estop/resume", "{}", Some(&admins)).await, still);
    assert_eq!(status("/estop/release", "{}", Some(&admins)).await, ok);
    assert_eq!((of(&latch, A), of(&latch, B)), ("released", "resumed"));

    latch.await_stored();
    let unread = refused(503, "fleet.estop_unread");
    assert_eq!(status("/estop/resume", "{}", Some(&admins)).await, unread);
    let nothing_known = status("/estop/release", "{}", Some(&admins)).await;
    assert_eq!(nothing_known, unread, "one may be stored");
    latch.mark_read();
    assert_eq!(status("/estop/resume", "{}", Some(&admins)).await, ok);
    assert_eq!((of(&latch, A), of(&latch, B)), ("resumed", "resumed"));
    let state = latch.state();
    for deed in [state.released.unwrap(), state.resumed.unwrap()] {
        assert_eq!(deed.by, person(&admin.to_string(), "Administrator"));
        assert!(deed.at_ms > 1_700_000_000_000);
    }
}

fn person(sub: &str, role: &str) -> Person {
    Person {
        sub: sub.to_owned(),
        role: role.to_owned(),
    }
}

/// Waits up to five seconds for `check` to hold.
async fn eventually(mut check: impl AsyncFnMut() -> bool) -> bool {
    for _ in 0..50 {
        if check().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

/// The latch of a fleet run started on `ledger`, once it has read what is stored.
async fn run(ledger: &Ledger) -> Arc<EstopLatch> {
    let latch = Arc::new(EstopLatch::default());
    latch.add_robot(A);
    latch.add_robot(B);
    read_stored(latch, ledger).await
}

/// [`run`] before the solution named the fleet its robots.
async fn run_without_robots(ledger: &Ledger) -> Arc<EstopLatch> {
    read_stored(Arc::new(EstopLatch::default()), ledger).await
}

async fn read_stored(latch: Arc<EstopLatch>, ledger: &Ledger) -> Arc<EstopLatch> {
    let intake = Intake::Ledger(ledger.clone());
    await_stored(&intake, &latch);
    assert!(latch.holds_robot(A), "unread");
    spawn_keeper(&intake, Arc::clone(&latch));
    assert!(eventually(async || !latch.is_unread()).await, "read");
    latch
}

/// Ends the run of `latch` once all it did is kept, and starts the next.
async fn restart(latch: Arc<EstopLatch>, ledger: &Ledger) -> Arc<EstopLatch> {
    let kept = eventually(async || latch.next_unkept().is_none()).await;
    assert!(kept, "every change is kept");
    drop(latch);
    run(ledger).await
}

/// Ended at any stage, the fleet goes on where it was: the same stops of the same robots, set
/// by the same people, released and not resumed, and who is still to go on.
#[tokio::test]
async fn the_stops_outlive_a_restart_at_every_stage() {
    let Some(url) = database_url() else {
        return;
    };
    let ledger = Ledger::connect(&url)
        .await
        .expect("connect + migrate test database");
    let clear = async || {
        sqlx::query("DELETE FROM ledger.estop_latch")
            .execute(ledger.pool())
            .await
            .unwrap();
    };
    clear().await;

    let latch = run(&ledger).await;
    assert_eq!((of(&latch, A), of(&latch, B)), ("clear", "clear"));
    let cause = LatchCause::ImmediateStop {
        solution: "line".to_owned(),
    };
    let manager = person("manager-1", "Manager");
    latch.stop(StopScope::Fleet, cause, manager.clone().into());
    let by = person("operator-1", "Operator").into();
    latch.stop(StopScope::Robot(A), LatchCause::RobotStoppedByPerson, by);
    let before = latch.state();

    let latch = restart(latch, &ledger).await;
    let after = latch.state();
    assert_eq!(after.stops, before.stops, "set by the same, when and why");
    assert_eq!(after.stops[0].by, manager.into());
    assert_eq!((of(&latch, A), of(&latch, B)), ("stopped", "stopped"));

    let admin = person("admin-1", "Administrator");
    latch
        .release(Some(before.stops[0].id), admin.clone())
        .unwrap();
    let latch = restart(latch, &ledger).await;
    assert_eq!((of(&latch, A), of(&latch, B)), ("stopped", "released"));
    assert_eq!(latch.state().released.unwrap().by, admin);
    latch.resume(admin.clone()).unwrap();
    let latch = restart(latch, &ledger).await;
    assert_eq!((of(&latch, A), of(&latch, B)), ("stopped", "resumed"));
    let refused = latch.resume(admin.clone());
    assert_eq!(refused, Err(ResumeRefused::NotReleased));
    latch.release(None, admin.clone()).unwrap();
    let latch = restart(latch, &ledger).await;
    assert_eq!((of(&latch, A), of(&latch, B)), ("released", "resumed"));

    let other = person("admin-2", "Administrator");
    latch.resume(other.clone()).unwrap();
    let Stage::Resumed(stop) = latch.stage_of(A) else {
        panic!("resumed")
    };
    latch.went_on(A, stop);
    let latch = restart(latch, &ledger).await;
    assert_eq!((of(&latch, A), of(&latch, B)), ("clear", "resumed"));
    let state = latch.state();
    assert_eq!(state.released.unwrap().by, admin);
    assert_eq!(state.resumed.unwrap().by, other);

    // Stopped again on its own, a robot is not owed to the resume before.
    let by = StoppedBy::unknown();
    latch.stop(StopScope::Robot(B), LatchCause::RobotStoppedByPerson, by);
    latch.release(None, admin.clone()).unwrap();
    latch.resume(admin.clone()).unwrap();
    let Stage::Resumed(stop) = latch.stage_of(B) else {
        panic!("resumed")
    };
    latch.went_on(B, stop);
    let latch = restart(latch, &ledger).await;
    assert_eq!((of(&latch, A), of(&latch, B)), ("clear", "clear"));
    let kept = eventually(async || latch.next_unkept().is_none()).await;
    assert!(kept);

    rows_of_an_earlier_build(&ledger).await;
    clear().await;
    a_database_that_comes_late(&ledger).await;
    clear().await;
    the_last_release_is_the_last_made(&ledger).await;
    clear().await;
    resumed_before_the_robots_came(&ledger).await;
    clear().await;
    a_run_that_lost_the_lease(&ledger).await;
    clear().await;
}

/// A run of a pair whose lease passed to the other keeps no change of a stop: a release made
/// at it does not end the stop the new holder has in force. It says so, as of any change not
/// kept.
async fn a_run_that_lost_the_lease(ledger: &Ledger) {
    const TTL: Duration = Duration::from_secs(30);
    let pass = async |holder: Uuid| {
        let seen = ledger.lease_holder().await.unwrap().map(|h| h.renewals);
        let taken = ledger.try_take_lease(holder, "host-t", TTL, seen).await;
        assert!(taken.unwrap().is_some());
    };
    let old = Uuid::new_v4();
    pass(old).await;
    let latch = run(&ledger.clone().fenced_by(old)).await;
    latch.stop(StopScope::Fleet, LatchCause::Unknown, StoppedBy::unknown());
    assert!(eventually(async || latch.next_unkept().is_none()).await);
    assert!(!latch.is_not_kept());

    pass(Uuid::new_v4()).await;
    let admin = person("admin-1", "Administrator");
    latch.release(None, admin).unwrap();
    assert!(
        eventually(async || latch.is_not_kept()).await,
        "the release was kept"
    );
    assert!(latch.next_unkept().is_some());
    let latch = run(ledger).await;
    assert_eq!((of(&latch, A), of(&latch, B)), ("stopped", "stopped"));
}

/// Released and resumed by a run that knew no robot yet, a stop still lets go of those it
/// stopped, in that run and in the next.
async fn resumed_before_the_robots_came(ledger: &Ledger) {
    let admin = person("admin-1", "Administrator");
    let latch = run(ledger).await;
    latch.stop(StopScope::Fleet, LatchCause::Unknown, StoppedBy::unknown());
    assert!(eventually(async || latch.next_unkept().is_none()).await);
    drop(latch);
    let latch = run_without_robots(ledger).await;
    latch.release(None, admin.clone()).unwrap();
    latch.resume(admin).unwrap();
    latch.add_robot(A);
    assert_eq!(of(&latch, A), "resumed");
    let latch = restart(latch, ledger).await;
    assert_eq!((of(&latch, A), of(&latch, B)), ("resumed", "resumed"));
}

/// Who released and resumed last is read by the order it was done in, whatever the clock said.
async fn the_last_release_is_the_last_made(ledger: &Ledger) {
    let people = [("admin-1", "1 hour"), ("admin-2", "0")];
    let mut latch = run(ledger).await;
    for (sub, ahead) in people {
        let by = person(sub, "Administrator");
        latch.stop(StopScope::Fleet, LatchCause::Unknown, StoppedBy::unknown());
        latch.release(None, by.clone()).unwrap();
        latch.resume(by).unwrap();
        assert!(eventually(async || latch.next_unkept().is_none()).await);
        sqlx::query(
            "UPDATE ledger.estop_latch SET released_at = released_at + $2::interval,
                 resumed_at = resumed_at + $2::interval
             WHERE released_sub = $1",
        )
        .bind(sub)
        .bind(ahead)
        .execute(ledger.pool())
        .await
        .unwrap();
        latch = restart(latch, ledger).await;
    }
    let state = latch.state();
    assert_eq!(state.released.unwrap().by.sub, "admin-2");
    assert_eq!(state.resumed.unwrap().by.sub, "admin-2");
}

/// A stop an earlier build kept is one of nobody known, in force or ended as that build left
/// it; and what this build keeps, that build reads as held until the resume.
async fn rows_of_an_earlier_build(ledger: &Ledger) {
    let write = async |engaged: bool, cause: Option<&str>, actor: Option<&str>| {
        sqlx::query(
            "INSERT INTO ledger.estop_latch (engaged, cause, actor_sub, actor_role)
             VALUES ($1, $2::jsonb, $3, $3)",
        )
        .bind(engaged)
        .bind(cause)
        .bind(actor)
        .execute(ledger.pool())
        .await
        .unwrap();
    };
    // That build reads the last row alone.
    let read = async || -> bool {
        sqlx::query_scalar("SELECT engaged FROM ledger.estop_latch ORDER BY id DESC LIMIT 1")
            .fetch_one(ledger.pool())
            .await
            .unwrap()
    };
    let solution = r#"{"kind": "immediate_stop", "solution": "line"}"#;
    write(true, Some(solution), None).await;
    write(false, None, Some("admin-0")).await;
    let latch = run(ledger).await;
    assert_eq!(of(&latch, A), "clear", "ended by the row after it");
    drop(latch);

    let robot =
        r#"{"kind": "robot_emergency_stop", "robot_id": "00000000-0000-0000-0000-00000000000a"}"#;
    write(true, Some(robot), None).await;
    let latch = run(ledger).await;
    let state = latch.state();
    assert_eq!(state.stops.len(), 1);
    let stop = &state.stops[0];
    assert_eq!(
        (stop.scope, &stop.by),
        (StopScope::Fleet, &StoppedBy::unknown())
    );
    assert_eq!(stop.cause, LatchCause::RobotEmergencyStop { robot_id: A });
    assert!(stop.since_ms > 1_700_000_000_000);

    let admin = person("admin-1", "Administrator");
    latch.release(None, admin.clone()).unwrap();
    let latch = restart(latch, ledger).await;
    assert_eq!(of(&latch, B), "released");
    assert!(read().await, "held until the resume");
    latch.resume(admin).unwrap();
    let latch = restart(latch, ledger).await;
    assert_eq!(of(&latch, B), "resumed");
    assert!(!read().await);
}

/// A fleet whose database comes late holds as unread until it is reached, and keeps every
/// change made meanwhile.
async fn a_database_that_comes_late(ledger: &Ledger) {
    let late = Arc::new(EstopLatch::default());
    let (reached, waiting) = tokio::sync::watch::channel(None);
    let intake = Intake::Connecting(waiting);
    await_stored(&intake, &late);
    spawn_keeper(&intake, Arc::clone(&late));
    assert!(late.holds() && !late.is_engaged(), "unread while away");
    let stop = |solution: &str| {
        let cause = LatchCause::ImmediateStop {
            solution: solution.to_owned(),
        };
        late.stop(StopScope::Fleet, cause, StoppedBy::unknown());
    };
    stop("first");
    late.release(None, person("admin-2", "Administrator"))
        .unwrap();
    stop("second");
    reached.send_replace(Some(ledger.clone()));
    assert!(eventually(async || late.next_unkept().is_none()).await);
    let rows: Vec<(bool, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT engaged, cause->>'solution', released_sub FROM ledger.estop_latch ORDER BY id",
    )
    .fetch_all(ledger.pool())
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            (true, Some("first".to_owned()), Some("admin-2".to_owned())),
            (true, Some("second".to_owned()), None),
        ]
    );
    assert!(!late.is_unread(), "read once reached");
    assert_eq!(of(&late, A), "stopped");
}

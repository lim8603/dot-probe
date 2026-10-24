//! The fleet's emergency stop latch: released only by an administrator through
//! `POST /estop/release`, and kept in the fleet database so a restart and a
//! standby taking over hold the same stop.
//!
//! The database half is gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL`
//! (a `_test` database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a
//! failure. The latch rows are global, so every database step lives in one test.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::Arc;
use std::time::Duration;

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use probe_fleet_server::estop_latch::{
    EstopLatch, LatchCause, Releaser, await_stored, spawn_keeper,
};
use probe_fleet_server::ledger::{Intake, Ledger};
use probe_fleet_server::serve::{ReplaySources, RunInfo, ws_router};
use probe_fleet_server::ws_auth::WsAuth;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{broadcast, mpsc};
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

fn token(sub: Uuid, role: &str) -> String {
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
            sub,
            role: role.to_owned(),
            token_type: "fleet_access",
            exp: iat + 900,
            iat,
        },
        &EncodingKey::from_secret(SECRET),
    )
    .unwrap()
}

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

async fn release(port: u16, bearer: Option<&str>) -> u16 {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let auth = bearer.map_or(String::new(), |b| format!("Authorization: Bearer {b}\r\n"));
    let request = format!(
        "POST /estop/release HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Length: 0\r\n{auth}\r\n",
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).await.unwrap();
    String::from_utf8_lossy(&raw)
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap()
}

/// Only an administrator releases the latch, and only a latch that is engaged;
/// the release names who made it.
#[tokio::test]
async fn only_an_administrator_releases_the_latch() {
    let latch = Arc::new(EstopLatch::default());
    let port = serve(Arc::clone(&latch)).await;
    let admin = Uuid::new_v4();

    assert_eq!(
        release(port, Some(&token(admin, "Administrator"))).await,
        409
    );

    latch.engage(LatchCause::Unknown);
    assert_eq!(release(port, None).await, 401);
    assert_eq!(
        release(port, Some(&token(Uuid::new_v4(), "Operator"))).await,
        403
    );
    assert!(latch.is_engaged());

    assert_eq!(
        release(port, Some(&token(admin, "Administrator"))).await,
        200
    );
    assert!(!latch.is_engaged());
    assert_eq!(
        latch.state().released_by,
        Some(Releaser {
            sub: admin.to_string(),
            role: "Administrator".to_owned(),
        })
    );
}

/// The last row of `ledger.estop_latch`: engaged, cause kind and releaser.
async fn last_row(ledger: &Ledger) -> Option<(bool, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT engaged, cause->>'kind', actor_sub FROM ledger.estop_latch
         ORDER BY id DESC LIMIT 1",
    )
    .fetch_optional(ledger.pool())
    .await
    .unwrap()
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

/// An engage is kept and the next run reads it back engaged; a release is kept
/// with who made it, and the run after that starts released.
#[tokio::test]
async fn the_latch_outlives_a_restart() {
    let Some(url) = database_url() else {
        return;
    };
    let ledger = Ledger::connect(&url)
        .await
        .expect("connect + migrate test database");
    sqlx::query("DELETE FROM ledger.estop_latch")
        .execute(ledger.pool())
        .await
        .unwrap();

    let robot = Uuid::new_v4();
    let first = Arc::new(EstopLatch::default());
    spawn_keeper(&Intake::Ledger(ledger.clone()), Arc::clone(&first));
    first.engage(LatchCause::RobotEmergencyStop { robot_id: robot });
    assert!(
        eventually(async || {
            last_row(&ledger).await == Some((true, Some("robot_emergency_stop".to_owned()), None))
        })
        .await,
        "the engage is kept"
    );

    let second = Arc::new(EstopLatch::default());
    spawn_keeper(&Intake::Ledger(ledger.clone()), Arc::clone(&second));
    assert!(
        eventually(async || second.is_engaged()).await,
        "the next run reads it back"
    );
    assert_eq!(
        second.state().cause,
        Some(LatchCause::RobotEmergencyStop { robot_id: robot })
    );

    second
        .release(Releaser {
            sub: "admin-1".to_owned(),
            role: "Administrator".to_owned(),
        })
        .unwrap();
    assert!(
        eventually(async || {
            last_row(&ledger).await == Some((false, None, Some("admin-1".to_owned())))
        })
        .await,
        "the release is kept with who made it"
    );

    let third = Arc::new(EstopLatch::default());
    spawn_keeper(&Intake::Ledger(ledger.clone()), Arc::clone(&third));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!third.is_engaged(), "released stays released");

    // A fleet whose database comes late holds as unread until it is reached,
    // and keeps every engage and release made meanwhile, each in its own row.
    sqlx::query("DELETE FROM ledger.estop_latch")
        .execute(ledger.pool())
        .await
        .unwrap();
    let late = Arc::new(EstopLatch::default());
    let (reached, waiting) = tokio::sync::watch::channel(None);
    let intake = Intake::Connecting(waiting);
    await_stored(&intake, &late);
    spawn_keeper(&intake, Arc::clone(&late));
    assert!(late.holds() && !late.is_engaged(), "unread while away");
    late.engage(LatchCause::ImmediateStop {
        solution: "A".to_owned(),
    });
    late.release(Releaser {
        sub: "admin-2".to_owned(),
        role: "Administrator".to_owned(),
    })
    .unwrap();
    late.engage(LatchCause::ImmediateStop {
        solution: "B".to_owned(),
    });
    reached.send_replace(Some(ledger.clone()));
    assert!(
        eventually(async || all_rows(&ledger).await.len() == 3).await,
        "every transition kept"
    );
    assert_eq!(
        all_rows(&ledger).await,
        vec![
            (true, Some("A".to_owned()), None),
            (false, None, Some("admin-2".to_owned())),
            (true, Some("B".to_owned()), None),
        ]
    );
    assert!(
        eventually(async || !late.is_unread()).await,
        "read once reached"
    );
    assert!(late.holds(), "engaged by B");
}

/// Every row of `ledger.estop_latch` in order: engaged, the solution of an
/// immediate stop, and the releaser.
async fn all_rows(ledger: &Ledger) -> Vec<(bool, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT engaged, cause->>'solution', actor_sub FROM ledger.estop_latch ORDER BY id",
    )
    .fetch_all(ledger.pool())
    .await
    .unwrap()
}

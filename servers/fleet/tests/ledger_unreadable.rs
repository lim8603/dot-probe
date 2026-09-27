//! Unfinished orders this fleet cannot read: the ledger keeps a record
//! another fleet version wrote, nobody drives it, and a person settles it
//! over HTTP — the order ends in the ledger, the act is recorded and the
//! upstream is told.
//!
//! ```bash
//! export TEST_FLEET_DATABASE_URL=postgresql://probe:probe@localhost:5433/probe_fleet_test
//! cargo test -p probe-fleet-server --features serve --test ledger_unreadable
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::Arc;
use std::time::Duration;

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::ledger::{Intake, Ledger};
use probe_fleet_server::serve::{FleetUpdate, ReplaySources, spawn_fleet_loop, ws_router};
use probe_fleet_server::ws_auth::WsAuth;
use probe_fleet_server::{FleetRuntime, ledger_outbox};
use probe_host_interface::{HostEndReason, HostOrderState, HostSystem};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use serde::Serialize;
use sqlx::PgPool;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;
use uuid::Uuid;

const SECRET: &[u8] = b"an-integration-test-secret-of-32-bytes-plus";
const PREFIX: &str = "t-unreadable-";
const WAIT: Duration = Duration::from_secs(20);

#[derive(Serialize)]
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

async fn clean_ledger() -> Option<(Ledger, PgPool)> {
    let Ok(url) = std::env::var("TEST_FLEET_DATABASE_URL") else {
        assert!(
            std::env::var("PROBE_REQUIRE_DB").is_err(),
            "PROBE_REQUIRE_DB is set but TEST_FLEET_DATABASE_URL is not — this test would \
             have skipped and reported green"
        );
        eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
        return None;
    };
    assert!(
        url.split('?').next().unwrap_or_default().ends_with("_test"),
        "TEST_FLEET_DATABASE_URL must name a `_test` database: the suite writes for real"
    );
    let ledger = Ledger::connect(&url).await.expect("connect + migrate");
    let pool = ledger.pool().clone();
    sqlx::query("DELETE FROM ledger.orders WHERE finished_at IS NULL OR external_id LIKE $1")
        .bind(format!("{PREFIX}%"))
        .execute(&pool)
        .await
        .expect("close out unfinished rows");
    Some((ledger, pool))
}

/// An unfinished order whose record no version of this fleet reads.
async fn unreadable_row(pool: &PgPool) -> (Uuid, String) {
    let (order_id, external_id) = (Uuid::new_v4(), format!("{PREFIX}{}", Uuid::new_v4()));
    sqlx::query(
        "INSERT INTO ledger.orders (order_id, host_system, external_id, source, state, record) \
         VALUES ($1, 'simulator', $2, 'order_simulator', 'running', \
                 '{\"written_by\": \"a newer fleet\"}')",
    )
    .bind(order_id)
    .bind(&external_id)
    .execute(pool)
    .await
    .expect("insert");
    (order_id, external_id)
}

async fn call(
    port: u16,
    method: &str,
    path: &str,
    body: &str,
    bearer: Option<&str>,
) -> (u16, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let auth = bearer
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n{auth}\r\n{body}",
        body.len()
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

/// How order `id` ended in the ledger — state, end reason, payload place —
/// and how many settle acts name who did them; the state is `open` while
/// the order is unfinished.
async fn ended(pool: &PgPool, id: Uuid) -> (String, Option<String>, Option<String>, i64) {
    sqlx::query_as(
        "SELECT CASE WHEN o.finished_at IS NULL THEN 'open' ELSE o.state END, o.end_reason, \
                o.payload_location->>'kind', \
                (SELECT count(*) FROM ledger.order_events e \
                  WHERE e.order_id = o.order_id AND e.kind = 'PayloadSettled' \
                    AND e.actor_sub IS NOT NULL) \
           FROM ledger.orders o WHERE o.order_id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Two people settle the unreadable order `id` at once: one wins, the other
/// is told it is no longer one to settle, and the ledger keeps the winner's
/// ending with one settle act.
async fn settle_twice_at_once(port: u16, token: &str, pool: &PgPool, id: Uuid) {
    let path = format!("/orders/{id}/settle-unreadable");
    let (first, second) = tokio::join!(
        call(
            port,
            "POST",
            &path,
            r#"{"outcome":"delivered"}"#,
            Some(token)
        ),
        call(
            port,
            "POST",
            &path,
            r#"{"outcome":"returned_to_origin"}"#,
            Some(token)
        ),
    );
    let mut statuses = [first.0, second.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 404], "{first:?} {second:?}");
    let winner = if first.0 == 200 {
        ("completed", "settled_by_person", "destination")
    } else {
        ("failed", "unreadable_record", "origin")
    };
    assert_eq!(
        ended(pool, id).await,
        (
            winner.0.into(),
            Some(winner.1.into()),
            Some(winner.2.into()),
            1
        )
    );
}

/// A fleet on `ledger` with a running tick loop and its HTTP surface;
/// returns the port and the upstream it reports to.
async fn serve_fleet(ledger: &Ledger) -> (u16, QueuedHost) {
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port_host, outbox) = ledger_outbox::spawn(ledger, host.clone());
    let mut rt = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    );
    rt.set_host(Box::new(port_host));
    let handle = spawn_fleet_loop(
        rt,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox),
    );
    let (updates, _) = broadcast::channel::<FleetUpdate>(16);
    let app = ws_router(
        updates,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        handle.commands.clone(),
        Intake::Ledger(ledger.clone()),
        probe_fleet_server::serve::RunInfo::default(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (port, host)
}

#[tokio::test]
async fn a_person_settles_an_order_the_fleet_cannot_read() {
    let Some((ledger, pool)) = clean_ledger().await else {
        return;
    };
    let (returned, returned_ext) = unreadable_row(&pool).await;
    let (delivered, delivered_ext) = unreadable_row(&pool).await;
    let (raced, _) = unreadable_row(&pool).await;

    let (port, host) = serve_fleet(&ledger).await;
    let token = token();
    let settle = |id: Uuid| format!("/orders/{id}/settle-unreadable");

    assert_eq!(
        call(port, "GET", "/orders/unreadable", "", None).await.0,
        401
    );
    let anonymous = call(
        port,
        "POST",
        &settle(returned),
        r#"{"outcome":"unknown"}"#,
        None,
    )
    .await;
    assert_eq!(anonymous.0, 401);
    let (status, body) = call(port, "GET", "/orders/unreadable", "", Some(&token)).await;
    assert_eq!(status, 200, "{body}");
    for id in [returned, delivered] {
        assert!(body.contains(&id.to_string()), "{body}");
    }

    let (status, body) = call(
        port,
        "POST",
        &settle(returned),
        r#"{"outcome":"returned_to_origin"}"#,
        Some(&token),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"origin\""), "{body}");
    let (status, body) = call(
        port,
        "POST",
        &settle(delivered),
        r#"{"outcome":"delivered"}"#,
        Some(&token),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    // The upstream hears how each ended.
    tokio::time::timeout(WAIT, async {
        while host.status_of(&delivered_ext).is_none() || host.status_of(&returned_ext).is_none() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the upstream is told");
    let told = host.status_of(&returned_ext).unwrap();
    assert_eq!(
        (told.state, told.end_reason),
        (
            HostOrderState::Failed,
            Some(HostEndReason::UnreadableRecord)
        )
    );
    let told = host.status_of(&delivered_ext).unwrap();
    assert_eq!(
        (told.state, told.end_reason),
        (
            HostOrderState::Completed,
            Some(HostEndReason::SettledByPerson)
        )
    );

    // The ledger ends both and records who settled them.
    assert_eq!(
        ended(&pool, returned).await,
        (
            "failed".into(),
            Some("unreadable_record".into()),
            Some("origin".into()),
            1
        )
    );
    assert_eq!(
        ended(&pool, delivered).await,
        (
            "completed".into(),
            Some("settled_by_person".into()),
            Some("destination".into()),
            1
        )
    );

    settle_twice_at_once(port, &token, &pool, raced).await;

    let (status, body) = call(port, "GET", "/orders/unreadable", "", Some(&token)).await;
    assert_eq!((status, body.as_str()), (200, "[]"));
    let (status, _) = call(
        port,
        "POST",
        &settle(returned),
        r#"{"outcome":"unknown"}"#,
        Some(&token),
    )
    .await;
    assert_eq!(status, 404, "a settled order is no longer one to settle");
}

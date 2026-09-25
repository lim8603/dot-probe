//! Order events on the event stream are copies of committed ledger rows
//! (ADR-077 ④ ⑤): never ahead of the ledger, never lost to a stream outage,
//! never doubled by a replay.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test`
//! database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a failure. A
//! relay takes every unsent row in the database, so the tests here run one at
//! a time.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::net::SocketAddr;
use std::str::FromStr as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use probe_event_stream::{EventStream, MemoryStream};
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::ledger::Ledger;
use probe_fleet_server::{ledger_outbox, ledger_stream};
use probe_host_interface::{
    HostInterfacePort as _, HostOrder, HostOrderState, HostSystem, OrderStatusReport,
};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::sync::watch;
use uuid::Uuid;

const PREFIX: &str = "t-stream-";
const WAIT: Duration = Duration::from_secs(20);
const HOUR: Duration = Duration::from_hours(1);

/// A relay takes every unsent row: one test at a time.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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

async fn ledger() -> Option<(String, PgPool)> {
    let url = database_url()?;
    let pool = Ledger::connect(&url)
        .await
        .expect("connect + migrate test database")
        .pool()
        .clone();
    sqlx::query("DELETE FROM ledger.orders WHERE external_id LIKE $1")
        .bind(format!("{PREFIX}%"))
        .execute(&pool)
        .await
        .expect("reclaim the previous run's rows");
    Some((url, pool))
}

/// A recorded order: its external id and id.
async fn recorded_order(pool: &PgPool) -> (String, Uuid) {
    let ext = format!("{PREFIX}{}", Uuid::new_v4().simple());
    let order_id = Uuid::new_v4();
    Ledger::from_pool(pool.clone())
        .record_order(
            &HostOrder::new(&ext, "A", "B", "tote").with_order_id(order_id),
            "simulator",
            "order_simulator",
            None,
        )
        .await
        .unwrap();
    (ext, order_id)
}

/// The order's ledger events: `(seq, kind, stream_sent_at is set)`.
async fn ledger_events(pool: &PgPool, order_id: Uuid) -> Vec<(u64, String, bool)> {
    let rows: Vec<(i64, String, bool)> = sqlx::query_as(
        "SELECT seq, kind, stream_sent_at IS NOT NULL FROM ledger.order_events \
         WHERE order_id = $1 ORDER BY seq",
    )
    .bind(order_id)
    .fetch_all(pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(seq, kind, sent)| (u64::try_from(seq).unwrap(), kind, sent))
        .collect()
}

/// The order's entries on the stream, in stream order: `(seq, kind)`.
fn stream_events(stream: &MemoryStream, order_id: Uuid) -> Vec<(u64, String)> {
    let id = order_id.to_string();
    stream
        .snapshot()
        .into_iter()
        .filter(|e| e.payload.contains(&id))
        .map(|e| (e.seq.expect("a ledger copy carries its seq"), e.kind))
        .collect()
}

async fn wait_until(what: &str, mut done: impl AsyncFnMut() -> bool) {
    let reached = tokio::time::timeout(WAIT, async {
        while !done().await {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(reached.is_ok(), "timed out waiting for {what}");
}

fn relay(pool: &PgPool, stream: Arc<dyn EventStream>) -> Arc<ledger_stream::StreamLag> {
    ledger_stream::spawn(
        watch::channel(Some(Ledger::from_pool(pool.clone()))).1,
        stream,
        HOUR,
    )
}

/// A TCP forwarder to the database that can be cut and restored.
struct Proxy {
    addr: SocketAddr,
    down: Arc<AtomicBool>,
    links: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>,
}

impl Proxy {
    async fn start(upstream: (String, u16)) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let down = Arc::new(AtomicBool::new(false));
        let links = Arc::new(Mutex::new(Vec::new()));
        let (accept_down, accept_links) = (Arc::clone(&down), Arc::clone(&links));
        tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                if accept_down.load(Ordering::SeqCst) {
                    continue;
                }
                let upstream = upstream.clone();
                let link = tokio::spawn(async move {
                    if let Ok(mut server) =
                        tokio::net::TcpStream::connect((upstream.0.as_str(), upstream.1)).await
                    {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
                    }
                });
                accept_links.lock().unwrap().push(link);
            }
        });
        Self { addr, down, links }
    }

    fn cut(&self) {
        self.down.store(true, Ordering::SeqCst);
        for link in self.links.lock().unwrap().drain(..) {
            link.abort();
        }
    }

    fn restore(&self) {
        self.down.store(false, Ordering::SeqCst);
    }
}

/// While the writer cannot commit, the stream holds the order's committed
/// receipt and nothing of the held report; once it commits, the report follows
/// in `seq` order and every row is marked sent.
#[tokio::test]
async fn an_order_event_reaches_the_stream_only_once_committed() {
    let _one = SERIAL.lock().await;
    let Some((url, pool)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let proxied = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));
    proxy.cut();

    let (ext, order_id) = recorded_order(&pool).await;
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (mut port, mut outbox) = ledger_outbox::spawn(&Ledger::from_pool(proxied), host.clone());
    port.report_status(&OrderStatusReport::new(
        &ext,
        order_id,
        HostOrderState::Processing,
        1_234,
    ))
    .unwrap();
    outbox.offer(Vec::new());

    let stream = Arc::new(MemoryStream::new());
    let _lag = relay(&pool, stream.clone());
    wait_until("the receipt on the stream", async || {
        !stream_events(&stream, order_id).is_empty()
    })
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        stream_events(&stream, order_id)
            .into_iter()
            .map(|(_, kind)| kind)
            .collect::<Vec<_>>(),
        ["OrderReceived"],
        "an uncommitted report must not reach the stream"
    );

    proxy.restore();
    wait_until("the report on the stream, all marked", async || {
        let ledger = ledger_events(&pool, order_id).await;
        ledger.len() == 2 && ledger.iter().all(|e| e.2)
    })
    .await;
    let ledger: Vec<(u64, String)> = ledger_events(&pool, order_id)
        .await
        .into_iter()
        .map(|(seq, kind, _)| (seq, kind))
        .collect();
    assert_eq!(stream_events(&stream, order_id), ledger);
    assert_eq!(ledger[1].1, "OrderStatus");
    let status = stream
        .snapshot()
        .into_iter()
        .find(|e| e.seq == Some(ledger[1].0))
        .unwrap();
    assert_eq!(status.sim_time_ms, 1_234);
}

/// A stream outage leaves the rows unsent and counted; the stream gets them
/// once it is back. A row published again because its mark was lost, as after
/// a crash, is not appended twice.
#[tokio::test]
async fn a_stream_outage_delays_the_copy_and_a_replay_does_not_double_it() {
    let _one = SERIAL.lock().await;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let stream = Arc::new(MemoryStream::new());
    stream.set_unavailable(true);
    let (_, order_id) = recorded_order(&pool).await;
    let lag = relay(&pool, stream.clone());

    wait_until("the unsent row to be counted", async || lag.unsent() >= 1).await;
    assert!(lag.oldest_unsent_age().is_some());
    assert!(stream_events(&stream, order_id).is_empty());
    assert!(
        !ledger_events(&pool, order_id).await[0].2,
        "not marked sent"
    );

    stream.set_unavailable(false);
    wait_until("the row published and marked", async || {
        ledger_events(&pool, order_id).await[0].2
    })
    .await;
    let seq = ledger_events(&pool, order_id).await[0].0;
    assert_eq!(
        stream_events(&stream, order_id),
        [(seq, "OrderReceived".to_owned())]
    );

    // The mark is lost: the relay publishes the row again.
    sqlx::query("UPDATE ledger.order_events SET stream_sent_at = NULL WHERE order_id = $1")
        .bind(order_id)
        .execute(&pool)
        .await
        .unwrap();
    wait_until("the row marked again", async || {
        ledger_events(&pool, order_id).await[0].2
    })
    .await;
    assert_eq!(
        stream_events(&stream, order_id),
        [(seq, "OrderReceived".to_owned())],
        "a replayed row is appended once"
    );
}

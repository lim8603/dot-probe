//! Fleet Server runner (TASK-049 c) — gRPC `FleetService` + WebSocket fanout.
//!
//! Wires a [`FleetRuntime`] with the reference plugins and two in-process
//! simulated robots, spawns the tick loop, and serves:
//!
//! - gRPC `FleetService` (`SubmitMission` / `CancelMission` / `GetFleetStatus`)
//!   on `127.0.0.1:51061`
//! - WebSocket fanout (`fleet.robots.positions` / `fleet.events`) on
//!   `ws://127.0.0.1:8081/ws`
//!
//! Submit a mission with grpcurl, e.g.:
//!
//! ```text
//! grpcurl -plaintext -d '{"mission_spec_json":"{...}"}' \
//!   127.0.0.1:51061 probe.fleet.FleetService/SubmitMission
//! ```
//!
//! Build/run needs protoc and the `serve` feature:
//!
//! ```text
//! PROTOC=$(which protoc) cargo run -p probe-fleet-server --features serve --bin fleet-serve
//! ```

use std::sync::Arc;
use std::time::Duration;

use probe_event_stream::EventStream;
use probe_event_stream_redis::RedisEventStream;
use probe_fleet_interface::{Capabilities, capability};
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_fleet_server::runtime::FleetRuntime;
use probe_fleet_server::serve::{serve, spawn_fleet_loop};
use probe_fleet_server::session::RobotSession;
use probe_fleet_server::ws_auth::WsAuth;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use uuid::Uuid;

const GRPC_ADDR: &str = "127.0.0.1:51061";
const WS_ADDR: &str = "127.0.0.1:8081";
/// Redis Stream key + approximate trim bound for the event fanout buffer.
const EVENT_STREAM_KEY: &str = "probe:fleet:events";
const EVENT_STREAM_MAXLEN: usize = 10_000;
/// Same floor the Solution Server enforces on the signing key, so a secret that
/// is accepted there cannot be silently weakened here.
const MIN_JWT_SECRET_BYTES: usize = 32;

/// Read the shared HMAC secret the console's access tokens are signed with
/// (ADR-029). Startup **fails** when it is missing or too short: a Fleet Server
/// that cannot verify tokens has no safe fallback — running anyway would serve
/// the fanout to anyone, which is exactly the hole this closes.
fn ws_auth() -> Result<WsAuth, Box<dyn std::error::Error + Send + Sync>> {
    let secret = std::env::var("JWT_SECRET").map_err(|_| {
        "JWT_SECRET must be set — the same signing key the Solution Server uses \
         (the Fleet fanout verifies its access tokens)"
    })?;
    if secret.len() < MIN_JWT_SECRET_BYTES {
        return Err(format!(
            "JWT_SECRET must be at least {MIN_JWT_SECRET_BYTES} bytes, got {}",
            secret.len()
        )
        .into());
    }
    Ok(WsAuth::from_secret(secret.as_bytes()))
}

fn nav_caps() -> Capabilities {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    caps
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt::init();

    // Resolved before anything is spawned: an unauthenticated fanout must not be
    // reachable even for the moment it takes to notice the misconfiguration.
    let auth = Arc::new(ws_auth()?);

    let mut runtime = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    );
    for i in 0..2u64 {
        let config = StubAdapterConfig::new(Uuid::new_v4(), nav_caps(), 1 + i);
        // Serials the console can join to `robot_instances` (B3). A real fleet
        // learns the pairing from `InitFleet` (still unimplemented, MS-003/008);
        // until then the runner names its simulated robots explicitly rather
        // than leaving the console with an unjoinable random UUID.
        let session = RobotSession::new(Box::new(StubAdapter::new(config)))
            .with_serial_number(format!("SIM-{:02}", i + 1));
        runtime.register_robot(session);
    }

    // ADR-003 layer 2: publish events to a Redis Stream when REDIS_URL is set;
    // otherwise the in-process WebSocket fanout is the only consumer.
    let event_stream: Option<Arc<dyn EventStream>> = if let Ok(url) = std::env::var("REDIS_URL") {
        match RedisEventStream::connect(&url, EVENT_STREAM_KEY, EVENT_STREAM_MAXLEN) {
            Ok(stream) => {
                println!("event stream: Redis at {url} (key `{EVENT_STREAM_KEY}`)");
                Some(Arc::new(stream))
            }
            Err(e) => {
                eprintln!("REDIS_URL set but connect failed ({e}); in-process fanout only");
                None
            }
        }
    } else {
        println!("REDIS_URL unset; in-process WebSocket fanout only");
        None
    };

    let handle = spawn_fleet_loop(
        runtime,
        Duration::from_millis(probe_fleet_server::DEFAULT_TICK_DT_MS),
        event_stream,
    );

    println!("fleet gRPC on {GRPC_ADDR} | WebSocket on ws://{WS_ADDR}/ws (JWT required)");
    serve(&handle, GRPC_ADDR.parse()?, WS_ADDR.parse()?, auth).await
}

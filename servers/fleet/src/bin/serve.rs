//! Fleet Server runner (TASK-049 c) — gRPC `FleetService` + WebSocket fanout.
//!
//! Wires a [`FleetRuntime`] with the reference plugins and two in-process
//! simulated robots, spawns the tick loop, and serves:
//!
//! - gRPC `FleetService` (`SubmitMission` / `CancelMission` / `GetFleetStatus`)
//!   on `127.0.0.1:21061`
//! - WebSocket fanout (`fleet.robots.positions` / `fleet.events`) on
//!   `ws://127.0.0.1:8081/ws`
//!
//! ## World topology (B11)
//!
//! `WORLD_IR_PATH` may point at a `probe_world` IR JSON (the repo ships the
//! demo site at `deploy/examples/demo-world.ir.json` — the same file the E2E
//! seed builds the live solution's overlay from, so what the fleet routes on
//! and what the console draws are one geometry). When set, the runner:
//!
//! - routes with the IR's graph and gates traffic with its zones,
//! - registers a [`StubCharger`] per `charger` equipment (same ids, so the
//!   fanout's charger states join the overlay's equipment markers),
//! - parks the simulated robots on the first route nodes (instead of piling
//!   them at the origin, which is not on any corridor).
//!
//! `DEMO_PATROL` (comma-separated route-node ids) additionally drives the
//! demo: whenever no mission is active, the runner submits a navigate mission
//! to the next id in the cycle — so the console always has a robot bending
//! through the graph without an operator submitting missions by hand.
//!
//! Submit a mission with grpcurl, e.g.:
//!
//! ```text
//! grpcurl -plaintext -d '{"mission_spec_json":"{...}"}' \
//!   127.0.0.1:21061 probe.fleet.FleetService/SubmitMission
//! ```
//!
//! Build/run needs protoc and the `serve` feature:
//!
//! ```text
//! PROTOC=$(which protoc) cargo run -p probe-fleet-server --features serve --bin fleet-serve
//! ```

use std::sync::Arc;
use std::time::Duration;

use probe_charger::StubCharger;
use probe_event_stream::EventStream;
use probe_event_stream_redis::RedisEventStream;
use probe_fleet_interface::{Capabilities, capability};
use probe_fleet_interface_conduit::MqttConduitAdapter;
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::mission::{Mission, MissionSpec};
use probe_fleet_server::persist::{RecoveryPolicy, SqlitePersist};
use probe_fleet_server::runtime::FleetRuntime;
use probe_fleet_server::serve::{ServerCommand, serve, spawn_fleet_loop};
use probe_fleet_server::session::RobotSession;
use probe_fleet_server::task::{Task, TaskDag};
use probe_fleet_server::ws_auth::WsAuth;
use probe_host_interface::HostSystem;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteGraph, WorldModel, equipment_type};
use tokio::sync::oneshot;
use uuid::Uuid;

// Below every OS's dynamic/ephemeral range — Linux 32768–60999, Windows/macOS
// 49152–65535 — so no source-port steal or WinNAT/Hyper-V exclusion can ever
// break this bind (ADR-057, F1).
const GRPC_ADDR: &str = "127.0.0.1:21061";
const WS_ADDR: &str = "127.0.0.1:8081";
/// Redis Stream key for the event/rewind buffer.
const EVENT_STREAM_KEY: &str = "probe:fleet:events";
/// Stream MAXLEN for the open segment's tail (ADR-042 ③ — Redis no longer
/// holds the whole rewind window, only what the newest unsealed segment
/// spans; sealed history lives in MCAP files).
///
/// One frame lands per tick (5/s at the default 200 ms tick) plus the domain
/// events of the same span; 2× slack covers the moment right after a rotation
/// when a window may still stitch across the seam.
fn stream_maxlen(segment_secs: u64) -> usize {
    let ticks_per_sec = 1_000 / probe_fleet_server::DEFAULT_TICK_DT_MS;
    usize::try_from(segment_secs * ticks_per_sec * 2).unwrap_or(usize::MAX)
}

/// `REWIND_WINDOW_MIN` is retired (ADR-042 ③) — refusing it beats silently
/// ignoring a knob an operator believes is doing something (#113).
fn reject_retired_rewind_window() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if std::env::var("REWIND_WINDOW_MIN").is_ok() {
        return Err(
            "REWIND_WINDOW_MIN is retired: the Redis stream only holds the open segment's \
             tail now (sealed history lives in MCAP segments) — size follows \
             REWIND_SEGMENT_SECS"
                .into(),
        );
    }
    Ok(())
}

/// Defaulted positive-integer env var; set-but-broken is a startup error.
fn env_positive_u64(
    name: &str,
    default: u64,
    unit: &str,
) -> Result<u64, Box<dyn std::error::Error + Send + Sync>> {
    let Ok(raw) = std::env::var(name) else {
        return Ok(default);
    };
    let value: u64 = raw
        .parse()
        .map_err(|_| format!("{name} must be a positive integer ({unit}), got `{raw}`"))?;
    if value == 0 {
        return Err(format!("{name} must be at least 1 ({unit})").into());
    }
    Ok(value)
}

/// Segment length when `REWIND_SEGMENT_SECS` is unset (ADR-042: 5 minutes).
const DEFAULT_REWIND_SEGMENT_SECS: u64 = 300;
/// Recording retention when `REWIND_RETENTION_HOURS` is unset (24 h — a full
/// shift plus slack; the disk budget is what actually bounds this, B10).
const DEFAULT_REWIND_RETENTION_HOURS: u64 = 24;
/// Segment directory when `REWIND_DIR` is unset (#115 asset-root convention).
const DEFAULT_REWIND_DIR: &str = "./storages/rewind";

/// Default ops-history retention (ADR-056 D4, Master #169). Configurable via
/// `OPS_HISTORY_RETENTION_DAYS`. Sourced from the index module so the library
/// default and this fallback never drift.
const DEFAULT_OPS_HISTORY_RETENTION_DAYS: u64 =
    probe_fleet_server::timeline_index::RETENTION_DAYS_DEFAULT;

/// Start the MCAP segment recorder (ADR-042, TASK-157 ①) and resolve the
/// runtime-mutable retention config both recording axes share (ADR-056 S4).
///
/// The config is loaded from `<dir>/retention_config.json` if present (the SSOT
/// once saved) or seeded from the two env knobs (`REWIND_RETENTION_HOURS`,
/// `OPS_HISTORY_RETENTION_DAYS`); the recorder then reads the **rewind** window
/// from it live, so the settings page changes it without a restart.
///
/// A fleet that cannot record still serves — but it must say so at startup
/// (#132 port-banner lesson: a silently non-recording rewind looks identical
/// to a healthy one until an operator needs yesterday). Broken env values are
/// still startup errors, same rule as every other knob here.
type RecordingWiring = (
    Option<probe_fleet_server::recorder::RecorderHandle>,
    Option<std::path::PathBuf>,
    Option<std::sync::Arc<probe_fleet_server::retention_config::RetentionConfig>>,
);

fn rewind_recorder(
    segment_secs: u64,
) -> Result<RecordingWiring, Box<dyn std::error::Error + Send + Sync>> {
    let dir = std::env::var("REWIND_DIR").unwrap_or_else(|_| DEFAULT_REWIND_DIR.to_string());
    let env_hours = env_positive_u64(
        "REWIND_RETENTION_HOURS",
        DEFAULT_REWIND_RETENTION_HOURS,
        "hours",
    )?;
    let env_days = env_positive_u64(
        "OPS_HISTORY_RETENTION_DAYS",
        DEFAULT_OPS_HISTORY_RETENTION_DAYS,
        "days",
    )?;
    let path = std::path::PathBuf::from(&dir);
    // File wins over env once saved; env is only the fresh-deploy default.
    let retention = probe_fleet_server::retention_config::RetentionConfig::load_or_init(
        &path, env_days, env_hours,
    );
    let cfg = probe_fleet_server::recorder::RecorderConfig {
        dir: path.clone(),
        segment_ms: segment_secs.saturating_mul(1_000),
        retention_ms: retention.rewind_ms_handle(),
    };
    match probe_fleet_server::recorder::spawn(cfg) {
        Ok(handle) => {
            println!(
                "rewind: recording to {dir} (MCAP+zstd, segment {segment_secs}s, retention {}h)",
                retention.rewind_hours()
            );
            Ok((Some(handle), Some(path), Some(retention)))
        }
        Err(e) => {
            eprintln!("rewind: recording DISABLED ({e})");
            Ok((None, None, None))
        }
    }
}

/// Start the ops-history event index (ADR-056, TASK-172) — the daily counts/list
/// query source. Co-located with the rewind recording and sharing its lifecycle
/// (D5): if recording is off, so is the index. Reads the **ops-history** window
/// from the shared retention config (live-mutable, S4). A failure disables the
/// daily history but never blocks serving.
fn ops_history_index(
    rewind_dir: Option<&std::path::Path>,
    retention: Option<&std::sync::Arc<probe_fleet_server::retention_config::RetentionConfig>>,
) -> Option<probe_fleet_server::timeline_index::IndexHandle> {
    let (Some(dir), Some(retention)) = (rewind_dir, retention) else {
        return None;
    };
    let path = dir.join("ops_history.sqlite");
    match probe_fleet_server::timeline_index::spawn(path.clone(), retention.ops_ms_handle()) {
        Ok(handle) => {
            println!(
                "ops-history: indexing to {} (SQLite, retention {}d)",
                path.display(),
                retention.ops_history_days()
            );
            Some(handle)
        }
        Err(e) => {
            eprintln!("ops-history: indexing DISABLED ({e})");
            None
        }
    }
}
/// Same floor the Solution Server enforces on the signing key, so a secret that
/// is accepted there cannot be silently weakened here.
const MIN_JWT_SECRET_BYTES: usize = 32;
/// Simulated charger feed-in power (W) — display-only in the stub.
const STUB_CHARGER_POWER_W: f64 = 7_400.0;
/// How often the patrol driver checks whether the fleet went idle.
const PATROL_POLL: Duration = Duration::from_secs(3);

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
    // The demo fleet carries loads, so pick/drop steps are allocatable
    // (ADR-037). `InitFleet` replaces this the moment Solution commissions.
    caps.add(capability::LOAD_HANDLING);
    caps
}

/// Embedded conduit MQTT broker (ADR-053): started on its own thread when
/// `CONDUIT_MQTT_LISTEN` names a bind address (e.g. `0.0.0.0:1883`). Returns the
/// port the fleet's own adapters dial over loopback, or `None` when conduit MQTT
/// is not configured. Blocks until the broker accepts connections — an adapter
/// that dialed a not-yet-listening broker would fail its first connect. Broker
/// placement is Fleet-embedded by default but config-switchable (ADR-053): point
/// the robots' `CONDUIT_BROKER_*` and this listen address at a separate or
/// external broker and no code changes.
fn start_conduit_broker() -> Result<Option<(u16, bool)>, Box<dyn std::error::Error + Send + Sync>> {
    use std::collections::HashMap;
    let Ok(listen) = std::env::var("CONDUIT_MQTT_LISTEN") else {
        return Ok(None);
    };
    let addr: std::net::SocketAddr = listen
        .parse()
        .map_err(|e| format!("CONDUIT_MQTT_LISTEN `{listen}`: {e}"))?;
    let port = addr.port();

    // mTLS when the fleet's TLS material is present (ADR-041/053): the broker
    // serves with the server cert and requires client certs signed by the client
    // CA. rumqttd takes file paths, and `capath` present = require+verify client
    // certs (the `verify-client-cert` feature is on, else the CA is ignored —
    // memory `mqtt-conduit-rumqtt-gotchas`). Unset (e.g. insecure-plaintext dev)
    // = plaintext broker.
    let (broker_tls, tls_on) = match (
        std::env::var(probe_tls::ENV_CERT),
        std::env::var(probe_tls::ENV_KEY),
        std::env::var(probe_tls::ENV_CLIENT_CA),
    ) {
        (Ok(cert), Ok(key), Ok(ca)) => (
            Some(rumqttd::TlsConfig::Rustls {
                capath: Some(ca),
                certpath: cert,
                keypath: key,
            }),
            true,
        ),
        _ => (None, false),
    };

    // Same v4 broker shape the conduit crate's B2 tracer stands up, but on the
    // configured listen address rather than a free port.
    let router = rumqttd::RouterConfig {
        max_connections: 100,
        max_outgoing_packet_count: 200,
        max_segment_size: 104_857_600,
        max_segment_count: 10,
        ..Default::default()
    };
    let connections = rumqttd::ConnectionSettings {
        connection_timeout_ms: 10_000,
        max_payload_size: 1024 * 1024,
        max_inflight_count: 100,
        auth: None,
        external_auth: None,
        dynamic_filters: false,
    };
    let server = rumqttd::ServerSettings {
        name: "v4".to_owned(),
        listen: addr,
        tls: broker_tls,
        next_connection_delay_ms: 0,
        connections,
    };
    let mut v4 = HashMap::new();
    v4.insert("v4".to_owned(), server);
    let config = rumqttd::Config {
        id: 0,
        router,
        v4: Some(v4),
        ..Default::default()
    };
    let mut broker = rumqttd::Broker::new(config);
    std::thread::spawn(move || {
        if let Err(e) = broker.start() {
            eprintln!("conduit MQTT broker stopped: {e}");
        }
    });

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        if std::time::Instant::now() > deadline {
            return Err(format!("conduit MQTT broker did not come up on {addr}").into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    println!(
        "conduit MQTT broker (rumqttd) listening on {addr} (CONDUIT_MQTT_LISTEN){}",
        if tls_on { " [mTLS]" } else { "" }
    );
    Ok(Some((port, tls_on)))
}

/// The robot ids the fleet expects over conduit MQTT, from `CONDUIT_MQTT_ROBOTS`
/// (comma-separated UUIDs). Unset/empty = none.
fn conduit_robot_ids() -> Result<Vec<Uuid>, Box<dyn std::error::Error + Send + Sync>> {
    let Ok(raw) = std::env::var("CONDUIT_MQTT_ROBOTS") else {
        return Ok(Vec::new());
    };
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            Uuid::parse_str(s).map_err(|e| {
                Box::<dyn std::error::Error + Send + Sync>::from(format!(
                    "CONDUIT_MQTT_ROBOTS `{s}`: {e}"
                ))
            })
        })
        .collect()
}

/// Start the embedded conduit broker (if configured) and register each conduit
/// MQTT robot as a [`RobotSession`], the same seam the stub robots use — so the
/// scheduler allocates to it and the tick folds in its reports, the conduit
/// fidelity round trip now cross-process over a real broker (ADR-053). A no-op
/// when `CONDUIT_MQTT_LISTEN` is unset (default: only the in-process stubs).
fn wire_conduit_robots(
    runtime: &mut FleetRuntime,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let Some((broker_port, tls_on)) = start_conduit_broker()? else {
        return Ok(());
    };
    // The fleet's own adapter dials its embedded broker as a client; under mTLS it
    // must present a client cert too (the broker requires one, ADR-053).
    let client_cfg = if tls_on {
        let material = probe_tls::client_material()
            .map_err(|e| format!("conduit broker adapter TLS: {e}"))?
            .ok_or(
                "conduit mTLS: the embedded broker requires client certs — set \
                 PROBE_TLS_CA / PROBE_TLS_CLIENT_CERT / PROBE_TLS_CLIENT_KEY so the \
                 fleet's own adapter can present one",
            )?;
        Some(
            probe_tls::rustls_client_config(&material)
                .map_err(|e| format!("conduit broker adapter TLS config: {e}"))?,
        )
    } else {
        None
    };
    for (i, robot_id) in conduit_robot_ids()?.into_iter().enumerate() {
        let adapter = match &client_cfg {
            Some(cfg) => MqttConduitAdapter::connect_mtls(
                "127.0.0.1".to_owned(),
                broker_port,
                robot_id,
                nav_caps(),
                cfg.clone(),
            ),
            None => MqttConduitAdapter::connect(
                "127.0.0.1".to_owned(),
                broker_port,
                robot_id,
                nav_caps(),
            ),
        }
        .map_err(|e| format!("conduit robot {robot_id}: {e}"))?;
        let session = RobotSession::new(Box::new(adapter))
            .with_serial_number(format!("CONDUIT-{:02}", i + 1));
        runtime.register_robot(session);
        println!(
            "conduit robot {robot_id} (CONDUIT-{:02}) connected via broker 127.0.0.1:{broker_port}",
            i + 1
        );
    }
    Ok(())
}

/// Register the simulated stub robots (default 2, `FLEET_STUB_ROBOTS` to size).
/// A deployment driving only conduit MQTT robots sets it to 0 so the real
/// out-of-process robots are the whole fleet.
fn wire_stub_robots(
    runtime: &mut FleetRuntime,
    world: Option<&WorldModel>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Start poses: on the graph when there is one — a robot piled at the origin
    // is off every corridor, so its first routed leg would cut across the site.
    let start_pose = |i: usize| {
        world
            .and_then(|m| m.navigation.route_nodes.get(i))
            .map(|n| (n.position.x, n.position.y, n.position.theta))
    };
    // **기본 0** (ADR-070 결정 3). 예전 기본값 2 는 fleet 을 띄우기만 하면 가상 로봇
    // 두 대가 서게 했고, 그래서 **라이브 배포의 안전이 운영자가 `0` 을 기억하는 데**
    // 달려 있었다 — 켜는 쪽이 기본이고 끄는 쪽이 명시적이었다는 뜻이다.
    //
    // 이제 이 변수는 **개발 전용 손잡이**다. 가상 로봇을 세우는 정규 경로는 솔루션이
    // 시뮬레이션 모드로 시작하는 것이고(SOL-SLN-003), 그 실물은 `servers/simulation`
    // 이 선 뒤에 닿는다(MS-006). 그때까지 이 자리는 `probe-fleet-interface-stub` —
    // **테스트 stub** 이다(TASK-130 이 정체성을 그렇게 정정했다).
    let stub_robots: u64 = std::env::var("FLEET_STUB_ROBOTS")
        .ok()
        .map_or(Ok(0), |v| v.parse())
        .map_err(|e| format!("FLEET_STUB_ROBOTS: {e}"))?;
    for i in 0..stub_robots {
        #[allow(clippy::cast_possible_truncation)] // small robot count
        let idx = i as usize;
        let mut config = StubAdapterConfig::new(Uuid::new_v4(), nav_caps(), 1 + i);
        if let Some((x, y, theta)) = start_pose(idx) {
            config = config.with_position(x, y, theta);
        }
        // The second robot starts below the energy policy's low-SoC threshold,
        // so the demo always shows a fleet-managed charge cycle (dock approach
        // along the graph + a `Charging` station) without operator action.
        if world.is_some() && idx == 1 {
            config = config.with_initial_battery(0.25);
        }
        // Serials the console can join to `robot_instances` (B3). A real fleet
        // learns the pairing from `InitFleet` (still unimplemented, MS-003/008);
        // until then the runner names its simulated robots explicitly rather
        // than leaving the console with an unjoinable random UUID.
        let session = RobotSession::new(Box::new(StubAdapter::new(config)))
            .with_serial_number(format!("SIM-{:02}", i + 1));
        runtime.register_robot(session);
    }
    Ok(())
}

/// Wire the durable restart-recovery store and reload what a prior process left
/// (ADR-051 D1 `FleetPersist`, TASK-170 S3b). Off unless `FLEET_PERSIST_PATH`
/// names a `SQLite` file — the default (`UpstreamResubmit`) keeps the fleet
/// stateless, so a deployment opts into persistence by naming the store.
///
/// A set-but-unopenable path is a startup error, not a silent fallback: a
/// `FleetPersist` fleet that came up stateless because it could not reach its
/// store would drop in-flight orders while looking configured — the exact failure
/// the policy exists to prevent.
fn wire_persistence(
    runtime: &mut FleetRuntime,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let Ok(path) = std::env::var("FLEET_PERSIST_PATH") else {
        println!("restart recovery: UpstreamResubmit (FLEET_PERSIST_PATH unset — fleet stateless)");
        return Ok(());
    };
    let store =
        SqlitePersist::open(&path).map_err(|e| format!("FLEET_PERSIST_PATH `{path}`: {e}"))?;
    runtime.set_persistence(RecoveryPolicy::FleetPersist, Box::new(store));
    runtime.restore();
    let orders = runtime.orders().len();
    let missions = runtime.missions().len();
    println!(
        "restart recovery: FleetPersist at `{path}` (restored {orders} orders, {missions} missions)"
    );
    Ok(())
}

/// Load the world IR when `WORLD_IR_PATH` is set. A set-but-broken path is a
/// startup error, not a silent fallback — a runner that quietly dropped its
/// world would route nothing while looking configured.
fn load_world() -> Result<Option<WorldModel>, Box<dyn std::error::Error + Send + Sync>> {
    let Ok(path) = std::env::var("WORLD_IR_PATH") else {
        return Ok(None);
    };
    let json =
        std::fs::read_to_string(&path).map_err(|e| format!("WORLD_IR_PATH `{path}`: {e}"))?;
    let model = WorldModel::from_json(&json)
        .map_err(|e| format!("WORLD_IR_PATH `{path}` is not a valid world IR: {e}"))?;
    Ok(Some(model))
}

/// One navigate-to-`node` mission for the patrol driver.
fn patrol_mission(node: &str) -> Mission {
    #[expect(
        clippy::expect_used,
        reason = "unreachable: a one-task DAG with no dependencies cannot form a cycle. RSK-014 (3) / TASK-140"
    )]
    let dag = TaskDag::new(vec![Task::new("navigate").with_target(node)])
        .expect("a single task cannot form a cycle");
    Mission::new(MissionSpec::new(format!("demo-patrol-{node}")), dag)
}

/// Keep exactly one patrol mission in flight (B11 demo drive). Whenever the
/// fleet has no active mission, submit a navigate mission to the next node in
/// the cycle. Runs forever; exits when the command channel closes (shutdown).
async fn patrol_loop(commands: tokio::sync::mpsc::Sender<ServerCommand>, nodes: Vec<String>) {
    let mut next = 0usize;
    loop {
        tokio::time::sleep(PATROL_POLL).await;
        let (tx, rx) = oneshot::channel();
        if commands
            .send(ServerCommand::Status { reply: tx })
            .await
            .is_err()
        {
            return;
        }
        let Ok(status) = rx.await else { return };
        if !status.missions.is_empty() {
            continue;
        }
        let node = &nodes[next % nodes.len()];
        next += 1;
        let (tx, rx) = oneshot::channel();
        let submit = ServerCommand::SubmitMission {
            mission: Box::new(patrol_mission(node)),
            reply: tx,
        };
        if commands.send(submit).await.is_err() {
            return;
        }
        match rx.await {
            Ok(Ok(id)) => println!("patrol: mission {id} -> {node}"),
            Ok(Err(e)) => eprintln!("patrol: submit to {node} refused: {e}"),
            Err(_) => return,
        }
    }
}

/// ADR-003 layer 2: the Redis event stream when `REDIS_URL` is set; otherwise
/// the in-process WebSocket fanout is the only consumer (and rewind windows
/// have no live tail). The tick loop publishes events + rewind frames to it;
/// since ADR-042 ③ it is only the **open segment's tail** — sealed history is
/// read from MCAP segments.
async fn event_stream(segment_secs: u64) -> Option<Arc<dyn EventStream>> {
    let Ok(url) = std::env::var("REDIS_URL") else {
        println!("REDIS_URL unset; in-process WebSocket fanout only");
        return None;
    };
    let maxlen = stream_maxlen(segment_secs);
    match RedisEventStream::connect(&url, EVENT_STREAM_KEY, maxlen) {
        Ok(stream) => {
            // Fresh key per run: a restart resets the sim clock, and Redis
            // refuses ids below the stream's last — a persisted key would
            // reject every write of the new run (port invariant).
            if let Err(e) = stream.clear().await {
                eprintln!(
                    "event stream: clearing `{EVENT_STREAM_KEY}` failed ({e}); stale ids may refuse writes"
                );
            }
            println!(
                "event stream: Redis at {url} (key `{EVENT_STREAM_KEY}`, open-segment tail ≈ {segment_secs}s, maxlen {maxlen})"
            );
            Some(Arc::new(stream))
        }
        Err(e) => {
            eprintln!("REDIS_URL set but connect failed ({e}); in-process fanout only");
            None
        }
    }
}

/// `fmt::init()` alone falls back to ERROR when `RUST_LOG` is unset, which is how
/// the "listening WITHOUT TLS — must not be shipped" warning and the certificate
/// expiry warnings stayed invisible on a default start (#130). A warning nobody
/// sees is not a warning. Solution already defaults to info; match it.
fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
}

/// Wire the loaded world into the runtime — graph, zones, ports, stub
/// chargers — and say what was wired.
fn wire_world(runtime: FleetRuntime, model: &WorldModel, graph: RouteGraph) -> FleetRuntime {
    // 설비까지 넘긴다 — 꺼진 배치는 제 포트를 전부 데리고 나간다(ADR-068 결정 4).
    let mut runtime = runtime.with_world_ports_and_equipment(
        graph,
        model.semantic.zones.clone(),
        &model.semantic.ports,
        &model.semantic.equipments,
    );
    // Charge stations mirror the IR's charger equipments **by id**, so the
    // fanout's `ChargerLive.charger_id` joins the console's equipment
    // markers without a mapping table. (`기준정보` writes `Charger`, the
    // world constant is `charger` — compare case-insensitively.)
    for eq in &model.semantic.equipments {
        if eq
            .equipment_type
            .eq_ignore_ascii_case(equipment_type::CHARGER)
        {
            runtime.register_charger(Box::new(StubCharger::new(
                eq.id.as_str(),
                (eq.pose.x, eq.pose.y),
                STUB_CHARGER_POWER_W,
            )));
        }
    }
    // Ports are in the banner because nothing else would show them missing:
    // wiring them is one call, a public method with no caller still
    // compiles, and every unit test builds `WorldContext` directly. #132
    // shipped exactly that bug and only a real run caught it — an order
    // naming a port came back `DestinationUnavailable`.
    println!(
        "world: {} nodes, {} zones, {} ports, {} chargers (WORLD_IR_PATH)",
        model.navigation.route_nodes.len(),
        model.semantic.zones.len(),
        model.semantic.ports.len(),
        model
            .semantic
            .equipments
            .iter()
            .filter(|e| e
                .equipment_type
                .eq_ignore_ascii_case(equipment_type::CHARGER))
            .count(),
    );
    runtime
}

/// Env naming Solution's fleet-signal endpoint (TASK-064 ④-c-①). Absent = no
/// Solution wired, so update-ready signals are dropped (a fleet can run alone).
const ENV_SOLUTION_SIGNAL_ADDR: &str = "FLEET_SOLUTION_SIGNAL_ADDR";

/// Spawn the task that drains update-ready signals and reports each to Solution
/// (TASK-064 ④-c-①). Returns the sender to hand the runtime, or `None` when no
/// Solution address is set. Best-effort: a failed report is logged, never fatal
/// — the direction is a report, and ④-c-② reconciles from the ledger.
fn spawn_signal_forwarder()
-> Option<tokio::sync::mpsc::UnboundedSender<probe_fleet_server::fleet_core::UpdateReadySignal>> {
    let addr = std::env::var(ENV_SOLUTION_SIGNAL_ADDR).ok()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let report_addr = addr.clone();
    tokio::spawn(async move {
        while let Some(signal) = rx.recv().await {
            if let Err(e) = report_ready(&report_addr, &signal).await {
                tracing::warn!(
                    robot = %signal.robot_serial,
                    error = %e,
                    "could not report an update-ready signal to Solution"
                );
            }
        }
    });
    println!("fleet→solution signal: reporting to {addr} (FLEET_SOLUTION_SIGNAL_ADDR)");
    Some(tx)
}

/// Report one update-ready signal to Solution's `FleetSignalService`. Connects
/// per call — the rate is a robot parking, not a stream. The scheme follows the
/// environment's TLS material (`endpoint_for`): mTLS matching the agent surface
/// is on when the certificates are, off (plaintext) when they are not — the
/// ④-c-②-b hardening this comment used to defer.
async fn report_ready(
    addr: &str,
    signal: &probe_fleet_server::fleet_core::UpdateReadySignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use probe_proto::fleetsignal::RobotReadyForUpdateRequest;
    use probe_proto::fleetsignal::fleet_signal_service_client::FleetSignalServiceClient;

    let channel = probe_tls::grpc::endpoint_for(addr)?.connect().await?;
    let mut client = FleetSignalServiceClient::new(channel);
    let resp = client
        .robot_ready_for_update(RobotReadyForUpdateRequest {
            envelope: None,
            robot_serial: signal.robot_serial.clone(),
            release_id: signal.release_id.clone(),
        })
        .await?
        .into_inner();
    if !resp.accepted {
        tracing::warn!(
            robot = %signal.robot_serial,
            reason = %resp.reason,
            "Solution refused an update-ready signal"
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    init_tracing();

    // Resolved before anything is spawned: an unauthenticated fanout must not be
    // reachable even for the moment it takes to notice the misconfiguration.
    let auth = Arc::new(ws_auth()?);

    let world = load_world()?;
    let graph = world
        .as_ref()
        .and_then(WorldModel::route_graph)
        .cloned()
        .unwrap_or_else(RouteGraph::default);

    let mut runtime = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    );
    if let Some(model) = &world {
        runtime = wire_world(runtime, model, graph);
    }

    // Simulated stub robots (default 2). A deployment driving only conduit MQTT
    // robots sets `FLEET_STUB_ROBOTS=0` so the real out-of-process robots are the
    // whole fleet rather than competing with simulated ones for dispatches.
    wire_stub_robots(&mut runtime, world.as_ref())?;

    // conduit MQTT robots (ADR-053, TASK-067 slice B): out-of-process robots that
    // reach us through the embedded broker. Off unless `CONDUIT_MQTT_LISTEN` names
    // a broker to embed — the stub robots above stay the default demo fleet.
    wire_conduit_robots(&mut runtime)?;

    // Restart recovery (ADR-051 D1, TASK-170 S3b): reload what a prior process
    // persisted, before order intake so a reloaded order is present on re-sync.
    wire_persistence(&mut runtime)?;

    // Order intake (TASK-066 ①): the gRPC `OrderService` pushes here and the
    // tick takes them in. Always wired — an upstream that cannot reach us is
    // different from a fleet that cannot receive.
    let order_host = QueuedHost::new("order-sim", HostSystem::Simulator);
    runtime.set_host(Box::new(order_host.clone()));

    // Fleet → Solution: forward update-ready signals (TASK-064 ④-c-①). Wired only
    // when FLEET_SOLUTION_SIGNAL_ADDR names a Solution; otherwise signals drop.
    if let Some(tx) = spawn_signal_forwarder() {
        runtime = runtime.with_signal_sink(tx);
    }

    // Intake guard sized to the site (ADR-043 ⑥, #135): the default fits the
    // demo, but at 300 robots a fixed 200 is a guard smaller than the fleet it
    // guards — ordinary load would be refused as QueueOverflow. In the banner
    // for the same reason ports are: a mis-sized guard is invisible until the
    // upstream starts hearing refusals.
    let max_live_orders = env_positive_u64(
        "FLEET_MAX_LIVE_ORDERS",
        probe_fleet_server::DEFAULT_MAX_LIVE_ORDERS as u64,
        "orders",
    )?;
    runtime.set_max_live_orders(usize::try_from(max_live_orders).unwrap_or(usize::MAX));
    println!("order intake: up to {max_live_orders} live orders (FLEET_MAX_LIVE_ORDERS)");

    reject_retired_rewind_window()?;
    let segment_secs = env_positive_u64(
        "REWIND_SEGMENT_SECS",
        DEFAULT_REWIND_SEGMENT_SECS,
        "seconds",
    )?;
    let event_stream = event_stream(segment_secs).await;
    let (recorder, rewind_dir, retention) = rewind_recorder(segment_secs)?;
    let ops_index = ops_history_index(rewind_dir.as_deref(), retention.as_ref());

    let handle = spawn_fleet_loop(
        runtime,
        Duration::from_millis(probe_fleet_server::DEFAULT_TICK_DT_MS),
        event_stream.clone(),
        recorder,
        ops_index,
    );

    // Demo patrol (B11): only meaningful on top of a world — without a graph
    // there is nothing to bend a route through.
    if let Ok(spec) = std::env::var("DEMO_PATROL") {
        let nodes: Vec<String> = spec
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if world.is_none() || nodes.is_empty() {
            eprintln!("DEMO_PATROL ignored: needs WORLD_IR_PATH and at least one node id");
        } else {
            println!("patrol: cycling {nodes:?}");
            tokio::spawn(patrol_loop(handle.commands.clone(), nodes));
        }
    }

    // Resolve the transport before announcing the addresses: the banner is what
    // an operator copies, and a hard-coded `ws://` on a TLS build sends them to
    // a port that will not talk to them.
    let transport = probe_tls::server_transport()?;
    println!(
        "fleet gRPC on {}://{GRPC_ADDR} | WebSocket on {}://{WS_ADDR}/ws (JWT required)",
        transport.http_scheme(),
        transport.ws_scheme()
    );
    // Same file the ops-history writer opened (co-located with the recording),
    // so the HTTP read connections hit the writer's table (ADR-056 D5).
    let timeline_db = rewind_dir.as_ref().map(|d| d.join("ops_history.sqlite"));
    serve(
        &handle,
        GRPC_ADDR.parse()?,
        WS_ADDR.parse()?,
        auth,
        probe_fleet_server::serve::ReplaySources {
            stream: event_stream,
            segments: rewind_dir,
            timeline_db,
            retention,
        },
        order_host,
        transport,
    )
    .await
}

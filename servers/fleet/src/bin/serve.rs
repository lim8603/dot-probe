//! Fleet Server runner: the gRPC and HTTP front of a [`FleetRuntime`].
//!
//! Wires a [`FleetRuntime`] with the reference plugins, spawns the tick loop, and serves:
//!
//! - gRPC `FleetService` and `OrderService` on `127.0.0.1:21061` (`FLEET_GRPC_ADDR`)
//! - HTTP on `127.0.0.1:8081` (`FLEET_HTTP_ADDR`): the WebSocket fanout at `/ws`
//!   (`fleet.robots.positions` / `fleet.events`) plus the rewind, timeline, retention and
//!   order routes, all behind the console's JWT
//!
//! ## World topology
//!
//! `WORLD_IR_PATH` may point at a `probe_world` IR JSON. The repo ships the demo site at
//! `deploy/examples/demo-world.ir.json`, the same file the E2E seed builds the solution's
//! overlay from, so what the fleet routes on and what the console draws are one geometry.
//! When set, the runner:
//!
//! - routes with the IR's graph and gates traffic with its zones and ports,
//! - registers a stub charger per `charger` equipment (same ids, so the fanout's charger
//!   states join the overlay's equipment markers),
//! - parks the stub robots on the first route nodes instead of piling them at the origin,
//!   which is not on any corridor.
//!
//! `DEMO_PATROL` (comma-separated route-node ids) additionally drives the demo: whenever
//! no mission is active, the runner submits a navigate mission to the next id in the
//! cycle, so the console always has a robot moving through the graph without an operator
//! submitting missions by hand.
//!
//! Work enters as an order, and an order is accepted only once the ledger at
//! `FLEET_LEDGER_DATABASE_URL` holds it (ADR-077). A restart restores what the
//! ledger holds unfinished before intake opens. Without a reachable ledger the
//! fleet refuses orders (`UNAVAILABLE`); `FLEET_LEDGER=off` accepts them in memory
//! only, for development.
//!
//! `FLEET_HA=external` makes this fleet one of a redundant pair on one ledger
//! (ADR-081): it boots into standby, serving only `GET /status`, until it takes
//! the ledger's active lease, and it exits the moment it cannot keep that lease,
//! so two fleets never drive robots at once. Submit an order with grpcurl on a
//! plaintext build, e.g.:
//!
//! ```text
//! grpcurl -plaintext -d '{"source_zone_id":"N-WH-N","dest_zone_id":"N-SHIP"}' \
//!   127.0.0.1:21061 probe.order.OrderService/SubmitOrder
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
use probe_fleet_interface::capability::Channel;
use probe_fleet_interface::pair_settings::{LeaselessDb, without_a_lease};
use probe_fleet_interface::{Capabilities, capability};
use probe_fleet_interface_conduit::ConduitHub;
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_fleet_interface_vda5050::hub::Vda5050Hub;
use probe_fleet_server::fleet_core::DEFAULT_CLAIM_WINDOW_MS;
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::lease::{self, LeaseLost, LeaseTerms, LoopBeat};
use probe_fleet_server::ledger::{self, Intake, Ledger};
use probe_fleet_server::managed::{self, ManagedSurface, ShutdownRequest};
use probe_fleet_server::mission::{Mission, MissionSpec};
use probe_fleet_server::order_retention_config::OrderRetentionConfig;
use probe_fleet_server::other_run;
use probe_fleet_server::pair::{self, PairService, PairVotes, Peers};
use probe_fleet_server::place_check::NEW_PLACE_AFTER;
use probe_fleet_server::recorder::RecorderHandle;
use probe_fleet_server::replication::{self, LeaselessList, SyncGuard};
use probe_fleet_server::retention_config::RetentionConfig;
use probe_fleet_server::runtime::{ChannelRequest, FleetRuntime, RunState, WorldInstall};
use probe_fleet_server::serve::{
    FleetServerHandle, ReplaySources, RobotConnector, ServerCommand, serve, spawn_fleet_loop,
};
use probe_fleet_server::session::RobotSession;
use probe_fleet_server::signal_map::keeper::{self, KeeperLinks, SignalFeed};
use probe_fleet_server::signal_map::store::{SignalMap, SignalSettings};
use probe_fleet_server::task::{Task, TaskDag};
use probe_fleet_server::tick_times::{self, TickTimes};
use probe_fleet_server::wire::BootPhase;
use probe_fleet_server::witness::{self, HaDb, Witness};
use probe_fleet_server::world_install::{BOOT_WORLD_MAP, world_install};
use probe_fleet_server::ws_auth::WsAuth;
use probe_fleet_server::{
    ledger_outbox, ledger_restore, ledger_retention, ledger_stream, link_drops, robot_counters,
};
use probe_host_interface::HostSystem;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteGraph, WorldModel, equipment_type};
use tokio::sync::{oneshot, watch};
use uuid::Uuid;

// Below every OS's dynamic/ephemeral range (Linux 32768–60999, Windows/macOS
// 49152–65535), so no source-port steal or WinNAT/Hyper-V exclusion can break this
// bind. See ADR-057.
const GRPC_ADDR: &str = "127.0.0.1:21061";
const WS_ADDR: &str = "127.0.0.1:8081";

/// A listen address from `name`, or `default` when unset. Loopback by default so a
/// fresh fleet is not reachable from the network until a deployment says so.
fn bind_addr(
    name: &str,
    value: Option<&str>,
    default: &str,
) -> Result<std::net::SocketAddr, String> {
    let raw = value.unwrap_or(default);
    raw.parse().map_err(|e| format!("{name} `{raw}`: {e}"))
}
/// A gRPC surface the network can reach must know who calls it (ADR-041). Loopback
/// keeps the warning `serve` logs.
fn require_client_auth(
    addr: std::net::SocketAddr,
    transport: &probe_tls::ServerTransport,
) -> Result<(), String> {
    probe_tls::require_client_ca("FLEET_GRPC_ADDR", addr, transport, probe_tls::ENV_CLIENT_CA)
}

/// Redis Stream key for the event/rewind buffer. Kept across restarts.
const EVENT_STREAM_KEY: &str = "probe:fleet:events";
/// How long the event stream keeps an entry (ADR-077 ⑤):
/// `REWIND_STREAM_RETENTION_SECS`, never less than twice the segment span.
/// Redis needs only the open segment's tail, sealed history living in MCAP
/// files (ADR-042), and twice the span covers the moment right after a
/// rotation, when a window may still stitch across the seam. Kept longer, a
/// whole run can be read back from Redis alone; the Redis memory cap
/// (`REDIS_MAXMEMORY`) has to hold it, as a full stream refuses new entries.
fn stream_retention(
    segment_secs: u64,
) -> Result<Duration, Box<dyn std::error::Error + Send + Sync>> {
    let span = segment_secs.saturating_mul(2);
    let wanted = env_positive_u64("REWIND_STREAM_RETENTION_SECS", span, "seconds")?;
    Ok(Duration::from_secs(wanted.max(span)))
}

/// Where this run's entries on the event stream begin: its clock now, taken
/// before the tick publishes anything. Older entries belong to an earlier run,
/// whose sim times a rewind window would confuse with this one's. A stream not
/// answering yet falls back to this host's clock.
async fn live_since(stream: Option<&dyn EventStream>) -> u64 {
    let host_now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    };
    match stream {
        Some(stream) => stream.clock_ms().await.unwrap_or_else(|e| {
            eprintln!(
                "event stream: clock unreadable ({e}); live tail starts at this host's clock"
            );
            host_now()
        }),
        None => host_now(),
    }
}

/// `REWIND_WINDOW_MIN` is retired (ADR-042): refusing it beats silently
/// ignoring a knob an operator believes is doing something.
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

/// `FLEET_PERSIST_PATH` is retired (ADR-077): the order ledger is the restart
/// store now. Refused rather than ignored, so a deployment that still names a
/// `SQLite` file learns its orders are kept elsewhere.
fn reject_retired_persist_path(value: Option<&str>) -> Result<(), String> {
    match value {
        Some(path) => Err(format!(
            "FLEET_PERSIST_PATH (`{path}`) is retired: unfinished orders are restored from \
             the order ledger at FLEET_LEDGER_DATABASE_URL (ADR-077) — unset it"
        )),
        None => Ok(()),
    }
}

/// `FLEET_STOP_UNSTARTED` and `FLEET_RESTART_QUARANTINE` are retired: the
/// solution's policy is the only place for them. Refused rather than
/// ignored, so a deployment that still sets one learns it no longer decides.
fn reject_retired_policy_env(name: &str, key: &str, value: Option<&str>) -> Result<(), String> {
    match value {
        Some(value) => Err(format!(
            "{name} (`{value}`) is retired: set `{key}` in the solution's policy and unset it"
        )),
        None => Ok(()),
    }
}

/// Refuses to start while a retired variable is still set.
fn reject_retired_settings() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    reject_retired_persist_path(std::env::var("FLEET_PERSIST_PATH").ok().as_deref())?;
    for (name, key) in [
        ("FLEET_STOP_UNSTARTED", "stop.unstarted"),
        ("FLEET_RESTART_QUARANTINE", "restart.quarantine"),
    ] {
        reject_retired_policy_env(name, key, std::env::var(name).ok().as_deref())?;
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

/// Read a positive, finite number from the environment, or `default` when unset.
fn env_positive_f64(
    name: &str,
    default: f64,
    unit: &str,
) -> Result<f64, Box<dyn std::error::Error + Send + Sync>> {
    let Ok(raw) = std::env::var(name) else {
        return Ok(default);
    };
    match raw.parse::<f64>() {
        Ok(value) if value.is_finite() && value > 0.0 => Ok(value),
        _ => Err(format!("{name} must be a positive number ({unit}), got `{raw}`").into()),
    }
}

/// One drive grade's times from `FLEET_<grade>_CRUISE_MM_S`,
/// `FLEET_<grade>_TURN_MS_PER_RAD` and `FLEET_<grade>_TURN_STOP_MS`, each
/// `default`'s when unset.
fn env_drive_times(
    grade: &str,
    default: probe_orchestration::DriveTimes,
) -> Result<probe_orchestration::DriveTimes, Box<dyn std::error::Error + Send + Sync>> {
    let field = |name: &str,
                 default: u32,
                 unit: &str|
     -> Result<u32, Box<dyn std::error::Error + Send + Sync>> {
        let name = format!("FLEET_{grade}_{name}");
        let value = env_positive_u64(&name, u64::from(default), unit)?;
        u32::try_from(value).map_err(|_| format!("{name} is too large ({unit})").into())
    };
    Ok(probe_orchestration::DriveTimes {
        cruise_mm_s: field("CRUISE_MM_S", default.cruise_mm_s, "mm/s")?,
        turn_ms_per_rad: field("TURN_MS_PER_RAD", default.turn_ms_per_rad, "ms per radian")?,
        stop_ms: field("TURN_STOP_MS", default.stop_ms, "ms")?,
    })
}

/// How a robot of each drive grade spends time on a route: what a dispatch is
/// routed by and work is allocated by (ADR-109). The defaults are measured on
/// the simulation server; a site whose robots drive otherwise sets its own.
/// Routes are costed by time, busy weighting included, unless
/// `FLEET_ROUTE_BY=metres`.
fn wire_drive_times(
    runtime: &mut FleetRuntime,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use probe_fleet_server::fleet_core::GradeTimes;
    use probe_orchestration::DriveTimes;
    let defaults = GradeTimes::default();
    let by_time = match std::env::var("FLEET_ROUTE_BY").as_deref() {
        Err(_) => defaults.by_time,
        Ok("time") => true,
        Ok("metres") => false,
        Ok(other) => {
            return Err(format!("FLEET_ROUTE_BY must be `time` or `metres`, got `{other}`").into());
        }
    };
    let times = GradeTimes {
        pivots: env_drive_times("PIVOT", defaults.pivots)?,
        steers: env_drive_times("STEER", defaults.steers)?,
        by_time,
    };
    runtime.set_drive_times(times);
    println!(
        "route cost: routes are costed by {} (FLEET_ROUTE_BY=time|metres)",
        if by_time { "time" } else { "metres" }
    );
    let line = |t: DriveTimes| {
        format!(
            "{} mm/s, a turn {} ms + {} ms/rad",
            t.cruise_mm_s, t.stop_ms, t.turn_ms_per_rad
        )
    };
    println!(
        "route time: a robot that turns on the spot {}; one that steers {} \
         (FLEET_PIVOT_ and FLEET_STEER_ with CRUISE_MM_S, TURN_STOP_MS, TURN_MS_PER_RAD)",
        line(times.pivots),
        line(times.steers)
    );
    wire_busy_weights(runtime)
}

/// What each thing in the way of a route adds to a route costed by time
/// (ADR-109): a site tunes these to how long its robots stand and how many
/// ways round its aisles have.
fn wire_busy_weights(
    runtime: &mut FleetRuntime,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use probe_fleet_server::fleet_core::BusyWeights;
    let ms = |name: &str, default: u32| -> Result<u32, Box<dyn std::error::Error + Send + Sync>> {
        let name = format!("FLEET_BUSY_{name}_MS");
        let value = env_positive_u64(&name, u64::from(default), "ms")?;
        u32::try_from(value).map_err(|_| format!("{name} is too large (ms)").into())
    };
    let defaults = BusyWeights::default();
    let weights = BusyWeights {
        every_ms: ms("EVERY", defaults.every_ms)?,
        standing_ms: ms("STANDING", defaults.standing_ms)?,
        following_ms: ms("FOLLOWING", defaults.following_ms)?,
        opposing_ms: ms("OPPOSING", defaults.opposing_ms)?,
        bound_ms: ms("BOUND", defaults.bound_ms)?,
        zone_turn_ms: ms("ZONE_TURN", defaults.zone_turn_ms)?,
        cap_ms: ms("CAP", defaults.cap_ms)?,
    };
    runtime.set_busy_weights(weights);
    println!(
        "route cost by time adds, read every {} ms: a standing robot {} ms at least, one driving \
         {} ms behind it and {} ms the other way, one bound for a node {} ms, each turn at a zone \
         {} ms, {} ms at most (FLEET_BUSY_EVERY|STANDING|FOLLOWING|OPPOSING|BOUND|ZONE_TURN|CAP_MS)",
        weights.every_ms,
        weights.standing_ms,
        weights.following_ms,
        weights.opposing_ms,
        weights.bound_ms,
        weights.zone_turn_ms,
        weights.cap_ms
    );
    Ok(())
}

/// A robot farther than the tolerance from the route network is off the graph and
/// held out of assignment (ADR-039).
fn wire_off_graph(
    runtime: &mut FleetRuntime,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let off_graph_default = env_positive_f64(
        "FLEET_OFF_GRAPH_TOLERANCE_M",
        probe_fleet_server::fleet_core::DEFAULT_OFF_GRAPH_TOLERANCE_M,
        "metres",
    )?;
    let off_graph_factor = env_positive_f64(
        "FLEET_OFF_GRAPH_SIZE_FACTOR",
        probe_fleet_server::fleet_core::DEFAULT_OFF_GRAPH_SIZE_FACTOR,
        "times the longer side",
    )?;
    runtime.set_off_graph_tolerance(off_graph_default, off_graph_factor);
    let park_limit = env_positive_f64(
        "FLEET_WORLD_SWAP_PARK_LIMIT_M",
        probe_fleet_server::fleet_core::DEFAULT_PARK_LIMIT_M,
        "metres of route",
    )?;
    runtime.set_park_limit_m(park_limit);
    println!(
        "off-graph: beyond {off_graph_factor} × the model's longer side, or {off_graph_default} m \
         for a model with no size (FLEET_OFF_GRAPH_SIZE_FACTOR · FLEET_OFF_GRAPH_TOLERANCE_M); \
         before a world swap idle robots move up to {park_limit} m onto the new network \
         (FLEET_WORLD_SWAP_PARK_LIMIT_M); a value saved from the console replaces its own"
    );
    Ok(())
}

/// Segment length when `REWIND_SEGMENT_SECS` is unset (5 minutes, ADR-042).
const DEFAULT_REWIND_SEGMENT_SECS: u64 = 300;
/// Recording retention when `REWIND_RETENTION_HOURS` is unset: a full shift plus
/// slack.
const DEFAULT_REWIND_RETENTION_HOURS: u64 = 24;
/// Segment directory when `REWIND_DIR` is unset, under the `./storages` asset root.
const DEFAULT_REWIND_DIR: &str = "./storages/rewind";

/// Default ops-history retention, overridable with `OPS_HISTORY_RETENTION_DAYS`
/// (ADR-056). Taken from the index module so the library default and this fallback
/// never drift.
const DEFAULT_OPS_HISTORY_RETENTION_DAYS: u64 =
    probe_fleet_server::timeline_index::RETENTION_DAYS_DEFAULT;

/// Recorder handle and segment directory, both `None` when recording is off, and the
/// shared retention config.
type RecordingWiring = (
    Option<probe_fleet_server::recorder::RecorderHandle>,
    Option<std::path::PathBuf>,
    Option<std::sync::Arc<probe_fleet_server::retention_config::RetentionConfig>>,
);

/// Start the MCAP segment recorder (ADR-042) and resolve the runtime-mutable
/// retention config that both recording axes share (ADR-056).
///
/// The config is loaded from `<dir>/retention_config.json` if present (the source of
/// truth once saved) or seeded from the two env knobs (`REWIND_RETENTION_HOURS`,
/// `OPS_HISTORY_RETENTION_DAYS`); the recorder then reads the **rewind** window
/// from it live, so the settings page changes it without a restart.
///
/// A fleet that cannot record still serves, but it must say so at startup: a
/// silently non-recording rewind looks identical to a healthy one until an operator
/// needs yesterday. Broken env values are still startup errors, same rule as every
/// other knob here.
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
    Ok(record_into(
        std::path::PathBuf::from(dir),
        segment_secs,
        (env_days, env_hours),
    ))
}

/// Records into `path`, keeping the ops history and the recording for `(days, hours)` where
/// nothing else was saved.
fn record_into(
    path: std::path::PathBuf,
    segment_secs: u64,
    (days, hours): (u64, u64),
) -> RecordingWiring {
    let dir = path.display();
    // File wins over env once saved; env is only the fresh-deploy default.
    let retention = RetentionConfig::load_or_init(&path, days, hours);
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
            (Some(handle), Some(path), Some(retention))
        }
        Err(e) => {
            eprintln!("rewind: recording DISABLED ({e})");
            // The console sets the order retention beside it, which goes on.
            (None, None, Some(retention))
        }
    }
}

/// What the replay and history routes read: the event stream's live tail since
/// this run began, the sealed segments with the number this run's first takes,
/// and the ops-history index. The index is the file the ops-history writer
/// opened beside the recording, so the HTTP read connections hit the writer's
/// table (ADR-056).
fn replay_sources(
    stream: Option<Arc<dyn EventStream>>,
    live_since_wall_ms: u64,
    rewind_dir: Option<std::path::PathBuf>,
    first_segment_seq: u64,
    retention: Option<Arc<RetentionConfig>>,
) -> ReplaySources {
    let timeline_db = rewind_dir.as_ref().map(|d| d.join("ops_history.sqlite"));
    ReplaySources {
        stream,
        live_since_wall_ms,
        segments: rewind_dir,
        first_segment_seq,
        timeline_db,
        retention,
    }
}

/// Start the ops-history event index (ADR-056), the query source for the daily
/// counts and list. It sits beside the rewind recording and shares its lifecycle: if
/// recording is off, so is the index. Reads the **ops-history** window from the shared
/// retention config live. A failure disables the daily history but never blocks
/// serving.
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
    // (ADR-037). An `InitFleet` declaration overrides this for the robot it names.
    caps.add(capability::LOAD_HANDLING);
    caps
}

/// The fleet's links to its embedded broker, one to each channel robots speak over it.
struct Hubs {
    conduit: ConduitHub,
    vda5050: Vda5050Hub,
}

/// Embedded MQTT broker of the robots (ADR-053), started on its own thread when
/// `CONDUIT_MQTT_LISTEN` names a bind address (e.g. `0.0.0.0:1883`). Returns the
/// fleet's links to it, or `None` when it is not configured.
///
/// Robots dial the listener; the fleet does not. Under mTLS the broker keeps every
/// client that dials it inside the topics its certificate names
/// (`/tenants/{robot}/`), and the fleet needs the topics of all its robots, so it
/// holds an in-process link the broker leaves unconfined.
fn start_conduit_broker() -> Result<Option<Hubs>, Box<dyn std::error::Error + Send + Sync>> {
    let Ok(listen) = std::env::var("CONDUIT_MQTT_LISTEN") else {
        return Ok(None);
    };
    let addr: std::net::SocketAddr = listen
        .parse()
        .map_err(|e| format!("CONDUIT_MQTT_LISTEN `{listen}`: {e}"))?;

    // mTLS from the fleet's TLS material (ADR-041, ADR-053): the broker serves with
    // the server cert and requires client certs signed by the client CA. rumqttd
    // takes file paths, and a present `capath` requires and verifies client certs
    // only because the `verify-client-cert` feature is on; without it the CA is
    // silently ignored. `validate-tenant-prefix` on top of it refuses a certificate
    // that names no robot and any topic outside that robot's own. Missing material
    // stops startup, except that an insecure-plaintext build with no cert and key
    // gets a plaintext broker, which confines nobody.
    let broker_tls = broker_tls(
        probe_tls::env_path(probe_tls::ENV_CERT),
        probe_tls::env_path(probe_tls::ENV_KEY),
        probe_tls::env_path(probe_tls::ENV_CLIENT_CA),
    )?;
    let tls_on = broker_tls.is_some();
    let hubs = start_broker(addr, broker_tls)?;
    println!(
        "conduit MQTT broker (rumqttd) listening on {addr} (CONDUIT_MQTT_LISTEN){}",
        if tls_on {
            " [mTLS, one certificate per robot]"
        } else {
            ""
        }
    );
    Ok(Some(hubs))
}

/// Starts the rumqttd broker on `addr` on its own thread and returns the fleet's
/// links to it.
///
/// Blocks until the broker accepts connections, so a robot told the fleet is up
/// finds the listener there.
fn start_broker(
    addr: std::net::SocketAddr,
    broker_tls: Option<rumqttd::TlsConfig>,
) -> Result<Hubs, String> {
    use std::collections::HashMap;
    // rumqttd binds on a thread of its own and only logs a failed bind, and the
    // readiness dial below would then reach whoever holds the port. Binding here
    // first is the only way to learn the address is taken.
    std::net::TcpListener::bind(addr)
        .map_err(|e| format!("conduit MQTT broker cannot listen on {addr}: {e}"))?;
    let dial = broker_dial_addr(addr);

    let router = probe_fleet_server::conduit_broker::router_config();
    let connections = rumqttd::ConnectionSettings {
        connection_timeout_ms: 10_000,
        max_payload_size: probe_fleet_interface_conduit::MAX_PACKET_BYTES,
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
    // Before `start`, which never returns and takes the broker with it.
    let refused = |e| format!("conduit MQTT broker: {e}");
    let hubs = Hubs {
        conduit: ConduitHub::attach(&broker).map_err(refused)?,
        vda5050: Vda5050Hub::attach(&broker).map_err(refused)?,
    };
    std::thread::spawn(move || {
        if let Err(e) = broker.start() {
            eprintln!("conduit MQTT broker stopped: {e}");
        }
    });

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if std::net::TcpStream::connect(dial).is_ok() {
            break;
        }
        if std::time::Instant::now() > deadline {
            return Err(format!("conduit MQTT broker did not come up on {addr}"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(hubs)
}

/// The broker's listener TLS, decided by the same `probe_tls` rule as the gRPC
/// and HTTP listeners (plaintext only in an `insecure-plaintext` build, see
/// ADR-041). On top of that rule the broker requires the client CA: it has no
/// other client authentication, so TLS without mTLS would take any client.
/// `None` means plaintext.
fn broker_tls(
    cert: Option<std::path::PathBuf>,
    key: Option<std::path::PathBuf>,
    ca: Option<std::path::PathBuf>,
) -> Result<Option<rumqttd::TlsConfig>, String> {
    let transport = probe_tls::server_transport_from_paths(
        cert.as_deref(),
        key.as_deref(),
        ca.as_deref(),
        probe_tls::ENV_CLIENT_CA,
    )
    .map_err(|e| format!("conduit MQTT broker: {e:#}"))?;
    match (transport, cert, key, ca) {
        (probe_tls::ServerTransport::Plaintext, ..) => Ok(None),
        (probe_tls::ServerTransport::Tls(_), Some(cert), Some(key), Some(ca)) => {
            // rumqttd takes file paths and loads the PEM itself.
            let s = |p: std::path::PathBuf| p.to_string_lossy().into_owned();
            Ok(Some(rumqttd::TlsConfig::Rustls {
                capath: Some(s(ca)),
                certpath: s(cert),
                keypath: s(key),
            }))
        }
        (probe_tls::ServerTransport::Tls(_), ..) => Err(format!(
            "conduit MQTT broker: {} must be set — the broker authenticates clients only \
             by certificate, so it does not start with TLS but without mTLS",
            probe_tls::ENV_CLIENT_CA
        )),
    }
}

/// Where this host reaches a broker bound to `listen`, to see that it is up: the
/// bound IP itself, or loopback of the same family when the bind is unspecified
/// (`0.0.0.0`, `::`). A broker bound to one interface does not answer on loopback.
fn broker_dial_addr(listen: std::net::SocketAddr) -> std::net::SocketAddr {
    let ip = match listen.ip() {
        std::net::IpAddr::V4(v4) if v4.is_unspecified() => {
            std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
        }
        std::net::IpAddr::V6(v6) if v6.is_unspecified() => {
            std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)
        }
        ip => ip,
    };
    std::net::SocketAddr::new(ip, listen.port())
}

/// What robots reach the fleet through: the conduit broker and its robots (see
/// [`wire_conduit_robots`]) and the bundle listener (see [`wire_bundle_files`]),
/// whose serving future is returned for the caller to run beside the other
/// listeners.
async fn wire_robot_links(
    runtime: &mut FleetRuntime,
) -> Result<(Option<RobotConnector>, Listening), Box<dyn std::error::Error + Send + Sync>> {
    let conduit = wire_conduit_robots(runtime)?;
    let shelf = runtime.bundle_shelf();
    let files: Listening = match wire_bundle_files(&shelf).await? {
        Some((listener, transport)) => Box::pin(
            probe_fleet_server::bundle_files::serve_bundle_files(listener, transport, shelf),
        ),
        None => Box::pin(std::future::pending()),
    };
    Ok((conduit, files))
}

/// A listener serving until it fails.
type Listening = std::pin::Pin<
    Box<
        dyn std::future::Future<Output = Result<(), Box<dyn std::error::Error + Send + Sync>>>
            + Send,
    >,
>;

/// The listener robots fetch layout bundles from (ADR-087), bound when
/// `CONDUIT_FILES_LISTEN` names an address (e.g. `0.0.0.0:8443`), under the same
/// transport rule as the other listeners plus the client CA the broker requires.
/// Names its base URL on `shelf` before any handover can, so no robot is told a
/// bundle without where to fetch it. `None` when unset: handovers then name
/// bundles with no URL, and a robot can switch on only one it already holds.
async fn wire_bundle_files(
    shelf: &probe_fleet_server::bundle_shelf::BundleShelf,
) -> Result<
    Option<(tokio::net::TcpListener, probe_tls::ServerTransport)>,
    Box<dyn std::error::Error + Send + Sync>,
> {
    let Ok(listen) = std::env::var("CONDUIT_FILES_LISTEN") else {
        return Ok(None);
    };
    let addr = bind_addr("CONDUIT_FILES_LISTEN", Some(&listen), "")?;
    let transport = probe_tls::server_transport()?;
    let base_url = files_base_url(
        addr,
        std::env::var("CONDUIT_FILES_URL").ok().as_deref(),
        transport.http_scheme(),
    )?;
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("bundle listener cannot listen on {addr}: {e}"))?;
    shelf.set_base_url(&base_url);
    println!("bundle files for robots on {addr}, fetched at {base_url} (CONDUIT_FILES_LISTEN)");
    Ok(Some((listener, transport)))
}

/// The base URL robots fetch bundles at: `CONDUIT_FILES_URL` when set, else the
/// bound address itself. A robot cannot dial an unspecified address (`0.0.0.0`,
/// `::`), so such a bind needs the URL; one whose scheme the listener does not
/// speak would send every robot to a fetch that fails.
fn files_base_url(
    listen: std::net::SocketAddr,
    url: Option<&str>,
    scheme: &str,
) -> Result<String, String> {
    match url.map(str::trim).filter(|u| !u.is_empty()) {
        Some(url) if url.starts_with(&format!("{scheme}://")) => {
            Ok(url.trim_end_matches('/').to_owned())
        }
        Some(url) => Err(format!(
            "CONDUIT_FILES_URL `{url}` must start with {scheme}:// — the bundle listener              speaks {scheme}"
        )),
        None if listen.ip().is_unspecified() => Err(format!(
            "CONDUIT_FILES_LISTEN `{listen}` binds every interface, so robots cannot be told              where it is — set CONDUIT_FILES_URL to the address they reach it at"
        )),
        None => Ok(format!("{scheme}://{listen}")),
    }
}

/// Development override: robot ids to connect over conduit MQTT without a roster
/// declaring them, from `CONDUIT_MQTT_ROBOTS` (comma-separated UUIDs). Unset/empty =
/// none. The regular source is the roster: a robot that declares the `conduit`
/// channel is connected by its master-data id.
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

/// Start the embedded broker (if configured) and return the connector that opens the
/// channel one robot declares through it, conduit or VDA 5050. Robots named by the
/// `CONDUIT_MQTT_ROBOTS` override are connected here and registered as a
/// [`RobotSession`], the same seam the stub robots use (ADR-053). `None` when
/// `CONDUIT_MQTT_LISTEN` is unset.
fn wire_conduit_robots(
    runtime: &mut FleetRuntime,
) -> Result<Option<RobotConnector>, Box<dyn std::error::Error + Send + Sync>> {
    let Some(hubs) = start_conduit_broker()? else {
        return Ok(None);
    };
    let shelf = runtime.bundle_shelf();
    let layouts: probe_fleet_interface_vda5050::link::Layouts =
        Arc::new(move |hash| shelf.get(probe_world::BUNDLE_KIND_LAYOUT, hash));
    let connector: RobotConnector = Arc::new(move |request| {
        let (id, serial) = (request.robot_id, &request.serial_number);
        let failed = |e| format!("robot {serial}: {e}");
        Ok(match request.channel {
            Channel::Conduit => Box::new(hubs.conduit.adapter(id, nav_caps()).map_err(failed)?)
                as Box<dyn probe_fleet_interface::FleetInterfacePort>,
            Channel::Vda5050 => Box::new(
                hubs.vda5050
                    .adapter(id, serial, nav_caps(), Arc::clone(&layouts))
                    .map_err(failed)?,
            ),
        })
    });
    for (i, robot_id) in conduit_robot_ids()?.into_iter().enumerate() {
        let request = ChannelRequest {
            serial_number: format!("CONDUIT-{:02}", i + 1),
            robot_id,
            channel: Channel::Conduit,
        };
        let adapter = connector(&request)?;
        let session = RobotSession::new(adapter)
            .with_serial_number(request.serial_number)
            .with_first_place_checked();
        runtime.register_robot(session);
        println!(
            "conduit robot {robot_id} (CONDUIT-{:02}) channel open on the embedded broker",
            i + 1
        );
    }
    Ok(Some(connector))
}

/// Register `FLEET_STUB_ROBOTS` in-process stub robots (default 0).
///
/// The default is 0 so that starting the fleet never puts simulated robots on a live
/// site; turning them on is the explicit act (ADR-070). This is a development knob:
/// the regular way to run simulated robots is a solution started in simulation mode,
/// and `probe-fleet-interface-stub` is a test stub.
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
        // A name people and orders can call the robot by. Its id is its own, so
        // no master record or declaration is matched to it.
        let session = RobotSession::new(Box::new(StubAdapter::new(config)))
            .with_serial_number(format!("SIM-{:02}", i + 1));
        runtime.register_robot(session);
    }
    Ok(())
}

/// How long a robot is heard before its place is believed where nothing the fleet knew
/// speaks for it (`FLEET_NEW_PLACE_WAIT_S`, seconds), until a wait saved from the console
/// replaces it. Before the first robot is registered, which is told it then.
fn wire_new_place_wait(
    runtime: &mut FleetRuntime,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let wait_s: u64 = std::env::var("FLEET_NEW_PLACE_WAIT_S")
        .ok()
        .map_or(Ok(NEW_PLACE_AFTER.as_secs()), |v| v.parse())
        .map_err(|e| format!("FLEET_NEW_PLACE_WAIT_S: {e}"))?;
    runtime.set_new_place_after(Duration::from_secs(wait_s));
    Ok(())
}

/// The claim window this run starts with (`FLEET_RECOVERY_CLAIM_S`, seconds), until
/// one saved from the console replaces it. Returns the window in seconds.
fn wire_claim_window(
    runtime: &mut FleetRuntime,
) -> Result<u64, Box<dyn std::error::Error + Send + Sync>> {
    let claim_s: u64 = std::env::var("FLEET_RECOVERY_CLAIM_S")
        .ok()
        .map_or(Ok(DEFAULT_CLAIM_WINDOW_MS / 1_000), |v| v.parse())
        .map_err(|e| format!("FLEET_RECOVERY_CLAIM_S: {e}"))?;
    runtime.set_claim_window_ms(claim_s.saturating_mul(1_000));
    Ok(claim_s)
}

/// A ledger configured but not reached at boot. Once `connected` holds it, the
/// unfinished orders are restored and only then is it handed to `open`, which
/// intake and the ledger writer wait on (ADR-077 ⑧).
struct LateLedger {
    connected: watch::Receiver<Option<Ledger>>,
    open: watch::Sender<Option<Ledger>>,
    target: String,
}

/// Restart recovery (ADR-051, ADR-077 ⑧): with a ledger reached at boot, what
/// it holds unfinished is back in `runtime` and announced upstream before the
/// first tick and before intake opens. A failed read-back stops startup rather
/// than take orders over the ones the ledger holds. Returns the solution the
/// previous run served, as its record holds it.
async fn restore_from_ledger(
    runtime: &mut FleetRuntime,
    intake: &Intake,
    order_host: &QueuedHost,
    epoch: Uuid,
) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
    // The latch is read later, by its keeper; until then no tick may take it for
    // released.
    probe_fleet_server::estop_latch::await_stored(intake, &runtime.estop_latch());
    let claim_s = wire_claim_window(runtime)?;
    let mut last_solution = None;
    match intake {
        Intake::Ledger(ledger) => {
            let host_name = ledger::host_name();
            let before = ledger_restore::record_run(ledger, epoch).await;
            let raised =
                ledger::boot_alarms(before.as_ref(), &host_name, env!("CARGO_PKG_VERSION"));
            for alarm in raised {
                eprintln!("{}", alarm.1);
                runtime.note_fleet_event(alarm);
            }
            last_solution = before.as_ref().and_then(|p| p.serving_solution.clone());
            let restored =
                ledger_restore::restore_at_boot(ledger, runtime, &mut order_host.clone())
                    .await
                    .map_err(|e| {
                        format!(
                            "order ledger: reading back unfinished orders failed ({e}); not \
                         starting, so no order is taken over the ones it holds"
                        )
                    })?;
            let comms = runtime.comms();
            let source = if comms.saved_restart_claim_secs().is_some() {
                "saved from the console"
            } else {
                "FLEET_RECOVERY_CLAIM_S"
            };
            println!(
                "restart recovery: {restored} (robots reclaim within {}s — {source})",
                comms.restart_claim_secs()
            );
            if let Some(alarm) = ledger::unreadable_orders_alarm(&restored.unreadable) {
                eprintln!("{}", alarm.1);
            }
            runtime.note_unreadable_orders(restored.unreadable.clone());
            // Every run of a pair holds the lease (`stand_by` refused any other
            // value): the run before it held it too.
            if lease::running_settings().is_some()
                && let Some(failover) = ledger::Failover::after(
                    before.as_ref(),
                    &host_name,
                    restored.orders + restored.received,
                )
            {
                runtime.expect_failover(failover);
            }
            quarantine_at_boot(ledger, runtime, epoch).await;
        }
        Intake::Connecting(_) => println!(
            "restart recovery: waits for the order ledger; intake opens after it (robots reclaim \
             within {claim_s}s — FLEET_RECOVERY_CLAIM_S — unless the ledger holds a time saved \
             from the console)"
        ),
        Intake::Volatile | Intake::Unavailable => {
            eprintln!("restart recovery: NONE — no order ledger, so nothing survives a restart");
        }
    }
    Ok(last_solution)
}

/// When the two runs before this boot died young, hold apart the orders both
/// were moving as they died, and raise the alarm — unless `restart.quarantine`
/// of the policy the last hand-over brought turns it off (see
/// [`ledger::restart_quarantine_on`]).
async fn quarantine_at_boot(ledger: &Ledger, runtime: &mut FleetRuntime, epoch: Uuid) {
    let decision = ledger.boot_quarantine().await;
    runtime.note_boot_quarantine(decision);
    if !decision.on {
        return;
    }
    match ledger.crash_loop_suspects(epoch).await {
        Ok(Some(orders)) => {
            let held = runtime.quarantine_orders(&orders).await;
            // Written now: the loop's first snapshot may never come if this boot dies too.
            ledger_restore::save_holds(ledger, &runtime.order_ledger_rows_of(&orders)).await;
            let (code, message, params) = ledger::crash_loop_alarm(orders.len());
            eprintln!("{message} ({held} mission(s) held)");
            runtime.note_fleet_event((code, message, params));
        }
        Ok(None) => {}
        Err(e) => eprintln!("order ledger: the crash-loop check failed: {e}"),
    }
}

/// The host agent passes a managed program its install's ledger id in this variable.
const ENV_SW_INSTANCE_ID: &str = "PROBE_SW_INSTANCE_ID";

/// This fleet as the handover names it: its host, its install's id when the host
/// agent passed one, and `FLEET_PAIR_ID` when it is one of a pair — read in every
/// mode, not only a replicated one. A value that is not an id is left out with an
/// error: Solution still finds the install by its host.
fn asker(
    pair_id: Option<&str>,
    sw_instance_id: Option<&str>,
) -> probe_fleet_server::handover::Asker {
    let id = |value: Option<&str>, name: &str| {
        value
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .and_then(|v| {
                Uuid::parse_str(v)
                    .inspect_err(|e| {
                        eprintln!(
                            "fleet: {name} `{v}` is not an id ({e}); left out of the handover"
                        );
                    })
                    .ok()
            })
    };
    probe_fleet_server::handover::Asker {
        host: ledger::host_name(),
        pair_id: id(pair_id, witness::ENV_PAIR_ID),
        sw_instance_id: id(sw_instance_id, ENV_SW_INSTANCE_ID),
    }
}

/// Ask Solution for the handover when one is wired, and note this run's
/// service on its record as it changes.
fn spawn_handover(
    handle: &FleetServerHandle,
    intake: &Intake,
    epoch: Uuid,
    last_solution: Option<String>,
) {
    if let Ok(addr) = std::env::var(ENV_SOLUTION_SIGNAL_ADDR) {
        probe_fleet_server::handover::spawn_request(
            addr,
            epoch,
            last_solution,
            asker(
                std::env::var(witness::ENV_PAIR_ID).ok().as_deref(),
                std::env::var(ENV_SW_INSTANCE_ID).ok().as_deref(),
            ),
            handle.commands.clone(),
        );
    }
    probe_fleet_server::handover::spawn_service_record(
        handle.status.clone(),
        intake.clone(),
        epoch,
    );
}

/// Finished orders past the order retention leave the ledger, once it is reached
/// and then hourly. After the restore, which reads the period saved from the
/// console.
fn spawn_retention_sweep(intake: &Intake, host: &QueuedHost) {
    match intake {
        Intake::Ledger(ledger) => {
            ledger_retention::spawn(watch::channel(Some(ledger.clone())).1, host.clone());
        }
        Intake::Connecting(opened) => ledger_retention::spawn(opened.clone(), host.clone()),
        Intake::Volatile | Intake::Unavailable => {}
    }
}

/// Another fleet alive on this fleet's ledger is raised as an alarm, once the ledger is
/// reached.
fn spawn_other_run_alarm(intake: &Intake, handle: &FleetServerHandle, epoch: Uuid) {
    let reached = match intake {
        Intake::Ledger(ledger) => watch::channel(Some(ledger.clone())).1,
        Intake::Connecting(opened) => opened.clone(),
        Intake::Volatile | Intake::Unavailable => return,
    };
    other_run::spawn(
        reached,
        epoch,
        ledger::host_name(),
        other_run::LOOK_EVERY,
        handle.commands.clone(),
    );
}

/// The robots' lifetime counters go to the ledger as the fleet's copy, once it
/// is reached. A fleet without a ledger keeps no copy: the robot keeps the whole
/// chain and sends its newest row again to whichever fleet it connects to. See
/// ADR-091.
fn spawn_counters_copy(intake: &Intake, runtime: &mut FleetRuntime) {
    let (Some(rows), Some(backlog)) = (
        runtime.take_counters_rx(),
        runtime.take_counters_backlog_tx(),
    ) else {
        return;
    };
    match intake {
        Intake::Ledger(ledger) => {
            robot_counters::spawn(watch::channel(Some(ledger.clone())).1, rows, backlog);
        }
        Intake::Connecting(opened) => {
            robot_counters::spawn(opened.clone(), rows, backlog);
        }
        Intake::Volatile | Intake::Unavailable => drop(rows),
    }
}

/// The robots' link drops go to the ledger for the dead-spot map, once it is
/// reached. A fleet without a ledger keeps none. See ADR-110.
fn spawn_link_drops(intake: &Intake, runtime: &mut FleetRuntime) {
    let Some(drops) = runtime.take_link_drops_rx() else {
        return;
    };
    match intake {
        Intake::Ledger(ledger) => {
            link_drops::spawn(watch::channel(Some(ledger.clone())).1, drops);
        }
        Intake::Connecting(opened) => link_drops::spawn(opened.clone(), drops),
        Intake::Volatile | Intake::Unavailable => drop(drops),
    }
}

/// How the signal map is kept, as the environment sets it: how often it is added
/// to, the side of its cells, and how long it and the link drops are kept.
fn signal_settings() -> Result<SignalSettings, Box<dyn std::error::Error + Send + Sync>> {
    let unset = SignalSettings::default();
    let within = |name: &str, default: u64, unit: &str, most: u64| {
        let value = env_positive_u64(name, default, unit)?;
        if value > most {
            return Err(format!("{name} must be at most {most} ({unit}), got {value}").into());
        }
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(value)
    };
    let every = within(
        "FLEET_SIGNAL_MAP_MINUTES",
        unset.every.as_secs() / 60,
        "minutes",
        24 * 60,
    )?;
    let cell_m = within("FLEET_SIGNAL_CELL_M", 2, "metres", 10)?;
    let keep_days = within(
        "FLEET_SIGNAL_RETENTION_DAYS",
        u64::from(unset.keep_days),
        "days",
        3_650,
    )?;
    Ok(SignalSettings {
        every: Duration::from_secs(every * 60),
        cell_mm: i32::try_from(cell_m * 1_000)?,
        keep_days: u32::try_from(keep_days)?,
    })
}

/// What the signal map is kept from, between its taking from the runtime and the
/// start of its keeper, which tells the running loop of a new dead zone.
struct SignalWiring {
    map: Arc<SignalMap>,
    feed: Option<SignalFeed>,
}

impl SignalWiring {
    /// What the robots say of their wireless goes to the ledger as the signal
    /// map, once it is reached, and `handle` shows it. A fleet without a ledger
    /// keeps none. The keeper ends, with what was gathered last written, after
    /// the fleet loop did. See ADR-110.
    fn spawn(
        self,
        intake: &Intake,
        handle: &mut FleetServerHandle,
    ) -> Option<tokio::task::JoinHandle<()>> {
        handle.signal_map = Arc::clone(&self.map);
        let ledger = match intake {
            Intake::Ledger(ledger) => watch::channel(Some(ledger.clone())).1,
            Intake::Connecting(opened) => opened.clone(),
            Intake::Volatile | Intake::Unavailable => return None,
        };
        let links = KeeperLinks {
            ledger,
            map: self.map,
            comms: Arc::clone(&handle.comms),
            commands: handle.commands.clone(),
        };
        Some(keeper::spawn(self.feed?, links))
    }
}

/// What the robot actors note past the tick goes to the ledger: their counters
/// and link drops from now on, and what the signal map is kept from once the
/// loop runs.
fn spawn_robot_records(
    intake: &Intake,
    runtime: &mut FleetRuntime,
) -> Result<SignalWiring, Box<dyn std::error::Error + Send + Sync>> {
    spawn_counters_copy(intake, runtime);
    spawn_link_drops(intake, runtime);
    let feed = runtime.take_signal_notes_rx();
    Ok(SignalWiring {
        map: Arc::new(SignalMap::new(signal_settings()?, runtime.layout_told())),
        feed: feed.map(|(notes, lost)| SignalFeed { notes, lost }),
    })
}

/// Settings an administrator saved (offline threshold, retention) and the
/// emergency stop latch apply once the ledger is reached, so a standby that
/// takes over runs with them.
fn spawn_settings_restore(
    intake: &Intake,
    handle: &FleetServerHandle,
    retention: Option<&std::sync::Arc<probe_fleet_server::retention_config::RetentionConfig>>,
) {
    probe_fleet_server::fleet_settings::spawn_restore(
        intake,
        std::sync::Arc::clone(&handle.comms),
        std::sync::Arc::clone(&handle.sw_update),
        std::sync::Arc::clone(&handle.drive_stall),
        std::sync::Arc::clone(&handle.layout_rollout),
        std::sync::Arc::clone(&handle.clock_tolerance),
        retention.cloned(),
    );
    probe_fleet_server::estop_latch::spawn_keeper(
        intake,
        std::sync::Arc::clone(&handle.estop_latch),
    );
}

/// For a ledger reached after boot: restore through the running tick loop,
/// then open intake and say so.
fn spawn_late_restore(
    late: LateLedger,
    handle: &FleetServerHandle,
    host: &QueuedHost,
    epoch: Uuid,
) {
    let (commands, host) = (handle.commands.clone(), host.clone());
    let comms = std::sync::Arc::clone(&handle.comms);
    tokio::spawn(async move {
        let target = late.target;
        if let Some(restored) =
            ledger_restore::restore_then_open(late.connected, late.open, commands, host, epoch)
                .await
        {
            println!(
                "order ledger: PostgreSQL at {target} (schema `ledger`, migrations applied) — \
                 restart recovery: {restored} (robots reclaim within {}s) — order intake OPEN",
                comms.restart_claim_secs()
            );
        }
    });
}

/// What an intake without a ledger does, for the banner.
const REFUSING: &str = "new orders are refused (UNAVAILABLE) so the upstream keeps and resends \
     them; robot control continues. FLEET_LEDGER=off accepts orders without a ledger \
     (development only)";

/// How many days a finished order stays in the ledger
/// (`FLEET_LEDGER_RETENTION_DAYS`, default 90). Zero, negative or unparsable
/// refuses to start: a site that asked for a period must get that period.
fn ledger_retention_days(raw: Option<&str>) -> Result<u32, String> {
    let Some(raw) = raw else {
        return Ok(ledger::DEFAULT_RETENTION_DAYS);
    };
    match raw.trim().parse::<u32>() {
        Ok(days) if days > 0 => Ok(days),
        _ => Err(format!(
            "FLEET_LEDGER_RETENTION_DAYS must be a whole number of days, at least 1, got `{raw}`"
        )),
    }
}

/// How order intake stands with the ledger (ADR-077), announced in the banner.
///
/// `FLEET_LEDGER=off` is the only way to accept orders without one; otherwise
/// a missing or unreachable ledger refuses intake rather than accepting orders
/// it cannot keep.
///
/// `leased` is the ledger a fleet of a redundant pair already holds its lease on,
/// with the beat its lease holder watches: `runtime`'s loop keeps it.
async fn order_intake(
    leased: Option<(Ledger, LoopBeat)>,
    runtime: &mut FleetRuntime,
) -> Result<(Intake, Option<LateLedger>), Box<dyn std::error::Error + Send + Sync>> {
    let retention_days =
        ledger_retention_days(std::env::var("FLEET_LEDGER_RETENTION_DAYS").ok().as_deref())?;
    let retention = runtime.order_retention_config();
    retention.set_host_days(retention_days);
    if let Some((ledger, beat)) = leased {
        runtime.set_loop_beat(beat);
        announce_retention(&retention);
        return Ok((Intake::Ledger(ledger.with_retention(retention)), None));
    }
    match std::env::var("FLEET_LEDGER").ok().as_deref() {
        None => {}
        Some(v) if v.eq_ignore_ascii_case("off") => {
            eprintln!(
                "order ledger: OFF (FLEET_LEDGER=off) — !!! VOLATILE INTAKE: accepted orders \
                 live in memory only and are lost on restart; development and tests only !!!"
            );
            return Ok((Intake::Volatile, None));
        }
        Some(v) => return Err(format!("FLEET_LEDGER=`{v}`: only `off` is recognised").into()),
    }
    Ok(open_ledger(retention).await)
}

/// The banner line for how long finished orders are kept, before the ledger was
/// asked for a period saved from the console.
fn announce_retention(retention: &OrderRetentionConfig) {
    println!(
        "order ledger: finished orders kept {} days (FLEET_LEDGER_RETENTION_DAYS), unless the \
         ledger holds a period saved from the console",
        retention.days()
    );
}

/// Order intake: the gRPC `OrderService` writes to the ledger and pushes into
/// the returned queue, and the tick takes the orders in. Always wired: an
/// upstream that cannot reach us is different from a fleet that cannot receive.
/// With a ledger, the tick's reports reach the queue only once the ledger holds
/// them, through the returned outbox.
fn wire_order_host(
    runtime: &mut FleetRuntime,
    intake: &Intake,
) -> (QueuedHost, Option<ledger_outbox::OutboxHandle>) {
    let order_host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let wired = match intake {
        Intake::Ledger(ledger) => Some(ledger_outbox::spawn(ledger, order_host.clone())),
        Intake::Connecting(ledger) => Some(ledger_outbox::spawn_when_connected(
            ledger.clone(),
            order_host.clone(),
        )),
        Intake::Volatile | Intake::Unavailable => None,
    };
    if let Some((host, outbox)) = wired {
        runtime.set_host(Box::new(host));
        (order_host, Some(outbox))
    } else {
        runtime.set_host(Box::new(order_host.clone()));
        (order_host, None)
    }
}

/// Exit code of a fleet that lost its active lease: its agent starts it again,
/// and it comes back as the standby. The fleet's manifest lists it in
/// `respawn_exit_codes` (ADR-048 Am.4), or losses count toward a crash loop.
const EXIT_LEASE_LOST: i32 = 3;

/// Exit code of a paired fleet whose own loop stopped beating: a fault, so the
/// agent counts it towards repeated deaths, unlike [`EXIT_LEASE_LOST`].
const EXIT_LOOP_STALLED: i32 = 4;

/// The witness a replicated pair holds its lease at (`FLEET_HA_DB=replicated`),
/// set once this run stands by: the shutdown sequence lets the lease go there.
static WITNESS: std::sync::OnceLock<Witness> = std::sync::OnceLock::new();

/// A replicated pair's replication guard (`FLEET_SYNC_STANDBY_NAMES`): the lease
/// keeper drives it, or [`replication::keep_in_step`] in a fleet that holds no lease,
/// and the fleet loop raises its alarm once it runs.
static SYNC_GUARD: std::sync::OnceLock<SyncGuard> = std::sync::OnceLock::new();

fn sync_guard() -> &'static SyncGuard {
    SYNC_GUARD.get_or_init(|| {
        SyncGuard::from_env_value(std::env::var(replication::ENV_SYNC_NAMES).ok().as_deref())
    })
}

/// Where a replicated pair's active fleet takes the witness's notices from its
/// renewals to the fleet loop's alarms and back.
static NOTICES: std::sync::OnceLock<witness::NoticeDesk> = std::sync::OnceLock::new();

/// Whether this run promoted its database when it took a replicated pair's lease,
/// once that is settled; every renewal from then on says so, and the witness
/// settles the lease on the first.
static PROMOTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// The witness of a replicated pair: `FLEET_PAIR_ID` at Solution's fleet-signal
/// surface (`FLEET_SOLUTION_SIGNAL_ADDR`).
fn witness_from_env(terms: LeaseTerms) -> Result<Witness, String> {
    let pair = std::env::var(witness::ENV_PAIR_ID).map_err(|_| {
        format!(
            "{}=replicated needs {}",
            witness::ENV_HA_DB,
            witness::ENV_PAIR_ID
        )
    })?;
    let pair = Uuid::parse_str(pair.trim())
        .map_err(|e| format!("{} `{pair}`: {e}", witness::ENV_PAIR_ID))?;
    let addr = std::env::var("FLEET_SOLUTION_SIGNAL_ADDR").map_err(|_| {
        format!(
            "{}=replicated needs FLEET_SOLUTION_SIGNAL_ADDR: Solution holds the pair's lease",
            witness::ENV_HA_DB
        )
    })?;
    Ok(Witness::new(addr, pair, ledger::host_name(), terms.ttl))
}

/// One of a redundant pair (`FLEET_HA=external` or `builtin`): answer
/// `GET /status` and the agent's lower axis as the standby until this run takes
/// the ledger's active lease, then keep the lease in the background — renewed
/// only while the fleet loop beats — and exit the moment it is lost.
/// A stop asked for while standing by ends the process at once: it holds no
/// lease and has begun no run.
///
/// Returns the ledger the lease is held on — the pair cannot run without one —
/// and the beat the fleet loop must keep, or `None` for a single fleet, and the
/// run's one stop request, already fed by the OS signals: a stop asked for later
/// in the boot runs the sequence once it is wired.
async fn stand_by(
    auth: Arc<WsAuth>,
    epoch: Uuid,
) -> Result<(Option<(Ledger, LoopBeat)>, ShutdownRequest), Box<dyn std::error::Error + Send + Sync>>
{
    let shutdown = ShutdownRequest::default();
    spawn_os_signal(shutdown.clone());
    let Some(settings) = lease::boot_settings()? else {
        return Ok((None, shutdown));
    };
    let mode = settings.ha.as_str();
    let http_addr = bind_addr(
        "FLEET_HTTP_ADDR",
        std::env::var("FLEET_HTTP_ADDR").ok().as_deref(),
        WS_ADDR,
    )?;
    let terms = LeaseTerms::for_ttl(Duration::from_secs(settings.lease_ttl_secs.into()));
    if std::env::var("FLEET_LEDGER").is_ok_and(|v| v.eq_ignore_ascii_case("off")) {
        return Err(format!(
            "FLEET_HA={mode} needs the order ledger: FLEET_LEDGER=off holds no lease"
        )
        .into());
    }
    let url = std::env::var("FLEET_LEDGER_DATABASE_URL").map_err(|_| {
        format!(
            "FLEET_HA={mode} needs FLEET_LEDGER_DATABASE_URL: the active lease lives in the ledger"
        )
    })?;
    let witness = match settings.ha_db {
        HaDb::Shared => None,
        HaDb::Replicated => Some(WITNESS.get_or_init(|| {
            witness_from_env(terms).unwrap_or_else(|e| {
                eprintln!("fleet: {e}");
                std::process::exit(1)
            })
        })),
    };
    let transport = probe_tls::server_transport()?;
    let (votes, peers) = match witness {
        Some(witness) => {
            sync_guard();
            let (votes, peers) = spawn_pair_surface(witness, terms, &transport)?;
            (Some(votes), peers)
        }
        None => (None, None),
    };
    let standby = watch::channel(RunState {
        phase: BootPhase::Standby,
        ..RunState::default()
    });
    let phase = standby.1.clone();
    // Both surfaces bind before the wait begins: a standby that cannot answer
    // them would wait unwatched while the agent took it for dead.
    let listener = tokio::net::TcpListener::bind(http_addr)
        .await
        .map_err(|e| format!("fleet: standby status cannot bind {http_addr}: {e}"))?;
    let status = tokio::spawn(async move {
        if let Err(e) =
            probe_fleet_server::serve::serve_standby_status(listener, auth, epoch, transport, phase)
                .await
        {
            eprintln!("fleet: standby status on {http_addr} is not served: {e}");
        }
    });
    // The agent confirms an install and a running program through `Alive`; a
    // standby that did not answer would be rolled back or taken for hung.
    let lower_axis = spawn_lower_axis(peer_addr()?, standby.1, shutdown.clone())?;
    println!(
        "fleet: STANDBY (FLEET_HA={mode}) — waiting for the active lease in the ledger at {}; \
         only GET /status and the agent's lower axis answer",
        ledger::describe_url(&url)
    );
    let (ledger, held) = tokio::select! {
        taken = take_lease(&url, epoch, terms, &standby.0, witness, votes.as_ref()) => taken,
        _ = shutdown.requested() => {
            println!("fleet: standby stopped on request — it held no lease");
            std::process::exit(0);
        }
    };
    if let Some(votes) = &votes {
        votes.set_active();
    }
    let active = become_active(&url, ledger, epoch, held, terms, witness, peers).await?;
    // The full surfaces bind the same addresses next.
    status.abort();
    lower_axis.abort();
    let _ = status.await;
    let _ = lower_axis.await;
    Ok((Some(active), shutdown))
}

/// From the lease `held` on, keep it in the background and make `ledger` this
/// run's: the ledger to serve on, fenced by the lease when the pair shares it,
/// and the beat the fleet loop must keep.
///
/// The lease is kept from the moment it is held: a promotion and a migration
/// take as long as they take, and a lease left to run out meanwhile would end
/// this run before it serves, and every run after it at the same migration.
async fn become_active(
    url: &str,
    ledger: Ledger,
    epoch: Uuid,
    held: lease::HeldLease,
    terms: LeaseTerms,
    witness: Option<&'static Witness>,
    peers: Option<Peers>,
) -> Result<(Ledger, LoopBeat), String> {
    let generation = held.generation;
    println!(
        "fleet: took the lease (generation {generation}); it is kept while the ledger is made \
         ready"
    );
    // Its own connections: with the standby lost, commits hold the ledger's pool
    // until the keeper lets them go, and a renewal waiting on that pool would
    // outlast the guard.
    let keeper = match Ledger::reach(url).await {
        Ok(keeper) => keeper,
        Err(e) => {
            // The other fleet need not wait out a lease nobody keeps.
            let _ = ledger.release_lease(epoch).await;
            if let Some(witness) = witness {
                let _ = witness.release(epoch).await;
            }
            return Err(format!(
                "fleet: the lease keeper cannot reach the ledger: {e}"
            ));
        }
    };
    let beat = spawn_lease_keeper(keeper, epoch, held, terms, witness, peers);
    ready_ledger(&ledger, epoch, witness).await;
    println!(
        "fleet: ACTIVE — holds the lease (generation {generation}); it lasts {}s and is renewed \
         every {}s (FLEET_LEASE_TTL_SECS)",
        terms.ttl.as_secs(),
        terms.renew_every.as_secs()
    );
    // A pair on one ledger: its lease row fences what this run acknowledges.
    let ledger = if witness.is_none() {
        ledger.fenced_by(epoch)
    } else {
        ledger
    };
    Ok((ledger, beat))
}

/// Keep `held` for run `epoch` in the background — at `witness` with `peers`
/// for a replicated pair, in `keeper` otherwise — renewed only while the loop
/// beats, and exit the moment it is lost. Returns the beat the loop must keep.
fn spawn_lease_keeper(
    keeper: Ledger,
    epoch: Uuid,
    held: lease::HeldLease,
    terms: LeaseTerms,
    witness: Option<&'static Witness>,
    peers: Option<Peers>,
) -> LoopBeat {
    let beat = LoopBeat::default();
    let watched = beat.clone();
    tokio::spawn(async move {
        let lost = match witness {
            Some(witness) => {
                witness::keep_witness_lease(
                    witness::PairKeeping {
                        witness,
                        peers: peers.as_ref(),
                        guard: SYNC_GUARD.get(),
                        promoted: &PROMOTED,
                        notices: Some(NOTICES.get_or_init(witness::NoticeDesk::default)),
                    },
                    &keeper,
                    epoch,
                    held,
                    terms,
                    &watched,
                )
                .await
            }
            None => lease::keep_lease(&keeper, epoch, held, terms, &watched).await,
        };
        eprintln!(
            "fleet: LOST THE ACTIVE LEASE ({lost:?}) — exiting so that this fleet stops driving \
             robots; started again, it comes back as the standby"
        );
        std::process::exit(if lost == LeaseLost::LoopStalled {
            EXIT_LOOP_STALLED
        } else {
            EXIT_LEASE_LOST
        });
    });
    beat
}

/// Make the ledger this run took the lease on its own: a replicated pair's
/// fleet promotes its database and empties a synchronous list naming no
/// attached standby, then the ledger is migrated — a standby never changes the
/// schema under the active fleet. The lease is kept meanwhile, however long
/// this takes.
async fn ready_ledger(ledger: &Ledger, epoch: Uuid, witness: Option<&Witness>) {
    if let Some(witness) = witness {
        let promoted = match ledger.promote_if_standby().await {
            Ok(promoted) => promoted,
            Err(e) => {
                eprintln!(
                    "fleet: took the lease but could not promote the ledger ({e}); letting it go"
                );
                let _ = witness.release(epoch).await;
                std::process::exit(1);
            }
        };
        if promoted {
            println!("fleet: promoted this host's ledger database to primary");
        }
        // Before anything commits: a list naming a standby that is not there
        // would hold every commit, the migration's and the record's, forever.
        if let Some(guard) = SYNC_GUARD.get()
            && let Err(e) = guard.release_if_alone(ledger).await
        {
            eprintln!(
                "fleet: took the lease but could not release the synchronous standby list ({e}); \
                 letting it go"
            );
            let _ = witness.release(epoch).await;
            std::process::exit(1);
        }
        let _ = PROMOTED.set(promoted);
    }
    if let Err(e) = ledger.migrate().await {
        eprintln!("fleet: took the lease but could not migrate the ledger ({e}); letting it go");
        let _ = ledger.release_lease(epoch).await;
        if let Some(witness) = witness {
            let _ = witness.release(epoch).await;
        }
        std::process::exit(1);
    }
}

/// Reach the ledger at `url` without migrating it and wait there until this
/// run holds the lease — in the ledger, or at `witness` for a replicated pair.
/// `status` shows a standby too old to read the ledger, or one that cannot take
/// over on its own.
async fn take_lease(
    url: &str,
    epoch: Uuid,
    terms: LeaseTerms,
    status: &watch::Sender<RunState>,
    witness: Option<&Witness>,
    votes: Option<&PairVotes>,
) -> (Ledger, lease::HeldLease) {
    let ledger = connect_until_reached(url).await;
    let held = if let Some(witness) = witness {
        take_from_witness(&ledger, witness, epoch, terms, status, votes).await
    } else {
        lease::wait_for_lease(
            &ledger,
            epoch,
            &ledger::host_name(),
            terms,
            |event| match event {
                lease::StandbyEvent::Holder(Some(h)) if !h.released => println!(
                    "fleet: standby — host {} holds the lease (generation {})",
                    h.host, h.generation
                ),
                lease::StandbyEvent::Holder(Some(h)) => {
                    println!("fleet: standby — host {} let the lease go", h.host);
                }
                lease::StandbyEvent::Holder(None) => {}
                lease::StandbyEvent::Compat(ledger::Compat::TooOld { needs, reads }) => {
                    eprintln!(
                        "fleet: STANDBY CANNOT TAKE OVER — the ledger needs a fleet with migration \
                     {needs}, this one reads up to {reads}; install the version the active fleet \
                     runs (standby_incompatible)"
                    );
                    status.send_modify(|s| s.phase = BootPhase::StandbyIncompatible);
                }
                lease::StandbyEvent::Compat(ledger::Compat::Readable) => {
                    status.send_modify(|s| s.phase = BootPhase::Standby);
                }
                lease::StandbyEvent::LedgerReadOnly => {
                    eprintln!(
                        "fleet: STANDBY CANNOT TAKE OVER — the lease is free and the ledger at \
                         its address takes no write (a replica, or read-only); open that \
                         database, or set both fleets of the pair to one database layout \
                         (standby_manual)"
                    );
                    status.send_modify(|s| s.phase = BootPhase::StandbyManual);
                }
                lease::StandbyEvent::LedgerTooOld => {
                    tell_ledger_too_old();
                    status.send_modify(|s| s.phase = BootPhase::StandbyIncompatible);
                }
            },
        )
        .await
    };
    (ledger, held)
}

/// Wait at `witness` for the lease, asking only while this build can read the
/// ledger it would run on — a newer active fleet may have migrated the primary,
/// and the migration streams here — and, with `votes`, only once the other
/// fleet has been silent for a lease and did not last call this host's
/// database behind. `status` shows a standby that cannot take over on its own.
async fn take_from_witness(
    ledger: &Ledger,
    witness: &Witness,
    epoch: Uuid,
    terms: LeaseTerms,
    status: &watch::Sender<RunState>,
    votes: Option<&PairVotes>,
) -> lease::HeldLease {
    let mut said = None;
    let manual = pair::StandbyWatch::default();
    let manual = &manual;
    let show = move |phase: BootPhase| {
        status.send_if_modified(|s| {
            let changed = s.phase != phase;
            s.phase = phase;
            changed
        });
    };
    witness::wait_for_witness_lease(
        witness,
        epoch,
        terms,
        move || {
            // Judged and marked as one step: from a silence judged quiet on, the
            // other fleet's beat gets no vote while this one claims.
            let standing = votes.map(|v| v.begin_claim(tokio::time::Instant::now(), terms.ttl));
            if standing != said {
                tell_standing(standing.as_ref());
                said.clone_from(&standing);
            }
            let phase = manual.phase(standing.as_ref());
            let quiet = standing.is_none_or(|s| s == pair::Standing::Quiet);
            async move {
                let readable = match ledger.compat().await {
            Ok(ledger::Compat::Readable) => {
                show(phase);
                true
            }
            Ok(ledger::Compat::TooOld { needs, reads }) => {
                if status.send_if_modified(|s| {
                    let changed = s.phase != BootPhase::StandbyIncompatible;
                    s.phase = BootPhase::StandbyIncompatible;
                    changed
                }) {
                    eprintln!(
                        "fleet: STANDBY CANNOT TAKE OVER — the ledger needs a fleet with migration \
                         {needs}, this one reads up to {reads}; install the version the active \
                         fleet runs (standby_incompatible)"
                    );
                }
                false
            }
            Err(e) => {
                if ledger::schema_too_old(&e)
                    && status.send_if_modified(|s| {
                        let changed = s.phase != BootPhase::StandbyIncompatible;
                        s.phase = BootPhase::StandbyIncompatible;
                        changed
                    })
                {
                    tell_ledger_too_old();
                }
                false
            }
            };
                if !readable && let Some(votes) = votes {
                    votes.end_claim();
                }
                readable && quiet
            }
        },
        || witness::own_db(ledger, false),
        || votes.is_some_and(PairVotes::unheard),
        |reason, detail| {
            if let Some(phase) = manual.refused(reason) {
                show(phase);
            }
            tell_refusal(reason, detail);
        },
    )
    .await
}

/// The error line for a ledger whose schema is older than the lease statements
/// of this build can run on.
fn tell_ledger_too_old() {
    eprintln!(
        "fleet: STANDBY CANNOT TAKE OVER — the ledger's schema is too old for this build to \
         take the lease; open that ledger once with a build that has migrated it, then start \
         this one (standby_incompatible)"
    );
}

/// The log line for the witness refusing this standby's claim for `reason`.
fn tell_refusal(reason: &str, detail: &str) {
    match reason {
        "held" => println!("fleet: standby — host {detail} holds the lease"),
        "standby_behind" => eprintln!(
            "fleet: STANDBY CANNOT TAKE OVER ON ITS OWN — the active fleet last reported this \
             host's database behind, so a failover could lose commits; a person promotes it"
        ),
        "standby_unconfirmed" => eprintln!(
            "fleet: STANDBY CANNOT TAKE OVER ON ITS OWN — it started again and has not heard \
             the active fleet since, so it cannot know whether its database fell behind; a \
             person promotes it"
        ),
        "waiting_for_main" => println!(
            "fleet: standby — the pair starts on its main host; this backup takes the first \
             lease only if the main stays silent"
        ),
        "lease_length_differs" => eprintln!(
            "fleet: STANDBY CANNOT TAKE OVER — its FLEET_LEASE_TTL_SECS differs from the \
             active fleet's; the two fleets of a pair must run one lease length"
        ),
        "other_host_set_differently" => eprintln!(
            "fleet: STANDBY CANNOT TAKE OVER — the pair's saved settings have not reached the \
             other host, or it was given others: its fleet may be driving the robots on a lease \
             of its own; install them on the other host too"
        ),
        "unknown_pair" => eprintln!(
            "fleet: STANDBY CANNOT TAKE OVER — Solution knows no pair by this fleet's \
             FLEET_PAIR_ID; save the pair's settings and install them on both hosts"
        ),
        "unreachable" => eprintln!("fleet: standby — the witness is not reached ({detail})"),
        other => eprintln!("fleet: standby — the witness refused the lease ({other})"),
    }
}

/// Reach the ledger at `url`, retrying until it answers. A ledger nobody has
/// migrated yet is migrated here: there is no active fleet under it.
async fn connect_until_reached(url: &str) -> Ledger {
    let mut delay = Duration::from_secs(1);
    let mut said = false;
    loop {
        let reached = match Ledger::reach(url).await {
            Ok(ledger) => match ledger.is_blank().await {
                Ok(false) => Ok(ledger),
                Ok(true) => ledger
                    .migrate()
                    .await
                    .map(|()| ledger)
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            },
            Err(e) => Err(e.to_string()),
        };
        match reached {
            Ok(ledger) => return ledger,
            Err(e) => {
                if !said {
                    eprintln!("fleet: standby — the ledger is not reached yet ({e}); retrying");
                    said = true;
                }
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(30));
            }
        }
    }
}

/// The synchronous list this fleet settles though it holds no lease: that of a database
/// kept for a pair whose automatic failover is off, looked after from here on, or of one
/// that was kept for a pair. `None` for any other fleet.
fn leaseless_list(url: &str) -> Option<LeaselessList<'static>> {
    let of = |name: &str| std::env::var(name).ok();
    let db = without_a_lease(
        of(lease::ENV_HA).as_deref(),
        of(witness::ENV_HA_DB).as_deref(),
        of(witness::ENV_PAIR_ID).as_deref(),
    )?;
    let guard = sync_guard();
    if db == LeaselessDb::OfThePair {
        println!(
            "fleet: one of a pair with automatic failover off — this host's database is kept in \
             step with its standby on the other host"
        );
        let url = url.to_owned();
        tokio::spawn(async move { replication::keep_in_step(guard, &url).await });
    }
    Some(LeaselessList { guard, db })
}

/// Open the order ledger named by `FLEET_LEDGER_DATABASE_URL` (ADR-077).
///
/// Unset, unreachable or unmigratable is a loud banner, not a startup error:
/// robot control does not depend on the ledger. Unset stays unavailable; an
/// unreachable ledger is retried in the background, and once it answers the
/// unfinished orders are restored and intake opens (the returned [`LateLedger`]).
/// The ops-history database (`FLEET_HISTORY_DATABASE_URL`) defaults to the same
/// instance and is only announced here.
async fn open_ledger(retention: Arc<OrderRetentionConfig>) -> (Intake, Option<LateLedger>) {
    let Ok(url) = std::env::var("FLEET_LEDGER_DATABASE_URL") else {
        eprintln!("order ledger: UNAVAILABLE (FLEET_LEDGER_DATABASE_URL unset) — {REFUSING}");
        return (Intake::Unavailable, None);
    };
    let target = ledger::describe_url(&url);
    announce_retention(&retention);
    let list = leaseless_list(&url);
    let opened = match Ledger::connect_in_step(&url, list).await {
        Ok(ledger) => {
            println!("order ledger: PostgreSQL at {target} (schema `ledger`, migrations applied)");
            (Intake::Ledger(ledger.with_retention(retention)), None)
        }
        Err(e) => {
            eprintln!(
                "order ledger: UNAVAILABLE at {target} ({e}) — {REFUSING}; retrying in the background"
            );
            let (open, gate) = watch::channel(None);
            let late = LateLedger {
                connected: ledger::connect_in_background_retaining(url.clone(), retention, list),
                open,
                target,
            };
            (Intake::Connecting(gate), Some(late))
        }
    };
    let history = std::env::var("FLEET_HISTORY_DATABASE_URL").ok();
    println!(
        "ops-history database: {} (FLEET_HISTORY_DATABASE_URL{})",
        ledger::describe_url(history.as_deref().unwrap_or(&url)),
        if history.is_some() {
            ""
        } else {
            " unset, same as the ledger"
        }
    );
    opened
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
        reason = "unreachable: a one-task DAG with no dependencies cannot form a cycle."
    )]
    let dag = TaskDag::new(vec![Task::new("navigate").with_target(node)])
        .expect("a single task cannot form a cycle");
    Mission::new(MissionSpec::new(format!("demo-patrol-{node}")), dag)
}

/// Keep exactly one patrol mission in flight. Whenever the fleet has no active
/// mission, submit a navigate mission to the next node in the cycle. Runs until the
/// command channel closes (shutdown).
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

/// Demo patrol (`DEMO_PATROL`): only meaningful on top of a world; without a
/// graph there is nothing to route through.
fn spawn_demo_patrol(has_world: bool, handle: &FleetServerHandle) {
    let Ok(spec) = std::env::var("DEMO_PATROL") else {
        return;
    };
    let nodes: Vec<String> = spec
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if !has_world || nodes.is_empty() {
        eprintln!("DEMO_PATROL ignored: needs WORLD_IR_PATH and at least one node id");
    } else {
        println!("patrol: cycling {nodes:?}");
        tokio::spawn(patrol_loop(handle.commands.clone(), nodes));
    }
}

/// The Redis event stream when `REDIS_URL` is set (ADR-003 layer 2); otherwise the
/// in-process WebSocket fanout is the only consumer and rewind windows have no live
/// tail. The tick loop publishes events and rewind frames to it and the ledger
/// relay the order events; it holds only the **open segment's tail**, and sealed
/// history is read from MCAP segments (ADR-042).
fn event_stream(retention: Duration) -> Option<Arc<dyn EventStream>> {
    let Ok(url) = std::env::var("REDIS_URL") else {
        println!("REDIS_URL unset; in-process WebSocket fanout only");
        return None;
    };
    match RedisEventStream::connect(&url, EVENT_STREAM_KEY, retention) {
        Ok(stream) => {
            println!(
                "event stream: Redis at {url} (key `{EVENT_STREAM_KEY}`, kept across restarts, \
                 entries trimmed after {}s)",
                retention.as_secs()
            );
            Some(Arc::new(stream))
        }
        Err(e) => {
            eprintln!("REDIS_URL set but connect failed ({e}); in-process fanout only");
            None
        }
    }
}

/// `fmt::init()` alone falls back to ERROR when `RUST_LOG` is unset, which hides
/// the "listening WITHOUT TLS" warning and the certificate expiry warnings on a
/// default start. A warning nobody sees is not a warning, so default to info like
/// the Solution Server. The first thing it says is whether the fleet's client
/// certificate names the fleet role, which every surface it calls asks for.
fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    probe_tls::check_client_role(probe_tls::ROLE_FLEET);
}

/// Build the boot world — installed later on the same path a world delivered
/// by `InitFleet` takes (ADR-039) — and say what it holds.
fn boot_world(model: &WorldModel) -> WorldInstall {
    // Ports are in the banner because nothing else would show them missing:
    // only a real run shows an unwired world, as orders naming a port coming
    // back `DestinationUnavailable`.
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
    world_install(model, None, BOOT_WORLD_MAP)
}

/// How long a boot waits for its solution's handover before it raises an alarm
/// (or, with a boot world, goes on with it).
const DEFAULT_HANDOVER_DEADLINE_SECS: u64 = 30;

/// Fleet → Solution: forward update-ready and release signals, wired only when
/// `FLEET_SOLUTION_SIGNAL_ADDR` names a Solution (otherwise they drop). A fleet
/// with a Solution waits for its handover at every boot.
///
/// A fleet running alone installs `boot_world` at once. One with a Solution
/// holds it until the handover deadline passes: the world the handover brings
/// is the one work restored from the last run was routed on, and a boot world
/// already in would take its place for robots and routes until that work ended.
fn wire_solution(
    mut runtime: FleetRuntime,
    boot_world: Option<WorldInstall>,
) -> Result<FleetRuntime, Box<dyn std::error::Error + Send + Sync>> {
    let Some(tx) = spawn_signal_forwarder() else {
        if let Some(boot) = boot_world {
            runtime.install_world(boot);
        }
        return Ok(runtime);
    };
    let mut runtime = runtime.with_signal_sink(tx);
    let deadline_s = env_positive_u64(
        "FLEET_HANDOVER_DEADLINE_SECS",
        DEFAULT_HANDOVER_DEADLINE_SECS,
        "seconds",
    )?;
    let then = if boot_world.is_some() {
        "the boot world"
    } else {
        "alarm"
    };
    runtime.await_handover(Duration::from_secs(deadline_s), boot_world);
    println!(
        "boot: waiting for the solution's handover, {then} after {deadline_s} s \
         (FLEET_HANDOVER_DEADLINE_SECS)"
    );
    Ok(runtime)
}

/// Env naming Solution's fleet-signal endpoint. Absent = no Solution wired, so
/// update-ready signals are dropped (a fleet can run alone).
const ENV_SOLUTION_SIGNAL_ADDR: &str = "FLEET_SOLUTION_SIGNAL_ADDR";

/// Spawn the task that drains the fleet's signals and reports each to Solution.
/// Returns the sender to hand the runtime, or `None` when no Solution address is
/// set. Best-effort: a failed report is logged, never fatal, because the direction
/// is a report, not a gate.
///
/// Each report is bounded ([`SIGNAL_CALL_TIMEOUT`]), so a Solution that takes a
/// call and never answers delays the signals behind it rather than stopping them.
/// What queued meanwhile is sent with each hold said once
/// ([`FleetSignal::coalesce`]).
fn spawn_signal_forwarder()
-> Option<tokio::sync::mpsc::UnboundedSender<probe_fleet_server::runtime::FleetSignal>> {
    use probe_fleet_server::runtime::FleetSignal;

    let addr = std::env::var(ENV_SOLUTION_SIGNAL_ADDR).ok()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let report_addr = addr.clone();
    tokio::spawn(async move {
        while let Some(first) = rx.recv().await {
            let mut waiting = vec![first];
            while let Ok(more) = rx.try_recv() {
                waiting.push(more);
            }
            for signal in FleetSignal::coalesce(waiting) {
                forward(&report_addr, signal).await;
            }
        }
    });
    println!("fleet→solution signal: reporting to {addr} (FLEET_SOLUTION_SIGNAL_ADDR)");
    Some(tx)
}

/// Report one signal to Solution, logging a failure.
async fn forward(report_addr: &str, signal: probe_fleet_server::runtime::FleetSignal) {
    use probe_fleet_server::runtime::FleetSignal;

    match signal {
        FleetSignal::UpdateReady(signal) => {
            if let Err(e) = report_ready(report_addr, &signal).await {
                tracing::warn!(
                    robot = %signal.robot_id,
                    error = %e,
                    "could not report an update-ready signal to Solution"
                );
            }
        }
        FleetSignal::Released { solution_id } => {
            if let Err(e) = report_released(report_addr, &solution_id).await {
                // Solution asks again while the solution is `Stopping`,
                // so a lost report only delays the `Stopped`.
                tracing::warn!(
                    solution = %solution_id,
                    error = %e,
                    "could not report a released solution to Solution"
                );
            }
        }
    }
}

/// How long reaching Solution's signal endpoint may take.
const SIGNAL_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// How long one signal call to Solution may take once connected.
const SIGNAL_CALL_TIMEOUT: Duration = Duration::from_secs(10);

/// Run one signal report whole within [`SIGNAL_CONNECT_TIMEOUT`] +
/// [`SIGNAL_CALL_TIMEOUT`]. The channel's own timeout ends when the response
/// headers arrive; a unary call still reads the message and the trailers after
/// them, which a Solution that stalls there would hold for good.
async fn within_signal_bound<T>(
    report: impl std::future::Future<Output = Result<T, Box<dyn std::error::Error + Send + Sync>>>,
) -> Result<T, Box<dyn std::error::Error + Send + Sync>> {
    let bound = SIGNAL_CONNECT_TIMEOUT + SIGNAL_CALL_TIMEOUT;
    tokio::time::timeout(bound, report)
        .await
        .map_err(|_| format!("Solution did not answer within {bound:?}"))?
}

/// A channel to Solution's signal endpoint whose connecting and calls are both
/// bounded.
async fn signal_channel(
    addr: &str,
) -> Result<tonic::transport::Channel, Box<dyn std::error::Error + Send + Sync>> {
    Ok(probe_tls::grpc::connect(
        &probe_tls::grpc::endpoint_for(addr)?
            .connect_timeout(SIGNAL_CONNECT_TIMEOUT)
            .timeout(SIGNAL_CALL_TIMEOUT),
    )
    .await?)
}

/// Tell Solution the fleet has let a stopping solution go.
async fn report_released(
    addr: &str,
    solution_id: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use probe_proto::fleetsignal::FleetReleasedRequest;
    use probe_proto::fleetsignal::fleet_signal_service_client::FleetSignalServiceClient;

    let resp = within_signal_bound(async {
        let channel = signal_channel(addr).await?;
        let mut client = FleetSignalServiceClient::new(channel);
        Ok(client
            .fleet_released(FleetReleasedRequest {
                envelope: None,
                solution_id: solution_id.to_owned(),
            })
            .await?
            .into_inner())
    })
    .await?;
    if !resp.accepted {
        tracing::warn!(solution = %solution_id, "Solution did not take the release");
    }
    Ok(())
}

/// Report one update-ready signal to Solution's `FleetSignalService`. Connects
/// per call: the rate is a robot parking, not a stream. The scheme follows the
/// environment's TLS material (`endpoint_for`): mTLS when the certificates are
/// present, plaintext when they are not.
async fn report_ready(
    addr: &str,
    signal: &probe_fleet_server::fleet_core::UpdateReadySignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use probe_proto::fleetsignal::RobotReadyForUpdateRequest;
    use probe_proto::fleetsignal::fleet_signal_service_client::FleetSignalServiceClient;

    let resp = within_signal_bound(async {
        let channel = signal_channel(addr).await?;
        let mut client = FleetSignalServiceClient::new(channel);
        Ok(client
            .robot_ready_for_update(RobotReadyForUpdateRequest {
                // The hold's ticket: the same on every repeat, a fresh id per send.
                envelope: Some(probe_proto::common::MessageEnvelope {
                    message_id: Uuid::new_v4().to_string(),
                    correlation_id: signal.hold_ticket.to_string(),
                    producer: "fleet".to_owned(),
                    ..Default::default()
                }),
                robot_id: signal.robot_id.to_string(),
                release_id: signal.release_id.clone(),
            })
            .await?
            .into_inner())
    })
    .await?;
    if !resp.accepted {
        tracing::warn!(
            robot = %signal.robot_id,
            reason = %resp.reason,
            "Solution refused an update-ready signal"
        );
    }
    Ok(())
}

/// Seconds the shutdown sequence may take when no one waiting named a grace.
const DEFAULT_SHUTDOWN_DEADLINE_SECS: u64 = 20;

/// Taken off an asker's grace so the run record is written before it kills.
const SHUTDOWN_MARGIN: Duration = Duration::from_secs(2);

/// How long the process waits, once the shutdown sequence is done, for what the
/// signal map gathered last to be written: inside [`SHUTDOWN_MARGIN`].
const SIGNAL_MAP_WAIT: Duration = Duration::from_secs(1);

/// The OS asks the process to stop: Ctrl-C everywhere, SIGTERM on Unix, Ctrl-Break
/// and console close on Windows. A second signal ends the process at once.
fn spawn_os_signal(shutdown: ShutdownRequest) {
    tokio::spawn(async move {
        os_stop_signal().await;
        if shutdown.request(None) {
            tracing::info!("fleet: stop signal — running the shutdown sequence");
        }
        os_stop_signal().await;
        tracing::warn!("fleet: second stop signal — ending without the shutdown sequence");
        std::process::exit(130);
    });
}

#[cfg(unix)]
async fn os_stop_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let Ok(mut terminate) = signal(SignalKind::terminate()) else {
        let _ = tokio::signal::ctrl_c().await;
        return;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}

#[cfg(windows)]
async fn os_stop_signal() {
    use tokio::signal::windows::{ctrl_break, ctrl_close};
    let (Ok(mut brk), Ok(mut close)) = (ctrl_break(), ctrl_close()) else {
        let _ = tokio::signal::ctrl_c().await;
        return;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = brk.recv() => {}
        _ = close.recv() => {}
    }
}

/// `FLEET_PEER_ADDR`: loopback only — the agent's lower axis has no
/// authentication and can stop the fleet.
fn peer_addr() -> Result<std::net::SocketAddr, String> {
    let addr = bind_addr(
        "FLEET_PEER_ADDR",
        std::env::var("FLEET_PEER_ADDR").ok().as_deref(),
        managed::DEFAULT_PEER_ADDR,
    )?;
    if !addr.ip().is_loopback() {
        return Err(format!(
            "FLEET_PEER_ADDR `{addr}` must be a loopback address — the agent's lower axis has \
             no authentication and can stop the fleet"
        ));
    }
    Ok(addr)
}

/// What the standby hears from the other fleet of its pair, said once per change.
fn tell_standing(standing: Option<&pair::Standing>) {
    match standing {
        Some(pair::Standing::HearsActive {
            host,
            lease_differs: true,
        }) => eprintln!(
            "fleet: STANDBY CANNOT TAKE OVER — the active fleet on {host} runs on another \
             FLEET_LEASE_TTL_SECS; the two fleets of a pair must run one lease length"
        ),
        Some(pair::Standing::HearsActive { host, .. }) => {
            println!("fleet: standby — hears the active fleet on {host}; it has this fleet's vote");
        }
        Some(pair::Standing::Behind { host }) => eprintln!(
            "fleet: STANDBY CANNOT TAKE OVER ON ITS OWN — the active fleet on {host} last called \
             this host's database behind, so a failover could lose commits; a person promotes it"
        ),
        Some(pair::Standing::Quiet) => {
            println!(
                "fleet: standby — the other fleet has been silent for a lease; asking the witness"
            );
        }
        Some(pair::Standing::Listening) | None => {}
    }
}

/// A replicated pair's beat surface (`FLEET_PAIR_ADDR`): open from the standby
/// stage and kept after this run takes the lease, when it refuses the other
/// fleet's beat. Returns the votes it hears and the other fleet to beat
/// (`FLEET_PAIR_PEERS`) — without one the witness alone keeps the lease, and
/// the active fleet stops whenever Solution does not answer.
fn spawn_pair_surface(
    witness: &Witness,
    terms: LeaseTerms,
    transport: &probe_tls::ServerTransport,
) -> Result<(PairVotes, Option<Peers>), String> {
    let addr = bind_addr(
        pair::ENV_PAIR_ADDR,
        std::env::var(pair::ENV_PAIR_ADDR).ok().as_deref(),
        pair::DEFAULT_PAIR_ADDR,
    )?;
    let mut builder = tonic::transport::Server::builder();
    if let probe_tls::ServerTransport::Tls(material) = transport {
        let Some(ca) = &material.client_ca_pem else {
            return Err(format!(
                "{} `{addr}` takes the other fleet's vote, so it must require client \
                 certificates — set {}",
                pair::ENV_PAIR_ADDR,
                probe_tls::ENV_CLIENT_CA
            ));
        };
        let tls = tonic::transport::ServerTlsConfig::new()
            .identity(tonic::transport::Identity::from_pem(
                &material.cert_pem,
                &material.key_pem,
            ))
            .client_ca_root(tonic::transport::Certificate::from_pem(ca.clone()));
        builder = builder
            .tls_config(tls)
            .map_err(|e| format!("{}: {e}", pair::ENV_PAIR_ADDR))?;
    }
    let incoming = tonic::transport::server::TcpIncoming::bind(addr)
        .map_err(|e| format!("fleet: the pair's beat cannot bind {addr}: {e}"))?
        .with_nodelay(Some(true));
    let host = ledger::host_name();
    let votes = PairVotes::new(witness.pair_id(), host.clone());
    let service = PairService(votes.clone());
    tokio::spawn(async move {
        let served = builder
            .add_service(tonic::service::interceptor::InterceptedService::new(
                probe_proto::fleetsignal::fleet_pair_service_server::FleetPairServiceServer::new(
                    service,
                ),
                probe_tls::caller::admit(probe_tls::caller::Callers::Fleet),
            ))
            .serve_with_incoming(incoming)
            .await;
        if let Err(e) = served {
            tracing::error!("fleet: the pair's beat on {addr} stopped: {e}");
        }
    });
    let addrs = Peers::addrs_from_env_value(std::env::var(pair::ENV_PAIR_PEERS).ok().as_deref());
    let scheme = transport.http_scheme();
    let peers = if addrs.is_empty() {
        eprintln!(
            "fleet: {} is not set — the witness alone keeps the lease, and the active fleet \
             stops whenever Solution does not answer",
            pair::ENV_PAIR_PEERS
        );
        None
    } else {
        println!(
            "fleet: pair beat on {scheme}://{addr}; beats the other fleet at {}",
            addrs.join(", ")
        );
        Some(Peers::new(addrs, witness.pair_id(), host, terms.ttl))
    };
    Ok((votes, peers))
}

/// The agent's lower axis (ADR-048): safety, health, `Alive` and the optional
/// graceful stop. Bound before it returns: the agent judges installs and hangs
/// by `Alive`, so an address already taken stops the start instead of leaving
/// the fleet unanswerable.
fn spawn_lower_axis(
    addr: std::net::SocketAddr,
    status: watch::Receiver<RunState>,
    shutdown: ShutdownRequest,
) -> Result<tokio::task::JoinHandle<()>, String> {
    let incoming = tonic::transport::server::TcpIncoming::bind(addr)
        .map_err(|e| format!("fleet: the agent's lower axis cannot bind {addr}: {e}"))?
        .with_nodelay(Some(true));
    let package = std::env::var("FLEET_PACKAGE_NAME")
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| managed::DEFAULT_PACKAGE_NAME.to_owned());
    println!("agent lower axis on http://{addr} as `{package}` (FLEET_PEER_ADDR)");
    let surface = ManagedSurface::new(package, status, shutdown);
    Ok(tokio::spawn(async move {
        let served = tonic::transport::Server::builder()
            .add_service(
                probe_proto::managedsw::managed_software_service_server::ManagedSoftwareServiceServer::new(surface),
            )
            .serve_with_incoming(incoming)
            .await;
        if let Err(e) = served {
            tracing::error!("fleet: the agent's lower axis on {addr} stopped: {e}");
        }
    }))
}

/// The shutdown sequence, run once when asked: the loop closes
/// intake and hands the ledger what it held, then the run record is ended clean.
/// Past the deadline it ends anyway and the next boot reports an unclean stop.
/// The receiver fires when the process may exit.
fn spawn_shutdown_sequence(
    shutdown: ShutdownRequest,
    handle: FleetServerHandle,
    intake: Intake,
    epoch: Uuid,
    default_deadline: Duration,
    signal_keeper: Option<tokio::task::JoinHandle<()>>,
) -> oneshot::Receiver<()> {
    let (done, finished) = oneshot::channel();
    tokio::spawn(async move {
        let grace = shutdown.requested().await;
        let deadline = grace.map_or(default_deadline, |g| {
            g.saturating_sub(SHUTDOWN_MARGIN)
                .max(Duration::from_secs(1))
        });
        tracing::info!(
            deadline_secs = deadline.as_secs(),
            "fleet: shutdown sequence"
        );
        let sequence = async {
            if !handle.close().await {
                return false;
            }
            match intake.current() {
                Intake::Ledger(ledger) => match ledger.end_run(epoch).await {
                    Ok(()) => {
                        // The standby of a pair need not wait out the lease; a
                        // single fleet holds none, so nothing changes for it.
                        if let Err(e) = ledger.release_lease(epoch).await {
                            tracing::warn!("fleet: the active lease was not released: {e}");
                        }
                        if let Some(witness) = WITNESS.get()
                            && let Err(e) = witness.release(epoch).await
                        {
                            tracing::warn!("fleet: the witness did not take the release: {e}");
                        }
                        true
                    }
                    Err(e) => {
                        tracing::warn!("fleet: the run record was not ended: {e}");
                        false
                    }
                },
                // Nothing to record in; a ledger still out of reach cannot take it.
                Intake::Volatile | Intake::Unavailable => true,
                Intake::Connecting(_) => false,
            }
        };
        match tokio::time::timeout(deadline, sequence).await {
            Ok(true) => tracing::info!("fleet: stopped cleanly"),
            Ok(false) => tracing::warn!("fleet: stopped; the run record keeps it as unclean"),
            Err(_) => tracing::warn!(
                "fleet: the shutdown sequence passed its deadline — ending anyway; the next \
                 boot reports an unclean stop"
            ),
        }
        // After the lease is let go: the standby does not wait for a statistic.
        if let Some(keeper) = signal_keeper
            && tokio::time::timeout(SIGNAL_MAP_WAIT, keeper).await.is_err()
        {
            tracing::warn!("fleet: the signal map gathered last was not written in time");
        }
        let _ = done.send(());
    });
    finished
}

/// Copies committed order events from the ledger into the event stream, and
/// returns how far behind it is for `/status`.
fn spawn_ledger_copy(
    intake: &Intake,
    event_stream: Option<&Arc<dyn EventStream>>,
    retention: Duration,
) -> Option<Arc<ledger_stream::StreamLag>> {
    let lag = ledger_stream::spawn_for(intake, Arc::clone(event_stream?), retention)?;
    println!("event stream: order events are copied from the ledger once committed");
    Some(lag)
}

/// The two ways into the shutdown sequence — an OS signal and the agent's
/// `RequestStop` — and the sequence itself; the receiver fires when the process
/// may exit.
fn wire_shutdown(
    handle: &FleetServerHandle,
    intake: &Intake,
    epoch: Uuid,
    shutdown: ShutdownRequest,
    signal_keeper: Option<tokio::task::JoinHandle<()>>,
) -> Result<oneshot::Receiver<()>, Box<dyn std::error::Error + Send + Sync>> {
    let shutdown_deadline = env_positive_u64(
        "FLEET_SHUTDOWN_DEADLINE_SECS",
        DEFAULT_SHUTDOWN_DEADLINE_SECS,
        "seconds",
    )?;
    drop(spawn_lower_axis(
        peer_addr()?,
        handle.status.clone(),
        shutdown.clone(),
    )?);
    Ok(spawn_shutdown_sequence(
        shutdown,
        handle.clone(),
        intake.clone(),
        epoch,
        Duration::from_secs(shutdown_deadline),
        signal_keeper,
    ))
}

/// Intake guard sized to the site (ADR-043): the default fits the demo, but at
/// 300 robots a fixed 200 is a guard smaller than the fleet it guards, and
/// ordinary load would be refused as `QueueOverflow`. It is in the banner for the
/// same reason ports are: a mis-sized guard is invisible until the upstream starts
/// hearing refusals.
fn wire_max_live_orders(
    runtime: &mut FleetRuntime,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if std::env::var_os("FLEET_MAX_LIVE_ORDERS").is_none() {
        println!(
            "order intake: up to twice the robots, at least {} live orders \
             (FLEET_MAX_LIVE_ORDERS unset){}",
            probe_fleet_server::DEFAULT_MAX_LIVE_ORDERS,
            guard_saved(runtime)
        );
        return Ok(());
    }
    let max_live_orders = env_positive_u64(
        "FLEET_MAX_LIVE_ORDERS",
        probe_fleet_server::DEFAULT_MAX_LIVE_ORDERS as u64,
        "orders",
    )?;
    runtime.set_max_live_orders(usize::try_from(max_live_orders).unwrap_or(usize::MAX));
    println!(
        "order intake: up to {max_live_orders} live orders (FLEET_MAX_LIVE_ORDERS){}",
        guard_saved(runtime)
    );
    Ok(())
}

/// The banner's note that a guard saved from the console replaces the host's.
fn guard_saved(runtime: &FleetRuntime) -> String {
    let config = runtime.intake_config();
    if !config.is_saved() {
        return String::new();
    }
    config.chosen().map_or_else(
        || " — replaced by twice the robots, saved from the console".to_owned(),
        |orders| format!(" — replaced by {orders}, saved from the console"),
    )
}

/// Times the fleet loop's phases into the file `FLEET_TICK_REPORT` names, when
/// it names one; otherwise nothing is timed.
fn wire_tick_report(runtime: &mut FleetRuntime) {
    let Some(path) = tick_times::path_from_env() else {
        return;
    };
    let times = Arc::new(TickTimes::new(Duration::from_millis(
        probe_fleet_server::DEFAULT_TICK_DT_MS,
    )));
    runtime.set_tick_times(Arc::clone(&times));
    println!(
        "tick report: every {:?} to {} ({})",
        tick_times::PERIOD,
        path.display(),
        tick_times::ENV
    );
    // Detached: it writes for the life of the process.
    drop(tick_times::spawn(path, times));
}

/// The fleet loop's options the environment sets, read once the ledger has
/// restored the work: the live-order guard, the tick report, the off-graph
/// judgement and the drive times.
fn wire_runtime_options(
    runtime: &mut FleetRuntime,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    wire_max_live_orders(runtime)?;
    wire_tick_report(runtime);
    wire_off_graph(runtime)?;
    wire_drive_times(runtime)
}

/// Another fleet alive on this one's ledger is raised, whether or not this one is of a
/// pair; and the fleet that drives in a replicated pair raises its alarms: while it runs
/// unprotected, and for what the witness records about the pair's databases.
fn spawn_pair_alarms(intake: &Intake, handle: &FleetServerHandle, epoch: Uuid) {
    spawn_other_run_alarm(intake, handle, epoch);
    if let Some(guard) = SYNC_GUARD.get() {
        replication::spawn_protection_alarms(
            guard.watch(),
            handle.commands.clone(),
            ledger::host_name(),
        );
    }
    if let Some(desk) = NOTICES.get() {
        replication::spawn_notice_alarms(desk, handle.commands.clone());
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    init_tracing();
    // A host task the witness has this host's agent run; it never serves.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("db-rejoin") {
        std::process::exit(probe_fleet_server::rejoin::cli(&args).await);
    }
    reject_retired_settings()?;

    // Resolved before anything is spawned: an unauthenticated fanout must not be
    // reachable even for the moment it takes to notice the misconfiguration.
    let auth = Arc::new(ws_auth()?);

    // One per boot: the run record's key, the lease holder and the `fleet-epoch`
    // an upstream sees.
    let epoch = Uuid::new_v4();

    // Standby comes before anything that reaches robots, orders or Solution: the
    // broker, the adapters and the listeners start only once the lease is held.
    let (leased, shutdown) = stand_by(Arc::clone(&auth), epoch).await?;

    let world = load_world()?;

    // The planner is replaced with one on the world's graph when a world is
    // installed, at boot or by `InitFleet`.
    let mut runtime = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    );
    wire_new_place_wait(&mut runtime)?;
    let boot = world.as_ref().map(boot_world);
    // In-process stub robots, none unless `FLEET_STUB_ROBOTS` asks for them.
    wire_stub_robots(&mut runtime, world.as_ref())?;

    // Conduit MQTT robots (ADR-053): out-of-process robots that reach the fleet
    // through the embedded broker. Off unless `CONDUIT_MQTT_LISTEN` names a broker to
    // embed.
    let (conduit, files) = wire_robot_links(&mut runtime).await?;

    // Before the restore, so the claim window of restored work starts at the
    // handover.
    let mut runtime = wire_solution(runtime, boot)?;

    let (intake, late_ledger) = order_intake(leased, &mut runtime).await?;
    let (order_host, outbox) = wire_order_host(&mut runtime, &intake);
    let last_solution = restore_from_ledger(&mut runtime, &intake, &order_host, epoch).await?;
    spawn_retention_sweep(&intake, &order_host);
    let signal = spawn_robot_records(&intake, &mut runtime)?;

    wire_runtime_options(&mut runtime)?;

    reject_retired_rewind_window()?;
    let segment_secs = env_positive_u64(
        "REWIND_SEGMENT_SECS",
        DEFAULT_REWIND_SEGMENT_SECS,
        "seconds",
    )?;
    let stream_retention = stream_retention(segment_secs)?;
    let event_stream = event_stream(stream_retention);
    let live_since_wall_ms = live_since(event_stream.as_deref()).await;
    let stream_lag = spawn_ledger_copy(&intake, event_stream.as_ref(), stream_retention);
    let (recorder, rewind_dir, retention) = rewind_recorder(segment_secs)?;
    let ops_index = ops_history_index(rewind_dir.as_deref(), retention.as_ref());
    let first_segment_seq = recorder.as_ref().map_or(0, RecorderHandle::first_seq);

    let mut handle = spawn_fleet_loop(
        runtime,
        Duration::from_millis(probe_fleet_server::DEFAULT_TICK_DT_MS),
        event_stream.clone(),
        recorder,
        ops_index,
        outbox,
    );
    if let Some(connector) = conduit {
        handle = handle.with_connector(connector);
    }
    handle = handle.with_stream_lag(stream_lag);
    let signal_keeper = signal.spawn(&intake, &mut handle);
    spawn_pair_alarms(&intake, &handle, epoch);
    spawn_settings_restore(&intake, &handle, retention.as_ref());
    if let Some(late) = late_ledger {
        spawn_late_restore(late, &handle, &order_host, epoch);
    }

    spawn_handover(&handle, &intake, epoch, last_solution);
    spawn_demo_patrol(world.is_some(), &handle);

    let finished = wire_shutdown(&handle, &intake, epoch, shutdown, signal_keeper)?;

    // Resolve the transport before announcing the addresses: the banner is what
    // an operator copies, and a hard-coded `ws://` on a TLS build sends them to
    // a port that will not talk to them.
    let transport = probe_tls::server_transport()?;
    let grpc_addr = bind_addr(
        "FLEET_GRPC_ADDR",
        std::env::var("FLEET_GRPC_ADDR").ok().as_deref(),
        GRPC_ADDR,
    )?;
    require_client_auth(grpc_addr, &transport)?;
    let http_addr = bind_addr(
        "FLEET_HTTP_ADDR",
        std::env::var("FLEET_HTTP_ADDR").ok().as_deref(),
        WS_ADDR,
    )?;
    println!(
        "fleet gRPC on {}://{grpc_addr} | WebSocket on {}://{http_addr}/ws (JWT required)",
        transport.http_scheme(),
        transport.ws_scheme()
    );
    let serving = serve(
        &handle,
        grpc_addr,
        http_addr,
        auth,
        replay_sources(
            event_stream,
            live_since_wall_ms,
            rewind_dir,
            first_segment_seq,
            retention,
        ),
        probe_fleet_server::serve::OrderIntake {
            queue: order_host,
            intake,
            epoch,
        },
        transport,
    );
    // The listeners are not drained: a WebSocket client would hold the process
    // open. Once the sequence is done, the process ends. Every listener serves
    // until it fails, so the join ends on the first failure.
    tokio::select! {
        served = futures_util::future::try_join(serving, files) => served.map(drop),
        _ = finished => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    /// How long the orders are kept is set beside the recording's retention, and has nothing
    /// to do with whether this host can record.
    #[test]
    fn a_fleet_that_cannot_record_still_has_its_retention() {
        let taken = std::env::temp_dir().join(format!("probe-rec-{}", uuid::Uuid::new_v4()));
        std::fs::write(&taken, "").unwrap();
        let (recorder, dir, retention) = super::record_into(taken.clone(), 300, (30, 24));
        std::fs::remove_file(taken).unwrap();
        assert!(recorder.is_none() && dir.is_none());
        let retention = retention.expect("the settings stand");
        assert_eq!(retention.ops_history_days(), 30);
    }

    /// A Solution that takes the call and never answers holds a signal report
    /// only as long as the call's timeout, not the forwarder for good.
    #[tokio::test]
    async fn a_signal_report_to_a_mute_solution_ends() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let taken = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        });
        let signal = probe_fleet_server::fleet_core::UpdateReadySignal {
            robot_id: uuid::Uuid::new_v4(),
            release_id: "rel-1".to_owned(),
            hold_ticket: uuid::Uuid::new_v4(),
        };

        let bound = super::SIGNAL_CONNECT_TIMEOUT + super::SIGNAL_CALL_TIMEOUT;
        let ended = tokio::time::timeout(bound, super::report_ready(&addr, &signal)).await;

        assert!(matches!(ended, Ok(Err(_))), "the report gives up in time");
        taken.abort();
    }

    /// A Solution that sends the gRPC response headers and then stalls: with
    /// `message`, one framed message goes before the stall and the trailers
    /// never come. Returns its address.
    async fn solution_stalling_after_headers(message: Option<Vec<u8>>) -> String {
        use axum::body::{Body, Bytes};
        use futures_util::StreamExt as _;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let app = axum::Router::new().fallback(move || {
            let first = message
                .clone()
                .map(|m| Ok::<_, std::io::Error>(Bytes::from(m)));
            async move {
                let body = futures_util::stream::iter(first).chain(futures_util::stream::pending());
                axum::response::Response::builder()
                    .header("content-type", "application/grpc")
                    .body(Body::from_stream(body))
                    .unwrap()
            }
        });
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        addr
    }

    /// `accepted: true`, framed: no compression, four length bytes, then field
    /// 1 as a varint.
    const ACCEPTED: [u8; 7] = [0, 0, 0, 0, 2, 0x08, 0x01];

    /// The whole call is bounded, not only the wait for the headers: a Solution
    /// that stalls after them, with or without a message, ends the report.
    #[tokio::test]
    async fn a_signal_report_to_a_solution_stalling_after_its_headers_ends() {
        let bound = super::SIGNAL_CONNECT_TIMEOUT + super::SIGNAL_CALL_TIMEOUT;
        let signal = probe_fleet_server::fleet_core::UpdateReadySignal {
            robot_id: uuid::Uuid::new_v4(),
            release_id: "rel-1".to_owned(),
            hold_ticket: uuid::Uuid::new_v4(),
        };
        for message in [None, Some(ACCEPTED.to_vec())] {
            let addr = solution_stalling_after_headers(message.clone()).await;
            let ready = tokio::time::timeout(
                bound + std::time::Duration::from_secs(1),
                super::report_ready(&addr, &signal),
            )
            .await;
            assert!(matches!(ready, Ok(Err(_))), "ready, message {message:?}");
            let released = tokio::time::timeout(
                bound + std::time::Duration::from_secs(1),
                super::report_released(&addr, "s-1"),
            )
            .await;
            assert!(
                matches!(released, Ok(Err(_))),
                "released, message {message:?}"
            );
        }
    }

    #[test]
    fn the_handover_names_the_install_the_agent_passed() {
        let id = uuid::Uuid::new_v4();
        let named = super::asker(None, Some(&format!(" {id} ")));
        assert_eq!(named.sw_instance_id, Some(id));
        assert_eq!(named.pair_id, None);
        assert_eq!(super::asker(None, Some("not-an-id")).sw_instance_id, None);
        assert_eq!(super::asker(None, None).sw_instance_id, None);
    }

    use super::broker_dial_addr;
    use std::net::SocketAddr;

    fn dial(listen: &str) -> SocketAddr {
        broker_dial_addr(listen.parse().expect("socket address"))
    }

    #[test]
    fn a_broker_bound_to_one_interface_is_dialed_there() {
        assert_eq!(
            dial("192.168.10.5:1883"),
            "192.168.10.5:1883".parse().unwrap()
        );
        assert_eq!(dial("[fd00::5]:1883"), "[fd00::5]:1883".parse().unwrap());
        assert_eq!(dial("127.0.0.1:1883"), "127.0.0.1:1883".parse().unwrap());
    }

    #[test]
    fn an_unspecified_bind_is_dialed_on_loopback_of_its_family() {
        assert_eq!(dial("0.0.0.0:1883"), "127.0.0.1:1883".parse().unwrap());
        assert_eq!(dial("[::]:1883"), "[::1]:1883".parse().unwrap());
    }

    /// The agent judges installs and hangs by the lower axis's `Alive`: a
    /// fleet that could not bind it must not start as if it had.
    #[tokio::test]
    async fn a_lower_axis_address_already_taken_stops_the_start() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = taken.local_addr().expect("local address");
        let err = super::spawn_lower_axis(
            addr,
            tokio::sync::watch::channel(super::RunState::default()).1,
            super::ShutdownRequest::default(),
        )
        .expect_err("the address is taken");
        assert!(err.contains(&addr.to_string()), "{err}");
    }

    /// Robots would dial whoever holds the port and never reach the fleet's hub.
    #[test]
    fn a_broker_address_already_taken_stops_the_start() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = taken.local_addr().expect("local address");
        let Err(err) = super::start_broker(addr, None) else {
            panic!("the address is taken");
        };
        assert!(err.contains(&addr.to_string()), "{err}");
    }

    /// The check that the address is free must not keep rumqttd from binding it.
    #[test]
    fn a_broker_on_a_free_address_comes_up() {
        let addr = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("local address");
        if let Err(err) = super::start_broker(addr, None) {
            panic!("{err}");
        }
        assert!(
            std::net::TcpListener::bind(addr).is_err(),
            "rumqttd holds the port"
        );
    }

    mod reject_retired_persist_path {
        use super::super::reject_retired_persist_path;

        #[test]
        fn a_set_path_refuses_to_start_and_names_the_ledger() {
            let err = reject_retired_persist_path(Some("C:/probe/fleet-recovery.sqlite"))
                .expect_err("retired");
            assert!(err.contains("FLEET_PERSIST_PATH"), "{err}");
            assert!(err.contains("FLEET_LEDGER_DATABASE_URL"), "{err}");
        }

        #[test]
        fn unset_starts() {
            assert!(reject_retired_persist_path(None).is_ok());
        }
    }

    mod reject_retired_policy_env {
        use super::super::reject_retired_policy_env;

        #[test]
        fn a_set_variable_refuses_to_start_and_names_the_policy_key() {
            let err =
                reject_retired_policy_env("FLEET_STOP_UNSTARTED", "stop.unstarted", Some("hold"))
                    .expect_err("retired");
            assert!(err.contains("FLEET_STOP_UNSTARTED"), "{err}");
            assert!(err.contains("stop.unstarted"), "{err}");
        }

        #[test]
        fn unset_starts() {
            assert!(
                reject_retired_policy_env("FLEET_RESTART_QUARANTINE", "restart.quarantine", None)
                    .is_ok()
            );
        }
    }

    mod ledger_retention_days {
        use super::super::ledger_retention_days;

        #[test]
        fn unset_keeps_ninety_days() {
            assert_eq!(ledger_retention_days(None), Ok(90));
        }

        #[test]
        fn a_site_sets_its_own_period() {
            assert_eq!(ledger_retention_days(Some("365")), Ok(365));
        }

        #[test]
        fn zero_negative_or_garbage_refuses_to_start() {
            for raw in ["0", "-1", "ninety", "", "1.5"] {
                let err = ledger_retention_days(Some(raw)).expect_err(raw);
                assert!(err.contains("FLEET_LEDGER_RETENTION_DAYS"), "{err}");
            }
        }
    }

    mod bind_addr {
        use super::super::{GRPC_ADDR, bind_addr};

        #[test]
        fn unset_keeps_the_loopback_default() {
            assert_eq!(
                bind_addr("FLEET_GRPC_ADDR", None, GRPC_ADDR).unwrap(),
                "127.0.0.1:21061".parse().unwrap()
            );
        }

        #[test]
        fn a_set_value_overrides_the_default() {
            assert_eq!(
                bind_addr("FLEET_HTTP_ADDR", Some("0.0.0.0:8081"), GRPC_ADDR).unwrap(),
                "0.0.0.0:8081".parse().unwrap()
            );
        }

        #[test]
        fn a_broken_value_names_the_variable() {
            let err = bind_addr("FLEET_GRPC_ADDR", Some("fleet:21061"), GRPC_ADDR).unwrap_err();
            assert!(err.contains("FLEET_GRPC_ADDR `fleet:21061`"), "{err}");
        }
    }

    mod require_client_auth {
        use super::super::require_client_auth;

        fn tls(client_ca: bool) -> probe_tls::ServerTransport {
            probe_tls::ServerTransport::Tls(Box::new(probe_tls::ServerTlsMaterial {
                cert_pem: b"cert".to_vec(),
                key_pem: b"key".to_vec(),
                client_ca_pem: client_ca.then(|| b"ca".to_vec()),
            }))
        }

        #[test]
        fn a_network_bind_without_a_client_ca_refuses_to_start() {
            for addr in ["0.0.0.0:21061", "192.168.10.5:21061", "[::]:21061"] {
                let err = require_client_auth(addr.parse().unwrap(), &tls(false))
                    .expect_err("anonymous callers from the network");
                assert!(err.contains(probe_tls::ENV_CLIENT_CA), "{err}");
            }
        }

        #[test]
        fn loopback_or_mutual_tls_starts() {
            assert!(require_client_auth("127.0.0.1:21061".parse().unwrap(), &tls(false)).is_ok());
            assert!(require_client_auth("[::1]:21061".parse().unwrap(), &tls(false)).is_ok());
            assert!(require_client_auth("0.0.0.0:21061".parse().unwrap(), &tls(true)).is_ok());
        }
    }

    mod files_base_url {
        use super::super::files_base_url;

        #[test]
        fn a_bound_address_is_its_own_url_unless_one_is_set() {
            let listen = "10.0.0.5:8443".parse().unwrap();
            assert_eq!(
                files_base_url(listen, None, "https").unwrap(),
                "https://10.0.0.5:8443"
            );
            assert_eq!(
                files_base_url("[fd00::5]:8443".parse().unwrap(), None, "https").unwrap(),
                "https://[fd00::5]:8443"
            );
            assert_eq!(
                files_base_url(listen, Some("https://fleet-a.site:8443/"), "https").unwrap(),
                "https://fleet-a.site:8443"
            );
        }

        #[test]
        fn an_unspecified_bind_needs_the_url_robots_reach() {
            for listen in ["0.0.0.0:8443", "[::]:8443"] {
                let err = files_base_url(listen.parse().unwrap(), None, "https").unwrap_err();
                assert!(err.contains("CONDUIT_FILES_URL"), "{err}");
                let err = files_base_url(listen.parse().unwrap(), Some(" "), "https").unwrap_err();
                assert!(err.contains("CONDUIT_FILES_URL"), "blank = unset: {err}");
            }
        }

        #[test]
        fn a_url_in_another_scheme_than_the_listener_speaks_is_refused() {
            let listen = "10.0.0.5:8443".parse().unwrap();
            let err = files_base_url(listen, Some("http://fleet-a:8443"), "https").unwrap_err();
            assert!(err.contains("https://"), "{err}");
        }
    }

    mod broker_tls {
        use super::super::broker_tls;
        use std::path::PathBuf;

        /// Three readable files under a directory unique to `test`; the broker
        /// decision only reads them, it does not parse them.
        fn material(test: &str) -> (PathBuf, PathBuf, PathBuf) {
            let dir = std::env::temp_dir()
                .join(format!("fleet-broker-tls-{}-{test}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("temp dir");
            let file = |name: &str| {
                let path = dir.join(name);
                std::fs::write(&path, b"pem").expect("temp file");
                path
            };
            (file("server.crt"), file("server.key"), file("ca.crt"))
        }

        #[test]
        fn full_material_serves_mutual_tls() {
            let (cert, key, ca) = material("full");
            let tls = broker_tls(Some(cert), Some(key), Some(ca.clone()))
                .expect("full material starts")
                .expect("TLS on");
            let rumqttd::TlsConfig::Rustls { capath, .. } = tls else {
                panic!("rustls config expected");
            };
            assert_eq!(capath, Some(ca.to_string_lossy().into_owned()));
        }

        #[test]
        fn cert_and_key_without_client_ca_refuse_to_start() {
            let (cert, key, _) = material("no-ca");
            let err = broker_tls(Some(cert), Some(key), None).expect_err("no mTLS, no start");
            assert!(err.contains(probe_tls::ENV_CLIENT_CA), "{err}");
        }

        #[test]
        fn a_cert_without_its_key_refuses_to_start() {
            let (cert, _, ca) = material("no-key");
            let err = broker_tls(Some(cert), None, Some(ca)).expect_err("half a pair");
            assert!(err.contains(probe_tls::ENV_KEY), "{err}");
        }

        #[test]
        fn a_client_ca_alone_refuses_to_start() {
            let (_, _, ca) = material("ca-only");
            let err = broker_tls(None, None, Some(ca)).expect_err("half a configuration");
            assert!(err.contains(probe_tls::ENV_CLIENT_CA), "{err}");
        }

        #[cfg(not(feature = "insecure-plaintext"))]
        #[test]
        fn no_material_refuses_to_start_in_a_tls_build() {
            let err = broker_tls(None, None, None).expect_err("TLS build has no plaintext");
            assert!(err.contains(probe_tls::ENV_CERT), "{err}");
        }

        #[cfg(feature = "insecure-plaintext")]
        #[test]
        fn no_material_is_plaintext_in_an_insecure_plaintext_build() {
            assert!(
                broker_tls(None, None, None)
                    .expect("plaintext allowed")
                    .is_none()
            );
        }
    }
}

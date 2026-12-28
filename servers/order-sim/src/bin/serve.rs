//! Order Simulation server runner.
//!
//! Publishes orders to the Fleet's gRPC `OrderService` (`proto/order.proto`) as each
//! rule comes due. It is a separate process on purpose: an upstream system that lives
//! outside our address space is what makes the integration path (clock skew,
//! ordering, duplicates, reconnection) testable at all — folding it in would make the
//! stand-in less like the MES it stands for.
//!
//! The console's read surface (`GET /state`, `src/http.rs`) shows what we sent and
//! what the fleet says became of it; without the second half the reconciliation view
//! could only ever show one side. The fleet pushes that half (`StreamOrderStatus`),
//! so there is no polling pass: a state that comes and goes is still a frame.
//!
//! ```text
//! ORDER_SIM_SCHEDULE=deploy/examples/demo-order-schedule.json \
//! JWT_SECRET=<same as Solution> FLEET_GRPC_URL=http://127.0.0.1:21061 \
//! cargo run -p probe-order-sim-server --features serve,dev-schedule --bin order-sim-serve
//! ```
//!
//! Without `dev-schedule` the simulator comes up **waiting**: a solution starting
//! in simulation mode pushes the scenario in and that is what sets it running
//! (ADR-070). Booting is not starting.
//!
//! | Env | Default | Meaning |
//! |-----|---------|---------|
//! | `ORDER_SIM_SCHEDULE` | *(unset)* | Schedule file — **`dev-schedule` builds only** (ADR-070). The scenario's home is the Solution DB via `SyncSimulation`; a shipped binary refuses this variable rather than ignoring it |
//! | `JWT_SECRET` | *(required)* | Shared HS256 secret — same value as Solution/Fleet |
//! | `FLEET_GRPC_URL` | `http://127.0.0.1:21061` | Fleet `OrderService` endpoint — a redundant pair's two separated by commas; whichever answers is the fleet |
//! | `ORDER_SIM_HTTP_ADDR` | `0.0.0.0:21071` | Where the console reads `/state` |
//! | `ORDER_SIM_GRPC_ADDR` | `0.0.0.0:21081` | Where the Solution pushes `SyncSimulation` (ADR-043) |
//! | `ORDER_SIM_PEER_ADDR` | `127.0.0.1:21091` | Where the host's agent asks "safe to stop?" (ADR-048 §5) — loopback and plaintext by design |
//! | `ORDER_SIM_SEED` | `1` | Fallback RNG seed (BR-004) — a synced scenario carries its own |
//! | `ORDER_SIM_RATE` | `1.0` | Fallback speed multiplier — `10` runs a 10-min cycle in 1 min |
//! | `ORDER_SIM_CANCEL_RATE` | `0.0` | Fallback share of publications withdrawn on purpose (ADR-034) |
//! | `ORDER_SIM_START` | `one-period-out` | When each rule fires first, for a schedule file and for a synced scenario that does not say — `spread` draws it evenly over the rule's first period, so rules slower than the run still fire in it |

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use probe_order_sim_server::diversion::{
    CancelRefusal, CancelRefusalReason, ChangeAnswer, ChangeRequest, DestinationRefusal,
};
use probe_order_sim_server::http::{
    Control, ControlOutcome, OrderWithdrawer, RunControl, SharedRuntime, SnapshotSource,
    TokenVerifier, WithdrawFailure,
};
use probe_order_sim_server::{
    CancelInjector, CancelKind, ConfigSource, DueOrder, EndReason, FirstFiring, Journal,
    OrderProgress, Outcome, PayloadEvidence, PayloadGrounds, PayloadIdentity, PayloadIdentityState,
    PayloadLocation, Publication, RejectionReason, Schedule, ScheduleSet, ScheduleStep,
    SimSnapshot, StatusUpdate, SyncDecision, sync_decision,
};
use probe_proto::common::MessageEnvelope;
use probe_proto::order::order_service_client::OrderServiceClient;
use probe_proto::order::{
    CancelKind as ProtoCancelKind, CancelOrderRequest, CancelRefusal as ProtoCancelRefusal,
    CancelRefusalReason as ProtoCancelRefusalReason, ChangeOrderDestinationRequest,
    DestinationRefusal as ProtoDestinationRefusal, EndReason as ProtoEndReason,
    GetOrderStatusRequest, OrderPriority, OrderState, OrderStatus as ProtoOrderStatus,
    OrderStep as ProtoOrderStep, PayloadEvidence as ProtoPayloadEvidence,
    PayloadIdentity as ProtoPayloadIdentity, PayloadIdentityState as ProtoIdentityState,
    PayloadLocation as ProtoPayloadLocation, PayloadPlace as ProtoPayloadPlace,
    RejectionReason as ProtoRejectionReason, StepKind as ProtoStepKind, StreamOrderStatusRequest,
    SubmitOrderRequest,
};
use probe_proto::ordersim::order_sim_sync_service_server::{
    OrderSimSyncService, OrderSimSyncServiceServer,
};
use probe_proto::ordersim::{
    FirstFiring as ProtoFirstFiring, SimulationSnapshot, SyncSimulationRequest,
    SyncSimulationResponse,
};

// All defaults sit below every OS's dynamic/ephemeral range — Linux 32768–60999,
// Windows/macOS 49152–65535 — so no source-port steal or WinNAT/Hyper-V exclusion
// can break the bind (ADR-057).
/// Default Fleet endpoint (the runner's `GRPC_ADDR`).
const DEFAULT_FLEET_URL: &str = "http://127.0.0.1:21061";
/// Default bind address for the console's read surface.
const DEFAULT_HTTP_ADDR: &str = "0.0.0.0:21071";
/// Default bind address for the Solution's `SyncSimulation` push (ADR-043).
const DEFAULT_GRPC_ADDR: &str = "0.0.0.0:21081";
/// How often the loop checks its schedules against the clock.
const POLL: Duration = Duration::from_millis(500);
/// How long to wait before re-opening a dropped status stream.
///
/// The fleet restarting is normal in development, and a subscriber that gives
/// up on the first drop turns that into a console that silently stops updating.
const RESUBSCRIBE_DELAY: Duration = Duration::from_secs(2);

/// How long one fleet address may take to answer a connection before the next
/// is tried.
const FLEET_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// How long the fleet may take to answer a change of an order's destination before the
/// answer is taken for lost and the request sent again.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(5);
/// Publications the console can scroll back through.
const JOURNAL_CAP: usize = 200;
/// Sim-ms window an injected withdrawal fires within, counted from publication.
/// Wide enough to straddle dispatch: some land before a robot takes the order,
/// some after, which is the only way one dial produces both kinds (ADR-034).
const CANCEL_SPAN_MS: u64 = 30_000;
/// Producer name stamped on every envelope.
const PRODUCER: &str = "order-sim";

/// Everything the publish loop writes and the HTTP task reads.
struct Runtime {
    schedules: ScheduleSet,
    journal: Journal,
    rate: f64,
    /// Which of the publications are withdrawn again, and when.
    injector: CancelInjector,
    /// Where a payload goes when the fleet refuses to withdraw its order; `None` = back to
    /// where the order took it from.
    cancel_destination: Option<String>,
    /// Sim ms, accumulated rather than read off a start instant — that is what makes
    /// stopping possible. Against a fixed origin a stopped run keeps aging, and resuming
    /// would fire every rule that came due while it was held: an operator who paused
    /// for lunch would come back to a burst the site never produced.
    elapsed_ms: u64,
    /// Whether the loop is issuing orders.
    running: bool,
    /// Seed the rules were built from — `reset` reproduces the same run (BR-004).
    seed: u64,
    /// The solution this instance serves, once a `SyncSimulation` binds it. A file/env
    /// run never learns one.
    solution_id: Option<String>,
    /// Hash of the scenario in force — stamped on every publication so a run stays
    /// reproducible as (seed, hash) across runtime edits (ADR-043).
    snapshot_hash: Option<String>,
    /// Which config is live: file fallback, synced snapshot, or neither.
    config_source: ConfigSource,
}

impl SnapshotSource for Runtime {
    fn snapshot(&self) -> SimSnapshot {
        SimSnapshot {
            running: self.running,
            rate: self.rate,
            cancel_rate: self.injector.rate(),
            cancel_destination: self.cancel_destination.clone(),
            first_firing: self.schedules.start(),
            elapsed_ms: self.elapsed_ms,
            wall_time_ms: wall_time_ms(),
            schedules: self.schedules.views(self.elapsed_ms),
            recent: self.journal.recent(),
            tally: self.journal.tally(),
            solution_id: self.solution_id.clone(),
            snapshot_hash: self.snapshot_hash.clone(),
            config_source: self.config_source,
        }
    }
}

impl Runtime {
    /// Apply one control instruction.
    ///
    /// `reset` does not touch the external id counter — that lives in the publish loop
    /// and keeps counting, because an id the fleet has already taken comes back
    /// refused as `ExternalIdConflict` when the new order differs.
    fn control(&mut self, control: Control) -> ControlOutcome {
        match control {
            // Starting is the solution's job (ADR-070). This bar pauses and resumes a running
            // scenario, so a simulator no solution has started has nothing to resume; allowing
            // a start here would put the live/simulation split back in the hands of whoever is
            // looking at the screen.
            //
            // The check is on the scenario's source rather than `running`, for two reasons:
            // a stopped scenario must be resumable (the bar's purpose), and the development
            // path (`dev-schedule` file) must be startable too, since whoever supplied the file
            // already asked for a run. Shipped builds have no file path, so `None` there means
            // "no solution started it".
            Control::Start if self.config_source == ConfigSource::None => {
                return ControlOutcome::NotStartedByASolution;
            }
            Control::Start => self.running = true,
            Control::Stop => self.running = false,
            Control::Reset => {
                self.elapsed_ms = 0;
                self.schedules.reset(self.seed);
                self.injector.reset(self.seed);
                self.journal = Journal::new(JOURNAL_CAP);
            }
        }
        ControlOutcome::Applied
    }

    /// Adopt a synced scenario (ADR-043), effective from the next publication decision.
    ///
    /// The new set is rebased to the clock as it stands, so nothing bursts and nothing
    /// already published is touched: the journal, its pending set and the elapsed clock
    /// all carry on, and so does every rule the edit left alone. A new seed counts from
    /// the next draw on, for the cancels too. `None` = the solution deactivated its scenario — the rules clear and
    /// the simulator idles, explicitly.
    fn apply_sync(
        &mut self,
        snapshot: Option<Scenario>,
        solution_id: String,
        hash: String,
    ) -> usize {
        let count = if let Some(scenario) = snapshot {
            let Scenario {
                mut set,
                rate,
                cancel_rate,
                cancel_destination,
                seed,
            } = scenario;
            set.rebase(self.elapsed_ms);
            if self.config_source == ConfigSource::Sync {
                set.carry_on(&self.schedules, self.elapsed_ms);
            }
            let count = set.schedules().len();
            self.schedules = set;
            self.rate = rate;
            self.injector.set_rate(cancel_rate);
            self.cancel_destination = cancel_destination;
            if self.seed != seed {
                self.injector.reseed(seed);
            }
            self.seed = seed;
            count
        } else {
            self.schedules = ScheduleSet::empty(self.seed);
            0
        };
        self.solution_id = Some(solution_id);
        self.snapshot_hash = Some(hash);
        self.config_source = ConfigSource::Sync;
        // A solution start turns the simulator on (ADR-070). A snapshot arriving means that
        // solution is `Running(Simulation)` (the SQL filter in `sync_simulation` already
        // excludes live solutions, ADR-043), and withdrawing the scenario stops it.
        //
        // So no new contract is needed: the binding is the publish gate. A stop the operator
        // set with the run bar is overridden by the next sync, and that is right — a stop
        // means "pause this scenario", not "stop this solution"; stopping the solution says
        // the latter.
        self.running = count > 0;
        count
    }
}

/// A snapshot's rules as the scheduling domain wants them.
///
/// The step mapping is the exact inverse of [`submit_request`]'s — one
/// vocabulary, two directions. `extra_json` arrives as text (ADR-036) and is
/// parsed here so a malformed object fails the sync loudly instead of failing
/// every publication quietly later.
fn schedules_from(snapshot: &SimulationSnapshot) -> Result<Vec<Schedule>, String> {
    snapshot
        .reservations
        .iter()
        .map(|r| {
            let extra_json = if r.extra_json.is_empty() {
                None
            } else {
                let value: serde_json::Value =
                    serde_json::from_str(&r.extra_json).map_err(|e| {
                        format!("reservation `{}`: extra_json is not JSON: {e}", r.name)
                    })?;
                Some(value)
            };
            let level = r.priority.unwrap_or(OrderPriority::Normal.into());
            let priority = u32::try_from(level)
                .map_err(|_| format!("reservation `{}`: priority {level} is no level", r.name))?;
            Ok(Schedule {
                name: r.name.clone(),
                origin: r.origin.clone(),
                destination: r.destination.clone(),
                payload_type: r.payload_type.clone(),
                period_secs: r.period_secs,
                jitter_secs: r.jitter_secs,
                priority,
                limit: r.limit,
                paused: r.paused,
                extra_json,
                payload_id: None,
                steps: r
                    .steps
                    .iter()
                    .map(|s| {
                        let kind = match ProtoStepKind::try_from(s.kind) {
                            Ok(ProtoStepKind::StepMove) => "move",
                            Ok(ProtoStepKind::StepPick) => "pick",
                            Ok(ProtoStepKind::StepDrop) => "drop",
                            Ok(ProtoStepKind::StepWorkInstruction) => "work_instruction",
                            Ok(ProtoStepKind::Unspecified) | Err(_) => {
                                return Err(format!(
                                    "reservation `{}`: the step to {} names no kind this \
                                     simulator knows",
                                    r.name, s.target
                                ));
                            }
                        };
                        Ok(ScheduleStep {
                            kind: kind.to_string(),
                            target: s.target.clone(),
                        })
                    })
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

/// A pushed scenario, checked and ready to run.
struct Scenario {
    set: ScheduleSet,
    rate: f64,
    cancel_rate: f64,
    cancel_destination: Option<String>,
    seed: u64,
}

/// The scenario a pushed snapshot describes, checked in full before it may replace
/// the running one. Its rules first fire as it says itself; one that does not say goes
/// by `start`, what `ORDER_SIM_START` says.
///
/// # Errors
///
/// Every error is an invalid argument: the snapshot, not the simulator, is wrong.
fn scenario(snap: &SimulationSnapshot, start: FirstFiring) -> Result<Scenario, String> {
    if !(snap.rate.is_finite() && snap.rate > 0.0) {
        return Err("rate must be a positive number".to_owned());
    }
    if !(snap.cancel_rate.is_finite() && (0.0..=1.0).contains(&snap.cancel_rate)) {
        return Err("cancel_rate must be between 0.0 and 1.0".to_owned());
    }
    let start = match ProtoFirstFiring::try_from(snap.first_firing) {
        Ok(ProtoFirstFiring::Unspecified) => start,
        Ok(ProtoFirstFiring::OnePeriodOut) => FirstFiring::OnePeriodOut,
        Ok(ProtoFirstFiring::Spread) => FirstFiring::Spread,
        Err(_) => return Err("first_firing names no start this simulator knows".to_owned()),
    };
    let set = ScheduleSet::new(schedules_from(snap)?, snap.seed)
        .map_err(|e| e.to_string())?
        .with_start(start, snap.seed);
    let place = &snap.cancel_destination;
    Ok(Scenario {
        set,
        rate: snap.rate,
        cancel_rate: snap.cancel_rate,
        cancel_destination: (!place.is_empty()).then(|| place.clone()),
        seed: snap.seed,
    })
}

/// The Solution's push surface (ADR-043) — `SyncSimulation` over gRPC.
struct SyncService {
    runtime: Arc<Mutex<Runtime>>,
    /// When the rules of a synced scenario that does not say first fire
    /// (`ORDER_SIM_START`, read at startup).
    start: FirstFiring,
}

#[tonic::async_trait]
impl OrderSimSyncService for SyncService {
    async fn sync_simulation(
        &self,
        request: tonic::Request<SyncSimulationRequest>,
    ) -> Result<tonic::Response<SyncSimulationResponse>, tonic::Status> {
        let body = request.into_inner();
        if body.solution_id.is_empty() {
            return Err(tonic::Status::invalid_argument("solution_id is required"));
        }
        if body.snapshot_hash.is_empty() {
            return Err(tonic::Status::invalid_argument("snapshot_hash is required"));
        }
        // Built and validated before the lock — a bad snapshot must not stall
        // the publish loop, and refusing it must leave the running one intact.
        let prepared = body
            .snapshot
            .as_ref()
            .map(|snap| scenario(snap, self.start))
            .transpose()
            .map_err(tonic::Status::invalid_argument)?;

        let mut rt = lock(&self.runtime);
        let response = match sync_decision(
            rt.solution_id.as_deref(),
            rt.snapshot_hash.as_deref(),
            &body.solution_id,
            &body.snapshot_hash,
        ) {
            SyncDecision::Refuse => {
                let bound = rt.solution_id.clone().unwrap_or_default();
                return Err(tonic::Status::failed_precondition(format!(
                    "this simulator is bound to solution {bound} — one instance serves one \
                     solution, rebinding is a restart"
                )));
            }
            SyncDecision::NoOp => SyncSimulationResponse {
                envelope: None,
                applied: false,
                reservations: u32::try_from(rt.schedules.schedules().len()).unwrap_or(u32::MAX),
                error_message: String::new(),
            },
            SyncDecision::Apply => {
                let count = rt.apply_sync(prepared, body.solution_id.clone(), body.snapshot_hash);
                println!(
                    "sync: solution {} — {count} reservations (hash {}) in force from the \
                     next due check",
                    body.solution_id,
                    rt.snapshot_hash
                        .as_deref()
                        .map_or("", |h| &h[..h.len().min(8)])
                );
                SyncSimulationResponse {
                    envelope: None,
                    applied: true,
                    reservations: u32::try_from(count).unwrap_or(u32::MAX),
                    error_message: String::new(),
                }
            }
        };
        Ok(tonic::Response::new(response))
    }
}

/// Serve `SyncSimulation` on `ORDER_SIM_GRPC_ADDR` — the same TLS/mTLS idiom
/// as the Fleet's gRPC edge (ADR-041): callers are services, so the identity
/// that matters is a certificate.
fn serve_sync(
    runtime: Arc<Mutex<Runtime>>,
    start: FirstFiring,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let addr =
        std::env::var("ORDER_SIM_GRPC_ADDR").unwrap_or_else(|_| DEFAULT_GRPC_ADDR.to_string());
    let socket: std::net::SocketAddr = addr
        .parse()
        .map_err(|e| format!("ORDER_SIM_GRPC_ADDR `{addr}`: {e}"))?;

    let transport = probe_tls::server_transport()?;
    let mut builder = tonic::transport::Server::builder();
    if let probe_tls::ServerTransport::Tls(material) = &transport {
        let identity = tonic::transport::Identity::from_pem(&material.cert_pem, &material.key_pem);
        let mut tls = tonic::transport::ServerTlsConfig::new().identity(identity);
        if let Some(ca) = &material.client_ca_pem {
            tls = tls.client_ca_root(tonic::transport::Certificate::from_pem(ca.clone()));
        } else {
            tracing::warn!(
                "SyncSimulation is served over TLS without {} — any client that trusts our CA \
                 can replace the scenario. Set it to require client certificates.",
                probe_tls::ENV_CLIENT_CA
            );
        }
        builder = builder.tls_config(tls)?;
    }
    println!(
        "order-sim: SyncSimulation gRPC on {}://{addr}",
        transport.http_scheme()
    );

    tokio::spawn(async move {
        if let Err(e) = builder
            .add_service(OrderSimSyncServiceServer::new(SyncService {
                runtime,
                start,
            }))
            .serve(socket)
            .await
        {
            tracing::error!("order-sim sync surface stopped: {e}");
        }
    });
    Ok(())
}

/// [`SafetySource`](probe_order_sim_server::managed::SafetySource) over the shared
/// runtime — the agent's half of the lower axis.
struct SharedSafety(Arc<Mutex<Runtime>>);

impl probe_order_sim_server::managed::SafetySource for SharedSafety {
    fn outstanding(&self) -> Vec<String> {
        lock(&self.0).journal.outstanding()
    }
}

/// Serve `ManagedSoftwareService` for the agent that shares this host
/// (ADR-048 §5, `proto/managed_sw.proto`).
///
/// **Loopback and plaintext, unlike every other surface here.** This axis is
/// implemented by vendors, and demanding our CA turns a three-call integration
/// into a certificate-distribution project. The control is the bind address,
/// not a certificate: nothing off this host can reach it. Widening the bind
/// therefore removes the only thing protecting it, so it says so out loud.
fn serve_managed(
    runtime: Arc<Mutex<Runtime>>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use probe_order_sim_server::managed::{DEFAULT_PEER_PORT, ManagedSurface, PACKAGE_NAME};
    use probe_proto::managedsw::managed_software_service_server::ManagedSoftwareServiceServer;

    let addr = std::env::var("ORDER_SIM_PEER_ADDR")
        .unwrap_or_else(|_| format!("127.0.0.1:{DEFAULT_PEER_PORT}"));
    let socket: std::net::SocketAddr = addr
        .parse()
        .map_err(|e| format!("ORDER_SIM_PEER_ADDR `{addr}`: {e}"))?;

    if !socket.ip().is_loopback() {
        tracing::warn!(
            "ManagedSoftwareService is bound to {addr}, which is not loopback — this surface \
             answers \"is it safe to stop me\" in plaintext and has no other guard. Bind it to \
             127.0.0.1 unless the agent genuinely runs on another host."
        );
    }
    println!("order-sim: ManagedSoftwareService on http://{addr} (package `{PACKAGE_NAME}`)");

    let surface = ManagedSurface::new(Arc::new(SharedSafety(runtime)));
    tokio::spawn(async move {
        if let Err(e) = tonic::transport::Server::builder()
            .add_service(ManagedSoftwareServiceServer::new(surface))
            .serve(socket)
            .await
        {
            // Not fatal on purpose: losing the lower axis costs the agent its
            // ability to ask, and the agent's answer to "no answer" is to hold
            // (fail-closed). A simulator that killed itself over it would turn
            // a degraded update path into a stopped simulation.
            tracing::error!("order-sim managed surface stopped: {e}");
        }
    });
    Ok(())
}

/// [`RunControl`] over the shared runtime — the HTTP task's half.
struct SharedControl(Arc<Mutex<Runtime>>);

impl RunControl for SharedControl {
    fn apply(&self, control: Control) -> ControlOutcome {
        // Judged inside the lock, not in the handler: reading the binding and
        // then acting on it are one decision, and splitting them would let a
        // sync land in between.
        let outcome = lock(&self.0).control(control);
        println!("control: {control:?} -> {outcome:?}");
        outcome
    }
}

/// Unix epoch ms.
fn wall_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Lock the runtime, surviving a poisoned mutex: a panicked tick must not also
/// take down the surface you would use to see what happened.
fn lock(runtime: &Mutex<Runtime>) -> std::sync::MutexGuard<'_, Runtime> {
    runtime.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `ORDER_SIM_RATE`, defaulted. A set-but-broken value is a startup error, not a
/// silent fallback — the same rule the Fleet runner applies to `WORLD_IR_PATH`.
fn rate() -> Result<f64, Box<dyn std::error::Error + Send + Sync>> {
    let Ok(raw) = std::env::var("ORDER_SIM_RATE") else {
        return Ok(1.0);
    };
    let rate: f64 = raw
        .parse()
        .map_err(|_| format!("ORDER_SIM_RATE must be a positive number, got `{raw}`"))?;
    if rate <= 0.0 || !rate.is_finite() {
        return Err("ORDER_SIM_RATE must be greater than 0".into());
    }
    Ok(rate)
}

/// `ORDER_SIM_SEED`, defaulted.
fn seed() -> Result<u64, Box<dyn std::error::Error + Send + Sync>> {
    let Ok(raw) = std::env::var("ORDER_SIM_SEED") else {
        return Ok(1);
    };
    raw.parse()
        .map_err(|_| format!("ORDER_SIM_SEED must be an unsigned integer, got `{raw}`").into())
}

/// `ORDER_SIM_START`, defaulted to one period out. A set-but-unknown value is a
/// startup error: a run meant to start spread that quietly started one period out
/// would leave the slow rules' equipment idle and look like a traffic problem.
fn start() -> Result<FirstFiring, Box<dyn std::error::Error + Send + Sync>> {
    match std::env::var("ORDER_SIM_START").as_deref() {
        Err(_) | Ok("one-period-out") => Ok(FirstFiring::OnePeriodOut),
        Ok("spread") => Ok(FirstFiring::Spread),
        Ok(raw) => {
            Err(format!("ORDER_SIM_START must be `one-period-out` or `spread`, got `{raw}`").into())
        }
    }
}

/// Build the submit request for one due order.
///
/// The upstream identifier goes in the envelope's `correlation_id`: that is the id
/// the Fleet echoes back on every status report, so it is what lets this process
/// match "what I sent" to "what the fleet says happened" — the whole point of the
/// reconciliation view.
fn submit_request(external_id: &str, due: &DueOrder) -> SubmitOrderRequest {
    SubmitOrderRequest {
        envelope: Some(envelope(external_id)),
        order_source: "ORDER_SIM".to_string(),
        // order-sim issues transport orders only; the kind is fixed, not chosen.
        kind: probe_proto::order::OrderKind::Transport as i32,
        source_zone_id: due.origin.clone(),
        dest_zone_id: due.destination.clone(),
        payload_type: due.payload_type.clone(),
        priority: i32::try_from(due.priority).ok(),
        steps: due
            .steps
            .iter()
            .map(|s| ProtoOrderStep {
                kind: match s.kind.as_str() {
                    "move" => ProtoStepKind::StepMove,
                    "pick" => ProtoStepKind::StepPick,
                    "drop" => ProtoStepKind::StepDrop,
                    "work_instruction" => ProtoStepKind::StepWorkInstruction,
                    // The schedule set let no other name in; the fleet refuses
                    // an unspecified kind rather than drive there.
                    _ => ProtoStepKind::Unspecified,
                } as i32,
                target: s.target.clone(),
            })
            .collect(),
        // Empty = this station sends nothing. A serialization failure would look
        // identical, so it is logged.
        extra_json: due.extra_json.as_ref().map_or_else(String::new, |v| {
            serde_json::to_string(v).unwrap_or_else(|e| {
                tracing::error!("extra_json could not be serialized, sending none: {e}");
                String::new()
            })
        }),
        // Transport only: no job template.
        template_id: String::new(),
        template_bindings: std::collections::HashMap::new(),
        // A reservation pins no robot: the fleet decides who goes.
        robot: String::new(),
        payload_id: due.payload_id.clone().unwrap_or_default(),
    }
}

/// A withdrawal — keyed by **our** identifier, since an order may be cancelled
/// before the tick that mints a Probe id (ADR-034).
fn cancel_request(external_id: &str) -> CancelOrderRequest {
    CancelOrderRequest {
        envelope: Some(envelope(external_id)),
        external_id: external_id.to_string(),
    }
}

/// Publish one due order and say what became of it.
///
/// The three outcomes are kept apart on purpose: *refused* is the fleet's judgement
/// and *unreachable* is nobody's — folding them together would let a dead network
/// read as a rejected order in the reconciliation counters.
async fn submit_one(
    client: &mut OrderServiceClient<tonic::transport::Channel>,
    addresses: &str,
    external_id: &str,
    name: &str,
    due: &DueOrder,
) -> Outcome {
    match client.submit_order(submit_request(external_id, due)).await {
        Ok(response) => {
            let body = response.into_inner();
            if body.success {
                println!(
                    "publish {external_id}: {name} — {} → {}",
                    due.origin, due.destination
                );
                Outcome::taken(body.order_id)
            } else {
                tracing::warn!("fleet refused {external_id}: {}", body.error_message);
                Outcome::Refused {
                    message: body.error_message,
                }
            }
        }
        // A dead fleet must not kill the simulator: the rule re-arms and the
        // next period tries again, which is what a real MES does.
        Err(e) => {
            tracing::warn!("submit {external_id} failed: {e}");
            redial(addresses, client).await;
            Outcome::Unreachable {
                message: e.to_string(),
            }
        }
    }
}

/// After a publication that did not reach the fleet, dial `addresses` again:
/// the fleet the channel reached may have handed over to its pair.
async fn redial(addresses: &str, client: &mut OrderServiceClient<tonic::transport::Channel>) {
    if let Ok(channel) = probe_tls::grpc::connect_first(addresses, FLEET_CONNECT_TIMEOUT).await {
        *client = OrderServiceClient::new(channel);
    }
}

/// The fleet client, as the HTTP surface sees it.
///
/// Cancellation has two origins — the rate dial's background noise and the operator
/// aiming at a row — and one path out, so the console's cancel reaches the fleet
/// exactly as the injector's does.
struct FleetWithdrawer {
    /// `FLEET_GRPC_URL`: dialled per withdrawal, which are rare, so one always
    /// reaches whichever fleet of a pair is active.
    url: String,
}

#[async_trait::async_trait]
impl probe_order_sim_server::http::OrderWithdrawer for FleetWithdrawer {
    async fn withdraw(&self, external_id: &str) -> Result<bool, WithdrawFailure> {
        let channel = probe_tls::grpc::connect_first(&self.url, FLEET_CONNECT_TIMEOUT)
            .await
            .map_err(|e| WithdrawFailure::Unreachable(format!("{e:#}")))?;
        let mut client = OrderServiceClient::new(channel);
        match client.cancel_order(cancel_request(external_id)).await {
            Ok(response) => Ok(response.into_inner().accepted),
            // The code does not tell: the fleet answers `Unavailable` itself when its
            // ledger is down. Only a failure of the channel carries a source.
            Err(status) if std::error::Error::source(&status).is_some() => {
                Err(WithdrawFailure::Unreachable(status.message().to_owned()))
            }
            Err(status) => Err(WithdrawFailure::Refused(status.message().to_owned())),
        }
    }
}

/// Asks the fleet to take the payloads of refused withdrawals elsewhere for as long as this
/// process lives, whether or not the run is stopped: the orders of a stopped run go on, and
/// a robot may be waiting for the word.
async fn divert_refused(runtime: Arc<Mutex<Runtime>>, url: String) {
    let started = std::time::Instant::now();
    loop {
        tokio::time::sleep(POLL).await;
        let now_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        send_changes(&runtime, &url, now_ms).await;
    }
}

/// Sends the changes of destination due at `now_ms` and takes in their answers.
async fn send_changes(runtime: &Mutex<Runtime>, url: &str, now_ms: u64) {
    let due = {
        let mut rt = lock(runtime);
        let place = rt.cancel_destination.clone();
        rt.journal.changes_due(now_ms, place.as_deref())
    };
    if due.is_empty() {
        return;
    }
    // Dialled per batch, which are rare, so it reaches whichever fleet of a pair is active.
    let mut client = match probe_tls::grpc::connect_first(url, FLEET_CONNECT_TIMEOUT).await {
        Ok(channel) => Some(OrderServiceClient::new(channel)),
        Err(e) => {
            tracing::warn!(
                "no fleet to ask for {} destination changes: {e:#}",
                due.len()
            );
            None
        }
    };
    for request in due {
        let answer = match client.as_mut() {
            Some(client) => send_change(client, &request).await,
            None => ChangeAnswer::Unanswered,
        };
        lock(runtime).journal.change_answered(&request, answer);
    }
}

/// Sends one change of destination and says what came of it.
async fn send_change(
    client: &mut OrderServiceClient<tonic::transport::Channel>,
    request: &ChangeRequest,
) -> ChangeAnswer {
    let ChangeRequest {
        external_id,
        destination,
        message_id,
        ..
    } = request;
    let asked = client.change_order_destination(ChangeOrderDestinationRequest {
        envelope: Some(MessageEnvelope {
            message_id: message_id.clone(),
            ..envelope(external_id)
        }),
        external_id: external_id.clone(),
        destination: destination.clone(),
    });
    match tokio::time::timeout(CHANGE_TIMEOUT, asked).await {
        Ok(Ok(response)) => {
            let body = response.into_inner();
            if body.accepted {
                println!("divert {external_id}: to {destination}");
                return ChangeAnswer::Accepted;
            }
            let why = destination_refusal(body.refusal);
            tracing::warn!("{external_id} does not go to {destination}: the fleet says {why:?}");
            ChangeAnswer::Refused(why)
        }
        Ok(Err(status)) => {
            tracing::warn!("divert {external_id} to {destination} had no answer: {status}");
            ChangeAnswer::Unanswered
        }
        Err(_) => {
            tracing::warn!("divert {external_id} to {destination} had no answer in time");
            ChangeAnswer::Unanswered
        }
    }
}

/// Map why a destination was not changed onto ours. `UNSPECIFIED` and a value newer than
/// this build become `None`: a refusal, of a reason not known.
fn destination_refusal(raw: i32) -> Option<DestinationRefusal> {
    use ProtoDestinationRefusal as Proto;
    Some(match Proto::try_from(raw).ok()? {
        Proto::UnknownOrder => DestinationRefusal::UnknownOrder,
        Proto::Ended => DestinationRefusal::Ended,
        Proto::NotTakenIn => DestinationRefusal::NotTakenIn,
        Proto::Unavailable => DestinationRefusal::Unavailable,
        Proto::NoRoute => DestinationRefusal::NoRoute,
        Proto::HandoverStarted => DestinationRefusal::HandoverStarted,
        Proto::NotConfirmedAboard => DestinationRefusal::NotConfirmedAboard,
        Proto::NotOneDrop => DestinationRefusal::NotOneDrop,
        Proto::Unspecified => return None,
    })
}

/// Map a refused withdrawal onto ours, its reason as [`destination_refusal`] does.
fn cancel_refusal(raw: &ProtoCancelRefusal) -> CancelRefusal {
    use ProtoCancelRefusalReason as Proto;
    CancelRefusal {
        message_id: raw.message_id.clone(),
        reason: match Proto::try_from(raw.reason) {
            Ok(Proto::CancelRefusalPayloadAboard) => Some(CancelRefusalReason::PayloadAboard),
            Ok(Proto::CancelRefusalPayloadMayBeAboard) => {
                Some(CancelRefusalReason::PayloadMayBeAboard)
            }
            Ok(Proto::CancelRefusalUnspecified) | Err(_) => None,
        },
    }
}

fn envelope(correlation_id: &str) -> MessageEnvelope {
    MessageEnvelope {
        message_id: uuid::Uuid::new_v4().to_string(),
        correlation_id: correlation_id.to_string(),
        sim_time_ms: 0,
        world_pack_hash: String::new(),
        producer: PRODUCER.to_string(),
        timestamp: String::new(),
        session_id: String::new(),
    }
}

/// Map the wire state onto ours. An unknown discriminant is left unreported rather
/// than guessed — a made-up state in the reconciliation view is worse than a gap.
fn progress(state: i32) -> Option<OrderProgress> {
    match OrderState::try_from(state).ok()? {
        OrderState::OrderReceived => Some(OrderProgress::Received),
        OrderState::OrderProcessing => Some(OrderProgress::Processing),
        OrderState::OrderCompleted => Some(OrderProgress::Completed),
        OrderState::OrderPartiallyCompleted => Some(OrderProgress::PartiallyCompleted),
        OrderState::OrderFailed => Some(OrderProgress::Failed),
        OrderState::OrderRejected => Some(OrderProgress::Rejected),
        OrderState::OrderCancelled => Some(OrderProgress::Cancelled),
        OrderState::OrderDeadlineExceeded => Some(OrderProgress::DeadlineExceeded),
        OrderState::OrderException => Some(OrderProgress::Exception),
    }
}

/// Map the refusal vocabulary onto ours (ADR-034). `UNSPECIFIED` — and anything
/// this build does not know — becomes `None`: it counts as a refusal but not in
/// the distribution, so a gap shows up as two numbers disagreeing.
fn rejection_reason(raw: i32) -> Option<RejectionReason> {
    match ProtoRejectionReason::try_from(raw).ok()? {
        ProtoRejectionReason::RejectionFleetNotReady => Some(RejectionReason::FleetNotReady),
        ProtoRejectionReason::RejectionExternalIdConflict => {
            Some(RejectionReason::ExternalIdConflict)
        }
        ProtoRejectionReason::RejectionQueueOverflow => Some(RejectionReason::QueueOverflow),
        ProtoRejectionReason::RejectionDestinationUnavailable => {
            Some(RejectionReason::DestinationUnavailable)
        }
        ProtoRejectionReason::RejectionNoRoute => Some(RejectionReason::NoRoute),
        ProtoRejectionReason::RejectionNoCapableRobot => Some(RejectionReason::NoCapableRobot),
        ProtoRejectionReason::RejectionPositionUnknown => Some(RejectionReason::PositionUnknown),
        // Job-template, robot-targeting and no-service-point refusals cannot reach this
        // simulator, which issues transport orders only; a port-direction, unpinned-drop
        // or move-into-dock refusal answers a reservation's steps, and an unknown payload
        // type a declaration the solution lacks. Any of them is treated like
        // `UNSPECIFIED`: counted as a refusal but kept out of the distribution, so no bar
        // appears for a reason it has no label for.
        ProtoRejectionReason::RejectionUnspecified
        | ProtoRejectionReason::RejectionUnknownJobTemplate
        | ProtoRejectionReason::RejectionUnboundTemplateBinding
        | ProtoRejectionReason::RejectionUnknownRobot
        | ProtoRejectionReason::RejectionNoServicePoint
        | ProtoRejectionReason::RejectionPortDirectionMismatch
        | ProtoRejectionReason::RejectionDropWithoutRobot
        | ProtoRejectionReason::RejectionMoveIntoDock
        | ProtoRejectionReason::RejectionUnknownPayloadType => None,
    }
}

/// Map the withdrawal verdict onto ours. `UNSPECIFIED` becomes `None` — which
/// is what every non-cancellation carries.
fn cancel_kind(raw: i32) -> Option<CancelKind> {
    match ProtoCancelKind::try_from(raw).ok()? {
        ProtoCancelKind::CancelBeforeStart => Some(CancelKind::BeforeStart),
        ProtoCancelKind::CancelInFlight => Some(CancelKind::InFlight),
        ProtoCancelKind::Unspecified => None,
    }
}

/// `ORDER_SIM_CANCEL_RATE`, defaulted to none.
fn cancel_rate() -> Result<f64, Box<dyn std::error::Error + Send + Sync>> {
    let Ok(raw) = std::env::var("ORDER_SIM_CANCEL_RATE") else {
        return Ok(0.0);
    };
    let rate: f64 = raw
        .parse()
        .map_err(|_| format!("ORDER_SIM_CANCEL_RATE must be 0.0–1.0, got `{raw}`"))?;
    if !(0.0..=1.0).contains(&rate) || !rate.is_finite() {
        return Err("ORDER_SIM_CANCEL_RATE must be between 0.0 and 1.0".into());
    }
    Ok(rate)
}

/// Everything the process needs before it can talk to anything.
///
/// The scenario's home is the Solution DB, pushed in over `SyncSimulation` (ADR-043).
/// A shipped binary has no other way in: `ORDER_SIM_SCHEDULE` lives behind the
/// `dev-schedule` feature (ADR-070), because a file path is a second entrance that
/// also skips the live/simulation split — the simulator would publish with no
/// solution having started it.
///
/// Starting empty is said out loud — by the banner and by `config_source` on
/// `/state` — instead of looking broken.
type Configured = (ScheduleSet, ConfigSource, f64, Arc<TokenVerifier>);

/// Rules from `ORDER_SIM_SCHEDULE`, when this build has that entrance at all.
///
/// A set-but-broken path stays a startup error — a demo run that silently came
/// up empty because of a typo is the failure this check has always existed to
/// prevent.
#[cfg(feature = "dev-schedule")]
fn schedule_from_file()
-> Result<Option<(ScheduleSet, ConfigSource)>, Box<dyn std::error::Error + Send + Sync>> {
    let Ok(path) = std::env::var("ORDER_SIM_SCHEDULE") else {
        return Ok(None);
    };
    let json =
        std::fs::read_to_string(&path).map_err(|e| format!("ORDER_SIM_SCHEDULE `{path}`: {e}"))?;
    let seed = seed()?;
    Ok(Some((
        ScheduleSet::from_json(&json, seed)?.with_start(start()?, seed),
        ConfigSource::File,
    )))
}

/// A shipped binary has no file entrance (ADR-070).
///
/// The variable is refused, not ignored: an operator who set it expects orders, and
/// a simulator that quietly waits for a solution instead would look broken in
/// exactly the way that is hardest to diagnose.
#[cfg(not(feature = "dev-schedule"))]
fn schedule_from_file()
-> Result<Option<(ScheduleSet, ConfigSource)>, Box<dyn std::error::Error + Send + Sync>> {
    if std::env::var_os("ORDER_SIM_SCHEDULE").is_some() {
        return Err(
            "ORDER_SIM_SCHEDULE is a development-only entrance and this build does not \
                    have it (ADR-070) — the scenario comes from the solution that starts this \
                    simulator; rebuild with `--features dev-schedule` for a standalone run"
                .into(),
        );
    }
    Ok(None)
}

fn configure() -> Result<Configured, Box<dyn std::error::Error + Send + Sync>> {
    let (schedules, source) = match schedule_from_file()? {
        Some(from_file) => from_file,
        None => (ScheduleSet::empty(seed()?), ConfigSource::None),
    };

    // Same rule as the Fleet (ADR-029): a server that cannot verify the token
    // does not start. Defaulting to "no auth" would ship an open surface the
    // day someone forgets the variable.
    let secret = std::env::var("JWT_SECRET").map_err(|_| {
        "JWT_SECRET must be set to the same value as the Solution Server — the \
         console reads /state with the access token it already holds"
    })?;
    Ok((
        schedules,
        source,
        rate()?,
        Arc::new(TokenVerifier::from_secret(secret.as_bytes())),
    ))
}

/// What the operator sees at startup — the reservations and where they came from,
/// spelled out: an empty simulator and a broken one look identical unless the banner
/// says which.
fn banner(schedules: &ScheduleSet, source: ConfigSource, url: &str, rate: f64) {
    let origin = match source {
        ConfigSource::File => "ORDER_SIM_SCHEDULE file (fallback until a sync arrives)",
        ConfigSource::Sync => "synced snapshot",
        ConfigSource::None => "none — waiting for SyncSimulation",
    };
    println!(
        "order-sim: {} reservations ({} active) → {url}, rate {rate}× — config: {origin}",
        schedules.schedules().len(),
        schedules.active_count()
    );
    for s in schedules.schedules() {
        println!(
            "  · {} — {} → {} every {}s{}",
            s.name,
            s.origin,
            s.destination,
            s.period_secs,
            if s.paused { " [paused]" } else { "" }
        );
    }
}

/// Start the console's read surface on `ORDER_SIM_HTTP_ADDR`.
async fn serve_state(
    runtime: &Arc<Mutex<Runtime>>,
    withdrawer: Arc<dyn OrderWithdrawer>,
    control: Arc<dyn RunControl>,
    verifier: Arc<TokenVerifier>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let addr =
        std::env::var("ORDER_SIM_HTTP_ADDR").unwrap_or_else(|_| DEFAULT_HTTP_ADDR.to_string());
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .map_err(|e| format!("ORDER_SIM_HTTP_ADDR `{addr}`: {e}"))?;
    let router = probe_order_sim_server::http::router(
        Arc::new(SharedRuntime(Arc::clone(runtime))),
        withdrawer,
        control,
        verifier,
    );

    // TLS wraps the listener; the serve call is otherwise unchanged (ADR-041).
    let transport = probe_tls::server_transport()?;
    println!("order-sim: GET {}://{addr}/state", transport.http_scheme());

    tokio::spawn(async move {
        let outcome = match transport {
            probe_tls::ServerTransport::Tls(material) => {
                // client_ca is deliberately stripped: this process legitimately carries
                // PROBE_TLS_CLIENT_CA for the SyncSimulation gRPC surface (ADR-043), and passing it
                // through here would make /state demand a client certificate the console cannot
                // present — its identity is the bearer token.
                let material = probe_tls::ServerTlsMaterial {
                    client_ca_pem: None,
                    ..*material
                };
                match probe_tls::rustls_server_config(&material)
                    .and_then(|c| Ok(probe_tls::TlsListener::from_listener(listener, c)?))
                {
                    Ok(tls) => axum::serve(tls, router).await,
                    Err(e) => {
                        tracing::error!("order-sim TLS setup failed: {e:#}");
                        return;
                    }
                }
            }
            probe_tls::ServerTransport::Plaintext => axum::serve(listener, router).await,
        };
        if let Err(e) = outcome {
            tracing::error!("order-sim http surface stopped: {e}");
        }
    });
    Ok(())
}

/// Default to info, not ERROR: the plaintext and certificate-expiry warnings are the
/// whole point of emitting them. Same policy as the other servers.
fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    init_tracing();
    probe_tls::check_client_role(probe_tls::ROLE_ORDERS);

    let (schedules, config_source, rate, verifier) = configure()?;
    let cancel_rate = cancel_rate()?;
    let url = std::env::var("FLEET_GRPC_URL").unwrap_or_else(|_| DEFAULT_FLEET_URL.to_string());
    // Same helper the Solution server dials with, so both reach the fleet over
    // the same transport — one of them speaking plaintext while the other
    // presents a certificate is a failure that only shows up in production.
    let channel = probe_tls::grpc::connect_first(&url, FLEET_CONNECT_TIMEOUT).await?;
    let mut client = OrderServiceClient::new(channel);
    let withdrawer = Arc::new(FleetWithdrawer { url: url.clone() });
    banner(&schedules, config_source, &url, rate);
    if cancel_rate > 0.0 {
        println!(
            "order-sim: cancel injection {}% of publications",
            cancel_rate * 100.0
        );
    }

    let seed = seed()?;
    let runtime = Arc::new(Mutex::new(Runtime {
        schedules,
        journal: Journal::new(JOURNAL_CAP),
        rate,
        injector: CancelInjector::new(cancel_rate, CANCEL_SPAN_MS, seed),
        cancel_destination: None,
        elapsed_ms: 0,
        // Booting is not starting (ADR-070). The process being up and the simulation
        // running are different facts, and starting is the solution's job — `apply_sync`
        // raises it when a snapshot arrives.
        //
        // An idle boot would be indistinguishable from a failed one if `/state` did not
        // report three things together: `running`, `config_source` and the binding
        // (`solution_id`). Those separate "up and waiting" from "not up".
        //
        // One exception: a run given rules explicitly with `ORDER_SIM_SCHEDULE` is the
        // development path, where booting is starting — whoever supplied the file already
        // asked for a run.
        running: matches!(config_source, ConfigSource::File),
        seed,
        solution_id: None,
        snapshot_hash: None,
        config_source,
    }));

    serve_state(
        &runtime,
        Arc::<FleetWithdrawer>::clone(&withdrawer),
        Arc::new(SharedControl(Arc::clone(&runtime))),
        verifier,
    )
    .await?;
    serve_sync(Arc::clone(&runtime), start()?)?;
    // The agent's lower axis. Opened last of the three so the two surfaces that
    // actually run the simulation are up before anything can be asked whether
    // it is safe to take them down.
    serve_managed(Arc::clone(&runtime))?;

    // The fleet pushes status from here on. Spawned rather than folded into the loop
    // below: publishing and following are independent, and a reconnect must not hold up
    // the next publication.
    tokio::spawn(follow_status(Arc::clone(&runtime), url.clone()));
    tokio::spawn(divert_refused(Arc::clone(&runtime), url.clone()));

    let mut last = std::time::Instant::now();
    let run = probe_order_sim_server::run_token(wall_time_ms());
    let mut published: u64 = 0;
    loop {
        tokio::time::sleep(POLL).await;
        // The delta is scaled, not the sleep: at rate 10 a 600 s rule fires every
        // 60 s of wall time without turning the loop into a spin. Accumulating a
        // delta rather than reading an origin is what lets `stop` hold the clock
        // — see `Runtime::elapsed_ms`.
        let now = std::time::Instant::now();
        let wall = (now - last).as_secs_f64();
        last = now;

        let (elapsed_ms, snapshot_hash, due): (u64, Option<String>, Vec<(String, DueOrder)>) = {
            let mut rt = lock(&runtime);
            if !rt.running {
                // Held: no time passes, so nothing comes due and no injected
                // withdrawal fires either. Both are the same clock, and that is
                // the point — a stop that kept cancelling would be a stop that
                // still touches the fleet.
                continue;
            }
            // The multiplier lives on the runtime, not in a startup variable — a synced
            // scenario's rate takes effect on the very next tick (ADR-043).
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let delta_ms = (wall * rt.rate * 1_000.0) as u64;
            rt.elapsed_ms = rt.elapsed_ms.saturating_add(delta_ms);
            let elapsed_ms = rt.elapsed_ms;
            let due = rt
                .schedules
                .due(elapsed_ms)
                .into_iter()
                .map(|d| (rt.schedules.schedules()[d.schedule].name.clone(), d))
                .collect();
            (elapsed_ms, rt.snapshot_hash.clone(), due)
        };

        for (name, due) in due {
            published += 1;
            let external_id = probe_order_sim_server::external_id(&run, published);
            let outcome = submit_one(&mut client, &url, &external_id, &name, &due).await;
            let mut rt = lock(&runtime);
            if matches!(outcome, Outcome::Accepted { .. }) {
                rt.injector.consider(&external_id, elapsed_ms);
            }
            rt.journal.record(Publication {
                external_id,
                schedule: name,
                origin: due.origin,
                destination: due.destination,
                payload_type: due.payload_type,
                sim_time_ms: elapsed_ms,
                wall_time_ms: wall_time_ms(),
                outcome,
                // The hash in force when this was *decided* — a sync landing
                // between decision and record belongs to the next row.
                snapshot_hash: snapshot_hash.clone(),
            });
        }

        // Withdrawals are checked on every tick: a cancel that waited would reach the fleet
        // late, and the whole point of the injection is to hit a specific moment.
        let withdrawn = lock(&runtime).injector.due(elapsed_ms);
        for external_id in withdrawn {
            match withdrawer.withdraw(&external_id).await {
                Ok(true) => println!("cancel {external_id}"),
                // A withdrawal the fleet declined must not be reported as one it took.
                Ok(false) => tracing::warn!("cancel {external_id}: fleet did not take it"),
                Err(e) => tracing::warn!("cancel {external_id} failed: {e}"),
            }
        }
    }
}

/// Follow the fleet's status stream for as long as this process lives.
///
/// The fleet pushes, so there is no cursor to starve and no pass length to
/// tune, and a state that comes and goes between two polls is still seen.
///
/// Reconnects forever. The fleet restarting is ordinary: each new subscription
/// resumes after the last status read here (the ledger's `seq`, ADR-077), so
/// nothing reported while the stream was down is missed. A fleet that cannot
/// resume from it opens with a snapshot of every order it knows instead.
async fn follow_status(runtime: Arc<Mutex<Runtime>>, endpoint: String) {
    // Transitions are what deserve a line, not attempts. A retry loop that logs every
    // failure buries the console in noise while the fleet is down; one that logs none
    // leaves an operator staring at a view that quietly stopped updating, with nothing
    // to read.
    let mut connected = false;
    // The fleet's identity as of the last subscription. A change across a reconnect is
    // the only proof the fleet *restarted* rather than merely dropped the stream.
    let mut last_epoch: Option<String> = None;
    // The last ledger `seq` read; 0 until one is.
    let mut cursor = 0;
    loop {
        match subscribe_status(
            &runtime,
            &endpoint,
            &mut connected,
            &mut last_epoch,
            &mut cursor,
        )
        .await
        {
            // The stream ended without an error — the fleet closed it.
            Ok(()) => tracing::info!("order status stream closed by the fleet; re-subscribing"),
            Err(e) => {
                if connected {
                    tracing::warn!("order status stream lost: {e}; retrying");
                } else {
                    tracing::debug!("order status stream unavailable: {e}");
                }
            }
        }
        connected = false;
        tokio::time::sleep(RESUBSCRIBE_DELAY).await;
    }
}

/// One subscription, from connect to close.
async fn subscribe_status(
    runtime: &Mutex<Runtime>,
    endpoint: &str,
    connected: &mut bool,
    last_epoch: &mut Option<String>,
    cursor: &mut u64,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Dialled per attempt rather than shared with the publisher: a reconnect has
    // to build a new connection anyway, and the same helper keeps the transport
    // decision (TLS or not) in one place (ADR-041).
    let channel = probe_tls::grpc::connect_first(endpoint, FLEET_CONNECT_TIMEOUT).await?;
    let mut client = OrderServiceClient::new(channel);
    // Empty id = every order. We are the upstream for all of them, and asking
    // per order would bring back the polling this stream replaced.
    let response = client
        .stream_order_status(StreamOrderStatusRequest {
            envelope: Some(envelope("")),
            order_id: String::new(),
            after_seq: *cursor,
        })
        .await?;
    // Only now: everything above can fail, and a failure before this point is
    // "still not up", not "lost what we had".
    *connected = true;

    // The fleet stamps its per-process identity in a response header. Read before
    // consuming the stream, so a restart with zero orders — an empty snapshot that looks
    // identical to "nothing happened" — is still detected. A restarted fleet with a
    // ledger still holds our orders, so each one in flight is asked about rather than
    // written off.
    let epoch = response
        .metadata()
        .get("fleet-epoch")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    if let Some(new_epoch) = &epoch {
        if last_epoch.as_deref().is_some_and(|prev| prev != new_epoch) {
            let (held, orphaned) = reconcile_after_restart(runtime, &mut client).await;
            tracing::warn!(
                "fleet restarted (epoch changed): {held} in-flight orders still held, \
                 {orphaned} unknown to it and orphaned"
            );
        }
        *last_epoch = Some(new_epoch.clone());
    }

    let mut stream = response.into_inner();
    tracing::info!("following the fleet's order status stream");

    while let Some(body) = stream.message().await? {
        // Keyed by **our** id, not the fleet's: the journal was written when we
        // published, before any Probe id existed. This is why `OrderStatus`
        // carries both.
        if let Some(update) = status_update(&body) {
            lock(runtime).journal.report(&body.external_id, update);
        }
        *cursor = (*cursor).max(body.seq);
    }
    Ok(())
}

/// A status frame as a journal update; `None` for a state we do not know.
fn status_update(body: &ProtoOrderStatus) -> Option<StatusUpdate> {
    Some(StatusUpdate {
        state: progress(body.state)?,
        reason: rejection_reason(body.rejection_reason),
        cancel_kind: cancel_kind(body.cancel_kind),
        mission_ids: body.linked_mission_ids.clone(),
        end_reason: end_reason(body.end_reason),
        payload_location: body.payload_location.as_ref().and_then(payload_location),
        payload_grounds: body.payload_location.as_ref().and_then(payload_grounds),
        cancel_refusal: body.cancel_refusal.as_ref().map(cancel_refusal),
        payload_identity: body.payload_identity.as_ref().map(payload_identity),
    })
}

/// What the fleet says of the payload's identity. A state newer than this build
/// is not said.
fn payload_identity(raw: &ProtoPayloadIdentity) -> PayloadIdentity {
    let state = match ProtoIdentityState::try_from(raw.state) {
        Ok(ProtoIdentityState::PayloadIdentityNotScanned) => Some(PayloadIdentityState::NotScanned),
        Ok(ProtoIdentityState::PayloadIdentityMatch) => Some(PayloadIdentityState::Match),
        Ok(ProtoIdentityState::PayloadIdentityMismatch) => Some(PayloadIdentityState::Mismatch),
        Ok(ProtoIdentityState::PayloadIdentityUnreadable) => Some(PayloadIdentityState::Unreadable),
        Ok(ProtoIdentityState::PayloadIdentityPersonConfirmed) => {
            Some(PayloadIdentityState::PersonConfirmed)
        }
        Ok(ProtoIdentityState::PayloadIdentityUnspecified) | Err(_) => None,
    };
    let said = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
    PayloadIdentity {
        expected: said(&raw.expected),
        scanned: said(&raw.scanned),
        state,
    }
}

/// Map why the order ended onto ours. `UNSPECIFIED` and a value newer than
/// this build become `None`: the state still stands without it.
fn end_reason(raw: i32) -> Option<EndReason> {
    Some(match ProtoEndReason::try_from(raw).ok()? {
        ProtoEndReason::UpstreamCancel => EndReason::UpstreamCancel,
        ProtoEndReason::DeadlineExceeded => EndReason::DeadlineExceeded,
        ProtoEndReason::OperatorCancel => EndReason::OperatorCancel,
        ProtoEndReason::TaskFailed => EndReason::TaskFailed,
        ProtoEndReason::EmergencyStop => EndReason::EmergencyStop,
        ProtoEndReason::CircuitBreaker => EndReason::CircuitBreaker,
        ProtoEndReason::RestoredUnclaimed => EndReason::RestoredUnclaimed,
        ProtoEndReason::SolutionStop => EndReason::SolutionStop,
        ProtoEndReason::WorldSwap => EndReason::WorldSwap,
        ProtoEndReason::SettledByPerson => EndReason::SettledByPerson,
        ProtoEndReason::RestartSuspect => EndReason::RestartSuspect,
        ProtoEndReason::UnreadableRecord => EndReason::UnreadableRecord,
        ProtoEndReason::PayloadMismatch => EndReason::PayloadMismatch,
        ProtoEndReason::Unspecified => return None,
    })
}

/// What the fleet says of the payload's place beside the place; `None` when it says
/// nothing.
fn payload_grounds(raw: &ProtoPayloadLocation) -> Option<PayloadGrounds> {
    let evidence = match ProtoPayloadEvidence::try_from(raw.evidence) {
        Ok(ProtoPayloadEvidence::RobotSensor) => Some(PayloadEvidence::RobotSensor),
        Ok(ProtoPayloadEvidence::EquipmentSensor) => Some(PayloadEvidence::EquipmentSensor),
        Ok(ProtoPayloadEvidence::Handshake) => Some(PayloadEvidence::Handshake),
        Ok(ProtoPayloadEvidence::Person) => Some(PayloadEvidence::Person),
        Ok(ProtoPayloadEvidence::Progress) => Some(PayloadEvidence::Progress),
        Ok(ProtoPayloadEvidence::PortSensor) => Some(PayloadEvidence::PortSensor),
        Ok(ProtoPayloadEvidence::Unspecified) | Err(_) => None,
    };
    let node_id = (!raw.node_id.is_empty()).then(|| raw.node_id.clone());
    let known_at_ms = (raw.known_at_ms != 0).then_some(raw.known_at_ms);
    let said = node_id.is_some() || evidence.is_some() || known_at_ms.is_some();
    said.then_some(PayloadGrounds {
        node_id,
        evidence,
        known_at_ms,
    })
}

/// Map where the payload is onto ours; an unset or newer kind is `None`.
fn payload_location(raw: &ProtoPayloadLocation) -> Option<PayloadLocation> {
    let named = |value: &str| (!value.is_empty()).then(|| value.to_owned());
    Some(match ProtoPayloadPlace::try_from(raw.kind).ok()? {
        ProtoPayloadPlace::Origin => PayloadLocation::Origin {
            target: named(&raw.target),
        },
        ProtoPayloadPlace::OnRobot => PayloadLocation::OnRobot {
            robot_id: raw.robot_id.clone(),
        },
        ProtoPayloadPlace::Destination => PayloadLocation::Destination {
            target: named(&raw.target),
        },
        ProtoPayloadPlace::Named => PayloadLocation::Named {
            place: raw.place.clone(),
        },
        ProtoPayloadPlace::Unknown => PayloadLocation::Unknown,
        ProtoPayloadPlace::Unspecified => return None,
    })
}

/// After a fleet restart, ask about every order still in flight here: apply what
/// the fleet answers, and orphan only the orders it answers `NOT_FOUND` for. Any
/// other error leaves the order in flight for the stream to settle. Returns
/// `(held, orphaned)`.
async fn reconcile_after_restart(
    runtime: &Mutex<Runtime>,
    client: &mut OrderServiceClient<tonic::transport::Channel>,
) -> (usize, usize) {
    let outstanding = lock(runtime).journal.outstanding();
    let (mut held, mut orphaned) = (0, 0);
    for order_id in outstanding {
        let answer = client
            .get_order_status(GetOrderStatusRequest {
                envelope: Some(envelope(&order_id)),
                order_id: order_id.clone(),
            })
            .await;
        let answer = answer.map(tonic::Response::into_inner);
        match settle_after_restart(&mut lock(runtime).journal, &order_id, answer) {
            Settled::Held => held += 1,
            Settled::Orphaned => orphaned += 1,
            Settled::Unanswered => {}
        }
    }
    (held, orphaned)
}

/// What one restarted-fleet answer did to an open order.
#[derive(Debug, PartialEq, Eq)]
enum Settled {
    /// The fleet still holds it; its answer was applied.
    Held,
    /// The fleet does not know it (`NOT_FOUND`): orphaned.
    Orphaned,
    /// No answer (any other error, or already settled): left for the stream.
    Unanswered,
}

/// Apply a restarted fleet's `GetOrderStatus` answer about `order_id`.
fn settle_after_restart(
    journal: &mut Journal,
    order_id: &str,
    answer: Result<ProtoOrderStatus, tonic::Status>,
) -> Settled {
    match answer {
        Ok(status) => {
            if let Some(update) = status_update(&status) {
                journal.report(order_id, update);
            }
            Settled::Held
        }
        Err(status) if status.code() == tonic::Code::NotFound => {
            if journal.orphan(order_id) {
                Settled::Orphaned
            } else {
                Settled::Unanswered
            }
        }
        Err(status) => {
            tracing::debug!("order {order_id} status not answered after a restart: {status}");
            Settled::Unanswered
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pushed scenario of two hourly rules, slower than any test run.
    fn hourly_snapshot() -> SimulationSnapshot {
        let rule = |name: &str| probe_proto::ordersim::ReservationRule {
            name: name.to_owned(),
            origin: "A".to_owned(),
            destination: "B".to_owned(),
            payload_type: "tote".to_owned(),
            period_secs: 3_600,
            ..Default::default()
        };
        SimulationSnapshot {
            rate: 1.0,
            seed: 42,
            reservations: vec![rule("first"), rule("second")],
            ..Default::default()
        }
    }

    /// `ORDER_SIM_START` reaches a scenario the Solution pushes, not only a schedule
    /// file: set to spread, a synced run's rules first fire inside their first period
    /// instead of all at one period out.
    #[test]
    fn a_synced_scenario_first_fires_as_order_sim_start_says() {
        let first_due = |start| {
            let scenario = scenario(&hourly_snapshot(), start).expect("a valid snapshot");
            scenario
                .set
                .views(0)
                .into_iter()
                .map(|v| v.next_due_in_ms.expect("an active rule"))
                .collect::<Vec<_>>()
        };
        assert_eq!(first_due(FirstFiring::OnePeriodOut), [3_600_000, 3_600_000]);
        let spread = first_due(FirstFiring::Spread);
        assert!(
            spread.iter().all(|&ms| ms < 3_600_000),
            "spread first firings fall inside the first period: {spread:?}"
        );
        assert_ne!(spread[0], spread[1], "each rule draws its own first firing");
    }

    /// What the scenario says of its first firings stands above `ORDER_SIM_START`; one that
    /// does not say goes by it. A start this simulator does not know refuses the scenario.
    #[test]
    fn a_scenarios_own_first_firing_stands_above_order_sim_start() {
        let env = [FirstFiring::OnePeriodOut, FirstFiring::Spread];
        for env in env {
            for (says, starts) in [
                (ProtoFirstFiring::Unspecified, env),
                (ProtoFirstFiring::OnePeriodOut, FirstFiring::OnePeriodOut),
                (ProtoFirstFiring::Spread, FirstFiring::Spread),
            ] {
                let mut snapshot = hourly_snapshot();
                snapshot.set_first_firing(says);
                let scenario = scenario(&snapshot, env).expect("a valid snapshot");
                assert_eq!(scenario.set.start(), starts, "{env:?}, {says:?}");
                let mut rt = waiting();
                rt.apply_sync(Some(scenario), "sol-1".to_owned(), "hash-1".to_owned());
                assert_eq!(rt.snapshot().first_firing, starts, "the console sees it");
            }
        }
        let mut snapshot = hourly_snapshot();
        snapshot.first_firing = 99;
        assert!(scenario(&snapshot, FirstFiring::Spread).is_err());
    }

    /// A journal with `ids` accepted and open.
    fn open_orders(ids: &[&str]) -> Journal {
        let mut journal = Journal::new(JOURNAL_CAP);
        for id in ids {
            journal.record(Publication {
                external_id: (*id).to_string(),
                schedule: "s".to_string(),
                origin: "A".to_string(),
                destination: "B".to_string(),
                payload_type: "tote".to_string(),
                sim_time_ms: 0,
                wall_time_ms: 0,
                outcome: Outcome::taken((*id).to_string()),
                snapshot_hash: None,
            });
        }
        journal
    }

    /// After a fleet restart only an order the fleet answers `NOT_FOUND` for is
    /// orphaned; an answered one takes the answer, and a failed call leaves the
    /// order open for the stream to settle.
    #[test]
    fn a_restarted_fleets_answers_settle_open_orders() {
        let mut journal = open_orders(&["held", "done", "lost", "silent"]);
        let status = |external_id: &str, state: OrderState| ProtoOrderStatus {
            external_id: external_id.to_string(),
            state: state as i32,
            ..Default::default()
        };

        assert_eq!(
            settle_after_restart(
                &mut journal,
                "held",
                Ok(status("held", OrderState::OrderProcessing))
            ),
            Settled::Held
        );
        assert_eq!(
            settle_after_restart(
                &mut journal,
                "done",
                Ok(status("done", OrderState::OrderCompleted))
            ),
            Settled::Held
        );
        assert_eq!(
            settle_after_restart(&mut journal, "lost", Err(tonic::Status::not_found("no"))),
            Settled::Orphaned
        );
        assert_eq!(
            settle_after_restart(
                &mut journal,
                "silent",
                Err(tonic::Status::unavailable("order ledger unavailable"))
            ),
            Settled::Unanswered
        );
        // Orphaning twice counts once.
        assert_eq!(
            settle_after_restart(&mut journal, "lost", Err(tonic::Status::not_found("no"))),
            Settled::Unanswered
        );

        assert_eq!(journal.outstanding(), ["held", "silent"]);
        assert_eq!(journal.tally().completed, 1);
        assert_eq!(journal.tally().orphaned, 1);
    }

    /// What the fleet of the test below has heard and done.
    #[derive(Default)]
    struct Heard {
        /// The withdrawals, by message id.
        withdrawals: Vec<String>,
        /// Each change of destination: its message id and where to.
        changes: Vec<(String, String)>,
        /// Where it takes the payload, once told; the requests it has carried out.
        goes_to: Option<String>,
        carried_out: Vec<String>,
    }

    /// A fleet whose robot has the payload of its one order: it refuses each withdrawal,
    /// and carries out a change of destination once. The answer to the first is lost.
    #[derive(Clone, Default)]
    struct LadenFleet(Arc<Mutex<Heard>>);

    impl LadenFleet {
        fn heard(&self) -> std::sync::MutexGuard<'_, Heard> {
            self.0.lock().expect("not poisoned")
        }
    }

    #[tonic::async_trait]
    impl probe_proto::order::order_service_server::OrderService for LadenFleet {
        type StreamOrderStatusStream = tonic::codegen::BoxStream<ProtoOrderStatus>;

        async fn submit_order(
            &self,
            _: tonic::Request<SubmitOrderRequest>,
        ) -> Result<tonic::Response<probe_proto::order::SubmitOrderResponse>, tonic::Status>
        {
            Err(tonic::Status::unimplemented("the test submits none"))
        }

        async fn get_order_status(
            &self,
            _: tonic::Request<GetOrderStatusRequest>,
        ) -> Result<tonic::Response<ProtoOrderStatus>, tonic::Status> {
            Err(tonic::Status::unimplemented("the test does not ask"))
        }

        /// The order as it stands, and the end of the stream.
        async fn stream_order_status(
            &self,
            _: tonic::Request<StreamOrderStatusRequest>,
        ) -> Result<tonic::Response<Self::StreamOrderStatusStream>, tonic::Status> {
            let heard = self.heard();
            let state = match heard.goes_to {
                Some(_) => OrderState::OrderCompleted,
                None => OrderState::OrderProcessing,
            };
            let refusal = |message_id: &String| ProtoCancelRefusal {
                message_id: message_id.clone(),
                reason: ProtoCancelRefusalReason::CancelRefusalPayloadAboard as i32,
            };
            let status = ProtoOrderStatus {
                external_id: "OSIM-1".to_owned(),
                state: state as i32,
                cancel_refusal: heard.withdrawals.last().map(refusal),
                payload_location: heard.goes_to.as_ref().map(|to| ProtoPayloadLocation {
                    kind: ProtoPayloadPlace::Destination as i32,
                    target: to.clone(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let stream = tonic::codegen::tokio_stream::iter([Ok(status)]);
            Ok(tonic::Response::new(Box::pin(stream)))
        }

        async fn cancel_order(
            &self,
            request: tonic::Request<CancelOrderRequest>,
        ) -> Result<tonic::Response<probe_proto::order::CancelOrderResponse>, tonic::Status>
        {
            let envelope = request.into_inner().envelope.expect("an envelope");
            self.heard().withdrawals.push(envelope.message_id);
            Ok(tonic::Response::new(
                probe_proto::order::CancelOrderResponse {
                    envelope: None,
                    accepted: true,
                },
            ))
        }

        async fn change_order_priority(
            &self,
            _: tonic::Request<probe_proto::order::ChangeOrderPriorityRequest>,
        ) -> Result<tonic::Response<probe_proto::order::ChangeOrderPriorityResponse>, tonic::Status>
        {
            Err(tonic::Status::unimplemented("the test changes none"))
        }

        async fn change_order_destination(
            &self,
            request: tonic::Request<ChangeOrderDestinationRequest>,
        ) -> Result<
            tonic::Response<probe_proto::order::ChangeOrderDestinationResponse>,
            tonic::Status,
        > {
            let request = request.into_inner();
            assert_eq!(request.external_id, "OSIM-1");
            let id = request.envelope.expect("an envelope").message_id;
            let mut heard = self.heard();
            heard
                .changes
                .push((id.clone(), request.destination.clone()));
            if !heard.carried_out.contains(&id) {
                heard.carried_out.push(id);
                heard.goes_to = Some(request.destination);
            }
            if heard.changes.len() == 1 {
                return Err(tonic::Status::unavailable("the answer is lost"));
            }
            Ok(tonic::Response::new(
                probe_proto::order::ChangeOrderDestinationResponse {
                    accepted: true,
                    ..Default::default()
                },
            ))
        }
    }

    /// Over the wire: the withdrawal a person makes at the console is refused, so the payload
    /// is asked to go where the scenario says. The answer is lost, the same request goes out
    /// again and is carried out once, and the order comes to its end there.
    #[tokio::test]
    async fn a_refused_withdrawal_has_the_fleet_take_the_payload_elsewhere() {
        use probe_proto::order::order_service_server::OrderServiceServer;

        let fleet = LadenFleet::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let incoming = tonic::transport::server::TcpIncoming::from(listener);
        tokio::spawn(
            tonic::transport::Server::builder()
                .add_service(OrderServiceServer::new(fleet.clone()))
                .serve_with_incoming(incoming),
        );
        let mut rt = waiting();
        rt.cancel_destination = Some("P-RETURNS".to_owned());
        rt.journal = open_orders(&["OSIM-1"]);
        let runtime = Mutex::new(rt);
        let hear = async || {
            subscribe_status(&runtime, &url, &mut false, &mut None, &mut 0)
                .await
                .expect("the fleet answers");
        };

        let withdrawer = FleetWithdrawer { url: url.clone() };
        assert_eq!(withdrawer.withdraw("OSIM-1").await, Ok(true));
        hear().await;
        send_changes(&runtime, &url, 0).await;
        send_changes(&runtime, &url, 500).await;
        assert_eq!(
            fleet.heard().changes.len(),
            1,
            "it waits before it asks again"
        );
        send_changes(&runtime, &url, 1_000).await;
        {
            let heard = fleet.heard();
            let [first, again] = &heard.changes[..] else {
                panic!("asked twice: {:?}", heard.changes);
            };
            assert_eq!(first, again, "the same request");
            assert_eq!(first.1, "P-RETURNS");
            assert_eq!(heard.carried_out.len(), 1);
        }
        hear().await;

        let snapshot = lock(&runtime).snapshot();
        let tally = snapshot.tally;
        assert_eq!((tally.cancel_refused, tally.destination_changed), (1, 1));
        assert_eq!((tally.completed, tally.in_flight()), (1, 0));
        assert_eq!((tally.cancelled, tally.failed), (0, 0));
        let row = serde_json::to_value(&snapshot.recent[0].outcome).unwrap();
        assert_eq!(row["cancel_refusal"], "payload_aboard");
        assert_eq!(row["diverted_to"], "P-RETURNS");
        assert_eq!(row["payload_location"]["target"], "P-RETURNS");
    }

    /// A reservation's payload id goes with every order it sends, and what the fleet
    /// says of the payload's identity is kept on the publication, past reports that
    /// say nothing of it.
    #[test]
    fn a_payload_id_is_sent_and_what_was_read_is_kept() {
        let mut station = Schedule::new("s", "A", "B", "tote", 5);
        station.payload_id = Some("C-1".to_owned());
        let mut set = ScheduleSet::new(vec![station], 1).expect("a schedule");
        let due = set.due(5_000).remove(0);
        assert_eq!(submit_request("OSIM-1", &due).payload_id, "C-1");

        let mut journal = open_orders(&["o1"]);
        let frame = |identity| ProtoOrderStatus {
            state: OrderState::OrderProcessing as i32,
            payload_identity: identity,
            ..Default::default()
        };
        let read = probe_proto::order::PayloadIdentity {
            expected: "C-1".to_owned(),
            scanned: "C-2".to_owned(),
            state: probe_proto::order::PayloadIdentityState::PayloadIdentityMismatch as i32,
        };
        for body in [frame(Some(read)), frame(None)] {
            journal.report("o1", status_update(&body).expect("a known state"));
        }
        let row = serde_json::to_value(&journal.recent()[0].outcome).unwrap();
        assert_eq!(
            row["payload_identity"],
            serde_json::json!({ "expected": "C-1", "scanned": "C-2", "state": "mismatch" })
        );
    }

    /// What the fleet says of the payload's place rides along with the place; a fleet that
    /// says nothing of it leaves nothing.
    #[test]
    fn a_status_keeps_how_the_payloads_place_is_known() {
        let heard = |location: ProtoPayloadLocation| {
            let body = ProtoOrderStatus {
                state: OrderState::OrderFailed as i32,
                payload_location: Some(location),
                ..Default::default()
            };
            status_update(&body).expect("a known state").payload_grounds
        };
        let aboard = ProtoPayloadLocation {
            kind: ProtoPayloadPlace::OnRobot as i32,
            robot_id: "r1".to_owned(),
            ..Default::default()
        };
        assert_eq!(heard(aboard.clone()), None);
        for (raw, evidence) in [
            (1, PayloadEvidence::RobotSensor),
            (2, PayloadEvidence::EquipmentSensor),
            (3, PayloadEvidence::Handshake),
            (4, PayloadEvidence::Person),
            (5, PayloadEvidence::Progress),
            (6, PayloadEvidence::PortSensor),
        ] {
            let said = ProtoPayloadLocation {
                node_id: "B".to_owned(),
                evidence: raw,
                known_at_ms: 1_700,
                ..aboard.clone()
            };
            assert_eq!(
                heard(said),
                Some(PayloadGrounds {
                    node_id: Some("B".to_owned()),
                    evidence: Some(evidence),
                    known_at_ms: Some(1_700),
                })
            );
        }
    }

    /// Every reason the contract has is told apart, so one the fleet gives is not counted
    /// as unknown.
    #[test]
    fn every_reason_not_to_change_a_destination_is_known() {
        let known = (1..=8).map(destination_refusal);
        let known: Vec<_> = known.map(|why| why.expect("known")).collect();
        for (i, why) in known.iter().enumerate() {
            assert!(!known[..i].contains(why), "{why:?} twice");
        }
        assert_eq!(destination_refusal(0), None);
        assert_eq!(
            destination_refusal(9),
            None,
            "none added to the contract since"
        );
    }

    /// A runtime as it stands right after boot: nothing has given it a scenario.
    fn waiting() -> Runtime {
        Runtime {
            schedules: ScheduleSet::empty(1),
            journal: Journal::new(JOURNAL_CAP),
            rate: 1.0,
            injector: CancelInjector::new(0.0, CANCEL_SPAN_MS, 1),
            cancel_destination: None,
            elapsed_ms: 0,
            running: false,
            seed: 1,
            solution_id: None,
            snapshot_hash: None,
            config_source: ConfigSource::None,
        }
    }

    /// ADR-070: the run bar is not a way to start the simulator.
    ///
    /// Without this refusal one console button would bypass the solution start and put
    /// the live/simulation split back in the hands of whoever is looking at the screen.
    #[test]
    fn the_run_bar_cannot_start_a_simulator_no_solution_started() {
        let mut rt = waiting();
        assert_eq!(
            rt.control(Control::Start),
            ControlOutcome::NotStartedByASolution
        );
        assert!(!rt.running, "refused means it did not start");
    }

    /// Once a solution has started it, stopping and resuming is what this bar is for.
    #[test]
    fn a_synced_run_can_be_stopped_and_resumed() {
        let mut rt = waiting();
        // A `SyncSimulation` scenario sets the binding and the source together.
        rt.apply_sync(None, "sol-1".to_owned(), "hash-1".to_owned());
        assert_eq!(rt.config_source, ConfigSource::Sync);

        assert_eq!(rt.control(Control::Stop), ControlOutcome::Applied);
        assert!(!rt.running);
        assert_eq!(rt.control(Control::Start), ControlOutcome::Applied);
        assert!(rt.running, "resuming a synced run is what this bar is for");
    }

    /// Withdrawing the scenario stops the simulator — the path by which a solution stop
    /// halts it (ADR-070). No new contract is needed: an empty snapshot is the stop.
    ///
    /// This pins the simulator's side of that promise; the solution-side wiring is
    /// `release_simulation`.
    #[test]
    fn taking_the_scenario_back_idles_the_simulator() {
        let mut rt = waiting();
        let set = ScheduleSet::new(
            vec![Schedule {
                name: "loop".to_owned(),
                origin: "A".to_owned(),
                destination: "B".to_owned(),
                payload_type: "tote".to_owned(),
                period_secs: 5,
                jitter_secs: 0,
                priority: 0,
                limit: None,
                paused: false,
                extra_json: None,
                payload_id: None,
                steps: Vec::new(),
            }],
            42,
        )
        .expect("one valid rule");
        let scenario = Scenario {
            set,
            rate: 1.0,
            cancel_rate: 0.0,
            cancel_destination: None,
            seed: 42,
        };
        rt.apply_sync(Some(scenario), "sol-1".to_owned(), "hash-1".to_owned());
        assert!(rt.running, "a scenario with rules starts publishing");

        let count = rt.apply_sync(None, "sol-1".to_owned(), "hash-empty".to_owned());
        assert_eq!(count, 0);
        assert!(!rt.running, "an empty snapshot is the stop");
        assert!(
            rt.schedules.schedules().is_empty(),
            "the rules are gone, not paused"
        );
    }

    /// Saving one reservation of a running scenario pushes all of them again. The rules
    /// it did not change go on: a limit is not counted from zero again, and the next
    /// order comes when it was going to.
    #[test]
    fn an_edit_to_one_reservation_leaves_the_others_where_they_were() {
        let mut snapshot = hourly_snapshot();
        for (name, limit) in [("third", Some(1)), ("paused", None)] {
            snapshot
                .reservations
                .push(probe_proto::ordersim::ReservationRule {
                    name: name.to_owned(),
                    limit,
                    paused: name == "paused",
                    ..snapshot.reservations[0].clone()
                });
        }
        let sync = |rt: &mut Runtime, snapshot: &SimulationSnapshot, hash: &str| {
            let prepared = scenario(snapshot, FirstFiring::OnePeriodOut).expect("valid");
            rt.apply_sync(Some(prepared), "sol-1".to_owned(), hash.to_owned());
        };
        let mut rt = waiting();
        sync(&mut rt, &snapshot, "hash-1");
        rt.elapsed_ms = 3_600_000;
        assert_eq!(rt.schedules.due(rt.elapsed_ms).len(), 3);
        rt.elapsed_ms += 600_000;

        snapshot.reservations[1].period_secs = 60;
        snapshot.reservations[3].paused = false;
        sync(&mut rt, &snapshot, "hash-2");
        let now: Vec<_> = rt
            .schedules
            .views(rt.elapsed_ms)
            .into_iter()
            .map(|v| (v.name, v.published, v.next_due_in_ms))
            .collect();
        assert_eq!(
            now,
            [
                ("first".to_owned(), 1, Some(3_000_000)),
                ("second".to_owned(), 1, Some(60_000)),
                ("third".to_owned(), 1, None),
                ("paused".to_owned(), 0, Some(3_600_000)),
            ]
        );

        rt.apply_sync(None, "sol-1".to_owned(), "hash-none".to_owned());
        sync(&mut rt, &snapshot, "hash-2");
        assert_eq!(
            rt.schedules.published(),
            [0; 4],
            "a scenario started again counts from zero"
        );
    }

    /// Which orders are withdrawn follows the scenario's seed, so two runs of one
    /// scenario withdraw the same ones.
    #[test]
    fn the_scenarios_seed_and_a_reset_reach_the_cancel_draw() {
        fn drawn(injector: &mut CancelInjector) -> Vec<String> {
            for i in 0..40 {
                injector.consider(&format!("o-{i}"), 0);
            }
            injector.due(u64::MAX)
        }
        let expected = drawn(&mut CancelInjector::new(0.5, CANCEL_SPAN_MS, 42));
        let mut rt = waiting();
        let mut snapshot = hourly_snapshot();
        snapshot.cancel_rate = 0.5;
        let prepared = scenario(&snapshot, FirstFiring::OnePeriodOut).expect("valid");
        rt.apply_sync(Some(prepared), "sol-1".to_owned(), "hash-1".to_owned());
        assert_eq!(drawn(&mut rt.injector), expected);

        rt.injector.consider("of the run before", 3_600_000);
        rt.control(Control::Reset);
        assert_eq!(drawn(&mut rt.injector), expected, "a reset run draws alike");
    }

    /// The development path (`dev-schedule` file) must be resumable too — whoever
    /// supplied the file already asked for a run. Shipped builds have no such source, so
    /// `None` there means "no solution started it".
    #[test]
    fn a_file_run_is_startable_because_someone_asked_for_it() {
        let mut rt = waiting();
        rt.config_source = ConfigSource::File;
        assert_eq!(rt.control(Control::Start), ControlOutcome::Applied);
        assert!(rt.running);
    }
}

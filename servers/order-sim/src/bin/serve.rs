//! Order Simulation server runner (TASK-066 ①·②-a).
//!
//! Reads a schedule file, then publishes orders to the Fleet's gRPC
//! `OrderService` (`proto/order.proto`) as each rule comes due. It is a
//! **separate process on purpose**: an upstream system that lives outside our
//! address space is what makes the integration path (clock skew, ordering,
//! duplicates, reconnection) testable at all — folding it in would make the
//! stand-in less like the MES it stands for (#122).
//!
//! ②-a added the console's read surface (`GET /state`, `src/http.rs`): what we
//! sent, and what the fleet says became of it — without the second half the
//! 대조 view could only ever show one side.
//!
//! ②-b2 changed how that half arrives. The fleet **pushes** it now
//! (`StreamOrderStatus`), so there is no reconcile pass, no batch size, and no
//! rotating cursor to keep the tail of a long queue from starving. A state that
//! came and went between two polls used to be invisible; now it is a frame.
//!
//! ```text
//! ORDER_SIM_SCHEDULE=deploy/examples/demo-order-schedule.json \
//! JWT_SECRET=<Solution 과 동일> FLEET_GRPC_URL=http://127.0.0.1:21061 \
//! cargo run -p probe-order-sim-server --features serve,dev-schedule --bin order-sim-serve
//! ```
//!
//! Without `dev-schedule` the simulator comes up **waiting**: a solution starting
//! in simulation mode pushes the scenario in and that is what sets it running
//! (ADR-070). Booting is not starting.
//!
//! | Env | Default | Meaning |
//! |-----|---------|---------|
//! | `ORDER_SIM_SCHEDULE` | *(unset)* | Schedule file — **`dev-schedule` builds only** (ADR-070 결정 5). The scenario's home is the Solution DB via `SyncSimulation`; a shipped binary refuses this variable rather than ignoring it |
//! | `JWT_SECRET` | *(required)* | Shared HS256 secret — same value as Solution/Fleet |
//! | `FLEET_GRPC_URL` | `http://127.0.0.1:21061` | Fleet `OrderService` endpoint |
//! | `ORDER_SIM_HTTP_ADDR` | `0.0.0.0:21071` | Where the console reads `/state` |
//! | `ORDER_SIM_GRPC_ADDR` | `0.0.0.0:21081` | Where the Solution pushes `SyncSimulation` (ADR-043) |
//! | `ORDER_SIM_PEER_ADDR` | `127.0.0.1:21091` | Where the host's agent asks "safe to stop?" (ADR-048 §5) — loopback and plaintext by design |
//! | `ORDER_SIM_SEED` | `1` | Fallback RNG seed (BR-004) — a synced scenario carries its own |
//! | `ORDER_SIM_RATE` | `1.0` | Fallback speed multiplier — `10` runs a 10-min cycle in 1 min |
//! | `ORDER_SIM_CANCEL_RATE` | `0.0` | Fallback share of publications withdrawn on purpose (ADR-034) |

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use probe_order_sim_server::http::{
    Control, ControlOutcome, OrderWithdrawer, RunControl, SharedRuntime, SnapshotSource,
    TokenVerifier,
};
use probe_order_sim_server::{
    CancelInjector, CancelKind, ConfigSource, DueOrder, Journal, OrderProgress, Outcome,
    Publication, RejectionReason, Schedule, ScheduleSet, ScheduleStep, SimSnapshot, StatusUpdate,
    SyncDecision, sync_decision,
};
use probe_proto::common::MessageEnvelope;
use probe_proto::order::order_service_client::OrderServiceClient;
use probe_proto::order::{
    CancelKind as ProtoCancelKind, CancelOrderRequest, OrderState, OrderStep as ProtoOrderStep,
    RejectionReason as ProtoRejectionReason, StepKind as ProtoStepKind, StreamOrderStatusRequest,
    SubmitOrderRequest,
};
use probe_proto::ordersim::order_sim_sync_service_server::{
    OrderSimSyncService, OrderSimSyncServiceServer,
};
use probe_proto::ordersim::{SimulationSnapshot, SyncSimulationRequest, SyncSimulationResponse};

// All defaults sit below every OS's dynamic/ephemeral range — Linux 32768–60999,
// Windows/macOS 49152–65535 — so no source-port steal or WinNAT/Hyper-V exclusion
// can break the bind (ADR-057, F1).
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
    cancel_rate: f64,
    /// Sim ms, **accumulated** rather than read off a start instant — that is
    /// what makes stopping possible. Against a fixed origin a stopped run keeps
    /// aging, and resuming would fire every rule that came due while it was
    /// held: an operator who paused for lunch would come back to a burst the
    /// site never produced (제어 API ②-b2).
    elapsed_ms: u64,
    /// Whether the loop is issuing orders.
    running: bool,
    /// Seed the rules were built from — `reset` reproduces the same run (BR-004).
    seed: u64,
    /// The solution this instance serves, once a `SyncSimulation` binds it
    /// (B33 ⓐ). A file/env run never learns one.
    solution_id: Option<String>,
    /// Hash of the scenario in force — stamped on every publication so
    /// 재현 = (seed, hash) survives runtime edits (ADR-043).
    snapshot_hash: Option<String>,
    /// Which config is live: file fallback, synced snapshot, or neither.
    config_source: ConfigSource,
}

impl SnapshotSource for Runtime {
    fn snapshot(&self) -> SimSnapshot {
        SimSnapshot {
            running: self.running,
            rate: self.rate,
            cancel_rate: self.cancel_rate,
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
    /// `reset` does **not** touch the external id counter — that lives in the
    /// publish loop and keeps counting, because ids the fleet has already seen
    /// come back as `DuplicateOrder` (#125 실측: restarting the simulator is
    /// exactly how that trap is sprung).
    fn control(&mut self, control: Control) -> ControlOutcome {
        match control {
            // **켜는 것은 솔루션 시작이다** (ADR-070 결정 4). 이 막대는 도는 시나리오를
            // 멈추고 잇는 자리이므로, 아무 솔루션도 켜지 않은 시뮬레이터에는 이을 것이
            // 없다 — 여기서 켤 수 있게 두면 라이브/시뮬 구분이 화면을 보는 사람 손에
            // 다시 놓인다.
            //
            // 판정 기준이 `running` 이 아니라 **시나리오의 출처**인 이유가 둘이다.
            // ① 멈춰 세운 시나리오는 다시 이을 수 있어야 한다(그것이 이 버튼의 본래
            // 쓰임이다) ② 개발 경로(`dev-schedule` 파일)도 켤 수 있어야 한다 — 그 파일을
            // 준 사람이 이미 「돌려라」를 말했고, S1 이 같은 근거로 부팅 예외를 남겼다.
            // 출하 빌드에는 파일 경로가 없으므로 `None` = 「솔루션이 안 켰다」와 같다.
            Control::Start if self.config_source == ConfigSource::None => {
                return ControlOutcome::NotStartedByASolution;
            }
            Control::Start => self.running = true,
            Control::Stop => self.running = false,
            Control::Reset => {
                self.elapsed_ms = 0;
                self.schedules.reset(self.seed);
                self.journal = Journal::new(JOURNAL_CAP);
            }
        }
        ControlOutcome::Applied
    }

    /// Adopt a synced scenario (ADR-043) — 다음 발행 판정부터.
    ///
    /// The new set is rebased to the clock as it stands, so nothing bursts and
    /// nothing already published is touched: the journal, its pending set and
    /// the elapsed clock all carry on. `None` = the solution deactivated its
    /// scenario — the rules clear and the simulator idles, explicitly.
    fn apply_sync(
        &mut self,
        snapshot: Option<(ScheduleSet, f64, f64, u64)>,
        solution_id: String,
        hash: String,
    ) -> usize {
        let count = if let Some((mut set, rate, cancel_rate, seed)) = snapshot {
            set.rebase(self.elapsed_ms);
            let count = set.schedules().len();
            self.schedules = set;
            self.rate = rate;
            self.cancel_rate = cancel_rate;
            self.seed = seed;
            count
        } else {
            self.schedules = ScheduleSet::empty(self.seed);
            0
        };
        self.solution_id = Some(solution_id);
        self.snapshot_hash = Some(hash);
        self.config_source = ConfigSource::Sync;
        // **솔루션 시작이 시뮬레이터를 켠다** (ADR-070 결정 3). 스냅샷이 왔다는 것은
        // 그 솔루션이 `Running(Simulation)` 이라는 뜻이고(`sync_simulation` 의 SQL 필터가
        // 라이브를 이미 걸러 낸다 — ADR-043), 시나리오를 거둬 가면 멎는다.
        //
        // 그래서 새 계약이 필요 없다: **결속이 곧 발행 게이트다.** 운영자가 실행 바로
        // 세워 둔 상태는 다음 동기화가 덮는데, 그것이 맞다 — 정지는 「이 시나리오를
        // 그만」이지 「이 솔루션을 그만」이 아니고, 후자는 솔루션 정지가 말한다.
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
            Ok(Schedule {
                name: r.name.clone(),
                origin: r.origin.clone(),
                destination: r.destination.clone(),
                payload_type: r.payload_type.clone(),
                period_secs: r.period_secs,
                jitter_secs: r.jitter_secs,
                priority: r.priority,
                limit: r.limit,
                paused: r.paused,
                extra_json,
                steps: r
                    .steps
                    .iter()
                    .map(|s| ScheduleStep {
                        kind: match ProtoStepKind::try_from(s.kind) {
                            Ok(ProtoStepKind::StepPick) => "pick",
                            Ok(ProtoStepKind::StepDrop) => "drop",
                            Ok(ProtoStepKind::StepWorkInstruction) => "work_instruction",
                            _ => "move",
                        }
                        .to_string(),
                        target: s.target.clone(),
                    })
                    .collect(),
            })
        })
        .collect()
}

/// The Solution's push surface (ADR-043) — `SyncSimulation` over gRPC.
struct SyncService {
    runtime: Arc<Mutex<Runtime>>,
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
        let prepared = match &body.snapshot {
            Some(snap) => {
                if !(snap.rate.is_finite() && snap.rate > 0.0) {
                    return Err(tonic::Status::invalid_argument(
                        "rate must be a positive number",
                    ));
                }
                if !(snap.cancel_rate.is_finite() && (0.0..=1.0).contains(&snap.cancel_rate)) {
                    return Err(tonic::Status::invalid_argument(
                        "cancel_rate must be between 0.0 and 1.0",
                    ));
                }
                let set = ScheduleSet::new(
                    schedules_from(snap).map_err(tonic::Status::invalid_argument)?,
                    snap.seed,
                )
                .map_err(|e| tonic::Status::invalid_argument(e.to_string()))?;
                Some((set, snap.rate, snap.cancel_rate, snap.seed))
            }
            None => None,
        };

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
            .add_service(OrderSimSyncServiceServer::new(SyncService { runtime }))
            .serve(socket)
            .await
        {
            tracing::error!("order-sim sync surface stopped: {e}");
        }
    });
    Ok(())
}

/// [`SafetySource`](probe_order_sim_server::managed::SafetySource) over the
/// shared runtime — the agent's half of the lower axis (TASK-064 ②-a).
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

/// Build the submit request for one due order.
///
/// The upstream identifier goes in the envelope's `correlation_id`: that is the
/// id the Fleet echoes back on every status report, so it is what lets this
/// process match "what I sent" to "what the fleet says happened" — the whole
/// point of the 대조 view.
fn submit_request(external_id: &str, due: &DueOrder) -> SubmitOrderRequest {
    SubmitOrderRequest {
        envelope: Some(envelope(external_id)),
        order_source: "ORDER_SIM".to_string(),
        // 오더 시뮬은 **운반만** 낸다 — 기본값이 그것이라 값을 고르는 자리가 아니다.
        kind: probe_proto::order::OrderKind::Transport as i32,
        source_zone_id: due.origin.clone(),
        dest_zone_id: due.destination.clone(),
        payload_type: due.payload_type.clone(),
        priority: i32::try_from(due.priority).unwrap_or(i32::MAX),
        // Empty = this station sends nothing. A silent failure here would look
        // identical, so it says so.
        steps: due
            .steps
            .iter()
            .map(|s| ProtoOrderStep {
                kind: match s.kind.as_str() {
                    "pick" => ProtoStepKind::StepPick as i32,
                    "drop" => ProtoStepKind::StepDrop as i32,
                    "work_instruction" => ProtoStepKind::StepWorkInstruction as i32,
                    _ => ProtoStepKind::StepMove as i32,
                },
                target: s.target.clone(),
            })
            .collect(),
        extra_json: due.extra_json.as_ref().map_or_else(String::new, |v| {
            serde_json::to_string(v).unwrap_or_else(|e| {
                tracing::error!("extra_json could not be serialized, sending none: {e}");
                String::new()
            })
        }),
        // 오더 시뮬은 작업양식을 안 낸다 — 운반 전용이라 이 둘은 비어 있다 (TASK-064 ④-b-①).
        template_id: String::new(),
        template_bindings: std::collections::HashMap::new(),
        // SW 업데이트도 안 낸다 — 운반 전용이라 이 둘도 비어 있다 (TASK-064 ④-b-②b).
        release_id: String::new(),
        robots: Vec::new(),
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
/// The three outcomes are kept apart on purpose: *refused* is the fleet's
/// judgement and *unreachable* is nobody's — folding them together would let a
/// dead network read as a rejected order in the 대조 counters.
async fn submit_one(
    client: &mut OrderServiceClient<tonic::transport::Channel>,
    external_id: &str,
    name: &str,
    due: &DueOrder,
    elapsed_ms: u64,
    injector: &mut CancelInjector,
) -> Outcome {
    match client.submit_order(submit_request(external_id, due)).await {
        Ok(response) => {
            let body = response.into_inner();
            if body.success {
                println!(
                    "publish {external_id}: {name} — {} → {}",
                    due.origin, due.destination
                );
                injector.consider(external_id, elapsed_ms);
                Outcome::Accepted {
                    order_id: body.order_id,
                    state: OrderProgress::Received,
                    reason: None,
                    cancel_kind: None,
                    // Not split yet — the fleet mints missions on its own tick,
                    // and the stream tells us when it has.
                    mission_ids: Vec::new(),
                }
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
            Outcome::Unreachable {
                message: e.to_string(),
            }
        }
    }
}

/// The fleet client, as the HTTP surface sees it.
///
/// Cancellation has two origins — the rate dial's background noise and the
/// operator aiming at a row — and **one path out**. Two call sites building
/// their own request is how the same fact starts being told two ways (KB #33);
/// the console pressing 취소 must reach the fleet exactly as the injector does.
struct FleetWithdrawer {
    client: OrderServiceClient<tonic::transport::Channel>,
}

#[async_trait::async_trait]
impl probe_order_sim_server::http::OrderWithdrawer for FleetWithdrawer {
    async fn withdraw(&self, external_id: &str) -> Result<bool, String> {
        // Cloning is the tonic idiom: the channel is shared and cheap to clone,
        // and `cancel_order` needs `&mut`.
        let mut client = self.client.clone();
        match client.cancel_order(cancel_request(external_id)).await {
            Ok(response) => Ok(response.into_inner().accepted),
            Err(status) => Err(status.to_string()),
        }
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
    }
}

/// Map the wire state onto ours. An unknown discriminant is left unreported
/// rather than guessed — a made-up state in the 대조 view is worse than a gap.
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
    }
}

/// Map the refusal vocabulary onto ours (ADR-034). `UNSPECIFIED` — and anything
/// this build does not know — becomes `None`: it counts as a refusal but not in
/// the distribution, so a gap shows up as two numbers disagreeing.
fn rejection_reason(raw: i32) -> Option<RejectionReason> {
    match ProtoRejectionReason::try_from(raw).ok()? {
        ProtoRejectionReason::RejectionFleetNotReady => Some(RejectionReason::FleetNotReady),
        ProtoRejectionReason::RejectionDuplicateOrder => Some(RejectionReason::DuplicateOrder),
        ProtoRejectionReason::RejectionQueueOverflow => Some(RejectionReason::QueueOverflow),
        ProtoRejectionReason::RejectionDestinationUnavailable => {
            Some(RejectionReason::DestinationUnavailable)
        }
        ProtoRejectionReason::RejectionNoRoute => Some(RejectionReason::NoRoute),
        ProtoRejectionReason::RejectionNoCapableRobot => Some(RejectionReason::NoCapableRobot),
        ProtoRejectionReason::RejectionPositionUnknown => Some(RejectionReason::PositionUnknown),
        // 작업양식 거부(④-b-①)·로봇 지목 거부(④-b-②)·service_point 없음(④-b-②b)은 이
        // 시뮬에 도달할 수 없다 — 오더 시뮬은 운반만 낸다. 그래도 도착하면 `UNSPECIFIED` 와
        // 같이 다룬다: 거부로는 세되 분포에는 안 넣는다(모르는 사유에 없는 바를 만들지 않는다).
        ProtoRejectionReason::RejectionUnspecified
        | ProtoRejectionReason::RejectionUnknownJobTemplate
        | ProtoRejectionReason::RejectionUnboundTemplateBinding
        | ProtoRejectionReason::RejectionUnknownRobot
        | ProtoRejectionReason::RejectionNoServicePoint => None,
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
/// The scenario's home is the Solution DB, pushed in over `SyncSimulation`
/// (ADR-043 ⑤). A shipped binary has **no other way in**: `ORDER_SIM_SCHEDULE`
/// lives behind the `dev-schedule` feature (ADR-070 결정 5), because a file
/// path is a second entrance that also skips the live/simulation split — the
/// simulator would publish with no solution having started it.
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
    Ok(Some((
        ScheduleSet::from_json(&json, seed()?)?,
        ConfigSource::File,
    )))
}

/// A shipped binary has no file entrance (ADR-070 결정 5).
///
/// The variable is **refused, not ignored**: an operator who set it expects
/// orders, and a simulator that quietly waits for a solution instead would look
/// broken in exactly the way that is hardest to diagnose.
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

/// What the operator sees at startup — the reservations and where they came
/// from, spelled out (#132 port-banner lesson: an empty simulator and a broken
/// one look identical unless the banner says which).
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
            if s.paused { " [일시정지]" } else { "" }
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
                // client_ca deliberately stripped (fleet WS idiom): with
                // ADR-043 this process legitimately carries PROBE_TLS_CLIENT_CA
                // for the SyncSimulation gRPC surface, and passing it through
                // here would make /state demand a client certificate the
                // console cannot present — its identity is the bearer token
                // (실환경 검증이 실제로 잡은 결함, #135).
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

/// Default to info, not ERROR: the plaintext and certificate-expiry warnings are
/// the whole point of emitting them (#130). Same policy as the other two servers.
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

    let (schedules, config_source, rate, verifier) = configure()?;
    let cancel_rate = cancel_rate()?;
    let url = std::env::var("FLEET_GRPC_URL").unwrap_or_else(|_| DEFAULT_FLEET_URL.to_string());
    // Same helper the Solution server dials with, so both reach the fleet over
    // the same transport — one of them speaking plaintext while the other
    // presents a certificate is a failure that only shows up in production.
    let channel = probe_tls::grpc::endpoint(&url)?.connect().await?;
    let mut client = OrderServiceClient::new(channel);
    let withdrawer = Arc::new(FleetWithdrawer {
        client: client.clone(),
    });
    banner(&schedules, config_source, &url, rate);
    if cancel_rate > 0.0 {
        println!(
            "order-sim: cancel injection {}% of publications",
            cancel_rate * 100.0
        );
    }

    let seed = seed()?;
    let mut injector = CancelInjector::new(cancel_rate, CANCEL_SPAN_MS, seed);
    let runtime = Arc::new(Mutex::new(Runtime {
        schedules,
        journal: Journal::new(JOURNAL_CAP),
        rate,
        cancel_rate,
        elapsed_ms: 0,
        // **기동 ≠ 시작** (ADR-070 결정 3). 프로세스가 떠 있는 것과 시뮬레이션이
        // 도는 것은 다른 사실이고, 켜는 쪽은 **솔루션 시작**이다 — 스냅샷이 도착하면
        // `apply_sync` 가 올린다.
        //
        // 원래 여기 있던 주석은 *"idle 로 뜨면 기동 실패와 구분이 안 된다"* 였고 그 우려는
        // 정당했다. 답은 발행을 켜 두는 것이 아니라 **`/state` 가 셋을 함께 말하는 것**이다 —
        // `running` · `config_source` · 결속(`solution_id`). 「떠 있고 대기 중」과
        // 「안 떠 있음」은 그 셋으로 갈린다.
        //
        // 예외 하나: `ORDER_SIM_SCHEDULE` 로 규칙을 **명시적으로 준** 실행은 개발 경로이고,
        // 거기서는 기동이 곧 시작이다(그 파일을 준 사람이 이미 「돌려라」를 말했다).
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
    serve_sync(Arc::clone(&runtime))?;
    // The agent's lower axis. Opened last of the three so the two surfaces that
    // actually run the simulation are up before anything can be asked whether
    // it is safe to take them down.
    serve_managed(Arc::clone(&runtime))?;

    // The fleet pushes status from here on (슬라이스 ②-b2). Spawned rather than
    // folded into the loop below: publishing and following are independent, and
    // a reconnect must not hold up the next publication.
    tokio::spawn(follow_status(Arc::clone(&runtime), url.clone()));

    let mut last = std::time::Instant::now();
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
            // The multiplier lives on the runtime, not in a startup variable —
            // a synced scenario's rate takes effect on the very next poll
            // (ADR-043: 다음 발행 판정부터). Same for the injection dial below.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let delta_ms = (wall * rt.rate * 1_000.0) as u64;
            rt.elapsed_ms = rt.elapsed_ms.saturating_add(delta_ms);
            if (injector.rate() - rt.cancel_rate).abs() > f64::EPSILON {
                injector.set_rate(rt.cancel_rate);
            }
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
            let external_id = format!("OSIM-{published:06}");
            let outcome = submit_one(
                &mut client,
                &external_id,
                &name,
                &due,
                elapsed_ms,
                &mut injector,
            )
            .await;
            lock(&runtime).journal.record(Publication {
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

        // Withdrawals ride every poll, not the reconcile cadence: a cancel that
        // waits ten polls is a cancel the fleet acts on ten polls late, and the
        // whole point of the injection is to hit a specific moment.
        for external_id in injector.due(elapsed_ms) {
            match withdrawer.withdraw(&external_id).await {
                Ok(true) => println!("cancel {external_id}"),
                // Previously this printed `cancel <id>` either way, so a
                // withdrawal the fleet declined was reported as one it took.
                Ok(false) => tracing::warn!("cancel {external_id}: fleet did not take it"),
                Err(e) => tracing::warn!("cancel {external_id} failed: {e}"),
            }
        }
    }
}

/// Follow the fleet's status stream for as long as this process lives.
///
/// Replaces the rotating poll of slice ②-b1: the fleet pushes, so there is no
/// cursor to starve and no pass length to tune. What a poll could never do is
/// the reason for the change — a state that comes and goes between two passes
/// was simply never seen.
///
/// Reconnects forever. The fleet restarting is ordinary, and each new
/// subscription opens with a snapshot of every order it knows, so a reconnect
/// resynchronises rather than resuming blind.
async fn follow_status(runtime: Arc<Mutex<Runtime>>, endpoint: String) {
    // Transitions are what deserve a line, not attempts. A retry loop that logs
    // every failure buries the console in noise while the fleet is down; one
    // that logs none leaves an operator staring at a view that quietly stopped
    // updating, with nothing to read (#130 실측: 플릿을 재기동해도 로그가 조용했다).
    let mut connected = false;
    // The fleet's identity as of the last subscription. A change across a
    // reconnect is the only proof the fleet *restarted* (and forgot our orders)
    // rather than merely dropped the stream (TASK-066 ④).
    let mut last_epoch: Option<String> = None;
    loop {
        match subscribe_status(&runtime, &endpoint, &mut connected, &mut last_epoch).await {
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
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Dialled per attempt rather than shared with the publisher: a reconnect has
    // to build a new connection anyway, and the same helper keeps the transport
    // decision (TLS or not) in one place (ADR-041).
    let channel = probe_tls::grpc::endpoint(endpoint)?.connect().await?;
    let mut client = OrderServiceClient::new(channel);
    // Empty id = every order. We are the upstream for all of them, and asking
    // per order would rebuild the cursor we just removed.
    let response = client
        .stream_order_status(StreamOrderStatusRequest {
            envelope: Some(envelope("")),
            order_id: String::new(),
        })
        .await?;
    // Only now: everything above can fail, and a failure before this point is
    // "still not up", not "lost what we had".
    *connected = true;

    // The fleet stamps its per-process identity in a response header (TASK-066
    // ④). Read before consuming the stream, so a restart with zero orders — an
    // empty snapshot that looks identical to "nothing happened" — is still
    // detected. A changed epoch means the fleet forgot everything it held, so
    // every order still in flight on our side is orphaned.
    let epoch = response
        .metadata()
        .get("fleet-epoch")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    if let Some(new_epoch) = &epoch {
        if last_epoch.as_deref().is_some_and(|prev| prev != new_epoch) {
            let orphaned = lock(runtime).journal.orphan_pending();
            if orphaned > 0 {
                tracing::warn!(
                    "fleet restarted (epoch changed); {orphaned} in-flight orders orphaned"
                );
            }
        }
        *last_epoch = Some(new_epoch.clone());
    }

    let mut stream = response.into_inner();
    tracing::info!("following the fleet's order status stream");

    while let Some(body) = stream.message().await? {
        let Some(state) = progress(body.state) else {
            continue;
        };
        // Keyed by **our** id, not the fleet's: the journal was written when we
        // published, before any Probe id existed. This is why `OrderStatus`
        // carries both.
        lock(runtime).journal.report(
            &body.external_id,
            StatusUpdate {
                state,
                reason: rejection_reason(body.rejection_reason),
                cancel_kind: cancel_kind(body.cancel_kind),
                mission_ids: body.linked_mission_ids,
            },
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A runtime as it stands right after boot: nothing has given it a scenario.
    fn waiting() -> Runtime {
        Runtime {
            schedules: ScheduleSet::empty(1),
            journal: Journal::new(JOURNAL_CAP),
            rate: 1.0,
            cancel_rate: 0.0,
            elapsed_ms: 0,
            running: false,
            seed: 1,
            solution_id: None,
            snapshot_hash: None,
            config_source: ConfigSource::None,
        }
    }

    /// ADR-070 결정 4 — 실행 바는 **켜는 자리가 아니다**.
    ///
    /// 이 거절이 없으면 콘솔의 버튼 하나가 솔루션 시작을 우회하고, 라이브/시뮬 구분이
    /// 화면을 보는 사람 손에 다시 놓인다.
    #[test]
    fn the_run_bar_cannot_start_a_simulator_no_solution_started() {
        let mut rt = waiting();
        assert_eq!(
            rt.control(Control::Start),
            ControlOutcome::NotStartedByASolution
        );
        assert!(!rt.running, "refused means it did not start");
    }

    /// 솔루션이 켠 뒤에는 **멈추고 다시 잇는 것**이 이 막대의 쓰임이다.
    #[test]
    fn a_synced_run_can_be_stopped_and_resumed() {
        let mut rt = waiting();
        // `SyncSimulation` 이 시나리오를 주면 결속과 출처가 함께 선다.
        rt.apply_sync(None, "sol-1".to_owned(), "hash-1".to_owned());
        assert_eq!(rt.config_source, ConfigSource::Sync);

        assert_eq!(rt.control(Control::Stop), ControlOutcome::Applied);
        assert!(!rt.running);
        assert_eq!(rt.control(Control::Start), ControlOutcome::Applied);
        assert!(rt.running, "resuming a synced run is what this bar is for");
    }

    /// **거둬 가면 멎는다** — 솔루션 정지가 시뮬레이터를 멈추는 경로다 (ADR-070 결정 3 의
    /// 나머지 반쪽). 새 계약 없이 성립하는 것이 요점이라, 빈 스냅샷이 곧 「그만」이다.
    ///
    /// #198 실기동이 이 자리를 잡았다: 솔루션 `stop` 이 이 푸시를 보내지 않아 정지한
    /// 솔루션의 시나리오가 계속 발행됐다. 이 테스트는 **시뮬레이터 쪽 약속**을 못박고,
    /// 솔루션 쪽 배선은 `release_simulation` 이 든다.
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
                steps: Vec::new(),
            }],
            42,
        )
        .expect("one valid rule");
        rt.apply_sync(
            Some((set, 1.0, 0.0, 42)),
            "sol-1".to_owned(),
            "hash-1".to_owned(),
        );
        assert!(rt.running, "a scenario with rules starts publishing");

        let count = rt.apply_sync(None, "sol-1".to_owned(), "hash-empty".to_owned());
        assert_eq!(count, 0);
        assert!(!rt.running, "an empty snapshot is the stop");
        assert!(
            rt.schedules.schedules().is_empty(),
            "the rules are gone, not paused"
        );
    }

    /// 개발 경로(`dev-schedule` 파일)도 이을 수 있어야 한다 — 그 파일을 준 사람이 이미
    /// 「돌려라」를 말했고, 부팅 예외(S1)가 같은 근거 위에 있다. 출하 빌드에는 이 출처가
    /// 없으므로 `None` = 「솔루션이 안 켰다」와 같다.
    #[test]
    fn a_file_run_is_startable_because_someone_asked_for_it() {
        let mut rt = waiting();
        rt.config_source = ConfigSource::File;
        assert_eq!(rt.control(Control::Start), ControlOutcome::Applied);
        assert!(rt.running);
    }
}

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
//! JWT_SECRET=<Solution 과 동일> FLEET_GRPC_URL=http://127.0.0.1:51061 \
//! cargo run -p probe-order-sim-server --features serve --bin order-sim-serve
//! ```
//!
//! | Env | Default | Meaning |
//! |-----|---------|---------|
//! | `ORDER_SIM_SCHEDULE` | *(required)* | Path to the schedule file |
//! | `JWT_SECRET` | *(required)* | Shared HS256 secret — same value as Solution/Fleet |
//! | `FLEET_GRPC_URL` | `http://127.0.0.1:51061` | Fleet `OrderService` endpoint |
//! | `ORDER_SIM_HTTP_ADDR` | `0.0.0.0:51071` | Where the console reads `/state` |
//! | `ORDER_SIM_SEED` | `1` | RNG seed for jitter (BR-004 determinism) |
//! | `ORDER_SIM_RATE` | `1.0` | Speed multiplier — `10` runs a 10-min cycle in 1 min |
//! | `ORDER_SIM_CANCEL_RATE` | `0.0` | Share of publications withdrawn on purpose (배경 소음, ADR-034) |

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use probe_order_sim_server::http::{
    Control, OrderWithdrawer, RunControl, SharedRuntime, SnapshotSource, TokenVerifier,
};
use probe_order_sim_server::{
    CancelInjector, CancelKind, DueOrder, Journal, OrderProgress, Outcome, Publication,
    RejectionReason, ScheduleSet, SimSnapshot, StatusUpdate,
};
use probe_proto::common::MessageEnvelope;
use probe_proto::order::order_service_client::OrderServiceClient;
use probe_proto::order::{
    CancelKind as ProtoCancelKind, CancelOrderRequest, OrderState, OrderStep as ProtoOrderStep,
    RejectionReason as ProtoRejectionReason, StepKind as ProtoStepKind, StreamOrderStatusRequest,
    SubmitOrderRequest,
};

/// Default Fleet endpoint (the runner's `GRPC_ADDR`).
const DEFAULT_FLEET_URL: &str = "http://127.0.0.1:51061";
/// Default bind address for the console's read surface.
const DEFAULT_HTTP_ADDR: &str = "0.0.0.0:51071";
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
    fn control(&mut self, control: Control) {
        match control {
            Control::Start => self.running = true,
            Control::Stop => self.running = false,
            Control::Reset => {
                self.elapsed_ms = 0;
                self.schedules.reset(self.seed);
                self.journal = Journal::new(JOURNAL_CAP);
            }
        }
    }
}

/// [`RunControl`] over the shared runtime — the HTTP task's half.
struct SharedControl(Arc<Mutex<Runtime>>);

impl RunControl for SharedControl {
    fn apply(&self, control: Control) {
        lock(&self.0).control(control);
        println!("control: {control:?}");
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
        ProtoRejectionReason::RejectionUnspecified => None,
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
fn configure()
-> Result<(ScheduleSet, f64, Arc<TokenVerifier>), Box<dyn std::error::Error + Send + Sync>> {
    let path = std::env::var("ORDER_SIM_SCHEDULE").map_err(|_| {
        "ORDER_SIM_SCHEDULE must point at a schedule file — an order simulator \
         with no reservations would start up and publish nothing, which looks \
         exactly like a broken one"
    })?;
    let json =
        std::fs::read_to_string(&path).map_err(|e| format!("ORDER_SIM_SCHEDULE `{path}`: {e}"))?;
    let schedules = ScheduleSet::from_json(&json, seed()?)?;

    // Same rule as the Fleet (ADR-029): a server that cannot verify the token
    // does not start. Defaulting to "no auth" would ship an open surface the
    // day someone forgets the variable.
    let secret = std::env::var("JWT_SECRET").map_err(|_| {
        "JWT_SECRET must be set to the same value as the Solution Server — the \
         console reads /state with the access token it already holds"
    })?;
    Ok((
        schedules,
        rate()?,
        Arc::new(TokenVerifier::from_secret(secret.as_bytes())),
    ))
}

/// What the operator sees at startup — the reservations, spelled out.
fn banner(schedules: &ScheduleSet, url: &str, rate: f64) {
    println!(
        "order-sim: {} reservations ({} active) → {url}, rate {rate}×",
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

    let (schedules, rate, verifier) = configure()?;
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
    banner(&schedules, &url, rate);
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
        // Starts running: this process exists to publish, and a simulator that
        // comes up idle would look identical to one that failed to start.
        running: true,
        seed,
    }));

    serve_state(
        &runtime,
        Arc::<FleetWithdrawer>::clone(&withdrawer),
        Arc::new(SharedControl(Arc::clone(&runtime))),
        verifier,
    )
    .await?;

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
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let delta_ms = ((now - last).as_secs_f64() * rate * 1_000.0) as u64;
        last = now;

        let (elapsed_ms, due): (u64, Vec<(String, DueOrder)>) = {
            let mut rt = lock(&runtime);
            if !rt.running {
                // Held: no time passes, so nothing comes due and no injected
                // withdrawal fires either. Both are the same clock, and that is
                // the point — a stop that kept cancelling would be a stop that
                // still touches the fleet.
                continue;
            }
            rt.elapsed_ms = rt.elapsed_ms.saturating_add(delta_ms);
            let elapsed_ms = rt.elapsed_ms;
            let due = rt
                .schedules
                .due(elapsed_ms)
                .into_iter()
                .map(|d| (rt.schedules.schedules()[d.schedule].name.clone(), d))
                .collect();
            (elapsed_ms, due)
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
    loop {
        match subscribe_status(&runtime, &endpoint, &mut connected).await {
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
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Dialled per attempt rather than shared with the publisher: a reconnect has
    // to build a new connection anyway, and the same helper keeps the transport
    // decision (TLS or not) in one place (ADR-041).
    let channel = probe_tls::grpc::endpoint(endpoint)?.connect().await?;
    let mut client = OrderServiceClient::new(channel);
    // Empty id = every order. We are the upstream for all of them, and asking
    // per order would rebuild the cursor we just removed.
    let mut stream = client
        .stream_order_status(StreamOrderStatusRequest {
            envelope: Some(envelope("")),
            order_id: String::new(),
        })
        .await?
        .into_inner();
    // Only now: everything above can fail, and a failure before this point is
    // "still not up", not "lost what we had".
    *connected = true;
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

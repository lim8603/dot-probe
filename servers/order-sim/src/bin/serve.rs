//! Order Simulation server runner (TASK-066 ①·②-a).
//!
//! Reads a schedule file, then publishes orders to the Fleet's gRPC
//! `OrderService` (`proto/order.proto`) as each rule comes due. It is a
//! **separate process on purpose**: an upstream system that lives outside our
//! address space is what makes the integration path (clock skew, ordering,
//! duplicates, reconnection) testable at all — folding it in would make the
//! stand-in less like the MES it stands for (#122).
//!
//! ②-a adds the console's read surface (`GET /state`, `src/http.rs`) and the
//! reconcile pass that fills it: what we sent, and what the fleet says became of
//! it. Without that pass the 대조 view could only ever show one side.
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

use probe_order_sim_server::http::{SharedRuntime, SnapshotSource, TokenVerifier};
use probe_order_sim_server::{
    CancelInjector, CancelKind, DueOrder, Journal, OrderProgress, Outcome, Publication,
    RejectionReason, ScheduleSet, SimSnapshot, StatusUpdate,
};
use probe_proto::common::MessageEnvelope;
use probe_proto::order::order_service_client::OrderServiceClient;
use probe_proto::order::{
    CancelKind as ProtoCancelKind, CancelOrderRequest, GetOrderStatusRequest, OrderState,
    OrderStep as ProtoOrderStep, RejectionReason as ProtoRejectionReason,
    StepKind as ProtoStepKind, SubmitOrderRequest,
};

/// Default Fleet endpoint (the runner's `GRPC_ADDR`).
const DEFAULT_FLEET_URL: &str = "http://127.0.0.1:51061";
/// Default bind address for the console's read surface.
const DEFAULT_HTTP_ADDR: &str = "0.0.0.0:51071";
/// How often the loop checks its schedules against the clock.
const POLL: Duration = Duration::from_millis(500);
/// How many polls between passes that ask the fleet about unfinished orders.
const RECONCILE_EVERY: u32 = 10;
/// Orders re-checked per reconcile pass. The rest are not dropped — the cursor
/// rotates, so a backlog is covered over several passes instead of starving.
const RECONCILE_BATCH: usize = 50;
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
    elapsed_ms: u64,
}

impl SnapshotSource for Runtime {
    fn snapshot(&self) -> SimSnapshot {
        SimSnapshot {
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

/// A status query — the order id is the subject, so there is nothing to
/// correlate.
fn status_request(order_id: &str) -> GetOrderStatusRequest {
    GetOrderStatusRequest {
        envelope: Some(envelope("")),
        order_id: order_id.to_string(),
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
    verifier: Arc<TokenVerifier>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let addr =
        std::env::var("ORDER_SIM_HTTP_ADDR").unwrap_or_else(|_| DEFAULT_HTTP_ADDR.to_string());
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .map_err(|e| format!("ORDER_SIM_HTTP_ADDR `{addr}`: {e}"))?;
    let router = probe_order_sim_server::http::router(
        Arc::new(SharedRuntime(Arc::clone(runtime))),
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
    banner(&schedules, &url, rate);
    if cancel_rate > 0.0 {
        println!(
            "order-sim: cancel injection {}% of publications",
            cancel_rate * 100.0
        );
    }

    let mut injector = CancelInjector::new(cancel_rate, CANCEL_SPAN_MS, seed()?);
    let runtime = Arc::new(Mutex::new(Runtime {
        schedules,
        journal: Journal::new(JOURNAL_CAP),
        rate,
        cancel_rate,
        elapsed_ms: 0,
    }));

    serve_state(&runtime, verifier).await?;

    let started = std::time::Instant::now();
    let mut published: u64 = 0;
    let mut ticks: u32 = 0;
    // 재조정 커서 — 패스마다 앞으로 돈다(굶주림 방지, Journal::outstanding_batch).
    let mut cursor: usize = 0;
    loop {
        tokio::time::sleep(POLL).await;
        ticks = ticks.wrapping_add(1);
        // Elapsed is scaled, not the sleep: at rate 10 a 600 s rule fires every
        // 60 s of wall time without turning the loop into a spin.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let elapsed_ms = (started.elapsed().as_secs_f64() * rate * 1_000.0) as u64;

        let due: Vec<(String, DueOrder)> = {
            let mut rt = lock(&runtime);
            rt.elapsed_ms = elapsed_ms;
            rt.schedules
                .due(elapsed_ms)
                .into_iter()
                .map(|d| (rt.schedules.schedules()[d.schedule].name.clone(), d))
                .collect()
        };

        for (name, due) in due {
            published += 1;
            let external_id = format!("OSIM-{published:06}");
            let outcome = match client
                .submit_order(submit_request(&external_id, &due))
                .await
            {
                Ok(response) => {
                    let body = response.into_inner();
                    if body.success {
                        println!(
                            "publish {external_id}: {} — {} → {}",
                            name, due.origin, due.destination
                        );
                        injector.consider(&external_id, elapsed_ms);
                        Outcome::Accepted {
                            order_id: body.order_id,
                            state: OrderProgress::Received,
                            reason: None,
                            cancel_kind: None,
                        }
                    } else {
                        tracing::warn!("fleet refused {external_id}: {}", body.error_message);
                        Outcome::Refused {
                            message: body.error_message,
                        }
                    }
                }
                // A dead fleet must not kill the simulator: the rule re-arms and
                // the next period tries again, which is what a real MES does.
                Err(e) => {
                    tracing::warn!("submit {external_id} failed: {e}");
                    Outcome::Unreachable {
                        message: e.to_string(),
                    }
                }
            };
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
            match client.cancel_order(cancel_request(&external_id)).await {
                Ok(_) => println!("cancel {external_id}"),
                Err(e) => tracing::warn!("cancel {external_id} failed: {e}"),
            }
        }

        if ticks.is_multiple_of(RECONCILE_EVERY) {
            reconcile(&runtime, &mut client, &mut cursor).await;
        }
    }
}

/// Ask the fleet what became of the orders we have not seen finish.
///
/// `StreamOrderStatus` would push this instead, but it is `unimplemented` until
/// slice ②-b; polling the ids we are already holding gets the same answer today
/// without widening the contract.
async fn reconcile(
    runtime: &Mutex<Runtime>,
    client: &mut OrderServiceClient<tonic::transport::Channel>,
    cursor: &mut usize,
) {
    let (batch, next) = {
        let rt = lock(runtime);
        // 회전이라 남는 것은 버려지는 게 아니라 다음 패스 차례다 — info 로 매
        // 패스 찍으면 정상 동작이 경보처럼 읽힌다. 밀린 양 자체는 화면의
        // "진행 중" 이 말한다.
        tracing::debug!(
            outstanding = rt.journal.outstanding().len(),
            "reconcile pass"
        );
        rt.journal.outstanding_batch(*cursor, RECONCILE_BATCH)
    };
    *cursor = next;
    for order_id in batch {
        match client.get_order_status(status_request(&order_id)).await {
            Ok(response) => {
                let body = response.into_inner();
                if let Some(state) = progress(body.state) {
                    lock(runtime).journal.report(
                        &order_id,
                        StatusUpdate {
                            state,
                            reason: rejection_reason(body.rejection_reason),
                            cancel_kind: cancel_kind(body.cancel_kind),
                        },
                    );
                }
            }
            Err(e) => tracing::debug!("status {order_id} unavailable: {e}"),
        }
    }
}

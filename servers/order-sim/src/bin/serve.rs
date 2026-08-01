//! Order Simulation server runner (TASK-066 ①).
//!
//! Reads a schedule file, then publishes orders to the Fleet's gRPC
//! `OrderService` (`proto/order.proto`) as each rule comes due. It is a
//! **separate process on purpose**: an upstream system that lives outside our
//! address space is what makes the integration path (clock skew, ordering,
//! duplicates, reconnection) testable at all — folding it in would make the
//! stand-in less like the MES it stands for (#122).
//!
//! ```text
//! ORDER_SIM_SCHEDULE=deploy/examples/demo-order-schedule.json \
//! FLEET_GRPC_URL=http://127.0.0.1:51061 \
//! cargo run -p probe-order-sim-server --features serve --bin order-sim-serve
//! ```
//!
//! | Env | Default | Meaning |
//! |-----|---------|---------|
//! | `ORDER_SIM_SCHEDULE` | *(required)* | Path to the schedule file |
//! | `FLEET_GRPC_URL` | `http://127.0.0.1:51061` | Fleet `OrderService` endpoint |
//! | `ORDER_SIM_SEED` | `1` | RNG seed for jitter (BR-004 determinism) |
//! | `ORDER_SIM_RATE` | `1.0` | Speed multiplier — `10` runs a 10-min cycle in 1 min |

use std::time::Duration;

use probe_order_sim_server::{DueOrder, ScheduleSet};
use probe_proto::common::MessageEnvelope;
use probe_proto::order::order_service_client::OrderServiceClient;
use probe_proto::order::SubmitOrderRequest;

/// Default Fleet endpoint (the runner's `GRPC_ADDR`).
const DEFAULT_FLEET_URL: &str = "http://127.0.0.1:51061";
/// How often the loop checks its schedules against the clock.
const POLL: Duration = Duration::from_millis(500);
/// Producer name stamped on every envelope.
const PRODUCER: &str = "order-sim";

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
        envelope: Some(MessageEnvelope {
            message_id: uuid::Uuid::new_v4().to_string(),
            correlation_id: external_id.to_string(),
            sim_time_ms: 0,
            world_pack_hash: String::new(),
            producer: PRODUCER.to_string(),
            timestamp: String::new(),
        }),
        order_source: "ORDER_SIM".to_string(),
        source_zone_id: due.origin.clone(),
        dest_zone_id: due.destination.clone(),
        payload_type: due.payload_type.clone(),
        priority: i32::try_from(due.priority).unwrap_or(i32::MAX),
        extra_params: std::collections::HashMap::new(),
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt::init();

    let path = std::env::var("ORDER_SIM_SCHEDULE").map_err(|_| {
        "ORDER_SIM_SCHEDULE must point at a schedule file — an order simulator \
         with no reservations would start up and publish nothing, which looks \
         exactly like a broken one"
    })?;
    let json = std::fs::read_to_string(&path)
        .map_err(|e| format!("ORDER_SIM_SCHEDULE `{path}`: {e}"))?;
    let mut schedules = ScheduleSet::from_json(&json, seed()?)?;
    let rate = rate()?;

    let url = std::env::var("FLEET_GRPC_URL").unwrap_or_else(|_| DEFAULT_FLEET_URL.to_string());
    let mut client = OrderServiceClient::connect(url.clone()).await?;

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

    let started = std::time::Instant::now();
    let mut published: u64 = 0;
    loop {
        tokio::time::sleep(POLL).await;
        // Elapsed is scaled, not the sleep: at rate 10 a 600 s rule fires every
        // 60 s of wall time without turning the loop into a spin.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let elapsed_ms = (started.elapsed().as_secs_f64() * rate * 1_000.0) as u64;

        for due in schedules.due(elapsed_ms) {
            let name = schedules.schedules()[due.schedule].name.clone();
            let external_id = format!("OSIM-{:06}", published + 1);
            match client.submit_order(submit_request(&external_id, &due)).await {
                Ok(response) => {
                    let body = response.into_inner();
                    if body.success {
                        published += 1;
                        println!(
                            "publish {external_id}: {} — {} → {}",
                            name, due.origin, due.destination
                        );
                    } else {
                        tracing::warn!("fleet refused {external_id}: {}", body.error_message);
                    }
                }
                // A dead fleet must not kill the simulator: the rule re-arms and
                // the next period tries again, which is what a real MES does.
                Err(e) => tracing::warn!("submit {external_id} failed: {e}"),
            }
        }
    }
}

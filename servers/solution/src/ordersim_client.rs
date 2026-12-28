//! Solution → order-sim gRPC — keeping the running simulator's scenario in
//! step with the simulation domain (ADR-043; the same whole-snapshot + hash
//! idiom as `SyncFleet`).
//!
//! What travels is the **active** simulation job — settings plus reservations,
//! whole, in list order. Order is part of publication determinism (BR-004):
//! the simulator draws its seeded RNG per reservation in sequence, so the hash
//! must move when the order does, unlike the fleet roster's.
//!
//! Push goes to `Running(Simulation)` solutions only — a live solution never
//! reaches the simulator from here, so a live site cannot be handed a simulated
//! scenario by this path.

use probe_proto::order::{OrderPriority, OrderStep, StepKind};
use probe_proto::ordersim::order_sim_sync_service_client::OrderSimSyncServiceClient;
use probe_proto::ordersim::{
    FirstFiring, ReservationRule, SimulationSnapshot, SyncSimulationRequest,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::time::Duration;
use uuid::Uuid;

/// Where the order simulator's sync surface lives; unset means no simulator to
/// push to (standalone Solution deployments).
const ORDER_SIM_GRPC_URL: &str = "ORDER_SIM_GRPC_URL";

/// The port an order simulator serves its console surface on unless told
/// otherwise (`ORDER_SIM_HTTP_ADDR`).
const DEFAULT_CONSOLE_PORT: u16 = 21071;

/// Same bound as the fleet push: the save already committed, and an
/// unreachable simulator must not hold the HTTP request open — the retry path
/// is explicit (`POST /solutions/{id}/sync-simulation`).
const ORDER_SIM_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// The active job's execution settings, as stored (ADR-043).
#[derive(Debug, sqlx::FromRow)]
struct JobRow {
    id: Uuid,
    name: String,
    rate: f64,
    seed: i64,
    cancel_rate: f64,
    cancel_destination: Option<String>,
    first_firing: Option<String>,
}

/// One reservation row, in the order the simulator will consume it.
#[derive(Debug, sqlx::FromRow)]
struct ReservationRow {
    name: String,
    origin: String,
    destination: String,
    payload_type: String,
    period_secs: i64,
    jitter_secs: i64,
    priority: i32,
    limit_count: Option<i64>,
    paused: bool,
    extra_json: Option<Value>,
    steps: Value,
}

impl ReservationRow {
    /// The stored jsonb steps as the wire wants them. Unknown kinds cannot
    /// occur — the write path validates against the closed vocabulary — and a
    /// row predating a vocabulary change goes as an unspecified step, which the
    /// fleet refuses, rather than as a drive nobody asked for.
    fn wire_steps(&self) -> Vec<OrderStep> {
        self.steps
            .as_array()
            .map(|steps| {
                steps
                    .iter()
                    .map(|s| OrderStep {
                        kind: match s.get("kind").and_then(Value::as_str) {
                            Some("pick") => StepKind::StepPick,
                            Some("drop") => StepKind::StepDrop,
                            Some("work_instruction") => StepKind::StepWorkInstruction,
                            Some("move") => StepKind::StepMove,
                            _ => StepKind::Unspecified,
                        } as i32,
                        target: s
                            .get("target")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn wire_rule(&self) -> ReservationRule {
        ReservationRule {
            name: self.name.clone(),
            origin: self.origin.clone(),
            destination: self.destination.clone(),
            payload_type: self.payload_type.clone(),
            period_secs: u64::try_from(self.period_secs).unwrap_or_default(),
            jitter_secs: u64::try_from(self.jitter_secs).unwrap_or_default(),
            priority: Some(self.priority),
            limit: self
                .limit_count
                .map(|l| u64::try_from(l).unwrap_or_default()),
            paused: self.paused,
            extra_json: self
                .extra_json
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
            steps: self.wire_steps(),
        }
    }
}

/// Content hash of the scenario — what lets the simulator answer "same as
/// before" and makes pushing on every save free (the ADR-039 idiom).
///
/// Deliberately **order-preserving**, unlike the fleet roster hash: reordering
/// reservations reorders the simulator's RNG draws, so two lists with the same
/// rows in different order are different scenarios (BR-004).
fn scenario_hash(snapshot: Option<&SimulationSnapshot>) -> String {
    let mut hasher = Sha256::new();
    match snapshot {
        // A solution with no active scenario must not hash like any real one —
        // including a real one with zero reservations.
        None => hasher.update(b"no-active-scenario"),
        Some(snap) => {
            hasher.update(
                [
                    &snap.rate.to_string(),
                    &snap.seed.to_string(),
                    &snap.cancel_rate.to_string(),
                    &snap.cancel_destination,
                    &snap.first_firing.to_string(),
                ]
                .map(String::as_str)
                .join("\u{1f}")
                .as_bytes(),
            );
            hasher.update([b'\n']);
            for r in &snap.reservations {
                let steps: Vec<String> = r
                    .steps
                    .iter()
                    .map(|s| format!("{}:{}", s.kind, s.target))
                    .collect();
                hasher.update(
                    [
                        r.name.as_str(),
                        r.origin.as_str(),
                        r.destination.as_str(),
                        r.payload_type.as_str(),
                        &r.period_secs.to_string(),
                        &r.jitter_secs.to_string(),
                        &r.priority
                            .unwrap_or(OrderPriority::Normal.into())
                            .to_string(),
                        &r.limit.map(|l| l.to_string()).unwrap_or_default(),
                        &r.paused.to_string(),
                        &r.extra_json,
                        &steps.join("\u{1e}"),
                    ]
                    .join("\u{1f}")
                    .as_bytes(),
                );
                hasher.update([b'\n']);
            }
        }
    }
    hex::encode(hasher.finalize())
}

/// A stored `first_firing` as the wire wants it; one not stored leaves it to the
/// simulator's own setting.
fn wire_first_firing(stored: Option<&str>) -> FirstFiring {
    match stored {
        Some("one_period_out") => FirstFiring::OnePeriodOut,
        Some("spread") => FirstFiring::Spread,
        _ => FirstFiring::Unspecified,
    }
}

/// The solution's active scenario as the wire wants it, or `None` when no job
/// is active — which travels too, as an explicit clear (a deactivated scenario
/// left running in the simulator would be the stale-config drift ADR-043
/// exists to end).
async fn active_snapshot(
    pool: &PgPool,
    solution_id: Uuid,
) -> Result<Option<SimulationSnapshot>, String> {
    let job = sqlx::query_as::<_, JobRow>(
        "SELECT id, name, rate, seed, cancel_rate, cancel_destination, first_firing
           FROM simulation_jobs
          WHERE solution_id = $1 AND active",
    )
    .bind(solution_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("could not read the active simulation job: {e}"))?;
    let Some(job) = job else {
        return Ok(None);
    };

    // Same ordering as the reservations list endpoint — the screen, the wire
    // and the hash must all read one sequence.
    let rows = sqlx::query_as::<_, ReservationRow>(
        "SELECT name, origin, destination, payload_type, period_secs, jitter_secs,
                priority, limit_count, paused, extra_json, steps
         FROM simulation_reservations WHERE job_id = $1
         ORDER BY position, created_at, id",
    )
    .bind(job.id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read the job's reservations: {e}"))?;

    Ok(Some(SimulationSnapshot {
        job_id: job.id.to_string(),
        job_name: job.name,
        rate: job.rate,
        seed: u64::try_from(job.seed).unwrap_or_default(),
        cancel_rate: job.cancel_rate,
        cancel_destination: job.cancel_destination.unwrap_or_default(),
        first_firing: wire_first_firing(job.first_firing.as_deref()).into(),
        reservations: rows.iter().map(ReservationRow::wire_rule).collect(),
    }))
}

/// Dial the simulator, with a bounded wait. Same TLS decision point as every
/// other gRPC client (ADR-041) — with mTLS configured this presents the
/// service identity the simulator checks.
///
/// The error is a plain string; [`push`] wraps it as `Unavailable` so its two
/// callers can tell "could not reach it" from "it said no".
async fn connect(
    endpoint: &str,
) -> Result<OrderSimSyncServiceClient<tonic::transport::Channel>, String> {
    let target = probe_tls::grpc::endpoint(endpoint)
        .map_err(|e| format!("order-sim `{endpoint}`: {e:#}"))?
        .connect_timeout(ORDER_SIM_CONNECT_TIMEOUT);
    let channel = probe_tls::grpc::connect(&target)
        .await
        .map_err(|e| format!("order-sim at {endpoint} is unreachable: {e}"))?;
    Ok(OrderSimSyncServiceClient::new(channel))
}

/// What one `SyncSimulation` did.
#[derive(Debug, Clone, Copy)]
pub struct SyncSimOutcome {
    /// `false` = the simulator already had this exact scenario.
    pub applied: bool,
    /// Reservations now in force.
    pub reservations: u32,
}

/// Where solution `solution_id`'s order simulator is reached: the `service_url`
/// of the install it chose (`sim_order_sw_instance_id`) when one is written, or
/// `ORDER_SIM_GRPC_URL` as before. `Ok(None)` when neither exists. Not derived
/// from the install's host: solutions named their simulator before installs
/// carried addresses, and they keep reaching it where they did. See ADR-082.
async fn address(pool: &PgPool, solution_id: Uuid) -> Result<Option<String>, String> {
    let service: Option<Option<String>> = sqlx::query_scalar(
        "SELECT i.service_url
           FROM solutions s JOIN sw_instances i ON i.id = s.sim_order_sw_instance_id
          WHERE s.id = $1",
    )
    .bind(solution_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("could not read the solution's order simulator: {e}"))?;
    Ok(service
        .flatten()
        .map(|url| url.trim().to_owned())
        .filter(|url| !url.is_empty())
        .or_else(|| std::env::var(ORDER_SIM_GRPC_URL).ok()))
}

/// Where a browser reaches the console surface of solution `solution_id`'s
/// order simulator (`/state` and the controls): the `console_url` of the
/// install it chose (`sim_order_sw_instance_id`) when one is written, else that
/// install's host at the order simulator's console port, `https` when this
/// server has TLS client material. `Ok(None)` when it chose no install or the
/// install carries no address: the console's own order simulator address,
/// as the server falls back to `ORDER_SIM_GRPC_URL`. See ADR-082.
///
/// # Errors
/// The install's `console_url` is a socket address (`ws://`, `wss://`): that
/// is a fleet console's form, and an order simulator has no socket.
pub async fn console_address(pool: &PgPool, solution_id: Uuid) -> Result<Option<String>, String> {
    let install: Option<(Uuid, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT i.id, i.host_address, i.console_url
           FROM solutions s JOIN sw_instances i ON i.id = s.sim_order_sw_instance_id
          WHERE s.id = $1",
    )
    .bind(solution_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("could not read the solution's order simulator: {e}"))?;
    let Some((id, host, console)) = install else {
        return Ok(None);
    };
    let console = console.as_deref().map(str::trim).filter(|u| !u.is_empty());
    if let Some(url) = console
        && !(url.starts_with("http://") || url.starts_with("https://"))
    {
        return Err(format!(
            "order simulator install {id} has console_url {url}, a socket address; \
             its console is reached over http:// or https://"
        ));
    }
    let tls = probe_tls::client_material()
        .map_err(|e| format!("TLS material: {e:#}"))?
        .is_some();
    Ok(crate::fleet_client::install_url(
        host.as_deref(),
        console,
        tls,
        DEFAULT_CONSOLE_PORT,
    ))
}

/// Carry one snapshot to the simulator. `Ok(None)` = no simulator configured.
///
/// The `tonic::Status` travels out intact because the two callers read it
/// differently: a refused *start* is a problem, a refused *release* means the
/// simulator belongs to someone else and there was nothing of ours to take back.
async fn push(
    pool: &PgPool,
    solution_id: Uuid,
    snapshot: Option<SimulationSnapshot>,
) -> Result<Option<SyncSimOutcome>, tonic::Status> {
    let Some(endpoint) = address(pool, solution_id)
        .await
        .map_err(tonic::Status::unavailable)?
    else {
        return Ok(None);
    };
    let snapshot_hash = scenario_hash(snapshot.as_ref());
    let response = connect(&endpoint)
        .await
        .map_err(tonic::Status::unavailable)?
        .sync_simulation(SyncSimulationRequest {
            envelope: None,
            solution_id: solution_id.to_string(),
            snapshot_hash,
            snapshot,
        })
        .await?
        .into_inner();
    Ok(Some(SyncSimOutcome {
        applied: response.applied,
        reservations: response.reservations,
    }))
}

/// Push this solution's active scenario to its order simulator (ADR-043).
///
/// `Ok(None)` when no simulator is configured. The caller decides whether the
/// solution should be pushed at all — this function carries, it does not
/// judge (the `Running(Simulation)` filter in the caller's query does).
///
/// # Errors
/// The simulator's message if it is unreachable or refuses the snapshot.
pub async fn sync_simulation(
    pool: &PgPool,
    solution_id: Uuid,
) -> Result<Option<SyncSimOutcome>, String> {
    let snapshot = active_snapshot(pool, solution_id).await?;
    push(pool, solution_id, snapshot)
        .await
        .map_err(|e| format!("order-sim refused SyncSimulation: {}", e.message()))
}

/// Take the scenario back — **the other half of ADR-070**.
///
/// Starting the solution is what starts the simulator, so stopping it has to be
/// what stops the simulator; `apply_sync` already reads an empty snapshot as
/// "idle" (`running = count > 0`), so no new contract is needed — the release is
/// a sync that carries nothing.
///
/// A `FailedPrecondition` is **not an error here**: the simulator is bound to a
/// different solution, so nothing of ours was running on it. Anything else is
/// worth telling the operator about, because a simulator left publishing after
/// its solution stopped is the exact drift this push exists to prevent.
///
/// # Errors
/// The simulator's message when it is unreachable or refuses for any other reason.
pub async fn release_simulation(
    pool: &PgPool,
    solution_id: Uuid,
) -> Result<Option<SyncSimOutcome>, String> {
    match push(pool, solution_id, None).await {
        Ok(outcome) => Ok(outcome),
        Err(status) if status.code() == tonic::Code::FailedPrecondition => Ok(None),
        Err(status) => Err(format!(
            "order-sim refused to release the scenario: {}",
            status.message()
        )),
    }
}

/// Re-sync every `Running(Simulation)` solution after a simulation-domain
/// write (the ADR-039 idiom — the hash no-op is the impact analysis).
///
/// The state filter **is** the live exclusion: `Running(Live)` never matches,
/// so a live site's simulator — if one were even reachable — cannot be handed
/// a scenario from here.
///
/// Failures are logged, never propagated — the write already committed, and
/// recovery is the explicit `POST /solutions/{id}/sync-simulation`.
pub async fn resync_simulation_solutions(pool: &PgPool) {
    let ids: Vec<Uuid> = match sqlx::query_scalar(
        "SELECT id FROM solutions WHERE state = 'Running(Simulation)' ORDER BY updated_at",
    )
    .fetch_all(pool)
    .await
    {
        Ok(ids) => ids,
        Err(e) => {
            tracing::warn!(error = %e, "could not list running simulation solutions to re-sync");
            return;
        }
    };

    for id in ids {
        match sync_simulation(pool, id).await {
            Ok(Some(outcome)) if outcome.applied => tracing::info!(
                solution = %id,
                reservations = outcome.reservations,
                "re-synced the simulation scenario"
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!(
                solution = %id,
                error = %e,
                "order-sim is now behind the simulation domain — retry with \
                 POST /solutions/{{id}}/sync-simulation"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(name: &str, period: u64) -> ReservationRule {
        ReservationRule {
            name: name.to_owned(),
            origin: "port-1".to_owned(),
            destination: "port-4".to_owned(),
            payload_type: "pallet".to_owned(),
            period_secs: period,
            jitter_secs: 0,
            priority: None,
            limit: None,
            paused: false,
            extra_json: String::new(),
            steps: Vec::new(),
        }
    }

    fn snapshot(reservations: Vec<ReservationRule>) -> SimulationSnapshot {
        SimulationSnapshot {
            job_id: "j-1".to_owned(),
            job_name: "scenario".to_owned(),
            rate: 1.0,
            seed: 1,
            cancel_rate: 0.0,
            cancel_destination: String::new(),
            first_firing: FirstFiring::Unspecified.into(),
            reservations,
        }
    }

    /// Reordering reservations reorders the simulator's RNG draws, so it is a
    /// different scenario — the opposite of the fleet roster hash, and the
    /// reason this one must not sort.
    #[test]
    fn reordered_reservations_hash_differently() {
        let a = snapshot(vec![rule("r0", 600), rule("r1", 720)]);
        let b = snapshot(vec![rule("r1", 720), rule("r0", 600)]);
        assert_ne!(scenario_hash(Some(&a)), scenario_hash(Some(&b)));
    }

    #[test]
    fn changing_a_setting_changes_the_hash() {
        let a = snapshot(vec![rule("r0", 600)]);
        let edits: [fn(&mut SimulationSnapshot); 5] = [
            |s| s.rate = 2.0,
            |s| s.seed = 2,
            |s| s.cancel_rate = 0.5,
            |s| s.cancel_destination = "port-9".to_owned(),
            |s| s.first_firing = FirstFiring::Spread.into(),
        ];
        for (i, edit) in edits.iter().enumerate() {
            let mut b = snapshot(vec![rule("r0", 600)]);
            edit(&mut b);
            assert_ne!(scenario_hash(Some(&a)), scenario_hash(Some(&b)), "{i}");
        }
    }

    /// Every word a scenario stores reaches the simulator as itself.
    #[test]
    fn a_stored_first_firing_is_on_the_wire() {
        use crate::entities::simulation_jobs::FirstFiring as Stored;
        for (stored, wire) in [
            (None, FirstFiring::Unspecified),
            (Some(Stored::OnePeriodOut), FirstFiring::OnePeriodOut),
            (Some(Stored::Spread), FirstFiring::Spread),
        ] {
            assert_eq!(wire_first_firing(stored.map(Stored::as_str)), wire);
        }
    }

    /// "No active scenario" and "an active scenario with zero reservations"
    /// are different statements — the first is a clear, the second is a
    /// configured-but-empty job.
    #[test]
    fn no_active_scenario_hashes_unlike_an_empty_one() {
        assert_ne!(
            scenario_hash(None),
            scenario_hash(Some(&snapshot(Vec::new())))
        );
    }

    /// A reservation that names no priority runs as a normal one does, so naming
    /// it changes nothing; a low one is another scenario.
    #[test]
    fn an_unsaid_priority_hashes_as_normal() {
        let hash = |priority: Option<OrderPriority>| {
            let mut r = rule("r0", 600);
            r.priority = priority.map(i32::from);
            scenario_hash(Some(&snapshot(vec![r])))
        };
        assert_eq!(hash(None), hash(Some(OrderPriority::Normal)));
        assert_ne!(hash(None), hash(Some(OrderPriority::Low)));
    }

    #[test]
    fn the_same_scenario_hashes_the_same() {
        let a = snapshot(vec![rule("r0", 600)]);
        let b = snapshot(vec![rule("r0", 600)]);
        assert_eq!(scenario_hash(Some(&a)), scenario_hash(Some(&b)));
    }

    /// Field values must not run together across the separator — a name ending
    /// where an origin begins cannot collide.
    #[test]
    fn fields_do_not_run_together() {
        let mut a = rule("ab", 600);
        a.origin = "c".to_owned();
        let mut b = rule("a", 600);
        b.origin = "bc".to_owned();
        assert_ne!(
            scenario_hash(Some(&snapshot(vec![a]))),
            scenario_hash(Some(&snapshot(vec![b])))
        );
    }
}

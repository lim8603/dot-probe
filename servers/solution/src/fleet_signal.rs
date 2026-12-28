//! `FleetSignalService` — the Fleet talks and **the Solution listens**.
//!
//! Direction (ADR-048 §B-2): once the Fleet has parked a robot somewhere safe and
//! holds it, it **passes that fact on as a signal**, and the Solution records it
//! in its ledger — files, manifests and installation stay owned by the Solution.
//! This surface only records: a signal becomes a `sw_update_signals` row.
//! [`crate::sw_update_installer`] picks the row up, runs Stage/Install, and tells
//! the Fleet how the update ended.
//!
//! It lives on **a different port from the agent surface (27420)** — its
//! audience is the Fleet, not the agent. The Fleet names a robot by its instance
//! id; which host's agent installs is resolved by the installer.

use probe_proto::fleetsignal as pb;
use probe_proto::fleetsignal::fleet_signal_service_server::FleetSignalService;
use sqlx::PgPool;
use tonic::{Request, Response, Status};

/// Default address of the Fleet signal surface. **A different port from the
/// agent surface (27420)** because the audience differs; the next slot in the
/// same 27xxx group.
pub const DEFAULT_FLEET_SIGNAL_ADDR: &str = "0.0.0.0:27421";

/// Rejection reason token — a closed token, not free text (the same discipline
/// as the Fleet's `RejectionReason`: callers branch on the value, never parse a
/// sentence).
const REASON_UNKNOWN_ROBOT: &str = "unknown_robot";

/// Receiving end of the Fleet's update-ready signals.
pub struct FleetSignal {
    pool: PgPool,
}

impl FleetSignal {
    /// Opens the surface over the pool that writes the ledger.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[tonic::async_trait]
impl FleetSignalService for FleetSignal {
    /// The fleet let a stopping solution go (PROP-003 D5): `Stopping` → `Stopped`.
    async fn fleet_released(
        &self,
        request: Request<pb::FleetReleasedRequest>,
    ) -> Result<Response<pb::FleetReleasedResponse>, Status> {
        let req = request.into_inner();
        let id = uuid::Uuid::parse_str(req.solution_id.trim())
            .map_err(|_| Status::invalid_argument("solution_id is not a solution id"))?;
        let accepted = crate::solution_stop::mark_stopped(&self.pool, id)
            .await
            .map_err(|e| Status::internal(format!("could not settle the stop: {e}")))?;
        Ok(Response::new(pb::FleetReleasedResponse {
            envelope: None,
            accepted,
        }))
    }

    /// A booted fleet asks for its handover: `InitFleet` goes out
    /// before the answer does. `UNAVAILABLE` when it did not get through — the
    /// fleet asks again.
    async fn request_handover(
        &self,
        request: Request<pb::RequestHandoverRequest>,
    ) -> Result<Response<pb::RequestHandoverResponse>, Status> {
        use crate::fleet_handover::Handover;

        let req = request.into_inner();
        let last =
            match req.last_solution_id.trim() {
                "" => None,
                id => Some(uuid::Uuid::parse_str(id).map_err(|_| {
                    Status::invalid_argument("last_solution_id is not a solution id")
                })?),
            };
        let install = match req.sw_instance_id.trim() {
            "" => None,
            id => Some(
                uuid::Uuid::parse_str(id)
                    .map_err(|_| Status::invalid_argument("sw_instance_id is not an install id"))?,
            ),
        };
        let handover = crate::fleet_handover::choose(&self.pool, &req.host, install, last)
            .await
            .map_err(|e| match e {
                crate::fleet_handover::ChooseError::Ambiguous { .. } => {
                    tracing::warn!(host = %req.host, error = %e, "a booted fleet cannot be told apart from the others on its host");
                    Status::failed_precondition(e.to_string())
                }
                crate::fleet_handover::ChooseError::UnknownInstall { .. } => {
                    tracing::warn!(host = %req.host, error = %e, "a booted fleet names an install this server does not have");
                    Status::not_found(e.to_string())
                }
                crate::fleet_handover::ChooseError::Database(_) => Status::internal(e.to_string()),
            })?;
        tracing::info!(fleet_epoch = %req.fleet_epoch, host = %req.host, ?install, ?last, ?handover, "a booted fleet asks for its handover");
        // Aborted, not unavailable: this server answered and chose the
        // solution, and its own call to the fleet failed, so the fleet must
        // not read it as a Solution it cannot reach.
        crate::fleet_handover::hand_over(&self.pool, handover)
            .await
            .map_err(|e| {
                tracing::warn!(host = %req.host, error = %e, "the handover to a booted fleet failed");
                Status::aborted(e)
            })?;
        let (answer, solution_id) = match handover {
            Handover::Serve(id) | Handover::ServeAndStop(id) => {
                (pb::HandoverAnswer::HandoverSent, id.to_string())
            }
            Handover::Nothing => (pb::HandoverAnswer::HandoverNone, String::new()),
        };
        Ok(Response::new(pb::RequestHandoverResponse {
            envelope: None,
            answer: answer.into(),
            solution_id,
        }))
    }

    async fn robot_ready_for_update(
        &self,
        request: Request<pb::RobotReadyForUpdateRequest>,
    ) -> Result<Response<pb::RobotReadyForUpdateResponse>, Status> {
        let req = request.into_inner();
        let robot_id = req.robot_id.trim();
        let release_id = req.release_id.trim();
        if robot_id.is_empty() {
            return Err(Status::invalid_argument("robot_id is required"));
        }
        if release_id.is_empty() {
            return Err(Status::invalid_argument("release_id is required"));
        }
        let ticket = hold_ticket(req.envelope.as_ref()).map_err(Status::invalid_argument)?;

        // Look the robot up in the ledger; an unknown robot records no signal
        // (`accepted = false`), and the hold the fleet keeps for it is ended. The
        // row keeps the serial the robot goes by now, for people.
        let named = uuid::Uuid::parse_str(robot_id);
        let robot: Option<(uuid::Uuid, String)> = match named {
            Ok(id) => sqlx::query_as("SELECT id, serial_number FROM robot_instances WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| Status::internal(format!("could not resolve the robot: {e}")))?,
            Err(_) => None,
        };

        let Some((instance_id, serial)) = robot else {
            if let Ok(gone) = named {
                end_hold_of_unknown(self.pool.clone(), gone, release_id.to_owned(), ticket);
            }
            return Ok(Response::new(pb::RobotReadyForUpdateResponse {
                envelope: None,
                accepted: false,
                reason: REASON_UNKNOWN_ROBOT.to_owned(),
            }));
        };

        let taken = take_signal(&self.pool, &serial, instance_id, release_id, ticket)
            .await
            .map_err(|e| Status::internal(format!("could not record the readiness signal: {e}")))?;
        tracing::info!(
            robot = %serial,
            release = %release_id,
            ?ticket,
            ?taken,
            "fleet signalled a robot ready for a software update"
        );

        Ok(Response::new(pb::RobotReadyForUpdateResponse {
            envelope: None,
            accepted: true,
            reason: String::new(),
        }))
    }
}

/// Tells the fleets that the update `ticket` holds `robot` for is cancelled,
/// because the ledger has no such robot: with no row in the update history, no
/// person could end the hold. Nothing is installing on it, for a robot with an
/// unfinished update is not deleted.
///
/// Not waited on, as the fleet that is to hear it is waiting for the answer to
/// its signal. One that does not hear it signals again.
fn end_hold_of_unknown(pool: PgPool, robot: uuid::Uuid, release_id: String, ticket: uuid::Uuid) {
    tokio::spawn(async move {
        let cancelled = crate::fleet_client::UpdateOutcome::Cancelled;
        match crate::fleet_client::deliver_update_outcome(
            &pool,
            robot,
            &release_id,
            ticket,
            cancelled,
        )
        .await
        {
            Ok(taken) => {
                tracing::warn!(%robot, %release_id, %ticket, ?taken, "a fleet holds a robot this server does not know for a software update: the update is cancelled");
            }
            Err(err) => {
                tracing::warn!(%err, %robot, %release_id, %ticket, "could not tell the fleet to let go of a robot this server does not know — told again at its next signal");
            }
        }
    });
}

/// The hold ticket a readiness signal carries in its envelope's `correlation_id`
/// (ADR-084).
///
/// # Errors
/// What is wrong with it when it carries none or the value is not a UUID.
fn hold_ticket(
    envelope: Option<&probe_proto::common::MessageEnvelope>,
) -> Result<uuid::Uuid, &'static str> {
    let ticket = envelope.map_or("", |e| e.correlation_id.trim());
    if ticket.is_empty() {
        return Err("correlation_id (the hold ticket) is required");
    }
    uuid::Uuid::parse_str(ticket).map_err(|_| "correlation_id is not a hold ticket")
}

/// What a readiness signal did to the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taken {
    /// A new update: a new `pending` row.
    New,
    /// The update is already in hand (waiting, installing, or its outcome still
    /// owed to the Fleet); nothing changes.
    InHand,
    /// The Fleet forgot an outcome it had answered for (it restarted with the
    /// hold): the outcome is owed again.
    OutcomeOwedAgain,
}

/// Records a readiness signal once per update.
///
/// The Fleet repeats the signal until it hears the update's outcome, and again
/// after a restart, always with the hold's ticket (ADR-084). A ticket is one
/// update:
///
/// - no row has it: a new update.
/// - its row is `pending`, `installing`, or settled with the outcome still owed:
///   in hand.
/// - its row is settled and answered for: the Fleet restarted and forgot the
///   outcome, so it is owed again. A late repeat that crossed the outcome lands
///   here too and costs one resend the Fleet answers with "nothing held".
///
/// A transaction-scoped advisory lock on the pair keeps two concurrent signals
/// from both deciding "new".
async fn take_signal(
    pool: &PgPool,
    serial: &str,
    instance_id: uuid::Uuid,
    release_id: &str,
    ticket: uuid::Uuid,
) -> Result<Taken, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || ' ' || $2, 0))")
        .bind(instance_id.to_string())
        .bind(release_id)
        .execute(&mut *tx)
        .await?;
    let row: Option<(uuid::Uuid, String, bool)> = sqlx::query_as(
        "SELECT id, status, fleet_reported_at IS NOT NULL
           FROM sw_update_signals
          WHERE hold_ticket = $1",
    )
    .bind(ticket)
    .fetch_optional(&mut *tx)
    .await?;
    let taken = match row {
        Some((_, status, _)) if status == "pending" || status == "installing" => Taken::InHand,
        Some((_, _, false)) => Taken::InHand,
        Some((id, _, true)) => {
            sqlx::query("UPDATE sw_update_signals SET fleet_reported_at = NULL WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            Taken::OutcomeOwedAgain
        }
        None => {
            sqlx::query(
                "INSERT INTO sw_update_signals (robot_serial, robot_instance_id, release_id, hold_ticket)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(serial)
            .bind(instance_id)
            .bind(release_id)
            .bind(ticket)
            .execute(&mut *tx)
            .await?;
            Taken::New
        }
    };
    tx.commit().await?;
    Ok(taken)
}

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
//! audience is the Fleet, not the agent. Serial → robot resolution happens here;
//! which host's agent installs is resolved by the installer.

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
                crate::fleet_handover::ChooseError::Database(_) => Status::internal(e.to_string()),
            })?;
        tracing::info!(fleet_epoch = %req.fleet_epoch, host = %req.host, ?install, ?last, ?handover, "a booted fleet asks for its handover");
        crate::fleet_handover::hand_over(&self.pool, handover)
            .await
            .map_err(Status::unavailable)?;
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
        let serial = req.robot_serial.trim();
        let release_id = req.release_id.trim();
        if serial.is_empty() {
            return Err(Status::invalid_argument("robot_serial is required"));
        }
        if release_id.is_empty() {
            return Err(Status::invalid_argument("release_id is required"));
        }

        // Resolve the serial to a robot in the ledger; an unknown robot records no
        // signal (`accepted = false`). The Fleet and the Solution disagreeing on the
        // roster is for an operator to fix, not a reason to record a signal about a
        // ghost.
        let instance_id: Option<uuid::Uuid> =
            sqlx::query_scalar("SELECT id FROM robot_instances WHERE serial_number = $1")
                .bind(serial)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| Status::internal(format!("could not resolve robot serial: {e}")))?;

        let Some(instance_id) = instance_id else {
            return Ok(Response::new(pb::RobotReadyForUpdateResponse {
                envelope: None,
                accepted: false,
                reason: REASON_UNKNOWN_ROBOT.to_owned(),
            }));
        };

        let taken = take_signal(&self.pool, serial, instance_id, release_id)
            .await
            .map_err(|e| Status::internal(format!("could not record the readiness signal: {e}")))?;
        tracing::info!(
            robot = %serial,
            release = %release_id,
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

/// What a readiness signal did to the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taken {
    /// A new update: a new `pending` row.
    New,
    /// The update is already in hand (waiting, installing, or its outcome still
    /// owed to the Fleet); nothing changes.
    InHand,
    /// The Fleet forgot a failure it had answered for (it restarted): the
    /// failure is owed again.
    FailureOwedAgain,
}

/// Records a readiness signal once per update.
///
/// The Fleet repeats the signal until it hears the update's outcome, and again
/// after a restart, so the same (robot, release) arrives many times for one
/// update. The latest row of the pair decides:
///
/// - `pending` or `installing`: the install is under way.
/// - settled with the outcome still owed to the Fleet: the worker is sending it.
/// - `failed` and already answered for: the Fleet restarted and forgot it, so
///   the failure is owed again; a second install is a person's call.
/// - `installed` or `abandoned` and answered for: that update is over, so this
///   is a new one.
///
/// A transaction-scoped advisory lock on the pair keeps two concurrent signals
/// from both deciding "new".
async fn take_signal(
    pool: &PgPool,
    serial: &str,
    instance_id: uuid::Uuid,
    release_id: &str,
) -> Result<Taken, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || ' ' || $2, 0))")
        .bind(instance_id.to_string())
        .bind(release_id)
        .execute(&mut *tx)
        .await?;
    let latest: Option<(uuid::Uuid, String, bool)> = sqlx::query_as(
        "SELECT id, status, fleet_reported_at IS NOT NULL
           FROM sw_update_signals
          WHERE robot_instance_id = $1 AND release_id = $2
          ORDER BY signaled_at DESC, id DESC
          LIMIT 1",
    )
    .bind(instance_id)
    .bind(release_id)
    .fetch_optional(&mut *tx)
    .await?;
    let taken = match latest {
        Some((_, status, _)) if status == "pending" || status == "installing" => Taken::InHand,
        Some((_, _, false)) => Taken::InHand,
        Some((id, status, true)) if status == "failed" => {
            sqlx::query("UPDATE sw_update_signals SET fleet_reported_at = NULL WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            Taken::FailureOwedAgain
        }
        _ => {
            sqlx::query(
                "INSERT INTO sw_update_signals (robot_serial, robot_instance_id, release_id)
                 VALUES ($1, $2, $3)",
            )
            .bind(serial)
            .bind(instance_id)
            .bind(release_id)
            .execute(&mut *tx)
            .await?;
            Taken::New
        }
    };
    tx.commit().await?;
    Ok(taken)
}

//! Whether a running fleet has the live `enabled` layer, and the worker that
//! keeps sending it until it does.
//!
//! An override is saved before the fleet hears of it, and a save the fleet
//! missed leaves robots using the link the console draws as off. So every
//! change bumps a generation in the transaction that makes it, every send the
//! fleet answers raises `delivered` to the generation it carried, and a running
//! solution with `generation > delivered` is behind: the console says so and
//! this worker sends again. See ADR-068.

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

/// How often the worker re-sends a layer the fleet is behind on. The set is
/// small, and while it is behind a robot may still drive a link that is off.
pub const RETRY_INTERVAL: Duration = Duration::from_secs(5);

/// Why the last send did not reach the fleet. The console words these for the
/// operator; the raw error goes to the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// No connection, or it broke before an answer.
    Unreachable,
    /// The fleet answered with a refusal.
    Refused,
    /// The solution has no fleet to send to.
    NoFleet,
}

impl Failure {
    /// The stored spelling, mirrored by the table's CHECK.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::Refused => "refused",
            Self::NoFleet => "no_fleet",
        }
    }
}

/// Counts one change to `solution_id`'s overrides. Runs in the transaction that
/// changes the rows, so a committed change is never one the counter missed.
///
/// # Errors
/// The database's.
pub async fn bump(conn: &mut PgConnection, solution_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO solution_override_delivery (solution_id, generation) VALUES ($1, 1)
         ON CONFLICT (solution_id) DO UPDATE
            SET generation = solution_override_delivery.generation + 1",
    )
    .bind(solution_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The current generation; read **before** the rows a send carries, so what is
/// sent holds every change up to it (a later change only makes it a superset).
///
/// # Errors
/// The database's.
pub async fn generation(pool: &PgPool, solution_id: Uuid) -> Result<i64, sqlx::Error> {
    Ok(sqlx::query_scalar(
        "SELECT generation FROM solution_override_delivery WHERE solution_id = $1",
    )
    .bind(solution_id)
    .fetch_optional(pool)
    .await?
    .unwrap_or(0))
}

/// The fleet answered a send that carried `generation`.
///
/// `GREATEST`, so a slow answer to an older send cannot mark a newer change as
/// delivered. The failure clears only once nothing is behind.
pub async fn record_delivered(pool: &PgPool, solution_id: Uuid, generation: i64) {
    let result = sqlx::query(
        "UPDATE solution_override_delivery
            SET delivered = GREATEST(delivered, $2),
                failure = CASE WHEN GREATEST(delivered, $2) >= generation THEN NULL
                               ELSE failure END,
                attempted_at = now()
          WHERE solution_id = $1",
    )
    .bind(solution_id)
    .bind(generation)
    .execute(pool)
    .await;
    if let Err(e) = result {
        tracing::warn!(solution = %solution_id, error = %e, "could not record that the fleet has the live layer");
    }
}

/// A send did not reach the fleet.
pub async fn record_failure(pool: &PgPool, solution_id: Uuid, failure: Failure) {
    let result = sqlx::query(
        "INSERT INTO solution_override_delivery (solution_id, failure, attempted_at)
         VALUES ($1, $2, now())
         ON CONFLICT (solution_id) DO UPDATE
            SET failure = EXCLUDED.failure, attempted_at = EXCLUDED.attempted_at",
    )
    .bind(solution_id)
    .bind(failure.as_str())
    .execute(pool)
    .await;
    if let Err(e) = result {
        tracing::warn!(solution = %solution_id, error = %e, "could not record a failed send of the live layer");
    }
}

/// Whether the fleet has this solution's live layer, as the fleet console shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct OverrideDelivery {
    /// The solution runs and its fleet has not answered for the latest change.
    /// A solution that is not running has no fleet to be behind: its next start
    /// carries the layer.
    pub pending: bool,
    /// Why the last send failed, while pending: `unreachable`, `refused` or
    /// `no_fleet`. `null` while no send has failed yet.
    pub failure: Option<String>,
    /// The last send, answered or not.
    pub attempted_at: Option<DateTime<Utc>>,
    /// A write is taken now: the solution is stopped, and the write is kept for
    /// its next start, or it runs and its start has finished (ADR-084). While a
    /// running solution's start has not finished a write is refused
    /// `fleet_not_ready`, and the console disables the switch saying it waits
    /// for the fleet.
    pub fleet_ready: bool,
    /// The solution runs. A solution that does not has no start to wait for,
    /// so the console does not re-read while it is not ready.
    pub running: bool,
}

/// The delivery state of an existing solution whose fleet is `fleet_ready`
/// ([`fleet_client::fleet_ready`](crate::fleet_client::fleet_ready)).
///
/// # Errors
/// The database's.
pub async fn status(
    pool: &PgPool,
    solution_id: Uuid,
    fleet_ready: bool,
) -> Result<OverrideDelivery, sqlx::Error> {
    let (running, pending, failure, attempted_at): (
        bool,
        bool,
        Option<String>,
        Option<DateTime<Utc>>,
    ) = sqlx::query_as(
        "SELECT s.state LIKE 'Running%',
                    coalesce(s.state LIKE 'Running%' AND d.generation > d.delivered, false),
                    d.failure, d.attempted_at
               FROM solutions s
               LEFT JOIN solution_override_delivery d ON d.solution_id = s.id
              WHERE s.id = $1",
    )
    .bind(solution_id)
    .fetch_one(pool)
    .await?;
    Ok(OverrideDelivery {
        pending,
        failure: failure.filter(|_| pending),
        attempted_at,
        fleet_ready: fleet_ready || !running,
        running,
    })
}

/// Send the layer again to every running solution whose fleet is behind. One
/// step of the worker; a solution whose start has not finished is left to it.
pub async fn reconcile(pool: &PgPool) {
    let behind: Vec<Uuid> = match sqlx::query_scalar(
        "SELECT d.solution_id
           FROM solution_override_delivery d
           JOIN solutions s ON s.id = d.solution_id
          WHERE s.state LIKE 'Running%' AND d.generation > d.delivered",
    )
    .fetch_all(pool)
    .await
    {
        Ok(ids) => ids,
        Err(e) => {
            tracing::warn!(error = %e, "could not list solutions whose fleet is behind on the live layer");
            return;
        }
    };
    for id in behind {
        match crate::fleet_client::sync_overrides(pool, id).await {
            Ok(Some(_)) => tracing::info!(
                solution = %id,
                "the fleet caught up with the live enabled layer"
            ),
            Ok(None) => {}
            // Every retry fails the same way while the fleet is down; the
            // warning was logged at the first send and the console shows it.
            Err(e) => {
                tracing::debug!(solution = %id, error = %e, "the fleet is still behind on the live layer");
            }
        }
    }
}

/// The worker: send again every [`RETRY_INTERVAL`].
pub async fn run(pool: PgPool) {
    let mut ticker = tokio::time::interval(RETRY_INTERVAL);
    loop {
        ticker.tick().await;
        reconcile(&pool).await;
    }
}

//! The fleet half of stopping a solution (PROP-003 D5).
//!
//! A stop moves the solution to `Stopping`; it becomes `Stopped` once its fleet
//! has let it go — the fleet says so with a `FleetReleased` signal, and this
//! worker also asks the fleet again, so a lost signal or a fleet that was out of
//! reach when the stop was asked only delays the `Stopped`.

use std::time::Duration;

use sqlx::PgPool;
use uuid::Uuid;

/// How often the worker asks the fleet about solutions still stopping.
pub const RECONCILE_INTERVAL: Duration = Duration::from_secs(10);

/// Move `id` from `Stopping` to `Stopped`. Returns whether it moved; a solution
/// in any other state is left alone.
///
/// # Errors
/// The database's.
pub async fn mark_stopped(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let moved = sqlx::query(
        "UPDATE solutions SET state = 'Stopped', version = version + 1, updated_at = now()
         WHERE id = $1 AND state = 'Stopping'",
    )
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected()
        > 0;
    if moved {
        tracing::info!(solution = %id, "the fleet let the solution go: stopped");
    }
    Ok(moved)
}

/// Ask the fleet again about every solution still stopping, and settle the
/// ones it has let go. One step of the worker.
pub async fn reconcile(pool: &PgPool) {
    let stopping: Vec<Uuid> =
        match sqlx::query_scalar("SELECT id FROM solutions WHERE state = 'Stopping'")
            .fetch_all(pool)
            .await
        {
            Ok(ids) => ids,
            Err(e) => {
                tracing::warn!(error = %e, "could not list stopping solutions");
                return;
            }
        };
    for id in stopping {
        match crate::fleet_client::shutdown_fleet(id, false).await {
            Ok(None) => {
                let _ = mark_stopped(pool, id).await;
            }
            Ok(Some(progress)) if progress.released => {
                let _ = mark_stopped(pool, id).await;
            }
            Ok(Some(_)) => {}
            Err(e) => {
                tracing::warn!(solution = %id, error = %e, "the fleet does not answer the stop");
            }
        }
    }
}

/// The worker: ask again every [`RECONCILE_INTERVAL`].
pub async fn run(pool: PgPool) {
    let mut ticker = tokio::time::interval(RECONCILE_INTERVAL);
    loop {
        ticker.tick().await;
        reconcile(&pool).await;
    }
}

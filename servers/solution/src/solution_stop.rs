//! The fleet half of stopping a solution (PROP-003 D5).
//!
//! A stop moves the solution to `Stopping`; it becomes `Stopped` once its fleet
//! has let it go — the fleet says so with a `FleetReleased` signal, and this
//! worker also asks the fleet again, so a lost signal or a fleet that was out of
//! reach when the stop was asked only delays the `Stopped`.

use std::future::Future;
use std::time::Duration;

use sqlx::PgPool;
use uuid::Uuid;

use crate::fleet_client::StopProgress;

/// How often the worker asks the fleet about solutions still stopping.
pub const RECONCILE_INTERVAL: Duration = Duration::from_secs(10);

/// Move `id` from `Stopping` to `Stopped`, ending its fleet session. Returns
/// whether it moved; a solution in any other state is left alone.
///
/// The session goes in the same transaction as the state: a start waits on the
/// row until both are in, so the session it opens is not the one removed.
///
/// # Errors
/// The database's.
pub async fn mark_stopped(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    settle(pool, id, Settle::Any).await
}

/// [`mark_stopped`] for a release the fleet answered to a stop sent in
/// `session`: it settles only the run that holds that session, or none. A late
/// release from an earlier run, answered after the solution stopped, started
/// again and began stopping once more, leaves the newer run stopping.
///
/// # Errors
/// The database's.
pub async fn mark_released(
    pool: &PgPool,
    id: Uuid,
    session: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    settle(pool, id, Settle::ReleasedIn(session)).await
}

/// Which stop a settle closes.
enum Settle {
    /// Whatever stop the solution is in.
    Any,
    /// Only the run holding this session, or none: the session a release was
    /// answered for.
    ReleasedIn(Option<Uuid>),
}

async fn settle(pool: &PgPool, id: Uuid, which: Settle) -> Result<bool, sqlx::Error> {
    let (scoped, session) = match which {
        Settle::Any => (false, None),
        Settle::ReleasedIn(session) => (true, session),
    };
    let mut tx = pool.begin().await?;
    let moved = sqlx::query(
        "UPDATE solutions SET state = 'Stopped', version = version + 1, updated_at = now()
         WHERE id = $1 AND state = 'Stopping'
           AND ($2 = false OR NOT EXISTS (
                 SELECT 1 FROM fleet_sessions f
                  WHERE f.solution_id = $1 AND f.session_id IS DISTINCT FROM $3))",
    )
    .bind(id)
    .bind(scoped)
    .bind(session)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        > 0;
    if moved {
        crate::fleet_session::end_any(&mut *tx, id).await?;
    }
    tx.commit().await?;
    if moved {
        tracing::info!(solution = %id, "the fleet let the solution go: stopped");
    }
    Ok(moved)
}

/// Whether `id` is still stopping.
async fn still_stopping(pool: &PgPool, id: Uuid) -> Result<bool, String> {
    sqlx::query_scalar("SELECT state = 'Stopping' FROM solutions WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map(|stopping| stopping.unwrap_or(false))
        .map_err(|e| format!("could not read the solution's state: {e}"))
}

/// Which step of a stop did not go through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopAskError {
    /// ① The order simulator did not take the scenario back.
    Scenario(String),
    /// ② The fleet did not answer.
    Fleet(String),
}

/// Whether a solution in `lifecycle` runs as a simulation — the rule `start`
/// picks the running state by.
#[must_use]
pub fn runs_as_simulation(lifecycle: &str) -> bool {
    lifecycle != "live"
}

/// Ask for the stop of `id` in order (PROP-003 D5): ① a simulation's scenario
/// back, then ② the fleet. Every ask repeats ① — a release is idempotent — so
/// a simulator out of reach when the stop began is taken back before the fleet
/// may let the solution go.
///
/// `Ok(None)` when the solution is no longer stopping: a stop listed before it
/// stopped and started again asks nothing of the new run.
///
/// # Errors
/// The step that did not go through; the fleet is not asked when ① fails.
pub async fn ask(
    pool: &PgPool,
    id: Uuid,
    simulation: bool,
    immediate: bool,
) -> Result<Option<StopProgress>, StopAskError> {
    if !still_stopping(pool, id)
        .await
        .map_err(StopAskError::Fleet)?
    {
        return Ok(None);
    }
    ask_in_order(
        simulation,
        || async move {
            if let Some(o) = crate::ordersim_client::release_simulation(pool, id).await?
                && o.applied
            {
                tracing::info!(solution = %id, "took the simulation scenario back");
            }
            Ok(())
        },
        || crate::fleet_client::shutdown_fleet(pool, id, immediate),
    )
    .await
}

async fn ask_in_order<R, RF, S, SF>(
    simulation: bool,
    release: R,
    shutdown: S,
) -> Result<Option<StopProgress>, StopAskError>
where
    R: FnOnce() -> RF,
    RF: Future<Output = Result<(), String>>,
    S: FnOnce() -> SF,
    SF: Future<Output = Result<Option<StopProgress>, String>>,
{
    if simulation {
        release().await.map_err(StopAskError::Scenario)?;
    }
    shutdown().await.map_err(StopAskError::Fleet)
}

/// Ask again about every solution still stopping, and settle the ones the
/// fleet has let go. One step of the worker.
pub async fn reconcile(pool: &PgPool) {
    let stopping: Vec<(Uuid, String)> =
        match sqlx::query_as("SELECT id, lifecycle FROM solutions WHERE state = 'Stopping'")
            .fetch_all(pool)
            .await
        {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!(error = %e, "could not list stopping solutions");
                return;
            }
        };
    for (id, lifecycle) in stopping {
        match ask(pool, id, runs_as_simulation(&lifecycle), false).await {
            Ok(None) => {
                let _ = mark_stopped(pool, id).await;
            }
            Ok(Some(progress)) if progress.released => {
                let _ = mark_released(pool, id, progress.session).await;
            }
            Ok(Some(_)) => {}
            Err(StopAskError::Scenario(e)) => {
                tracing::warn!(solution = %id, error = %e, "the order simulator does not take the scenario back");
            }
            Err(StopAskError::Fleet(e)) => {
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const DRAINING: StopProgress = StopProgress {
        released: false,
        blocking_missions: 1,
        session: None,
    };

    /// A simulation whose scenario is not taken back does not reach the fleet:
    /// ① comes before ②, on every ask.
    #[tokio::test]
    async fn a_scenario_not_taken_back_keeps_the_fleet_unasked() {
        let asked = Cell::new(false);
        let outcome = ask_in_order(
            true,
            || async { Err("order-sim unreachable".to_owned()) },
            || async {
                asked.set(true);
                Ok(Some(DRAINING))
            },
        )
        .await;
        assert_eq!(
            outcome,
            Err(StopAskError::Scenario("order-sim unreachable".to_owned()))
        );
        assert!(!asked.get());
    }

    #[tokio::test]
    async fn a_simulation_asks_the_fleet_once_its_scenario_is_back() {
        let released = Cell::new(false);
        let outcome = ask_in_order(
            true,
            || async {
                released.set(true);
                Ok(())
            },
            || async { Ok(Some(DRAINING)) },
        )
        .await;
        assert!(released.get());
        assert_eq!(outcome, Ok(Some(DRAINING)));
    }

    #[tokio::test]
    async fn a_live_stop_has_no_scenario_to_take_back() {
        let outcome = ask_in_order(
            false,
            || async { Err("a live solution has no scenario".to_owned()) },
            || async { Err("fleet unreachable".to_owned()) },
        )
        .await;
        assert_eq!(
            outcome,
            Err(StopAskError::Fleet("fleet unreachable".to_owned()))
        );
    }

    #[test]
    fn only_a_live_solution_runs_live() {
        assert!(!runs_as_simulation("live"));
        assert!(runs_as_simulation("draft"));
    }
}

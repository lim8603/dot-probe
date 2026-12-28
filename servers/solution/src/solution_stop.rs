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

/// [`mark_stopped`] for the stop at `stop_version` only: the one a release was
/// answered to, or the one read before finding nothing to ask. A late answer
/// from an earlier run, settled after the solution stopped, started again and
/// began stopping once more, leaves the newer stop alone, whether or not that
/// run has opened its session yet. A stop that finds the solution edited since
/// is not settled here; the stop worker asks again.
///
/// # Errors
/// The database's.
pub async fn mark_released(
    pool: &PgPool,
    id: Uuid,
    stop_version: i32,
) -> Result<bool, sqlx::Error> {
    settle(pool, id, Settle::Released(stop_version)).await
}

/// Which stop a settle closes.
enum Settle {
    /// Whatever stop the solution is in.
    Any,
    /// Only the stop sent at this `version`.
    Released(i32),
}

async fn settle(pool: &PgPool, id: Uuid, which: Settle) -> Result<bool, sqlx::Error> {
    let (scoped, version) = match which {
        Settle::Any => (false, 0),
        Settle::Released(version) => (true, version),
    };
    let mut tx = pool.begin().await?;
    let moved = sqlx::query(
        "UPDATE solutions SET state = 'Stopped', version = version + 1, updated_at = now()
         WHERE id = $1 AND state = 'Stopping'
           AND ($2 = false OR version = $3)",
    )
    .bind(id)
    .bind(scoped)
    .bind(version)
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

/// The `version` of `id`'s stop, which names it; `None` when it is not
/// stopping.
async fn stopping_version(pool: &PgPool, id: Uuid) -> Result<Option<i32>, String> {
    sqlx::query_scalar("SELECT version FROM solutions WHERE id = $1 AND state = 'Stopping'")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("could not read the solution's state: {e}"))
}

/// What asking for a stop came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopAsked {
    /// The solution is not stopping: a stop listed before it stopped and started
    /// again asks nothing of the new run, and settles nothing.
    NotStopping,
    /// There was nothing to ask — no fleet, or none still holding the run — so
    /// the stop read at `stop_version` settles at once.
    Unasked { stop_version: i32 },
    /// The fleet's answer.
    Answered(StopProgress),
}

/// Settle what [`ask`] came to: the stop it read when there was nothing to ask,
/// the one the fleet released, and nothing else. Returns whether it settled.
///
/// # Errors
/// The database's.
pub async fn settle_asked(pool: &PgPool, id: Uuid, asked: &StopAsked) -> Result<bool, sqlx::Error> {
    let stop_version = match asked {
        StopAsked::Unasked { stop_version } => *stop_version,
        StopAsked::Answered(progress) if progress.released => progress.stop_version,
        // Not stopping when asked, or the fleet still draining.
        StopAsked::NotStopping | StopAsked::Answered(_) => return Ok(false),
    };
    mark_released(pool, id, stop_version).await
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
/// The stop is read first, with its `version`: whatever this comes to settles
/// that stop only (see [`settle_asked`]).
///
/// `by` is the person who asked, `None` where the Solution asks again of itself.
///
/// # Errors
/// The step that did not go through; the fleet is not asked when ① fails.
pub async fn ask(
    pool: &PgPool,
    id: Uuid,
    simulation: bool,
    immediate: bool,
    by: Option<probe_proto::fleet::Actor>,
) -> Result<StopAsked, StopAskError> {
    let Some(stop_version) = stopping_version(pool, id)
        .await
        .map_err(StopAskError::Fleet)?
    else {
        return Ok(StopAsked::NotStopping);
    };
    let answer = ask_in_order(
        simulation,
        || async move {
            if let Some(o) = crate::ordersim_client::release_simulation(pool, id).await?
                && o.applied
            {
                tracing::info!(solution = %id, "took the simulation scenario back");
            }
            Ok(())
        },
        || crate::fleet_client::shutdown_fleet(pool, id, immediate, by),
    )
    .await?;
    Ok(answer.map_or(StopAsked::Unasked { stop_version }, StopAsked::Answered))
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
        match ask(pool, id, runs_as_simulation(&lifecycle), false, None).await {
            Ok(asked) => {
                let _ = settle_asked(pool, id, &asked).await;
            }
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
        stop_version: 0,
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

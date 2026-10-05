//! The service session a running solution holds with its fleet (ADR-084).
//!
//! The start opens a session on the fleet and records it here before its
//! `InitFleet`; `ready_at` is set once that `InitFleet` has finished. Every sync
//! and stop carries the session's id, and the fleet takes only its current
//! session's, so a send from an earlier start, or from before another solution
//! took the fleet over, changes nothing there. A solution whose session is not
//! ready sends no sync and takes no override: its start carries them.
//!
//! `session_id` `None` = a fleet older than sessions answered the start, and the
//! solution works with it as before sessions.
//!
//! The fleet decides which session is current by the order it opens them, so
//! one solution's commissionings take turns ([`lock`]): a reply that comes back
//! late cannot record an older session over a newer one. A row is removed only
//! by the session it names, or with the state change that ends the run.

use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

/// Hold `solution_id`'s commissioning turn until the transaction on `conn`
/// ends: open the session, record it, `InitFleet`, mark it ready.
///
/// # Errors
/// The database's.
pub async fn lock(conn: &mut PgConnection, solution_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('fleet_session ' || $1::text, 0))")
        .bind(solution_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Record the session the start just opened, not ready yet; it replaces the
/// one before.
///
/// # Errors
/// The database's.
pub async fn open(
    pool: &PgPool,
    solution_id: Uuid,
    session: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO fleet_sessions (solution_id, session_id, opened_at, ready_at)
         VALUES ($1, $2, now(), NULL)
         ON CONFLICT (solution_id) DO UPDATE
            SET session_id = EXCLUDED.session_id, opened_at = now(), ready_at = NULL",
    )
    .bind(solution_id)
    .bind(session)
    .execute(pool)
    .await?;
    Ok(())
}

/// Session `session`'s `InitFleet` has finished. A session replaced meanwhile
/// is left alone.
///
/// # Errors
/// The database's.
pub async fn mark_ready(
    pool: &PgPool,
    solution_id: Uuid,
    session: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE fleet_sessions SET ready_at = now()
          WHERE solution_id = $1 AND session_id IS NOT DISTINCT FROM $2",
    )
    .bind(solution_id)
    .bind(session)
    .execute(pool)
    .await?;
    Ok(())
}

/// The session a running solution's syncs go in: `Some` once its start has
/// finished (holding `None` for a fleet older than sessions), `None` while the
/// solution is not running, has no session or its start has not finished.
///
/// # Errors
/// The database's.
pub async fn ready(pool: &PgPool, solution_id: Uuid) -> Result<Option<Option<Uuid>>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT f.session_id FROM fleet_sessions f
           JOIN solutions s ON s.id = f.solution_id
          WHERE f.solution_id = $1 AND f.ready_at IS NOT NULL AND s.state LIKE 'Running%'",
    )
    .bind(solution_id)
    .fetch_optional(pool)
    .await
}

/// The session the solution holds, ready or not; `None` without one or with a
/// fleet older than sessions.
///
/// # Errors
/// The database's.
pub async fn current(pool: &PgPool, solution_id: Uuid) -> Result<Option<Uuid>, sqlx::Error> {
    Ok(sqlx::query_scalar::<_, Option<Uuid>>(
        "SELECT session_id FROM fleet_sessions WHERE solution_id = $1",
    )
    .bind(solution_id)
    .fetch_optional(pool)
    .await?
    .flatten())
}

/// The session a stopping solution's stop goes in, read with the state in one
/// query: `None` when the solution is not stopping (a stop asked earlier must
/// not reach the run started since). Otherwise the session (`None` when it
/// holds none, or one with a fleet older than sessions) and the solution's
/// `version`, which names this stop: every transition raises it.
///
/// # Errors
/// The database's.
pub async fn stopping(
    pool: &PgPool,
    solution_id: Uuid,
) -> Result<Option<(Option<Uuid>, i32)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT f.session_id, s.version FROM solutions s
           LEFT JOIN fleet_sessions f ON f.solution_id = s.id
          WHERE s.id = $1 AND s.state = 'Stopping'",
    )
    .bind(solution_id)
    .fetch_optional(pool)
    .await
}

/// Session `session` is over: the fleet let it go. A session opened since is
/// left alone.
///
/// # Errors
/// The database's.
pub async fn released(
    pool: &PgPool,
    solution_id: Uuid,
    session: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    remove(pool, solution_id, session).await
}

async fn remove(
    pool: &PgPool,
    solution_id: Uuid,
    session: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM fleet_sessions
          WHERE solution_id = $1 AND session_id IS NOT DISTINCT FROM $2",
    )
    .bind(solution_id)
    .bind(session)
    .execute(pool)
    .await?;
    Ok(())
}

/// The fleet refused session `session` as stale: it is over. A session opened
/// since is left alone.
pub async fn end(pool: &PgPool, solution_id: Uuid, session: Option<Uuid>) {
    match remove(pool, solution_id, session).await {
        Ok(()) => {
            tracing::info!(solution = %solution_id, ?session, "the fleet no longer serves this session: it is over");
        }
        Err(e) => {
            tracing::warn!(solution = %solution_id, error = %e, "could not record that the fleet session is over");
        }
    }
}

/// The solution has no session any more: it stopped, or it is starting again.
///
/// # Errors
/// The database's.
pub async fn end_any<'e>(conn: impl PgExecutor<'e>, solution_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM fleet_sessions WHERE solution_id = $1")
        .bind(solution_id)
        .execute(conn)
        .await?;
    Ok(())
}

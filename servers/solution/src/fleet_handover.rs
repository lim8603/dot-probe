//! Answering a booted fleet's `RequestHandover`.
//!
//! A fleet remembers no world, roster or job templates across a restart, and
//! Solution owns them, so every boot asks for them. The fleet names its install
//! (when the host agent has passed it the id), its host and the solution its
//! previous run served; only a solution that chose that install is handed over.
//! Without the id the install is found by host: a solution that chose a fleet
//! install on that host — refused when solutions use more than one install there,
//! since the host alone cannot say which fleet is asking — or, when none did, one
//! that chose no install and runs on the server's fleet address. Solution's own state
//! decides what that solution gets. See ADR-082.

use sqlx::PgPool;
use uuid::Uuid;

/// What a fleet asking for its handover gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handover {
    /// `InitFleet` for this running solution.
    Serve(Uuid),
    /// `InitFleet`, then `ShutdownFleet` again: the solution was stopping, and
    /// the stop resumes on the fleet that came back.
    ServeAndStop(Uuid),
    /// No solution runs: the fleet stands released until one starts.
    Nothing,
}

/// The handover for a fleet whose previous run served `last` (in state
/// `last_state`), when `latest_running` is the solution started most recently.
/// The previous run's solution comes first while it still runs or stops; a
/// fleet that served none, or one that has stopped, gets the latest running
/// one, since the fleet serves the last solution to start.
#[must_use]
pub fn decide(last: Option<(Uuid, &str)>, latest_running: Option<Uuid>) -> Handover {
    match last {
        Some((id, state)) if state.starts_with("Running") => Handover::Serve(id),
        Some((id, "Stopping")) => Handover::ServeAndStop(id),
        _ => latest_running.map_or(Handover::Nothing, Handover::Serve),
    }
}

/// The solutions the asking fleet may be handed, as a condition on `solutions s`
/// with the host at `$1` and the install id at `install` (NULL when the fleet
/// named none): those that chose that install; without one, those with a fleet
/// install on that host, or — when none has one there, or the fleet names no
/// host — those that chose no install (the server's fleet address).
fn this_fleet(install: &str) -> String {
    format!(
        "(CASE WHEN {install}::uuid IS NOT NULL
               THEN {install} IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
          WHEN EXISTS (
            SELECT 1 FROM solutions o JOIN sw_instances i
                ON i.id IN (o.fleet_sw_instance_id, o.fleet_backup_sw_instance_id)
             WHERE $1 <> '' AND lower(i.host_name) = lower($1))
          THEN EXISTS (
            SELECT 1 FROM sw_instances i
             WHERE i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
               AND lower(i.host_name) = lower($1))
          ELSE s.fleet_sw_instance_id IS NULL END)"
    )
}

/// Why no handover could be chosen.
#[derive(Debug, thiserror::Error)]
pub enum ChooseError {
    /// The fleet named no install, and draft or live solutions use `installs` fleet
    /// installs on its host: the host alone does not say which one is asking.
    #[error(
        "host {host} has {installs} fleet installs in use — the fleet must name its install \
         (PROBE_SW_INSTANCE_ID, which its host agent passes once Solution has sent it)"
    )]
    Ambiguous { host: String, installs: i64 },
    /// The fleet named an install Solution's ledger does not have: one deleted,
    /// or an id from another Solution server. No solution can choose it, so
    /// none is handed over until the fleet names a known install; the fleet is
    /// told so rather than stood released as if no solution ran for it.
    #[error(
        "install {install} is not on this Solution server — check the fleet's install here \
         and the id its host agent passes (PROBE_SW_INSTANCE_ID)"
    )]
    UnknownInstall { install: Uuid },
    #[error("could not read the solutions: {0}")]
    Database(#[from] sqlx::Error),
}

/// Read what [`decide`] needs for the fleet that names `install` (or, without it,
/// runs on `host`) and decide.
///
/// # Errors
/// [`ChooseError::Ambiguous`], [`ChooseError::UnknownInstall`], or the database's.
pub async fn choose(
    pool: &PgPool,
    host: &str,
    install: Option<Uuid>,
    last: Option<Uuid>,
) -> Result<Handover, ChooseError> {
    let host = host.trim();
    if let Some(install) = install {
        let known: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM sw_instances WHERE id = $1)")
                .bind(install)
                .fetch_one(pool)
                .await?;
        if !known {
            return Err(ChooseError::UnknownInstall { install });
        }
    }
    if install.is_none() && !host.is_empty() {
        let installs: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT i.id) FROM solutions s
               JOIN sw_instances i
                 ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
              WHERE s.lifecycle <> 'retired' AND lower(i.host_name) = lower($1)",
        )
        .bind(host)
        .fetch_one(pool)
        .await?;
        if installs > 1 {
            return Err(ChooseError::Ambiguous {
                host: host.to_owned(),
                installs,
            });
        }
    }
    let last_state: Option<(Uuid, String)> = match last {
        Some(id) => sqlx::query_scalar::<_, String>(&format!(
            "SELECT s.state FROM solutions s WHERE s.id = $2 AND {}",
            this_fleet("$3")
        ))
        .bind(host)
        .bind(id)
        .bind(install)
        .fetch_optional(pool)
        .await?
        .map(|state| (id, state)),
        None => None,
    };
    let latest_running: Option<Uuid> = sqlx::query_scalar(&format!(
        "SELECT s.id FROM solutions s WHERE s.state LIKE 'Running%' AND {}
          ORDER BY s.updated_at DESC LIMIT 1",
        this_fleet("$2")
    ))
    .bind(host)
    .bind(install)
    .fetch_optional(pool)
    .await?;
    Ok(decide(
        last_state.as_ref().map(|(id, state)| (*id, state.as_str())),
        latest_running,
    ))
}

/// Carry `handover` out: `InitFleet`, and for a stopping solution the stop.
///
/// # Errors
/// No fleet is configured, or the fleet refused or did not answer.
pub async fn hand_over(pool: &PgPool, handover: Handover) -> Result<(), String> {
    let (Handover::Serve(id) | Handover::ServeAndStop(id)) = handover else {
        return Ok(());
    };
    if crate::fleet_client::commission_robots(pool, id)
        .await?
        .is_none()
    {
        return Err("no fleet is configured to hand over to".to_owned());
    }
    if handover == Handover::ServeAndStop(id) {
        crate::fleet_client::shutdown_fleet(pool, id, false, None).await?;
    }
    tracing::info!(solution = %id, stop = handover == Handover::ServeAndStop(id), "handed the solution over to a booted fleet");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_solution_still_running_is_handed_back() {
        let (last, other) = (Uuid::new_v4(), Uuid::new_v4());
        assert_eq!(
            decide(Some((last, "Running(Simulation)")), Some(other)),
            Handover::Serve(last)
        );
        assert_eq!(decide(Some((last, "Running")), None), Handover::Serve(last));
    }

    #[test]
    fn a_solution_that_was_stopping_is_handed_back_and_stopped_again() {
        let last = Uuid::new_v4();
        assert_eq!(
            decide(Some((last, "Stopping")), Some(Uuid::new_v4())),
            Handover::ServeAndStop(last)
        );
    }

    #[test]
    fn a_stopped_or_unknown_solution_gives_way_to_the_latest_running_one() {
        let (last, running) = (Uuid::new_v4(), Uuid::new_v4());
        assert_eq!(
            decide(Some((last, "Stopped")), Some(running)),
            Handover::Serve(running)
        );
        assert_eq!(decide(None, Some(running)), Handover::Serve(running));
        assert_eq!(decide(Some((last, "Stopped")), None), Handover::Nothing);
        assert_eq!(decide(None, None), Handover::Nothing);
    }
}

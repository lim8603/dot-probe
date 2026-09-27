//! Answering a booted fleet's `RequestHandover`.
//!
//! A fleet remembers no world, roster or job templates across a restart, and
//! Solution owns them, so every boot asks for them. The fleet names its host and
//! the solution its previous run served; only a solution that chose a fleet
//! install on that host is handed over — or, when none did, one that chose no
//! install and runs on the default fleet. Solution's own state decides what that
//! solution gets. See ADR-082.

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

/// The solutions a fleet on `host` may be handed: those with a fleet install on
/// that host, or — when none has one there, or the fleet names no host — those
/// that chose no install (the default fleet). A condition on `solutions s`.
const THIS_FLEET: &str = "(CASE WHEN EXISTS (
        SELECT 1 FROM solutions o JOIN sw_instances i
            ON i.id IN (o.fleet_sw_instance_id, o.fleet_backup_sw_instance_id)
         WHERE $1 <> '' AND lower(i.host_name) = lower($1))
     THEN EXISTS (
        SELECT 1 FROM sw_instances i
         WHERE i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
           AND lower(i.host_name) = lower($1))
     ELSE s.fleet_sw_instance_id IS NULL END)";

/// Read what [`decide`] needs for the fleet on `host` and decide.
///
/// # Errors
/// The database's.
pub async fn choose(
    pool: &PgPool,
    host: &str,
    last: Option<Uuid>,
) -> Result<Handover, sqlx::Error> {
    let last_state: Option<(Uuid, String)> = match last {
        Some(id) => sqlx::query_scalar::<_, String>(&format!(
            "SELECT s.state FROM solutions s WHERE s.id = $2 AND {THIS_FLEET}"
        ))
        .bind(host.trim())
        .bind(id)
        .fetch_optional(pool)
        .await?
        .map(|state| (id, state)),
        None => None,
    };
    let latest_running: Option<Uuid> = sqlx::query_scalar(&format!(
        "SELECT s.id FROM solutions s WHERE s.state LIKE 'Running%' AND {THIS_FLEET}
          ORDER BY s.updated_at DESC LIMIT 1"
    ))
    .bind(host.trim())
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
        crate::fleet_client::shutdown_fleet(pool, id, false).await?;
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

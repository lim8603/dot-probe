//! Coordinator that picks up update-ready signals and **actually installs**.
//!
//! The Fleet parks a robot somewhere safe and holds it, then signals the
//! Solution; the handler ([`crate::fleet_signal`]) records that in
//! `sw_update_signals`. This module picks the signal up and **runs `Stage` +
//! `Install` on that robot's host agent** — the same calls as the install a
//! person triggers through [`crate::entities::sw_operations`], with a different
//! safety basis. Once the install settles, it tells the Fleet how it ended.
//!
//! # Why a worker (not inline in the handler)
//!
//! The Fleet sends the signal **fire-and-forget** — it does not wait for an ack.
//! An install can move artifacts of up to 256 MiB and take minutes, so the
//! signal's ack must not wait on it. The handler therefore **only writes the
//! ledger**, and this worker picks up `pending` rows separately. The rows also
//! **survive a restart**: a process death does not forget an interrupted install
//! (`reclaim_orphaned`, the counterpart of `map_versions::fail_orphaned_jobs`).
//!
//! # The safety basis is "the Fleet prepared it"
//!
//! Unlike a first install (a person at the site, `HumanAtSite`), the safety here
//! was **established by the Fleet** — it sent the robot to its service point and
//! holds its task assignment. So the command carries
//! [`SafetyBasis::FleetPrepared`](probe_proto::agent::SafetyBasis), and the agent
//! reads silence from the lower axis as **not reached**, not as permission to
//! proceed. The agent already enforces that verdict (`install::admit`).
//!
//! # Deliberate boundaries
//!
//! - **Every outcome is owed to the Fleet until it answers.** The Fleet holds
//!   the robot until it hears how the update ended, so `installed`, `failed` and
//!   `cancelled` rows are sent again on every tick while `fleet_reported_at` is
//!   NULL. An unreachable Fleet costs a resend, never a robot held with nobody
//!   told. A Fleet that answers "nothing held" has heard it too: there is nothing
//!   left for it to settle.
//! - **A failed install waits for a person.** The Fleet keeps the robot held with
//!   an alarm; a person installs again (the row goes back to `pending`) or
//!   cancels the update (`cancelled`), see [`crate::entities::sw_update_signals`].
//! - **The agent channel** is `agent_client::connect`: TLS and client
//!   certificates follow the environment's `probe_tls` client material, plaintext
//!   when none is configured.
//! - **A robot's first install** — if the robot does not run this software
//!   family yet, the signal is recorded as failed. A first install is decided by
//!   a person at the site.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use probe_proto::agent as pb;
use sqlx::PgPool;
use uuid::Uuid;

use crate::entities::sw_operations;
use crate::fleet_client::{UpdateOutcome, deliver_update_outcome};

/// How often `pending` signals are scanned. A robot parking for an update is a
/// rare event, so there is no reason to poll tightly — the next tick picks up
/// what the handler just wrote.
const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// One claimed signal — what to install, on which robot.
#[derive(sqlx::FromRow)]
struct Signal {
    id: Uuid,
    robot_serial: String,
    robot_instance_id: Uuid,
    /// The release the Fleet asked this robot to run: a `sw_releases.id` by
    /// contract. The artifact to install is picked by this value + the host OS.
    release_id: String,
}

/// The signal install worker. Picks up `pending` signals and installs them for
/// as long as the process lives.
///
/// On start it first closes the `installing` rows a restart left behind — the
/// process driving them is gone, so they would never move again (the same reason
/// as ADR-028 §7). After that, every tick drains `pending` **until none is left**,
/// oldest first, then resends the outcomes the Fleet has not answered for.
pub async fn run(pool: PgPool) {
    match reclaim_orphaned(&pool).await {
        Ok(0) => {}
        Ok(closed) => {
            tracing::warn!(closed, "closed update installs orphaned by a restart");
        }
        Err(err) => tracing::error!(%err, "could not reclaim orphaned update installs"),
    }

    let mut ticker = tokio::time::interval(POLL_INTERVAL);
    loop {
        ticker.tick().await;
        while install_one_pending(&pool).await {}
        report_unreported(&pool).await;
    }
}

/// Claims the oldest pending signal and drives it; returns whether there was
/// one. One step of the worker's tick.
pub async fn install_one_pending(pool: &PgPool) -> bool {
    drive_claimed(pool, claim_next(pool).await).await
}

/// Claims and drives **this id's** signal if it is still pending. Unlike the
/// worker's "oldest first", it targets one signal — so a test can drive its own
/// signal without touching the pending rows of other suites sharing the ledger.
pub async fn install_signal(pool: &PgPool, id: Uuid) -> bool {
    drive_claimed(pool, claim_by_id(pool, id).await).await
}

/// Drives a claim result; returns whether there was a signal to drive.
async fn drive_claimed(pool: &PgPool, claimed: Result<Option<Signal>, sqlx::Error>) -> bool {
    match claimed {
        Ok(Some(signal)) => {
            process(pool, signal).await;
            true
        }
        Ok(None) => false,
        Err(err) => {
            tracing::error!(%err, "could not claim an update signal");
            false
        }
    }
}

/// Closes installs a restart left mid-way as failed. Returns how many it closed.
///
/// A row left `installing` means the process driving it died. It is not put back
/// to `pending` for a retry: re-running an install without knowing how far the
/// partial one got is less safe than **letting a person look and install again**
/// (the same verdict as `fail_orphaned_jobs`). The failure is owed to the Fleet
/// like any other, so it raises the alarm that brings that person.
///
/// # Errors
///
/// A failed ledger update returns its `sqlx::Error` unchanged. The caller (worker
/// start) only logs it and carries on — failing to reclaim is no reason to keep
/// the server from starting.
pub async fn reclaim_orphaned(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE sw_update_signals
            SET status = 'failed',
                failure_reason = 'interrupted by a Solution restart mid-install',
                completed_at = now(),
                fleet_reported_at = NULL
          WHERE status = 'installing'",
    )
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// Atomically claims the next `pending` signal and marks it `installing`.
///
/// `FOR UPDATE SKIP LOCKED` keeps two workers (or processes) from claiming the
/// same row. `None` = nothing to claim.
async fn claim_next(pool: &PgPool) -> Result<Option<Signal>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE sw_update_signals
            SET status = 'installing', attempted_at = now()
          WHERE id = (
              SELECT id FROM sw_update_signals
               WHERE status = 'pending'
               ORDER BY signaled_at
               LIMIT 1
               FOR UPDATE SKIP LOCKED
          )
        RETURNING id, robot_serial, robot_instance_id, release_id",
    )
    .fetch_optional(pool)
    .await
}

/// Claims this id's signal as `installing` if it is still pending. `None` when
/// it is already in another state (a signal is driven at most once).
async fn claim_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Signal>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE sw_update_signals
            SET status = 'installing', attempted_at = now()
          WHERE id = $1 AND status = 'pending'
        RETURNING id, robot_serial, robot_instance_id, release_id",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Drives one signal, settles its outcome in the ledger and tells the Fleet.
async fn process(pool: &PgPool, signal: Signal) {
    let id = signal.id;
    let recorded = match drive(pool, &signal).await {
        Ok(()) => {
            tracing::info!(%id, robot = %signal.robot_serial, "software update installed");
            mark(pool, id, "installed", None).await
        }
        Err(reason) => {
            tracing::warn!(%id, robot = %signal.robot_serial, %reason, "software update failed");
            mark(pool, id, "failed", Some(&reason)).await
        }
    };
    if let Err(err) = recorded {
        tracing::error!(%err, %id, "an update install settled but its outcome could not be recorded");
        return;
    }
    // Told at once so the robot is not held a tick longer than it must be; a
    // Fleet that does not answer now hears it from the next tick.
    report_outcome(pool, id).await;
}

/// Records a signal's outcome — `installed` without a reason, `failed` with one —
/// as owed to the Fleet.
async fn mark(
    pool: &PgPool,
    id: Uuid,
    status: &str,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sw_update_signals
            SET status = $2, failure_reason = $3, completed_at = now(),
                fleet_reported_at = NULL
          WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(reason)
    .execute(pool)
    .await?;
    Ok(())
}

/// A settled outcome the Fleet has not answered for.
#[derive(sqlx::FromRow)]
struct Owed {
    id: Uuid,
    robot_serial: String,
    release_id: String,
    status: String,
    failure_reason: Option<String>,
    completed_at: Option<DateTime<Utc>>,
    /// The fleet's hold this outcome ends; `None` on a row signalled without one.
    hold_ticket: Option<Uuid>,
}

/// The columns and the condition every resend reads.
const OWED: &str = "SELECT id, robot_serial, release_id, status, failure_reason, completed_at,
                           hold_ticket
                      FROM sw_update_signals
                     WHERE status IN ('installed', 'failed', 'cancelled')
                       AND fleet_reported_at IS NULL";

/// Sends every outcome the Fleet has not answered for, oldest first. Returns
/// how many the Fleet answered. One step of the worker's tick.
///
/// A send that fails is only logged: the row stays owed and the next tick sends
/// it again.
pub async fn report_unreported(pool: &PgPool) -> usize {
    let owed: Vec<Owed> =
        match sqlx::query_as(&format!("{OWED} ORDER BY completed_at, signaled_at"))
            .fetch_all(pool)
            .await
        {
            Ok(owed) => owed,
            Err(err) => {
                tracing::error!(%err, "could not read the update outcomes owed to the fleet");
                return 0;
            }
        };
    let mut heard = 0;
    for row in owed {
        if deliver(pool, &row).await {
            heard += 1;
        }
    }
    heard
}

/// Sends **this id's** outcome if the Fleet has not answered for it yet; returns
/// whether the Fleet answered now. Targets one row the way [`install_signal`]
/// does, so a test can drive its own row without sending other suites' rows.
pub async fn report_outcome(pool: &PgPool, id: Uuid) -> bool {
    let owed: Option<Owed> = match sqlx::query_as(&format!("{OWED} AND id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
    {
        Ok(owed) => owed,
        Err(err) => {
            tracing::error!(%err, %id, "could not read an update outcome owed to the fleet");
            return false;
        }
    };
    match owed {
        Some(row) => deliver(pool, &row).await,
        None => false,
    }
}

/// Sends one owed outcome and, once a Fleet answered, records that it was heard.
///
/// The record is conditional on the row still being the outcome that was sent
/// (same status, same `completed_at`): a person may have installed again or
/// cancelled while the send was in flight, and that newer outcome stays owed.
async fn deliver(pool: &PgPool, row: &Owed) -> bool {
    let outcome = match row.status.as_str() {
        "installed" => UpdateOutcome::Installed,
        "failed" => UpdateOutcome::Failed(row.failure_reason.as_deref().unwrap_or_default()),
        "cancelled" => UpdateOutcome::Cancelled,
        _ => return false,
    };
    let taken = match deliver_update_outcome(
        pool,
        &row.robot_serial,
        &row.release_id,
        row.hold_ticket,
        outcome,
    )
    .await
    {
        Ok(Some(taken)) => taken,
        Ok(None) => return false,
        Err(err) => {
            tracing::warn!(%err, id = %row.id, robot = %row.robot_serial, status = %row.status, "could not tell the fleet how a software update ended — sending again next tick");
            return false;
        }
    };
    if taken {
        tracing::info!(id = %row.id, robot = %row.robot_serial, status = %row.status, "fleet took a software update's outcome in");
    } else {
        tracing::info!(id = %row.id, robot = %row.robot_serial, status = %row.status, "fleet held nothing for a software update's outcome");
    }
    if let Err(err) = sqlx::query(
        "UPDATE sw_update_signals SET fleet_reported_at = now()
          WHERE id = $1 AND status = $2 AND completed_at IS NOT DISTINCT FROM $3
            AND fleet_reported_at IS NULL",
    )
    .bind(row.id)
    .bind(&row.status)
    .bind(row.completed_at)
    .execute(pool)
    .await
    {
        tracing::error!(%err, id = %row.id, "the fleet answered for an update outcome but it could not be recorded");
        return false;
    }
    true
}

/// Drives one signal into an actual install. `Ok` = the agent passed every
/// phase. `Err(reason)` = a failure reason for the operator to read.
///
/// Resolution **reuses** the joins of [`sw_operations`] — whether a person clicks
/// or the Fleet signals, the same join links an installation to its agent. Only
/// the **starting point** differs: REST starts from an installation id, while
/// this starts from (robot serial + release), finds **the installation of the
/// same family that robot already runs**, and follows the same path from there.
async fn drive(pool: &PgPool, signal: &Signal) -> Result<(), String> {
    let release_id = Uuid::parse_str(signal.release_id.trim())
        .map_err(|_| format!("release id `{}` is not a valid release", signal.release_id))?;

    // The release's family narrows down **which installation to update**. A
    // release missing from the catalog means the signal points at nothing.
    let package_id: Option<Uuid> =
        sqlx::query_scalar("SELECT package_id FROM sw_releases WHERE id = $1")
            .bind(release_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| internal("could not resolve the release", &e))?;
    let Some(package_id) = package_id else {
        return Err(format!("release {release_id} is not in the catalog"));
    };

    // The installation of that family **this robot already runs** is the target.
    // None means the robot does not run this family yet, and a first install is
    // decided by a person at the site.
    let target_instance: Option<Uuid> = sqlx::query_scalar(
        "SELECT si.id
           FROM sw_instances si
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
          WHERE si.robot_instance_id = $1 AND r.package_id = $2
          LIMIT 1",
    )
    .bind(signal.robot_instance_id)
    .bind(package_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| internal("could not resolve the robot's software", &e))?;
    let Some(target_instance) = target_instance else {
        return Err(format!(
            "robot {} is not running this software family yet — a first install is decided by a \
             human at the site",
            signal.robot_serial
        ));
    };

    // Installation → its host agent (address, OS). The same join as REST.
    let target = crate::agent_client::resolve(pool, target_instance)
        .await
        .map_err(|e| e.to_string())?;

    // The build to install is picked by **the host OS alone**. A missing build for
    // that OS is a fact, not a defect — an operator has to upload that build.
    let artifact_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT a.id FROM sw_release_artifacts a WHERE a.release_id = $1 AND a.os = $2",
    )
    .bind(release_id)
    .bind(&target.agent_os)
    .fetch_optional(pool)
    .await
    .map_err(|e| internal("could not resolve the release artifact", &e))?;
    let Some(artifact_id) = artifact_id else {
        return Err(format!(
            "release {release_id} has no {} build — installing is decided by the host OS alone",
            target.agent_os
        ));
    };

    let Some(mut client) = crate::agent_client::connect(&target).await else {
        return Err(format!(
            "the host agent at {} did not answer — nothing was installed",
            target.agent_address
        ));
    };

    // The safety basis is **the Fleet's** (it parked and holds the robot). No
    // per-instance values are sent: the host keeps the ones its first install set.
    sw_operations::stage_and_install(
        &mut client,
        artifact_id,
        pb::SafetyBasis::FleetPrepared,
        HashMap::default(),
    )
    .await
    .map_err(|e| e.to_string())
}

/// Logs a DB error **in full** and hands the operator a short sentence — the
/// driver message carries column values and table internals.
fn internal(what: &str, err: &sqlx::Error) -> String {
    tracing::error!(%err, "{what}");
    format!("{what} — see the server log")
}

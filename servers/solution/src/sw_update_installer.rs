//! Coordinator that picks up update-ready signals and **actually installs**.
//!
//! The Fleet parks a robot somewhere safe and holds it, then signals the
//! Solution; the handler ([`crate::fleet_signal`]) records that in
//! `sw_update_signals`. This module picks the signal up and **runs `Stage` +
//! `Install` on that robot's host agent** — the same calls as the install a
//! person triggers through [`crate::entities::sw_operations`], with a different
//! safety basis. Once installed, it tells the Fleet to release the hold.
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
//! - **Releasing the hold is best-effort.** A Fleet that does not hear the
//!   report keeps the robot held for a retry; the install stays recorded.
//! - **The agent channel** is `sw_operations::connect`: TLS and client
//!   certificates follow the environment's `probe_tls` client material, plaintext
//!   when none is configured.
//! - **A robot's first install** — if the robot does not run this software
//!   family yet, the signal is recorded as failed. A first install is decided by
//!   a person at the site.

use std::collections::HashMap;
use std::time::Duration;

use probe_proto::agent as pb;
use sqlx::PgPool;
use uuid::Uuid;

use crate::entities::sw_operations;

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
/// oldest first.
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
    }
}

/// Claims the oldest pending signal and drives it; returns whether there was
/// one. One step of the worker's tick.
pub async fn install_one_pending(pool: &PgPool) -> bool {
    drive_claimed(pool, claim_next(pool).await).await
}

/// Claims and drives **this id's** signal if it is still pending. Unlike the
/// worker's "oldest first", it targets one signal — so a test can drive its own
/// signal without touching the pending rows of other suites sharing the ledger,
/// and a future "retry this signal" action has a place to hook in.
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
/// partial one got is less safe than **letting a person look and signal again**
/// (the same verdict as `fail_orphaned_jobs`).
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
                completed_at = now()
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

/// Drives one signal and settles its outcome in the ledger.
async fn process(pool: &PgPool, signal: Signal) {
    let id = signal.id;
    match drive(pool, &signal).await {
        Ok(()) => {
            if let Err(err) = mark(pool, id, "installed", None).await {
                tracing::error!(%err, %id, "installed a robot but could not record it");
                return;
            }
            tracing::info!(%id, robot = %signal.robot_serial, "software update installed");
            // Close the loop: tell the Fleet to release the hold so the robot returns to
            // the pool. Best-effort — the install stands recorded; a Fleet that does not
            // hear this leaves the robot held for a retry, which is recoverable, not a
            // reason to unwind.
            match crate::fleet_client::report_software_update_installed(
                pool,
                &signal.robot_serial,
                &signal.release_id,
            )
            .await
            {
                Ok(true) => {
                    tracing::info!(robot = %signal.robot_serial, "fleet released the hold — robot returns");
                }
                Ok(false) => {
                    tracing::warn!(robot = %signal.robot_serial, "fleet had no held update to release (or no fleet is configured)");
                }
                Err(err) => {
                    tracing::warn!(%err, robot = %signal.robot_serial, "could not tell the fleet the update installed — the robot stays held until a retry");
                }
            }
        }
        Err(reason) => {
            tracing::warn!(%id, robot = %signal.robot_serial, %reason, "software update failed");
            if let Err(err) = mark(pool, id, "failed", Some(&reason)).await {
                tracing::error!(%err, %id, "an update install failed and the failure could not be recorded");
            }
        }
    }
}

/// Records a signal's outcome — `installed` without a reason, `failed` with one.
async fn mark(
    pool: &PgPool,
    id: Uuid,
    status: &str,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sw_update_signals
            SET status = $2, failure_reason = $3, completed_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(reason)
    .execute(pool)
    .await?;
    Ok(())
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
    let target = sw_operations::resolve(pool, target_instance)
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

    let Some(mut client) = sw_operations::connect(&target).await else {
        return Err(format!(
            "the host agent at {} did not answer — nothing was installed",
            target.agent_address
        ));
    };

    // The safety basis is **the Fleet's** (it parked and holds the robot). No
    // per-instance values are sent — those are set by the first install at the site.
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

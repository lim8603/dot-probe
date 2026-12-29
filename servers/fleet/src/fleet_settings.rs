//! Settings an administrator changes while the fleet runs, kept in the fleet's
//! own database rather than a host-local file: a redundant pair replicates that
//! database, so the fleet that takes over runs with the same values.
//!
//! The live values stay in memory ([`CommsConfig`], [`RetentionConfig`]). This
//! module applies the saved ones once the database is reached and saves each
//! change the console makes. What the restored orders go by from the first tick
//! is read with them instead ([`at_restore`]).

use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, MutexGuard, watch};

use crate::clock_tolerance_config::ClockToleranceConfig;
use crate::comms_config::{CommsConfig, LinkNotes};
use crate::drive_stall_config::DriveStallConfig;
use crate::layout_rollout_config::LayoutRolloutConfig;
use crate::ledger::{Intake, Ledger};
use crate::persist::SettingsAtRestore;
use crate::retention_config::RetentionConfig;
use crate::sw_update_config::SwUpdateConfig;

/// Key of the offline threshold.
pub const COMMS: &str = "comms";

/// Key of the software-update time limit.
pub const SW_UPDATE: &str = "sw_update";

/// Key of the drive-stall limit.
pub const DRIVE_STALL: &str = "drive_stall";

/// Key of the two recording retention windows and the order retention.
pub const RETENTION: &str = "retention";

/// Key of how the robots fetch a reserved layout.
pub const LAYOUT_ROLLOUT: &str = "layout_rollout";

/// Key of the robot clock thresholds.
pub const CLOCK_TOLERANCE: &str = "clock_tolerance";

/// Key of the live-order guard, a [`StoredIntake`](crate::intake_config::StoredIntake).
pub const INTAKE: &str = "intake";

/// Key of the network limits, a [`StoredNetwork`](crate::network_config::StoredNetwork).
pub const NETWORK: &str = "network";

/// How long a restore that could not read the database waits before trying again.
const RESTORE_RETRY: Duration = Duration::from_secs(10);

/// Serializes the restore with every console change: a restore that read the
/// old value must not apply it over a change the console was just told was
/// kept. One fleet runs per process, so one lock covers it.
static WRITES: Mutex<()> = Mutex::const_new(());

/// Holds off the restore and other changes while a change is saved and applied.
pub async fn write_lock() -> MutexGuard<'static, ()> {
    WRITES.lock().await
}

/// The comms thresholds as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredComms {
    /// Seconds without a report before a robot reads as offline.
    pub offline_after_secs: u64,
    /// Minutes a robot may stay silent holding work before its comms alarm
    /// turns Danger. A row saved before this existed reads as the default.
    #[serde(default = "default_danger_after_mins")]
    pub danger_after_mins: u64,
    /// The claim window in seconds, `None` when none was saved: each host then
    /// keeps the window it started with.
    #[serde(default)]
    pub restart_claim_secs: Option<u64>,
    /// The new-place wait in seconds, `None` as
    /// [`restart_claim_secs`](Self::restart_claim_secs).
    #[serde(default)]
    pub new_place_wait_secs: Option<u64>,
    /// What the fleet notes of a robot's link.
    #[serde(flatten)]
    pub link: LinkNotes,
}

fn default_danger_after_mins() -> u64 {
    crate::comms_config::DEFAULT_DANGER_AFTER.as_secs() / 60
}

/// The saved settings a restart reads ahead of the orders it brings back, so
/// they go by them from the start.
///
/// # Errors
///
/// Any database error.
pub async fn at_restore(ledger: &Ledger) -> Result<SettingsAtRestore, sqlx::Error> {
    let comms = load::<StoredComms>(ledger, COMMS).await?;
    Ok(SettingsAtRestore {
        restart_claim_secs: comms.and_then(|saved| saved.restart_claim_secs),
        new_place_wait_secs: comms.and_then(|saved| saved.new_place_wait_secs),
        intake: load(ledger, INTAKE).await?,
        network: load(ledger, NETWORK).await?,
    })
}

/// The order retention saved from the console, in days, if one was.
///
/// # Errors
///
/// Any database error.
pub async fn saved_order_retention(ledger: &Ledger) -> Result<Option<u32>, sqlx::Error> {
    Ok(load::<StoredRetention>(ledger, RETENTION)
        .await?
        .and_then(|saved| saved.order_retention_days))
}

/// The software-update time limit as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSwUpdate {
    /// Minutes a held update may go without an outcome before its alarm.
    pub timeout_mins: u64,
}

/// The drive-stall limit as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredDriveStall {
    /// Seconds a robot holding a move may make no progress before its alarm.
    pub timeout_s: u64,
    /// Seconds a robot may stay blocked before that alarm rises to `Danger`;
    /// the default for a value saved without it.
    #[serde(default = "default_danger_after_s")]
    pub danger_after_s: u64,
}

fn default_danger_after_s() -> u64 {
    crate::drive_stall_config::DEFAULT_DANGER_AFTER_S
}

/// How the robots fetch a reserved layout, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredLayoutRollout {
    /// Seconds the swap waits for the robots to hold the layout.
    pub take_limit_s: u64,
    /// Robots fetching at once.
    pub fetches_at_once: u64,
}

/// The robot clock thresholds as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredClockTolerance {
    /// Past this the robot is reported, ms.
    pub warn_ms: u64,
    /// Past this for long enough the robot is given no new work, ms.
    pub error_ms: u64,
}

/// The retention windows as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRetention {
    /// Days the ops history is kept.
    pub ops_history_retention_days: u64,
    /// Hours the rewind recording is kept.
    pub rewind_retention_hours: u64,
    /// Days the order ledger keeps a finished order, `None` when none was saved:
    /// each host then keeps the period it started with.
    #[serde(default)]
    pub order_retention_days: Option<u32>,
}

/// Reads the setting under `key`. A row this build cannot read is logged and
/// taken as absent, so the fleet keeps the value it runs with.
///
/// # Errors
///
/// Any database error.
pub async fn load<T: DeserializeOwned>(
    ledger: &Ledger,
    key: &str,
) -> Result<Option<T>, sqlx::Error> {
    let value: Option<serde_json::Value> =
        sqlx::query_scalar("SELECT value FROM ledger.fleet_settings WHERE key = $1")
            .bind(key)
            .fetch_optional(ledger.pool())
            .await?;
    Ok(value.and_then(|value| match serde_json::from_value(value) {
        Ok(read) => Some(read),
        Err(e) => {
            tracing::warn!(key, error = %e, "fleet setting unreadable; keeping the current value");
            None
        }
    }))
}

/// Writes `value` under `key`, replacing what was there.
///
/// # Errors
///
/// Any database error, or [`NOT_THE_HOLDER`](crate::ledger::NOT_THE_HOLDER) on a fenced
/// ledger whose lease is another run's.
pub async fn save<T: Serialize>(ledger: &Ledger, key: &str, value: &T) -> Result<(), sqlx::Error> {
    let value = serde_json::to_value(value).map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
    let mut tx = ledger.begin_fenced().await?;
    sqlx::query(
        "INSERT INTO ledger.fleet_settings (key, value) VALUES ($1, $2)
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()",
    )
    .bind(key)
    .bind(value)
    .execute(&mut *tx)
    .await?;
    ledger.commit_fenced(tx).await
}

/// Writes `value` under `key` unless a value is already there, and returns
/// what is stored: when both hosts of a pair seed at once, both end up with the
/// one that landed first.
///
/// # Errors
///
/// Any database error, or [`NOT_THE_HOLDER`](crate::ledger::NOT_THE_HOLDER) on a fenced
/// ledger whose lease is another run's.
pub async fn save_if_absent<T: Serialize + DeserializeOwned>(
    ledger: &Ledger,
    key: &str,
    value: &T,
) -> Result<Option<T>, sqlx::Error> {
    let encoded = serde_json::to_value(value).map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
    let mut tx = ledger.begin_fenced().await?;
    sqlx::query(
        "INSERT INTO ledger.fleet_settings (key, value) VALUES ($1, $2)
         ON CONFLICT (key) DO NOTHING",
    )
    .bind(key)
    .bind(encoded)
    .execute(&mut *tx)
    .await?;
    ledger.commit_fenced(tx).await?;
    load(ledger, key).await
}

/// Once the fleet's database is reached, applies the saved settings over what
/// this run started with. Retention never saved before is written from this
/// host's value (its file or env seed), so the pair shares it from then on.
/// Until retention is known nothing is pruned; a restore that could not read all
/// of them tries again.
///
/// Must be called inside a Tokio runtime. Without a ledger nothing is saved and
/// the run keeps its defaults.
pub fn spawn_restore(
    intake: &Intake,
    comms: Arc<CommsConfig>,
    sw_update: Arc<SwUpdateConfig>,
    drive_stall: Arc<DriveStallConfig>,
    layout_rollout: Arc<LayoutRolloutConfig>,
    clock_tolerance: Arc<ClockToleranceConfig>,
    retention: Option<Arc<RetentionConfig>>,
) {
    let mut reached = match intake {
        Intake::Ledger(ledger) => watch::channel(Some(ledger.clone())).1,
        Intake::Connecting(reached) => reached.clone(),
        Intake::Volatile | Intake::Unavailable => {
            if let Some(retention) = retention {
                retention.settle();
            }
            return;
        }
    };
    tokio::spawn(async move {
        let held = reached.borrow().clone();
        let ledger = match held {
            Some(ledger) => ledger,
            None => match reached.wait_for(Option::is_some).await {
                Ok(ready) => match ready.clone() {
                    Some(ledger) => ledger,
                    None => return,
                },
                Err(_) => return,
            },
        };
        loop {
            let read = [
                restore_sw_update(&ledger, &sw_update).await,
                restore_drive_stall(&ledger, &drive_stall).await,
                restore_layout_rollout(&ledger, &layout_rollout).await,
                restore_clock_tolerance(&ledger, &clock_tolerance).await,
                restore(&ledger, &comms, retention.as_deref()).await,
            ];
            if read.iter().all(|read| *read) {
                return;
            }
            tokio::time::sleep(RESTORE_RETRY).await;
        }
    });
}

/// Applies the saved software-update time limit. One that cannot be read leaves
/// the run on the value it has: the limit only decides when an alarm stands.
/// Returns whether it was read; `false` = to be asked for again.
pub async fn restore_sw_update(ledger: &Ledger, sw_update: &SwUpdateConfig) -> bool {
    let _writes = write_lock().await;
    match load::<StoredSwUpdate>(ledger, SW_UPDATE).await {
        Ok(Some(saved)) => {
            if let Err(e) = sw_update.apply_mins(saved.timeout_mins) {
                tracing::warn!("fleet settings: saved software-update time limit refused ({e})");
            }
        }
        Ok(None) => {}
        Err(e) => {
            tracing::warn!(
                "fleet settings: software-update time limit unread ({e}); judging by {} min",
                sw_update.timeout_mins()
            );
            return false;
        }
    }
    true
}

/// Applies the saved drive-stall limit. One that cannot be read leaves the run
/// on the value it has: the limit only decides when an alarm stands. Returns
/// whether it was read; `false` = to be asked for again.
pub async fn restore_drive_stall(ledger: &Ledger, drive_stall: &DriveStallConfig) -> bool {
    let _writes = write_lock().await;
    match load::<StoredDriveStall>(ledger, DRIVE_STALL).await {
        Ok(Some(saved)) => {
            // A limit saved without a danger limit may be as long as the
            // default one or longer, which the danger limit must pass.
            let danger_after_s = saved.danger_after_s.max(saved.timeout_s.saturating_add(1));
            if let Err(e) = drive_stall.apply_s(saved.timeout_s, danger_after_s) {
                tracing::warn!("fleet settings: saved drive-stall limit refused ({e})");
            }
        }
        Ok(None) => {}
        Err(e) => {
            tracing::warn!(
                "fleet settings: drive-stall limit unread ({e}); judging by {} s",
                drive_stall.timeout_s()
            );
            return false;
        }
    }
    true
}

/// Applies the saved layout rollout. One that cannot be read leaves the run on
/// the values it has: they only pace the fetches and bound the swap's wait.
/// Returns whether it was read; `false` = to be asked for again.
pub async fn restore_layout_rollout(ledger: &Ledger, layout_rollout: &LayoutRolloutConfig) -> bool {
    let _writes = write_lock().await;
    match load::<StoredLayoutRollout>(ledger, LAYOUT_ROLLOUT).await {
        Ok(Some(saved)) => {
            if let Err(e) = layout_rollout.apply(saved.take_limit_s, saved.fetches_at_once) {
                tracing::warn!("fleet settings: saved layout rollout refused ({e})");
            }
        }
        Ok(None) => {}
        Err(e) => {
            tracing::warn!(
                "fleet settings: layout rollout unread ({e}); {} at once, waiting {} s",
                layout_rollout.fetches_at_once(),
                layout_rollout.take_limit_s()
            );
            return false;
        }
    }
    true
}

/// Applies the saved robot clock thresholds. Ones that cannot be read leave the
/// run on the values it has. Returns whether they were read; `false` = to be
/// asked for again.
pub async fn restore_clock_tolerance(
    ledger: &Ledger,
    clock_tolerance: &ClockToleranceConfig,
) -> bool {
    let _writes = write_lock().await;
    match load::<StoredClockTolerance>(ledger, CLOCK_TOLERANCE).await {
        Ok(Some(saved)) => {
            if let Err(e) = clock_tolerance.apply(saved.warn_ms, saved.error_ms) {
                tracing::warn!("fleet settings: saved clock thresholds refused ({e})");
            }
        }
        Ok(None) => {}
        Err(e) => {
            let tolerance = clock_tolerance.tolerance();
            tracing::warn!(
                "fleet settings: clock thresholds unread ({e}); judging by {} / {} ms",
                tolerance.warn_ms,
                tolerance.error_ms
            );
            return false;
        }
    }
    true
}

/// Applies the saved settings, seeding retention when it was never saved.
/// Returns whether both were read; `false` = to be asked for again. Until
/// retention is read nothing is pruned, and until the offline threshold is the
/// run judges by its own.
pub async fn restore(
    ledger: &Ledger,
    comms: &CommsConfig,
    retention: Option<&RetentionConfig>,
) -> bool {
    let _writes = write_lock().await;
    let comms_read = match load::<StoredComms>(ledger, COMMS).await {
        Ok(Some(saved)) => {
            if let Err(e) = comms.apply_secs(saved.offline_after_secs) {
                tracing::warn!("fleet settings: saved offline threshold refused ({e})");
            }
            if let Err(e) = comms.apply_danger_mins(saved.danger_after_mins) {
                tracing::warn!("fleet settings: saved danger threshold refused ({e})");
            }
            comms.apply_saved_restart_claim(saved.restart_claim_secs);
            comms.apply_saved_new_place_wait(saved.new_place_wait_secs);
            if let Err(e) = comms.apply_link_notes(saved.link) {
                tracing::warn!("fleet settings: saved link settings refused ({e})");
            }
            true
        }
        Ok(None) => true,
        Err(e) => {
            tracing::warn!(
                "fleet settings: offline threshold unread ({e}); judging by {} s until it is",
                comms.offline_after_secs()
            );
            false
        }
    };
    let Some(retention) = retention else {
        return comms_read;
    };
    let saved = match load::<StoredRetention>(ledger, RETENTION).await {
        Ok(Some(saved)) => Ok(Some(saved)),
        Ok(None) => {
            let here = StoredRetention {
                ops_history_retention_days: retention.ops_history_days(),
                rewind_retention_hours: retention.rewind_hours(),
                order_retention_days: None,
            };
            save_if_absent(ledger, RETENTION, &here).await
        }
        Err(e) => Err(e),
    };
    match saved {
        Ok(Some(saved)) => {
            if let Err(e) = retention.set(
                saved.ops_history_retention_days,
                saved.rewind_retention_hours,
            ) {
                tracing::warn!("fleet settings: saved retention not applied ({e})");
            }
        }
        // Unreadable as this build stores it: this host's value stands.
        Ok(None) => {}
        Err(e) => {
            tracing::warn!("fleet settings: retention unread ({e}); nothing is pruned until it is");
            return false;
        }
    }
    retention.settle();
    comms_read
}

//! The fleet's emergency stop latch.
//!
//! An emergency stop the fleet raises (one robot's stop broadcast to the whole
//! fleet, or a solution's immediate stop) stays in force until a person releases
//! it on purpose: a robot that missed the broadcast, joins later or was reset at
//! the vehicle is stopped again, and nothing is dispatched or resumed while it
//! stands. Releasing it here only ends the fleet's hold; each robot is still
//! released at the vehicle, by its own rules. See ADR-088.
//!
//! The latch outlives a restart and a takeover by the standby: every engage and
//! release is a row in the fleet database, and the last row is read back once the
//! database is reached. A restore only ever engages, so a row lost or read late
//! never releases a stop.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use uuid::Uuid;

/// What engaged the latch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LatchCause {
    /// A robot went into emergency stop and the fleet stopped every robot.
    RobotEmergencyStop {
        /// The robot that stopped first.
        robot_id: Uuid,
    },
    /// A solution stopped the fleet immediately.
    ImmediateStop {
        /// The solution that stopped it.
        solution: String,
    },
    /// Read back from the fleet database with a cause this build cannot read.
    Unknown,
}

/// Who released the latch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Releaser {
    /// Token subject.
    pub sub: String,
    /// Token role.
    pub role: String,
}

/// The latch as it stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LatchState {
    /// Whether the fleet holds its emergency stop.
    pub engaged: bool,
    /// What engaged it, while engaged.
    pub cause: Option<LatchCause>,
    /// Wall clock (Unix ms, UTC) of the engage, while engaged.
    pub since_ms: Option<u64>,
    /// Who released it last, while released.
    pub released_by: Option<Releaser>,
    /// Bumped by every engage and release made in this run; a restore leaves it,
    /// so what was read back is not written again.
    pub generation: u64,
}

/// The release was refused: nothing is latched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no emergency stop is latched")]
pub struct NotEngaged;

/// The latch, shared by the fast path, every robot actor, the tick and the REST
/// surface.
#[derive(Debug)]
pub struct EstopLatch {
    /// Read on every actor poll; mirrors `state.engaged`.
    engaged: AtomicBool,
    state: Mutex<LatchState>,
    changed: watch::Sender<u64>,
}

impl Default for EstopLatch {
    fn default() -> Self {
        Self {
            engaged: AtomicBool::new(false),
            state: Mutex::new(LatchState::default()),
            changed: watch::channel(0).0,
        }
    }
}

impl EstopLatch {
    /// Whether the fleet holds its emergency stop.
    #[must_use]
    pub fn is_engaged(&self) -> bool {
        self.engaged.load(Ordering::Acquire)
    }

    /// The latch as it stands.
    #[must_use]
    pub fn state(&self) -> LatchState {
        self.lock().clone()
    }

    /// Engages the latch. Returns whether it was released before; an engaged
    /// latch keeps its first cause.
    pub fn engage(&self, cause: LatchCause) -> bool {
        let mut state = self.lock();
        if state.engaged {
            return false;
        }
        state.engaged = true;
        state.cause = Some(cause);
        state.since_ms = Some(now_ms());
        state.released_by = None;
        state.generation += 1;
        self.engaged.store(true, Ordering::Release);
        self.changed.send_replace(state.generation);
        true
    }

    /// Releases the latch on a person's explicit act.
    ///
    /// # Errors
    /// [`NotEngaged`] when nothing is latched.
    pub fn release(&self, by: Releaser) -> Result<(), NotEngaged> {
        let mut state = self.lock();
        if !state.engaged {
            return Err(NotEngaged);
        }
        state.engaged = false;
        state.cause = None;
        state.since_ms = None;
        state.released_by = Some(by);
        state.generation += 1;
        self.engaged.store(false, Ordering::Release);
        self.changed.send_replace(state.generation);
        Ok(())
    }

    /// Applies the latch read back from the fleet database. Only engages: a latch
    /// engaged in this run stays as it is, and one released in this run after a
    /// stored engage was a person's act this run already recorded.
    pub fn restore(&self, cause: LatchCause, since_ms: u64) {
        let mut state = self.lock();
        if state.engaged || state.generation > 0 {
            return;
        }
        state.engaged = true;
        state.cause = Some(cause);
        state.since_ms = Some(since_ms);
        self.engaged.store(true, Ordering::Release);
    }

    /// Ticks once per engage and release, for the writer that keeps them.
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LatchState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(feature = "serve")]
pub use store::spawn_keeper;

#[cfg(feature = "serve")]
mod store {
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::sync::watch;

    use super::{EstopLatch, LatchCause, LatchState};
    use crate::ledger::{Intake, Ledger};

    /// How long a read or write that failed waits before trying again.
    const RETRY: Duration = Duration::from_secs(5);

    /// Once the fleet database is reached: reads the stored latch back, then
    /// writes every engage and release this run makes, retrying until each is
    /// kept. A fleet without a database holds the latch for this run only.
    pub fn spawn_keeper(intake: &Intake, latch: Arc<EstopLatch>) {
        let mut reached = match intake {
            Intake::Ledger(ledger) => watch::channel(Some(ledger.clone())).1,
            Intake::Connecting(reached) => reached.clone(),
            Intake::Volatile | Intake::Unavailable => return,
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
            let mut changes = latch.subscribe();
            loop {
                match load(&ledger).await {
                    Ok(stored) => {
                        if let Some((cause, since_ms)) = stored {
                            latch.restore(cause, since_ms);
                        }
                        break;
                    }
                    Err(e) => {
                        tracing::warn!("emergency stop latch unread ({e}); trying again");
                        tokio::time::sleep(RETRY).await;
                    }
                }
            }
            let mut written = 0;
            loop {
                let state = latch.state();
                if state.generation != written {
                    if let Err(e) = save(&ledger, &state).await {
                        tracing::error!(
                            "emergency stop latch not kept ({e}); a restart would not see it yet"
                        );
                        tokio::time::sleep(RETRY).await;
                        continue;
                    }
                    written = state.generation;
                }
                if changes.changed().await.is_err() {
                    return;
                }
            }
        });
    }

    /// The last stored latch, when it is engaged: its cause and engage time.
    async fn load(ledger: &Ledger) -> Result<Option<(LatchCause, u64)>, sqlx::Error> {
        let row: Option<(bool, Option<serde_json::Value>, i64)> = sqlx::query_as(
            "SELECT engaged, cause, (extract(epoch FROM at) * 1000)::bigint
             FROM ledger.estop_latch ORDER BY id DESC LIMIT 1",
        )
        .fetch_optional(ledger.pool())
        .await?;
        Ok(row.and_then(|(engaged, cause, at_ms)| {
            engaged.then(|| {
                let cause = cause
                    .and_then(|c| serde_json::from_value(c).ok())
                    .unwrap_or(LatchCause::Unknown);
                (cause, u64::try_from(at_ms).unwrap_or(0))
            })
        }))
    }

    async fn save(ledger: &Ledger, state: &LatchState) -> Result<(), sqlx::Error> {
        let cause = state
            .cause
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
        let by = state.released_by.as_ref();
        sqlx::query(
            "INSERT INTO ledger.estop_latch (engaged, cause, actor_sub, actor_role)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(state.engaged)
        .bind(cause)
        .bind(by.map(|b| b.sub.as_str()))
        .bind(by.map(|b| b.role.as_str()))
        .execute(ledger.pool())
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn admin() -> Releaser {
        Releaser {
            sub: "u1".into(),
            role: "administrator".into(),
        }
    }

    #[test]
    fn an_engaged_latch_keeps_its_first_cause_until_a_person_releases_it() {
        let latch = EstopLatch::default();
        let first = LatchCause::RobotEmergencyStop {
            robot_id: Uuid::new_v4(),
        };
        assert!(latch.engage(first.clone()));
        assert!(!latch.engage(LatchCause::ImmediateStop {
            solution: "s1".into()
        }));
        assert!(latch.is_engaged());
        assert_eq!(latch.state().cause, Some(first));

        latch.release(admin()).expect("engaged");
        assert!(!latch.is_engaged());
        assert_eq!(latch.state().released_by, Some(admin()));
        assert_eq!(latch.release(admin()), Err(NotEngaged));
    }

    #[test]
    fn every_engage_and_release_is_a_change_to_keep() {
        let latch = EstopLatch::default();
        let changes = latch.subscribe();
        latch.engage(LatchCause::Unknown);
        assert_eq!(*changes.borrow(), 1);
        latch.engage(LatchCause::Unknown);
        assert_eq!(*changes.borrow(), 1, "no change while engaged");
        latch.release(admin()).expect("engaged");
        assert_eq!(*changes.borrow(), 2);
    }

    #[test]
    fn a_restore_only_engages_and_is_not_written_again() {
        let latch = EstopLatch::default();
        latch.restore(LatchCause::Unknown, 7);
        assert!(latch.is_engaged());
        assert_eq!(latch.state().since_ms, Some(7));
        assert_eq!(latch.state().generation, 0, "nothing new to write");

        // Released in this run: a stored engage read late does not undo it.
        latch.release(admin()).expect("engaged");
        latch.restore(LatchCause::Unknown, 7);
        assert!(!latch.is_engaged());

        // Engaged in this run: the stored cause does not replace it.
        let fresh = EstopLatch::default();
        let cause = LatchCause::ImmediateStop {
            solution: "s1".into(),
        };
        fresh.engage(cause.clone());
        fresh.restore(LatchCause::Unknown, 7);
        assert_eq!(fresh.state().cause, Some(cause));
    }
}

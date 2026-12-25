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
//! never releases a stop. Until the stored latch is read, the fleet does not know
//! whether a stop stands, so it holds as if one did: nothing is dispatched or
//! resumed. It sends no stop for it, though: an unread latch is not a stop.
//!
//! Neither wait is silent: a latch still unread past a grace, and an engage or
//! release the database has not taken, each stand as a fleet alarm until they
//! end (`FleetCore::judge_estop_latch`).

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use uuid::Uuid;

/// What engaged the latch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LatchCause {
    /// A robot went into emergency stop and an earlier build stopped every robot
    /// for it. Kept so such a latch reads back from the fleet database; a robot's
    /// emergency stop no longer engages the latch.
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
    /// The stored latch is read, or there is none to read.
    read: AtomicBool,
    /// Monotonic time the fleet began waiting for the stored latch, while it
    /// waits.
    unread_since: Mutex<Option<Instant>>,
    /// The last write of an engage or release failed and none has gone in
    /// since: a restart now would not see it.
    not_kept: AtomicBool,
    state: Mutex<LatchState>,
    /// Every engage and release of this run not kept yet, oldest first: each one
    /// is a row of its own, so a release made while the database was away is
    /// not lost under the engage that followed it.
    unkept: Mutex<VecDeque<LatchState>>,
    changed: watch::Sender<u64>,
}

impl Default for EstopLatch {
    fn default() -> Self {
        Self {
            engaged: AtomicBool::new(false),
            read: AtomicBool::new(true),
            unread_since: Mutex::new(None),
            not_kept: AtomicBool::new(false),
            state: Mutex::new(LatchState::default()),
            unkept: Mutex::new(VecDeque::new()),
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

    /// Whether dispatch and resume wait: the latch is engaged, or the stored one
    /// is not read yet.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.is_engaged() || !self.read.load(Ordering::Acquire)
    }

    /// Whether a stored latch is still to be read.
    #[must_use]
    pub fn is_unread(&self) -> bool {
        !self.read.load(Ordering::Acquire)
    }

    /// How long the fleet has waited for the stored latch, while it waits.
    #[must_use]
    pub fn unread_for(&self) -> Option<Duration> {
        if !self.is_unread() {
            return None;
        }
        lock(&self.unread_since).map(crate::clock::since)
    }

    /// Whether an engage or release is not in the fleet database because its
    /// last write failed.
    #[must_use]
    pub fn is_not_kept(&self) -> bool {
        self.not_kept.load(Ordering::Acquire)
    }

    /// Marks a stored latch as still to be read. Called before the fleet starts
    /// work, so its first tick already holds.
    pub fn await_stored(&self) {
        lock(&self.unread_since).get_or_insert_with(crate::clock::now);
        self.read.store(false, Ordering::Release);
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
        self.keep(&state);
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
        self.keep(&state);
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

    /// The stored latch is read: applied by [`restore`](Self::restore) when it
    /// was engaged. Dispatch no longer waits on it.
    pub fn mark_read(&self) {
        self.read.store(true, Ordering::Release);
        *lock(&self.unread_since) = None;
    }

    /// Records whether the last write of an engage or release went in.
    pub fn note_saved(&self, saved: bool) {
        self.not_kept.store(!saved, Ordering::Release);
    }

    /// Ticks once per engage and release, for the writer that keeps them.
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// The oldest engage or release not kept yet.
    #[must_use]
    pub fn next_unkept(&self) -> Option<LatchState> {
        self.unkept_lock().front().cloned()
    }

    /// The oldest engage or release not kept yet is kept now.
    pub fn kept(&self, generation: u64) {
        let mut unkept = self.unkept_lock();
        if unkept.front().is_some_and(|s| s.generation == generation) {
            unkept.pop_front();
        }
    }

    /// Queues `state` for the writer, under the state lock so the queue keeps
    /// the order of the transitions.
    fn keep(&self, state: &LatchState) {
        self.unkept_lock().push_back(state.clone());
        self.changed.send_replace(state.generation);
    }

    fn unkept_lock(&self) -> std::sync::MutexGuard<'_, VecDeque<LatchState>> {
        lock(&self.unkept)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LatchState> {
        lock(&self.state)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(feature = "serve")]
pub use store::{await_stored, spawn_keeper};

#[cfg(feature = "serve")]
mod store {
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::sync::watch;

    use super::{EstopLatch, LatchCause, LatchState};
    use crate::ledger::{Intake, Ledger};

    /// Marks `latch` unread when `intake` has a database to read it from. Called
    /// before the fleet starts work, so no tick runs on a latch it has not read.
    pub fn await_stored(intake: &Intake, latch: &EstopLatch) {
        if matches!(intake, Intake::Ledger(_) | Intake::Connecting(_)) {
            latch.await_stored();
        }
    }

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
                        latch.mark_read();
                        break;
                    }
                    Err(e) => {
                        tracing::warn!("emergency stop latch unread ({e}); trying again");
                        tokio::time::sleep(RETRY).await;
                    }
                }
            }
            loop {
                while let Some(state) = latch.next_unkept() {
                    if let Err(e) = save(&ledger, &state).await {
                        tracing::error!(
                            "emergency stop latch not kept ({e}); a restart would not see it yet"
                        );
                        latch.note_saved(false);
                        tokio::time::sleep(RETRY).await;
                        continue;
                    }
                    latch.note_saved(true);
                    latch.kept(state.generation);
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

    /// An unread latch holds without being engaged; read, it holds only if what
    /// was stored was engaged.
    #[test]
    fn an_unread_latch_holds_until_read() {
        let latch = EstopLatch::default();
        assert!(!latch.holds(), "nothing stored to read");
        latch.await_stored();
        assert!(latch.holds() && !latch.is_engaged());
        latch.mark_read();
        assert!(!latch.holds());

        let stored = EstopLatch::default();
        stored.await_stored();
        stored.restore(LatchCause::Unknown, 1);
        stored.mark_read();
        assert!(stored.holds() && stored.is_engaged());
    }

    /// The wait for the stored latch is timed from the first call to wait for
    /// it, and ends with the read.
    #[test]
    fn an_unread_latch_counts_how_long_it_waited() {
        let latch = EstopLatch::default();
        assert_eq!(latch.unread_for(), None);
        latch.await_stored();
        let first = latch.unread_for().expect("waiting");
        std::thread::sleep(Duration::from_millis(5));
        latch.await_stored();
        assert!(latch.unread_for().expect("still waiting") > first);
        latch.mark_read();
        assert_eq!(latch.unread_for(), None);
    }

    /// A failed write stands until a write goes in.
    #[test]
    fn a_failed_write_stands_until_one_goes_in() {
        let latch = EstopLatch::default();
        assert!(!latch.is_not_kept());
        latch.note_saved(false);
        assert!(latch.is_not_kept());
        latch.note_saved(true);
        assert!(!latch.is_not_kept());
    }

    /// Every engage and release waits to be kept on its own, in order, however
    /// many come before the writer gets to them.
    #[test]
    fn every_transition_is_kept_in_order() {
        let latch = EstopLatch::default();
        latch.engage(LatchCause::Unknown);
        latch.release(admin()).unwrap();
        latch.engage(LatchCause::ImmediateStop {
            solution: "B".into(),
        });
        let mut kept = Vec::new();
        while let Some(state) = latch.next_unkept() {
            kept.push((state.engaged, state.released_by.map(|b| b.sub)));
            latch.kept(state.generation);
        }
        assert_eq!(
            kept,
            vec![(true, None), (false, Some("u1".into())), (true, None)]
        );
        assert_eq!(latch.next_unkept(), None);
    }

    /// Keeping a generation that is not the oldest unkept leaves the queue.
    #[test]
    fn keeping_out_of_order_changes_nothing() {
        let latch = EstopLatch::default();
        latch.engage(LatchCause::Unknown);
        latch.release(admin()).unwrap();
        latch.kept(2);
        assert_eq!(latch.next_unkept().map(|s| s.generation), Some(1));
    }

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

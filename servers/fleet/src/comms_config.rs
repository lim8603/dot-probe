//! How long a robot may stay silent before the fleet takes it as offline, how
//! long one may stay silent holding work before its alarm turns Danger, how
//! long a restarted fleet waits for a robot it has not heard (the restart claim
//! window), and how long a robot is heard before a place nothing speaks for is
//! believed (the new-place wait).
//!
//! An administrator changes them from the console while the fleet runs, and the
//! robot Actors and the tick loop read them on their next pass, so a change
//! applies without a restart.
//! It is a property of the site's network rather than of a solution version,
//! which is why it lives with the fleet and not in the solution's site policy.
//!
//! The claim window and the new-place wait may also be set by the host
//! (`FLEET_RECOVERY_CLAIM_S`, `FLEET_NEW_PLACE_WAIT_S`): that is what a run starts
//! with, and a value saved from the console replaces it, the claim window's for
//! the waits after a restart.
//!
//! The value is persisted in the fleet's own database, which a redundant pair
//! replicates, so the fleet that takes over judges by the same value.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Silence a robot is allowed before it reads as offline, unless an
/// administrator has set another.
pub const DEFAULT_OFFLINE_AFTER: Duration = Duration::from_secs(10);

/// Shortest threshold accepted: three conduit heartbeats, so one late beat on a
/// roaming robot never takes it offline.
pub const MIN_OFFLINE_AFTER: Duration = Duration::from_secs(3);

/// Longest threshold accepted. Past this a lost robot keeps being assigned work
/// for longer than any operator would wait to hear about it.
pub const MAX_OFFLINE_AFTER: Duration = Duration::from_mins(5);

/// A threshold, in seconds, outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "offline_after_secs must be between {min} and {max}, got {got}",
    min = MIN_OFFLINE_AFTER.as_secs(),
    max = MAX_OFFLINE_AFTER.as_secs(),
    got = .0
)]
pub struct OutOfRange(pub u64);

/// Silence, holding work, after which a robot's comms alarm turns Danger, unless
/// an administrator has set another. Its work and the ground it holds stay with
/// it however long it is lost, since it may still be driving or carrying; past
/// this a person has to decide what becomes of them.
pub const DEFAULT_DANGER_AFTER: Duration = Duration::from_mins(5);

/// Shortest danger threshold accepted, in minutes: under a minute a robot
/// roaming between access points would call a person for nothing.
pub const MIN_DANGER_AFTER_MINS: u64 = 1;

/// Longest danger threshold accepted, in minutes.
pub const MAX_DANGER_AFTER_MINS: u64 = 60;

/// A danger threshold, in minutes, outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "danger_after_mins must be between {min} and {max}, got {got}",
    min = MIN_DANGER_AFTER_MINS,
    max = MAX_DANGER_AFTER_MINS,
    got = .0
)]
pub struct DangerOutOfRange(pub u64);

/// Checks a danger threshold in whole minutes against the accepted range.
///
/// # Errors
///
/// [`DangerOutOfRange`] outside
/// [`MIN_DANGER_AFTER_MINS`]..=[`MAX_DANGER_AFTER_MINS`].
pub fn check_danger_mins(mins: u64) -> Result<(), DangerOutOfRange> {
    if (MIN_DANGER_AFTER_MINS..=MAX_DANGER_AFTER_MINS).contains(&mins) {
        Ok(())
    } else {
        Err(DangerOutOfRange(mins))
    }
}

/// Checks a threshold in whole seconds against the accepted range.
///
/// # Errors
///
/// [`OutOfRange`] outside [`MIN_OFFLINE_AFTER`]..=[`MAX_OFFLINE_AFTER`].
pub fn check_secs(secs: u64) -> Result<(), OutOfRange> {
    if (MIN_OFFLINE_AFTER.as_secs()..=MAX_OFFLINE_AFTER.as_secs()).contains(&secs) {
        Ok(())
    } else {
        Err(OutOfRange(secs))
    }
}

/// The restart claim window of a run whose host and administrator set none. See
/// [`FleetCore::set_claim_window_ms`](crate::fleet_core::FleetCore::set_claim_window_ms).
pub const DEFAULT_RESTART_CLAIM: Duration =
    Duration::from_millis(crate::fleet_core::DEFAULT_CLAIM_WINDOW_MS);

/// Shortest claim window accepted, in seconds: a robot that was only cut off
/// needs time to connect again and report.
pub const MIN_RESTART_CLAIM_SECS: u64 = 30;

/// Longest claim window accepted, in seconds. Work no robot claims, and a stop
/// or world swap waiting on it, stands this long.
pub const MAX_RESTART_CLAIM_SECS: u64 = 1_800;

/// A claim window, in seconds, outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "restart_claim_secs must be between {min} and {max}, got {got}",
    min = MIN_RESTART_CLAIM_SECS,
    max = MAX_RESTART_CLAIM_SECS,
    got = .0
)]
pub struct RestartClaimOutOfRange(pub u64);

/// Checks a claim window in whole seconds against the accepted range.
///
/// # Errors
///
/// [`RestartClaimOutOfRange`] outside
/// [`MIN_RESTART_CLAIM_SECS`]..=[`MAX_RESTART_CLAIM_SECS`].
pub fn check_restart_claim_secs(secs: u64) -> Result<(), RestartClaimOutOfRange> {
    if (MIN_RESTART_CLAIM_SECS..=MAX_RESTART_CLAIM_SECS).contains(&secs) {
        Ok(())
    } else {
        Err(RestartClaimOutOfRange(secs))
    }
}

/// The new-place wait of a run whose host and administrator set none. See
/// [`FleetCore::set_new_place_after`](crate::fleet_core::FleetCore::set_new_place_after).
pub const DEFAULT_NEW_PLACE_WAIT: Duration = crate::place_check::NEW_PLACE_AFTER;

/// Shortest new-place wait accepted, in seconds. A localizer that starts wrong
/// may hold its wrong place for a while, and a robot believed there is sent off
/// on it.
pub const MIN_NEW_PLACE_WAIT_SECS: u64 = 30;

/// Longest new-place wait accepted, in seconds. A robot takes no work meanwhile.
pub const MAX_NEW_PLACE_WAIT_SECS: u64 = 600;

/// A new-place wait, in seconds, outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "new_place_wait_secs must be between {min} and {max}, got {got}",
    min = MIN_NEW_PLACE_WAIT_SECS,
    max = MAX_NEW_PLACE_WAIT_SECS,
    got = .0
)]
pub struct NewPlaceWaitOutOfRange(pub u64);

/// Checks a new-place wait in whole seconds against the accepted range.
///
/// # Errors
///
/// [`NewPlaceWaitOutOfRange`] outside
/// [`MIN_NEW_PLACE_WAIT_SECS`]..=[`MAX_NEW_PLACE_WAIT_SECS`].
pub fn check_new_place_wait_secs(secs: u64) -> Result<(), NewPlaceWaitOutOfRange> {
    if (MIN_NEW_PLACE_WAIT_SECS..=MAX_NEW_PLACE_WAIT_SECS).contains(&secs) {
        Ok(())
    } else {
        Err(NewPlaceWaitOutOfRange(secs))
    }
}

/// The live thresholds, shared by the REST surface that writes them and the
/// robot Actors and tick loop that read them.
#[derive(Debug)]
pub struct CommsConfig {
    offline_after_ms: AtomicU64,
    danger_after_ms: AtomicU64,
    restart_claim_ms: AtomicU64,
    /// The claim window saved from the console; 0 when none was.
    saved_restart_claim_secs: AtomicU64,
    new_place_wait_ms: AtomicU64,
    /// The new-place wait saved from the console; 0 when none was.
    saved_new_place_wait_secs: AtomicU64,
}

impl Default for CommsConfig {
    fn default() -> Self {
        Self {
            offline_after_ms: AtomicU64::new(duration_ms(DEFAULT_OFFLINE_AFTER)),
            danger_after_ms: AtomicU64::new(duration_ms(DEFAULT_DANGER_AFTER)),
            restart_claim_ms: AtomicU64::new(duration_ms(DEFAULT_RESTART_CLAIM)),
            saved_restart_claim_secs: AtomicU64::new(0),
            new_place_wait_ms: AtomicU64::new(duration_ms(DEFAULT_NEW_PLACE_WAIT)),
            saved_new_place_wait_secs: AtomicU64::new(0),
        }
    }
}

impl CommsConfig {
    /// The current threshold.
    #[must_use]
    pub fn offline_after(&self) -> Duration {
        Duration::from_millis(self.offline_after_ms.load(Ordering::Relaxed))
    }

    /// The current threshold in whole seconds, as the console speaks it.
    #[must_use]
    pub fn offline_after_secs(&self) -> u64 {
        self.offline_after().as_secs()
    }

    /// Applies a threshold in whole seconds at once; Actors use it from their
    /// next poll.
    ///
    /// # Errors
    ///
    /// [`OutOfRange`] as [`check_secs`]; nothing changes then.
    pub fn apply_secs(&self, secs: u64) -> Result<(), OutOfRange> {
        check_secs(secs)?;
        self.offline_after_ms
            .store(secs.saturating_mul(1000), Ordering::Relaxed);
        Ok(())
    }

    /// The current danger threshold.
    #[must_use]
    pub fn danger_after(&self) -> Duration {
        Duration::from_millis(self.danger_after_ms.load(Ordering::Relaxed))
    }

    /// The current danger threshold in whole minutes, as the console speaks it.
    #[must_use]
    pub fn danger_after_mins(&self) -> u64 {
        self.danger_after().as_secs() / 60
    }

    /// Applies a danger threshold in whole minutes at once; the next tick
    /// judges by it.
    ///
    /// # Errors
    ///
    /// [`DangerOutOfRange`] as [`check_danger_mins`]; nothing changes then.
    pub fn apply_danger_mins(&self, mins: u64) -> Result<(), DangerOutOfRange> {
        check_danger_mins(mins)?;
        self.danger_after_ms
            .store(mins.saturating_mul(60_000), Ordering::Relaxed);
        Ok(())
    }

    /// The claim window the next tick judges by, ms.
    #[must_use]
    pub fn restart_claim_ms(&self) -> u64 {
        self.restart_claim_ms.load(Ordering::Relaxed)
    }

    /// The claim window in whole seconds, as the console speaks it.
    #[must_use]
    pub fn restart_claim_secs(&self) -> u64 {
        self.restart_claim_ms() / 1_000
    }

    /// The claim window saved from the console, if one was. What a change that
    /// leaves the window out keeps saved: the window a host gave its run is
    /// never saved as one an administrator chose.
    #[must_use]
    pub fn saved_restart_claim_secs(&self) -> Option<u64> {
        Some(self.saved_restart_claim_secs.load(Ordering::Relaxed)).filter(|secs| *secs > 0)
    }

    /// Applies a claim window saved from the console; a wait already running
    /// goes by it from the next tick.
    ///
    /// # Errors
    ///
    /// [`RestartClaimOutOfRange`] as [`check_restart_claim_secs`]; nothing
    /// changes then.
    pub fn apply_restart_claim_secs(&self, secs: u64) -> Result<(), RestartClaimOutOfRange> {
        check_restart_claim_secs(secs)?;
        self.saved_restart_claim_secs.store(secs, Ordering::Relaxed);
        self.restart_claim_ms
            .store(secs.saturating_mul(1_000), Ordering::Relaxed);
        Ok(())
    }

    /// Applies what the fleet database holds over the window the run started
    /// with. With none saved, or one out of range, that one stands.
    pub fn apply_saved_restart_claim(&self, saved: Option<u64>) {
        if let Some(Err(e)) = saved.map(|secs| self.apply_restart_claim_secs(secs)) {
            tracing::warn!("fleet settings: saved restart claim window refused ({e})");
        }
    }

    /// Sets the claim window a run starts with, without the range check: a host
    /// drilling a restart goes far shorter than any site would.
    pub fn set_restart_claim_ms(&self, window_ms: u64) {
        self.restart_claim_ms.store(window_ms, Ordering::Relaxed);
    }

    /// How long a robot is heard before a place nothing speaks for is believed.
    #[must_use]
    pub fn new_place_wait(&self) -> Duration {
        Duration::from_millis(self.new_place_wait_ms.load(Ordering::Relaxed))
    }

    /// The new-place wait in whole seconds, as the console speaks it.
    #[must_use]
    pub fn new_place_wait_secs(&self) -> u64 {
        self.new_place_wait().as_secs()
    }

    /// The new-place wait saved from the console, if one was; kept saved as
    /// [`saved_restart_claim_secs`](Self::saved_restart_claim_secs) is.
    #[must_use]
    pub fn saved_new_place_wait_secs(&self) -> Option<u64> {
        Some(self.saved_new_place_wait_secs.load(Ordering::Relaxed)).filter(|secs| *secs > 0)
    }

    /// Applies a new-place wait saved from the console; a robot waiting now goes
    /// by it from its next poll.
    ///
    /// # Errors
    ///
    /// [`NewPlaceWaitOutOfRange`] as [`check_new_place_wait_secs`]; nothing
    /// changes then.
    pub fn apply_new_place_wait_secs(&self, secs: u64) -> Result<(), NewPlaceWaitOutOfRange> {
        check_new_place_wait_secs(secs)?;
        self.saved_new_place_wait_secs
            .store(secs, Ordering::Relaxed);
        self.new_place_wait_ms
            .store(secs.saturating_mul(1_000), Ordering::Relaxed);
        Ok(())
    }

    /// Applies what the fleet database holds over the wait the run started with.
    /// With none saved, or one out of range, that one stands.
    pub fn apply_saved_new_place_wait(&self, saved: Option<u64>) {
        if let Some(Err(e)) = saved.map(|secs| self.apply_new_place_wait_secs(secs)) {
            tracing::warn!("fleet settings: saved new-place wait refused ({e})");
        }
    }

    /// Sets the new-place wait a run starts with, without the range check: a
    /// drill that starts on an empty ledger goes far shorter than any site would.
    pub fn set_new_place_wait(&self, wait: Duration) {
        self.new_place_wait_ms
            .store(duration_ms(wait), Ordering::Relaxed);
    }

    /// Sets the threshold without the range check, for tests that need a robot
    /// to go offline faster than any site would allow.
    #[doc(hidden)]
    pub fn set_unchecked(&self, offline_after: Duration) {
        self.offline_after_ms
            .store(duration_ms(offline_after), Ordering::Relaxed);
    }
}

fn duration_ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_ten_seconds() {
        let config = CommsConfig::default();
        assert_eq!(config.offline_after(), Duration::from_secs(10));
        assert_eq!(config.offline_after_secs(), 10);
    }

    #[test]
    fn applies_a_value_in_range_and_refuses_one_outside() {
        let config = CommsConfig::default();
        config.apply_secs(3).expect("the minimum is accepted");
        assert_eq!(config.offline_after(), Duration::from_secs(3));

        for refused in [0, 2, 301] {
            assert_eq!(config.apply_secs(refused), Err(OutOfRange(refused)));
        }
        assert_eq!(
            config.offline_after(),
            Duration::from_secs(3),
            "a refused value leaves the threshold as it was"
        );
    }

    #[test]
    fn the_danger_threshold_defaults_to_five_minutes_and_keeps_to_its_range() {
        let config = CommsConfig::default();
        assert_eq!(config.danger_after_mins(), 5);
        config
            .apply_danger_mins(1)
            .expect("the minimum is accepted");
        assert_eq!(config.danger_after(), Duration::from_mins(1));
        for refused in [0, 61] {
            assert_eq!(
                config.apply_danger_mins(refused),
                Err(DangerOutOfRange(refused))
            );
        }
        assert_eq!(config.danger_after_mins(), 1);
    }

    #[test]
    fn a_saved_new_place_wait_replaces_the_hosts_and_keeps_to_its_range() {
        let config = CommsConfig::default();
        assert_eq!(config.new_place_wait_secs(), 60);
        config.set_new_place_wait(Duration::from_secs(3));
        assert_eq!(config.saved_new_place_wait_secs(), None);
        for refused in [0, 29, 601] {
            assert_eq!(
                config.apply_new_place_wait_secs(refused),
                Err(NewPlaceWaitOutOfRange(refused))
            );
        }
        config.apply_saved_new_place_wait(None);
        assert_eq!(config.new_place_wait_secs(), 3, "the host's stands");
        config.apply_saved_new_place_wait(Some(120));
        assert_eq!(config.new_place_wait(), Duration::from_mins(2));
        assert_eq!(config.saved_new_place_wait_secs(), Some(120));
    }
}

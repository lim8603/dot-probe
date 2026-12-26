//! What to do when a program the agent started dies on its own.
//!
//! Socket-free so the counting can be tested without processes: a death is restarted after a
//! doubling backoff, and past [`MAX_RESTARTS`] restarts within [`WINDOW`] the program is
//! left in a crash loop for a person to look at.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Restarts allowed within [`WINDOW`]; the next death is a crash loop.
pub const MAX_RESTARTS: usize = 3;

/// The window restarts are counted in.
pub const WINDOW: Duration = Duration::from_mins(10);

/// First backoff; it doubles per restart in the window up to [`MAX_BACKOFF`].
pub const FIRST_BACKOFF: Duration = Duration::from_secs(1);

/// Longest backoff.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// An automatic rollback goes back only from a version installed this recently.
pub const ROLLBACK_RECENT: Duration = Duration::from_hours(1);

/// The exit code of a system reset a person asked for at the robot. Listed in a
/// manifest's `respawn_exit_codes`, it is started again whatever the operator's
/// restart option, since a person at the machine asked for it; any other code listed
/// there is started again only while restarting is on. See ADR-048 Amendment 9.
pub const SYSTEM_RESET_EXIT: i32 = 75;

/// The operator's restart option for one managed program.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestartPolicy {
    /// Report the death, do nothing else.
    Off,
    /// Restart after a backoff; stop at a crash loop.
    #[default]
    OnFailure,
    /// As [`Self::OnFailure`], and a crash loop right after an install goes back to the
    /// previous version once.
    OnFailureRollback,
}

impl RestartPolicy {
    /// Whether a crash loop may roll back.
    #[must_use]
    pub fn rolls_back(self) -> bool {
        self == Self::OnFailureRollback
    }
}

/// How a program ended, as far as restarting goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Code 0: it ended itself, and a person's stop is not overridden.
    Clean,
    /// A code its manifest lists in `respawn_exit_codes`: it asked to be started
    /// again, which is not a failure.
    Respawn,
    /// [`SYSTEM_RESET_EXIT`], listed in its manifest: a person asked at the machine
    /// for it to start over.
    SystemReset,
    /// Any other code, a signal, or a start that failed.
    Failed,
}

impl Ended {
    /// The ending an exit code stands for, given the codes that ask for a restart.
    #[must_use]
    pub fn of(code: Option<i32>, respawn_exit_codes: &[i32]) -> Self {
        match code {
            Some(0) => Self::Clean,
            Some(SYSTEM_RESET_EXIT) if respawn_exit_codes.contains(&SYSTEM_RESET_EXIT) => {
                Self::SystemReset
            }
            Some(c) if respawn_exit_codes.contains(&c) => Self::Respawn,
            _ => Self::Failed,
        }
    }

    /// Whether a program that ended so is started again under `policy`, a crash loop aside.
    #[must_use]
    pub fn is_started_again(self, policy: RestartPolicy) -> bool {
        self == Self::SystemReset || (self != Self::Clean && policy != RestartPolicy::Off)
    }
}

/// What a death calls for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Leave it stopped: it ended itself (code 0) or restarting is off and nobody
    /// asked for a system reset.
    Leave,
    /// Start it again after this long.
    RestartAfter(Duration),
    /// It asked to be started again: after this long, outside the count.
    Respawn(Duration),
    /// It keeps dying: stop restarting.
    CrashLoop,
}

/// Restarts per package within the window.
#[derive(Debug, Default)]
pub struct RestartBook {
    recent: BTreeMap<String, VecDeque<Instant>>,
}

impl RestartBook {
    /// A program died; `clean` is an exit with code 0.
    pub fn on_exit(
        &mut self,
        package: &str,
        ended: Ended,
        policy: RestartPolicy,
        now: Instant,
    ) -> Verdict {
        if !ended.is_started_again(policy) {
            return Verdict::Leave;
        }
        if matches!(ended, Ended::SystemReset | Ended::Respawn) {
            return Verdict::Respawn(FIRST_BACKOFF);
        }
        let recent = self.recent.entry(package.to_owned()).or_default();
        while recent
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) > WINDOW)
        {
            recent.pop_front();
        }
        if recent.len() >= MAX_RESTARTS {
            return Verdict::CrashLoop;
        }
        let doublings = u32::try_from(recent.len()).unwrap_or(u32::MAX);
        recent.push_back(now);
        Verdict::RestartAfter(
            FIRST_BACKOFF
                .checked_mul(2u32.saturating_pow(doublings))
                .map_or(MAX_BACKOFF, |d| d.min(MAX_BACKOFF)),
        )
    }

    /// Forget the count: an operator started or stopped it, or it went back a version.
    pub fn clear(&mut self, package: &str) {
        self.recent.remove(package);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clean_exit_or_restart_off_is_left_alone() {
        let mut book = RestartBook::default();
        let now = Instant::now();
        assert_eq!(
            book.on_exit("fleet", Ended::Clean, RestartPolicy::OnFailure, now),
            Verdict::Leave
        );
        assert_eq!(
            book.on_exit("fleet", Ended::Failed, RestartPolicy::Off, now),
            Verdict::Leave
        );
    }

    /// A system reset asked for at the robot starts it again with restarting off,
    /// outside the count; another listed code still stays stopped (ADR-048 Am.4 and
    /// Am.9).
    #[test]
    fn a_system_reset_starts_again_whatever_the_restart_option() {
        let codes = [3, SYSTEM_RESET_EXIT];
        assert_eq!(
            Ended::of(Some(SYSTEM_RESET_EXIT), &codes),
            Ended::SystemReset
        );
        assert_eq!(
            Ended::of(Some(SYSTEM_RESET_EXIT), &[3]),
            Ended::Failed,
            "a program whose manifest does not list it ended in failure"
        );
        let mut book = RestartBook::default();
        let now = Instant::now();
        for policy in [
            RestartPolicy::Off,
            RestartPolicy::OnFailure,
            RestartPolicy::OnFailureRollback,
        ] {
            for i in 0..5 {
                assert_eq!(
                    book.on_exit(
                        "robot",
                        Ended::SystemReset,
                        policy,
                        now + Duration::from_secs(i)
                    ),
                    Verdict::Respawn(FIRST_BACKOFF),
                    "{policy:?}, reset {i}"
                );
            }
        }
        assert_eq!(
            book.on_exit("fleet", Ended::of(Some(3), &codes), RestartPolicy::Off, now),
            Verdict::Leave
        );
        assert_eq!(
            book.on_exit("robot", Ended::Failed, RestartPolicy::OnFailure, now),
            Verdict::RestartAfter(FIRST_BACKOFF),
            "the resets were not counted"
        );
    }

    #[test]
    fn deaths_back_off_then_loop_past_three_in_the_window() {
        let mut book = RestartBook::default();
        let now = Instant::now();
        let verdicts: Vec<Verdict> = (0..4)
            .map(|i| {
                book.on_exit(
                    "fleet",
                    Ended::Failed,
                    RestartPolicy::OnFailure,
                    now + Duration::from_secs(i),
                )
            })
            .collect();
        assert_eq!(
            verdicts,
            [
                Verdict::RestartAfter(Duration::from_secs(1)),
                Verdict::RestartAfter(Duration::from_secs(2)),
                Verdict::RestartAfter(Duration::from_secs(4)),
                Verdict::CrashLoop,
            ]
        );
    }

    #[test]
    fn an_exit_code_that_asks_for_a_restart_is_restarted_outside_the_count() {
        let mut book = RestartBook::default();
        let now = Instant::now();
        let respawn = [3];
        for i in 0..10 {
            assert_eq!(
                book.on_exit(
                    "fleet",
                    Ended::of(Some(3), &respawn),
                    RestartPolicy::OnFailure,
                    now + Duration::from_secs(i),
                ),
                Verdict::Respawn(FIRST_BACKOFF)
            );
        }
        // The failures after them still start from the first backoff.
        assert_eq!(
            book.on_exit(
                "fleet",
                Ended::of(Some(1), &respawn),
                RestartPolicy::OnFailure,
                now + Duration::from_secs(11),
            ),
            Verdict::RestartAfter(FIRST_BACKOFF)
        );
        // Restarting off still leaves it stopped.
        assert_eq!(
            book.on_exit(
                "fleet",
                Ended::of(Some(3), &respawn),
                RestartPolicy::Off,
                now
            ),
            Verdict::Leave
        );
    }

    #[test]
    fn endings_are_read_from_the_code() {
        assert_eq!(Ended::of(Some(0), &[0, 3]), Ended::Clean);
        assert_eq!(Ended::of(Some(3), &[3]), Ended::Respawn);
        assert_eq!(Ended::of(Some(3), &[]), Ended::Failed);
        assert_eq!(Ended::of(None, &[3]), Ended::Failed);
    }

    #[test]
    fn restarts_older_than_the_window_do_not_count() {
        let mut book = RestartBook::default();
        let now = Instant::now();
        for i in 0..3 {
            book.on_exit(
                "fleet",
                Ended::Failed,
                RestartPolicy::OnFailure,
                now + Duration::from_secs(i),
            );
        }
        let later = now + WINDOW + Duration::from_secs(10);
        assert_eq!(
            book.on_exit("fleet", Ended::Failed, RestartPolicy::OnFailure, later),
            Verdict::RestartAfter(Duration::from_secs(1))
        );
    }

    #[test]
    fn clearing_starts_the_count_again() {
        let mut book = RestartBook::default();
        let now = Instant::now();
        for i in 0..3 {
            book.on_exit(
                "fleet",
                Ended::Failed,
                RestartPolicy::OnFailure,
                now + Duration::from_secs(i),
            );
        }
        book.clear("fleet");
        assert_eq!(
            book.on_exit(
                "fleet",
                Ended::Failed,
                RestartPolicy::OnFailure,
                now + Duration::from_secs(5)
            ),
            Verdict::RestartAfter(Duration::from_secs(1))
        );
    }
}

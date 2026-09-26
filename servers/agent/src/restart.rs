//! What to do when a program the agent started dies on its own (TASK-193 R12a).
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

/// What a death calls for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Leave it stopped: it ended itself (code 0) or restarting is off.
    Leave,
    /// Start it again after this long.
    RestartAfter(Duration),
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
        clean: bool,
        policy: RestartPolicy,
        now: Instant,
    ) -> Verdict {
        if clean || policy == RestartPolicy::Off {
            return Verdict::Leave;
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
            book.on_exit("fleet", true, RestartPolicy::OnFailure, now),
            Verdict::Leave
        );
        assert_eq!(
            book.on_exit("fleet", false, RestartPolicy::Off, now),
            Verdict::Leave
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
                    false,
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
    fn restarts_older_than_the_window_do_not_count() {
        let mut book = RestartBook::default();
        let now = Instant::now();
        for i in 0..3 {
            book.on_exit(
                "fleet",
                false,
                RestartPolicy::OnFailure,
                now + Duration::from_secs(i),
            );
        }
        let later = now + WINDOW + Duration::from_secs(10);
        assert_eq!(
            book.on_exit("fleet", false, RestartPolicy::OnFailure, later),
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
                false,
                RestartPolicy::OnFailure,
                now + Duration::from_secs(i),
            );
        }
        book.clear("fleet");
        assert_eq!(
            book.on_exit(
                "fleet",
                false,
                RestartPolicy::OnFailure,
                now + Duration::from_secs(5)
            ),
            Verdict::RestartAfter(Duration::from_secs(1))
        );
    }
}

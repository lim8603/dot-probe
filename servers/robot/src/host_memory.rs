//! The host's memory as the agent reports it, graded into one of the
//! `HOST_MEMORY_*` alarms.
//!
//! The agent measures the host and pushes what it read down the lower axis; this
//! process decides what a host running short means for it. Each of memory in use,
//! swap in use and memory pressure is graded on its own and the worst grade raises
//! its alarm, one at a time. An indicator leaves a grade only once it falls a margin
//! below that grade's threshold, so a reading that hovers at a threshold does not
//! flap the alarm.
//!
//! The alarm acts as any other: by its grade it slows the robot or pauses it and
//! refuses new work. Short of memory, the parts that do not run in real time (paths,
//! the fleet link, the pose estimate) fall behind first, and the robot should not
//! drive on them at full speed.
//!
//! A reading not renewed within [`STALE_AFTER`] raises no grade, nor does an
//! indicator the agent did not send: an agent gone quiet is no sign that the host
//! runs short. Neither lowers a grade that stands either, as it is no sign that the
//! host no longer does; only a reading back under the grade lowers it. An agent that
//! reported once and then fell quiet raises `HOST_MEMORY_UNREPORTED` instead, until
//! a reading arrives again. See ADR-079.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use probe_robot::types::AlarmGrade;

/// How long a reading holds: three of the agent's 15 s pushes.
pub const STALE_AFTER: Duration = Duration::from_secs(45);

/// How far below a grade's threshold an indicator falls before it leaves the grade,
/// in percentage points.
pub const MARGIN: f64 = 5.0;

/// Caution, Warning and Danger thresholds, in percent: a reading at or above one is
/// in that grade.
pub const MEMORY_USED: [f64; 3] = [70.0, 80.0, 90.0];
/// See [`MEMORY_USED`].
pub const SWAP_USED: [f64; 3] = [10.0, 30.0, 50.0];
/// See [`MEMORY_USED`]. Linux PSI `some avg10`: the share of the last 10 s in which
/// some task waited for memory, which rises before the kernel kills anything.
pub const MEMORY_PRESSURE: [f64; 3] = [10.0, 20.0, 30.0];

/// What the agent read, in percent; `None` where it did not say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HostReading {
    /// Memory in use, the reclaimable cache left out.
    pub memory_used: Option<f64>,
    pub swap_used: Option<f64>,
    pub memory_pressure: Option<f64>,
}

/// What the host's reading raises.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostStatus {
    /// The grade of the `HOST_MEMORY_*` alarm, if any.
    pub grade: Option<AlarmGrade>,
    /// No reading for [`STALE_AFTER`] since the last one: `HOST_MEMORY_UNREPORTED`.
    pub unreported: bool,
}

#[derive(Default)]
struct State {
    /// Each indicator's grade, in the order of [`HostReading`]'s fields.
    grades: [Option<AlarmGrade>; 3],
    reading: HostReading,
    at: Option<Instant>,
}

/// The latest graded reading, shared by the lower axis that receives it and the task
/// that hands its grade to the safety loop.
#[derive(Clone, Default)]
pub struct HostMemory {
    state: Arc<Mutex<State>>,
}

impl HostMemory {
    /// Grades `reading`, taken at `now`.
    pub fn report(&self, reading: HostReading, now: Instant) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let values = [
            reading.memory_used,
            reading.swap_used,
            reading.memory_pressure,
        ];
        let thresholds = [MEMORY_USED, SWAP_USED, MEMORY_PRESSURE];
        for i in 0..3 {
            let held = state.grades[i];
            state.grades[i] = values[i].map_or(held, |v| grade(v, &thresholds[i], held));
        }
        state.reading = reading;
        state.at = Some(now);
    }

    /// What the readings so far raise at `now`.
    #[must_use]
    pub fn status(&self, now: Instant) -> HostStatus {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        HostStatus {
            grade: state.grades.iter().flatten().max().copied(),
            unreported: state
                .at
                .is_some_and(|at| now.duration_since(at) > STALE_AFTER),
        }
    }

    /// Hands the status to `set` every second, so a reading that goes stale raises
    /// its alarm without waiting for the next. Logs each change with the reading
    /// behind it, as the alarm itself reaches only the fleet.
    pub async fn follow(self, set: impl Fn(HostStatus)) {
        let mut every = tokio::time::interval(Duration::from_secs(1));
        let mut last = HostStatus::default();
        loop {
            every.tick().await;
            let status = self.status(Instant::now());
            if status != last {
                self.log_change(status);
                last = status;
            }
            set(status);
        }
    }

    fn log_change(&self, status: HostStatus) {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let r = state.reading;
        let shown = |v: Option<f64>| v.map_or_else(|| "?".to_owned(), |v| format!("{v:.1} %"));
        let read = format!(
            "in use {}, swap {}, pressure {}",
            shown(r.memory_used),
            shown(r.swap_used),
            shown(r.memory_pressure)
        );
        match status {
            HostStatus {
                unreported: true,
                grade,
            } => tracing::warn!(
                "host memory: no reading for {STALE_AFTER:?}, {grade:?} held from the last ({read})"
            ),
            HostStatus {
                grade: Some(grade), ..
            } => tracing::warn!("host memory: {grade:?} ({read})"),
            HostStatus { grade: None, .. } => {
                tracing::info!("host memory: within its thresholds ({read})");
            }
        }
    }
}

/// The grade of `value` against `thresholds`; `held`, the grade it had, stays until
/// the value falls [`MARGIN`] below its threshold.
fn grade(value: f64, thresholds: &[f64; 3], held: Option<AlarmGrade>) -> Option<AlarmGrade> {
    let grades = [AlarmGrade::Caution, AlarmGrade::Warning, AlarmGrade::Danger];
    grades
        .iter()
        .zip(thresholds)
        .rev()
        .find(|(g, t)| value >= **t || (held.is_some_and(|h| h >= **g) && value >= **t - MARGIN))
        .map(|(g, _)| *g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn used(percent: f64) -> HostReading {
        HostReading {
            memory_used: Some(percent),
            ..HostReading::default()
        }
    }

    const C: Option<AlarmGrade> = Some(AlarmGrade::Caution);
    const W: Option<AlarmGrade> = Some(AlarmGrade::Warning);
    const D: Option<AlarmGrade> = Some(AlarmGrade::Danger);

    #[test]
    fn memory_in_use_is_graded_at_seventy_eighty_and_ninety_percent() {
        let host = HostMemory::default();
        let now = Instant::now();
        for (percent, want) in [(69.9, None), (70.0, C), (80.0, W), (90.0, D)] {
            host.report(used(percent), now);
            assert_eq!(host.status(now).grade, want, "{percent} %");
        }
    }

    #[test]
    fn the_worst_indicator_raises_its_grade_alone() {
        let host = HostMemory::default();
        let now = Instant::now();
        host.report(
            HostReading {
                memory_used: Some(72.0),
                swap_used: Some(35.0),
                memory_pressure: Some(0.0),
            },
            now,
        );
        assert_eq!(host.status(now).grade, W);
        host.report(
            HostReading {
                memory_used: Some(72.0),
                swap_used: Some(5.0),
                memory_pressure: Some(31.0),
            },
            now,
        );
        assert_eq!(host.status(now).grade, D);
    }

    #[test]
    fn a_grade_is_left_only_a_margin_below_its_threshold() {
        let host = HostMemory::default();
        let now = Instant::now();
        host.report(used(81.0), now);
        host.report(used(76.0), now);
        assert_eq!(host.status(now).grade, W, "held at 76 %");
        host.report(used(74.9), now);
        assert_eq!(host.status(now).grade, C);
        host.report(used(64.9), now);
        assert_eq!(host.status(now).grade, None);
    }

    #[test]
    fn a_grade_never_reached_is_not_held_by_the_margin() {
        let host = HostMemory::default();
        let now = Instant::now();
        host.report(used(76.0), now);
        assert_eq!(host.status(now).grade, C);
    }

    #[test]
    fn a_reading_not_renewed_keeps_its_grade_and_says_it_is_not_renewed() {
        let host = HostMemory::default();
        let then = Instant::now();
        host.report(used(95.0), then);
        let late = then + STALE_AFTER + Duration::from_secs(1);
        let status = |grade, unreported| HostStatus { grade, unreported };
        assert_eq!(host.status(then + STALE_AFTER), status(D, false));
        assert_eq!(host.status(late), status(D, true));
        assert_eq!(
            host.status(late + Duration::from_secs(3600)),
            status(D, true),
            "however long the agent stays quiet"
        );
        // Back after a gap, the grade still holds its margin.
        host.report(used(86.0), late);
        assert_eq!(host.status(late), status(D, false));
        host.report(used(84.9), late);
        assert_eq!(host.status(late), status(W, false));
    }

    #[test]
    fn an_indicator_left_out_keeps_its_grade() {
        let host = HostMemory::default();
        let now = Instant::now();
        let read = |swap_used| HostReading {
            memory_used: Some(72.0),
            swap_used,
            memory_pressure: Some(0.0),
        };
        host.report(read(Some(55.0)), now);
        assert_eq!(host.status(now).grade, D);
        host.report(read(None), now);
        assert_eq!(host.status(now).grade, D, "swap not sent");
        host.report(read(Some(0.0)), now);
        assert_eq!(host.status(now).grade, C);
    }

    #[test]
    fn an_indicator_never_sent_raises_nothing() {
        let host = HostMemory::default();
        let now = Instant::now();
        host.report(HostReading::default(), now);
        assert_eq!(host.status(now).grade, None);
    }

    #[test]
    fn a_host_never_reported_is_not_unreported() {
        let now = Instant::now();
        assert_eq!(
            HostMemory::default().status(now + STALE_AFTER * 10),
            HostStatus::default()
        );
    }
}

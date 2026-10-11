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
//! A reading not renewed within [`STALE_AFTER`] counts as not known and raises
//! nothing, as does an indicator the agent did not send: an agent gone quiet is no
//! sign that the host runs short. See ADR-079.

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
        let fresh = state
            .at
            .is_some_and(|at| now.duration_since(at) <= STALE_AFTER);
        let values = [
            reading.memory_used,
            reading.swap_used,
            reading.memory_pressure,
        ];
        let thresholds = [MEMORY_USED, SWAP_USED, MEMORY_PRESSURE];
        for i in 0..3 {
            let held = if fresh { state.grades[i] } else { None };
            state.grades[i] = values[i].and_then(|v| grade(v, &thresholds[i], held));
        }
        state.reading = reading;
        state.at = Some(now);
    }

    /// The grade of the `HOST_MEMORY_*` alarm the latest reading raises at `now`, if
    /// any.
    #[must_use]
    pub fn grade(&self, now: Instant) -> Option<AlarmGrade> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let fresh = state
            .at
            .is_some_and(|at| now.duration_since(at) <= STALE_AFTER);
        state
            .grades
            .iter()
            .flatten()
            .max()
            .copied()
            .filter(|_| fresh)
    }

    /// Hands the grade to `set` every second, so a reading that goes stale lowers
    /// its alarm without waiting for the next. Logs each change of grade with the
    /// reading behind it, as the alarm itself reaches only the fleet.
    pub async fn follow(self, set: impl Fn(Option<AlarmGrade>)) {
        let mut every = tokio::time::interval(Duration::from_secs(1));
        let mut last = None;
        loop {
            every.tick().await;
            let now = Instant::now();
            let grade = self.grade(now);
            if grade != last {
                self.log_change(grade, now);
                last = grade;
            }
            set(grade);
        }
    }

    fn log_change(&self, grade: Option<AlarmGrade>, now: Instant) {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let gone_quiet = state
            .at
            .is_none_or(|at| now.duration_since(at) > STALE_AFTER);
        let r = state.reading;
        let shown = |v: Option<f64>| v.map_or_else(|| "?".to_owned(), |v| format!("{v:.1} %"));
        let read = format!(
            "in use {}, swap {}, pressure {}",
            shown(r.memory_used),
            shown(r.swap_used),
            shown(r.memory_pressure)
        );
        match grade {
            Some(grade) => tracing::warn!("host memory: {grade:?} ({read})"),
            None if gone_quiet && state.at.is_some() => {
                tracing::info!("host memory: no reading for {STALE_AFTER:?}, not known");
            }
            None => tracing::info!("host memory: back within its thresholds ({read})"),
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
            assert_eq!(host.grade(now), want, "{percent} %");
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
        assert_eq!(host.grade(now), W);
        host.report(
            HostReading {
                memory_used: Some(72.0),
                swap_used: Some(5.0),
                memory_pressure: Some(31.0),
            },
            now,
        );
        assert_eq!(host.grade(now), D);
    }

    #[test]
    fn a_grade_is_left_only_a_margin_below_its_threshold() {
        let host = HostMemory::default();
        let now = Instant::now();
        host.report(used(81.0), now);
        host.report(used(76.0), now);
        assert_eq!(host.grade(now), W, "held at 76 %");
        host.report(used(74.9), now);
        assert_eq!(host.grade(now), C);
        host.report(used(64.9), now);
        assert_eq!(host.grade(now), None);
    }

    #[test]
    fn a_grade_never_reached_is_not_held_by_the_margin() {
        let host = HostMemory::default();
        let now = Instant::now();
        host.report(used(76.0), now);
        assert_eq!(host.grade(now), C);
    }

    #[test]
    fn a_reading_not_renewed_raises_nothing_and_holds_no_grade() {
        let host = HostMemory::default();
        let then = Instant::now();
        host.report(used(95.0), then);
        let late = then + STALE_AFTER + Duration::from_secs(1);
        assert_eq!(host.grade(then + STALE_AFTER), D);
        assert_eq!(host.grade(late), None);
        // Back after a gap, the old grade does not hold the margin.
        host.report(used(86.0), late);
        assert_eq!(host.grade(late), W);
    }

    #[test]
    fn an_indicator_not_sent_is_not_known_and_raises_nothing() {
        let host = HostMemory::default();
        let now = Instant::now();
        host.report(HostReading::default(), now);
        assert_eq!(host.grade(now), None);
        assert_eq!(HostMemory::default().grade(now), None, "before any reading");
    }
}

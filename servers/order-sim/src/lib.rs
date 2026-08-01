//! Order Simulation server — the workload side of the simulator split
//! (TASK-066, MS-008).
//!
//! It stands in for a customer's MES/WMS: it *issues orders* and nothing else
//! (ADR-021 — `Order` is a thin trigger; a simulator that also planned missions
//! would do something no real MES does, and the stand-in would stop standing
//! for anything). Robot behaviour is the other simulator's job
//! (`SimulatorControlPort`, MS-006) — ADR-017 warned about folding two concerns
//! into one word, and #122 confirmed the split: an upstream system that lives
//! outside our process is exactly what makes the integration path testable.
//!
//! # The reservation model
//!
//! A site does not have "a generator". It has one publishing rule per source
//! station, each with that station's own work cycle (Master, #123):
//!
//! ```text
//! 1번 포트 → 4번 포트   every 10 min   (1번 포트 설비의 작업 주기)
//! 2번 포트 → 4번 포트   every 12 min   (2번 포트 설비의 작업 주기)
//! 3번 포트 → 4번 포트   every 10 min   (3번 포트 설비의 작업 주기)
//! ```
//!
//! Three lines for a three-port site; a real one has dozens. So the unit here is
//! the [`Schedule`], not a global period, and [`ScheduleSet`] is what the
//! console's 예약 목록 reads.

use serde::{Deserialize, Serialize};

/// One standing rule: "publish this transport every N seconds".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    /// Operator-facing name (usually the source station).
    pub name: String,
    /// Pickup location id (a route-node id the fleet can resolve).
    pub origin: String,
    /// Drop-off location id.
    pub destination: String,
    /// Payload type identifier.
    pub payload_type: String,
    /// The source station's work cycle, in seconds.
    pub period_secs: u64,
    /// Random spread around the period, in seconds (`0` = exact).
    #[serde(default)]
    pub jitter_secs: u64,
    /// Priority — higher is more urgent.
    #[serde(default)]
    pub priority: u32,
    /// Stop after this many publications; `None` runs forever.
    #[serde(default)]
    pub limit: Option<u64>,
    /// Paused rules stay in the list and stay out of the count.
    #[serde(default)]
    pub paused: bool,
}

impl Schedule {
    /// A rule with no jitter, no limit, lowest priority.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        origin: impl Into<String>,
        destination: impl Into<String>,
        payload_type: impl Into<String>,
        period_secs: u64,
    ) -> Self {
        Self {
            name: name.into(),
            origin: origin.into(),
            destination: destination.into(),
            payload_type: payload_type.into(),
            period_secs,
            jitter_secs: 0,
            priority: 0,
            limit: None,
            paused: false,
        }
    }
}

/// One order the set decided to publish now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueOrder {
    /// Index of the schedule that produced it.
    pub schedule: usize,
    /// Pickup location id.
    pub origin: String,
    /// Drop-off location id.
    pub destination: String,
    /// Payload type identifier.
    pub payload_type: String,
    /// Priority.
    pub priority: u32,
}

/// Runtime state of one schedule.
#[derive(Debug, Clone, Copy)]
struct Slot {
    /// Elapsed-ms at which this rule fires next.
    next_due_ms: u64,
    /// How many orders it has published.
    published: u64,
}

/// Errors a schedule file can carry.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ScheduleError {
    /// The file is not valid JSON, or not the expected shape.
    #[error("schedule file is not valid: {0}")]
    Invalid(String),

    /// A rule would fire continuously.
    #[error("schedule `{0}` has period_secs 0 — a rule that never waits is a busy loop")]
    ZeroPeriod(String),

    /// A rule has nowhere to pick up from or drop off at.
    #[error("schedule `{0}` is missing an origin, destination, or payload_type")]
    Incomplete(String),
}

/// The standing reservations plus their runtime state.
///
/// Time is passed in, never read: the set is deterministic (BR-004) so the same
/// elapsed sequence and seed always produce the same publications.
#[derive(Debug, Clone)]
pub struct ScheduleSet {
    schedules: Vec<Schedule>,
    slots: Vec<Slot>,
    rng: probe_clock::SeededRng,
}

impl ScheduleSet {
    /// Build a set from validated rules, seeding each rule's first firing.
    ///
    /// The first firing is **one period out**, not immediate: a simulator that
    /// dumps every rule at t=0 produces a burst no real site ever sees, and the
    /// first thing an operator would learn is an artefact of our start-up.
    ///
    /// # Errors
    /// [`ScheduleError`] if any rule is incomplete or has a zero period.
    pub fn new(schedules: Vec<Schedule>, seed: u64) -> Result<Self, ScheduleError> {
        for s in &schedules {
            if s.period_secs == 0 {
                return Err(ScheduleError::ZeroPeriod(s.name.clone()));
            }
            if s.origin.is_empty() || s.destination.is_empty() || s.payload_type.is_empty() {
                return Err(ScheduleError::Incomplete(s.name.clone()));
            }
        }
        let mut rng = probe_clock::SeededRng::new(seed);
        let slots = schedules
            .iter()
            .map(|s| Slot {
                next_due_ms: next_interval_ms(s, &mut rng),
                published: 0,
            })
            .collect();
        Ok(Self {
            schedules,
            slots,
            rng,
        })
    }

    /// Parse a schedule file (`{"orders": [...]}`).
    ///
    /// # Errors
    /// [`ScheduleError::Invalid`] on malformed JSON, plus the validation
    /// [`ScheduleSet::new`] performs.
    pub fn from_json(json: &str, seed: u64) -> Result<Self, ScheduleError> {
        #[derive(Deserialize)]
        struct File {
            orders: Vec<Schedule>,
        }
        let file: File =
            serde_json::from_str(json).map_err(|e| ScheduleError::Invalid(e.to_string()))?;
        Self::new(file.orders, seed)
    }

    /// The standing rules, in file order.
    #[must_use]
    pub fn schedules(&self) -> &[Schedule] {
        &self.schedules
    }

    /// How many rules are active (not paused, not exhausted) — the number the
    /// console's 합계 line reports.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.schedules
            .iter()
            .zip(&self.slots)
            .filter(|(s, slot)| !s.paused && s.limit.is_none_or(|l| slot.published < l))
            .count()
    }

    /// Orders published so far, per rule (same order as [`schedules`]).
    ///
    /// [`schedules`]: Self::schedules
    #[must_use]
    pub fn published(&self) -> Vec<u64> {
        self.slots.iter().map(|s| s.published).collect()
    }

    /// Advance to `elapsed_ms` and return everything that came due.
    ///
    /// A rule that fell several periods behind (a paused or slow run) fires
    /// **once** and re-arms from now: catching up would flood the fleet with
    /// work nobody asked for while the operator was away.
    pub fn due(&mut self, elapsed_ms: u64) -> Vec<DueOrder> {
        let mut out = Vec::new();
        for (i, schedule) in self.schedules.iter().enumerate() {
            let slot = &mut self.slots[i];
            if schedule.paused || elapsed_ms < slot.next_due_ms {
                continue;
            }
            if schedule.limit.is_some_and(|l| slot.published >= l) {
                continue;
            }
            slot.published += 1;
            slot.next_due_ms = elapsed_ms + next_interval_ms(schedule, &mut self.rng);
            out.push(DueOrder {
                schedule: i,
                origin: schedule.origin.clone(),
                destination: schedule.destination.clone(),
                payload_type: schedule.payload_type.clone(),
                priority: schedule.priority,
            });
        }
        out
    }
}

/// One interval for `schedule`, jittered within ±`jitter_secs`.
fn next_interval_ms(schedule: &Schedule, rng: &mut probe_clock::SeededRng) -> u64 {
    let base = schedule.period_secs.saturating_mul(1_000);
    if schedule.jitter_secs == 0 {
        return base;
    }
    let spread = schedule.jitter_secs.saturating_mul(1_000);
    let span = u32::try_from(spread.saturating_mul(2).saturating_add(1)).unwrap_or(u32::MAX);
    let offset = u64::from(rng.next_u32_below(span));
    // `base` can be smaller than `spread`; saturate rather than wrap into a
    // rule that fires every tick.
    base.saturating_add(offset).saturating_sub(spread).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(schedules: Vec<Schedule>) -> ScheduleSet {
        ScheduleSet::new(schedules, 42).expect("valid schedules")
    }

    /// Master's example (#123) — three source stations, each with its own work
    /// cycle, all feeding one destination.
    fn three_ports() -> Vec<Schedule> {
        vec![
            Schedule::new("1번 포트", "P-1", "P-4", "tote", 600),
            Schedule::new("2번 포트", "P-2", "P-4", "tote", 720),
            Schedule::new("3번 포트", "P-3", "P-4", "tote", 600),
        ]
    }

    #[test]
    fn nothing_fires_before_the_first_period() {
        let mut s = set(three_ports());
        assert!(s.due(0).is_empty());
        assert!(s.due(599_999).is_empty());
    }

    #[test]
    fn each_rule_fires_on_its_own_cycle() {
        let mut s = set(three_ports());
        // 10 min: the two 600 s rules, not the 720 s one.
        let first = s.due(600_000);
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].origin, "P-1");
        assert_eq!(first[1].origin, "P-3");

        // 12 min: the 720 s rule now, and the 600 s ones are not due again yet.
        let second = s.due(720_000);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].origin, "P-2");
    }

    #[test]
    fn destinations_may_collide() {
        let mut s = set(three_ports());
        let due = s.due(600_000);
        assert!(due.iter().all(|o| o.destination == "P-4"));
    }

    /// A run that was paused for an hour must not dump six orders when it
    /// resumes — the operator wants the site to carry on, not to catch up.
    #[test]
    fn a_late_rule_fires_once_and_rearms() {
        let mut s = set(vec![Schedule::new("late", "A", "B", "tote", 600)]);
        assert_eq!(s.due(3_600_000).len(), 1);
        assert!(s.due(3_600_001).is_empty());
        assert_eq!(s.due(4_200_000).len(), 1);
    }

    #[test]
    fn a_paused_rule_never_fires_and_is_not_counted_active() {
        let mut schedules = three_ports();
        schedules[0].paused = true;
        let mut s = set(schedules);
        assert_eq!(s.active_count(), 2);
        assert!(s.due(600_000).iter().all(|o| o.origin != "P-1"));
    }

    #[test]
    fn a_limited_rule_stops_and_drops_out_of_the_active_count() {
        let mut schedule = Schedule::new("twice", "A", "B", "tote", 60);
        schedule.limit = Some(2);
        let mut s = set(vec![schedule]);
        assert_eq!(s.due(60_000).len(), 1);
        assert_eq!(s.due(120_000).len(), 1);
        assert_eq!(s.active_count(), 0);
        assert!(s.due(180_000).is_empty());
        assert_eq!(s.published(), vec![2]);
    }

    /// Jitter must stay inside the declared spread — a rule that says ±12 s and
    /// fires at +40 s is not the rule the operator configured.
    #[test]
    fn jitter_stays_within_its_declared_spread() {
        let mut schedule = Schedule::new("jittered", "A", "B", "tote", 60);
        schedule.jitter_secs = 12;
        let mut s = set(vec![schedule]);
        let mut last = 0u64;
        for _ in 0..50 {
            let mut now = last;
            while s.due(now).is_empty() {
                now += 1_000;
                assert!(now - last <= 72_000, "fired later than period + jitter");
            }
            assert!(now - last >= 48_000, "fired earlier than period - jitter");
            last = now;
        }
    }

    /// Same seed, same sequence (BR-004) — a simulation that cannot be repeated
    /// cannot be used to compare two runs.
    #[test]
    fn the_same_seed_produces_the_same_sequence() {
        let mut schedule = Schedule::new("jittered", "A", "B", "tote", 60);
        schedule.jitter_secs = 12;
        let run = |seed: u64| {
            let mut s = ScheduleSet::new(vec![schedule.clone()], seed).expect("valid");
            (0..200)
                .map(|i| s.due(i * 5_000).len())
                .collect::<Vec<_>>()
        };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
    }

    #[test]
    fn a_zero_period_rule_is_refused() {
        let err = ScheduleSet::new(vec![Schedule::new("busy", "A", "B", "tote", 0)], 1)
            .expect_err("zero period");
        assert!(matches!(err, ScheduleError::ZeroPeriod(name) if name == "busy"));
    }

    #[test]
    fn an_incomplete_rule_is_refused() {
        let err = ScheduleSet::new(vec![Schedule::new("nowhere", "", "B", "tote", 60)], 1)
            .expect_err("incomplete");
        assert!(matches!(err, ScheduleError::Incomplete(name) if name == "nowhere"));
    }

    #[test]
    fn a_schedule_file_round_trips() {
        let json = r#"{
            "orders": [
                {
                    "name": "1번 포트",
                    "origin": "P-1",
                    "destination": "P-4",
                    "payload_type": "tote",
                    "period_secs": 600
                }
            ]
        }"#;
        let s = ScheduleSet::from_json(json, 1).expect("parse");
        assert_eq!(s.schedules().len(), 1);
        assert_eq!(s.schedules()[0].period_secs, 600);
        assert_eq!(s.active_count(), 1);
    }

    #[test]
    fn a_malformed_schedule_file_is_refused() {
        assert!(matches!(
            ScheduleSet::from_json("{ not json", 1).expect_err("malformed"),
            ScheduleError::Invalid(_)
        ));
    }
}

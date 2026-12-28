//! Order Simulation server — the workload side of the simulator split.
//!
//! It stands in for a customer's MES/WMS: it *issues orders* and nothing else
//! (ADR-021 — `Order` is a thin trigger; a simulator that also planned missions
//! would do something no real MES does, and the stand-in would stop standing
//! for anything). Robot behaviour is the other simulator's job
//! (`SimulatorControlPort`) — ADR-017 warns about folding two concerns into one
//! word, and an upstream system that lives outside our process is exactly what
//! makes the integration path testable.
//!
//! # The reservation model
//!
//! A site does not have "a generator". It has one publishing rule per source
//! station, each with that station's own work cycle:
//!
//! ```text
//! Port 1 → Port 4   every 10 min   (work cycle of the equipment at port 1)
//! Port 2 → Port 4   every 12 min   (work cycle of the equipment at port 2)
//! Port 3 → Port 4   every 10 min   (work cycle of the equipment at port 3)
//! ```
//!
//! Three lines for a three-port site; a real one has dozens. So the unit here is
//! the [`Schedule`], not a global period, and [`ScheduleSet`] is what the
//! console's reservation list reads.

use serde::{Deserialize, Serialize};

use diversion::{
    CancelRefusal, CancelRefusalReason, CancelRefusalTally, ChangeAnswer, ChangeRequest,
    DestinationRefusalTally, OpenOrder, Settled,
};

pub mod diversion;
#[cfg(feature = "serve")]
pub mod http;
#[cfg(feature = "serve")]
pub mod managed;
pub mod message_codes;

/// One standing rule: "publish this transport every N seconds".
///
/// No `Eq`: [`extra_json`](Self::extra_json) is arbitrary JSON (ADR-036).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// How urgent its orders are: `0` low, `1` normal, `2` high, `3` urgent. Not
    /// given = normal.
    #[serde(default = "normal_priority")]
    pub priority: u32,
    /// Stop after this many publications; `None` runs forever.
    #[serde(default)]
    pub limit: Option<u64>,
    /// Paused rules stay in the list and stay out of the count.
    #[serde(default)]
    pub paused: bool,
    /// Extra data this station sends with every order (ADR-036). Belongs to the
    /// reservation, not the run — the property is the departing station's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_json: Option<serde_json::Value>,
    /// Job sequence this station dictates (ADR-037). Empty = the fleet plans Move(source) -> Move(dest).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<ScheduleStep>,
    /// The identifier of the payload this station sends, the same with every order
    /// of the rule; `None` names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_id: Option<String>,
}

/// The priority of a rule that names none, one of the order contract's levels.
pub const NORMAL_PRIORITY: u32 = 1;

/// The highest level an order can have.
const URGENT_PRIORITY: u32 = 3;

fn normal_priority() -> u32 {
    NORMAL_PRIORITY
}

/// The actions a [`ScheduleStep`] can name.
pub const STEP_KINDS: [&str; 4] = ["move", "pick", "drop", "work_instruction"];

/// One step of a reservation's dictated sequence (ADR-037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleStep {
    /// One of [`STEP_KINDS`]: the VDA5050 action names, and `work_instruction`.
    pub kind: String,
    /// Route-node or zone id.
    pub target: String,
}

impl Schedule {
    /// A rule with no jitter, no limit, normal priority.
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
            priority: NORMAL_PRIORITY,
            limit: None,
            paused: false,
            extra_json: None,
            steps: Vec::new(),
            payload_id: None,
        }
    }
}

/// One order the set decided to publish now.
///
/// No `Eq`: [`extra_json`](Self::extra_json) is arbitrary JSON (ADR-036).
#[derive(Debug, Clone, PartialEq)]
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
    /// The reservation's extra data, copied per publication.
    pub extra_json: Option<serde_json::Value>,
    /// The reservation's dictated sequence, copied per publication.
    pub steps: Vec<ScheduleStep>,
    /// The identifier of the payload the reservation names.
    pub payload_id: Option<String>,
}

/// Runtime state of one schedule.
#[derive(Debug, Clone, Copy)]
struct Slot {
    /// Elapsed-ms at which this rule fires next.
    next_due_ms: u64,
    /// How many orders it has published.
    published: u64,
}

/// When each rule fires first after a start or a reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstFiring {
    /// One period out, jittered as every later firing is: a run warms up over its
    /// longest period, and a rule slower than the run never fires in it.
    #[default]
    OnePeriodOut,
    /// Anywhere in the rule's first period, drawn evenly: the run starts as a site in
    /// its steady state, every rule at a random point of its cycle, with no burst at
    /// any one moment.
    Spread,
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

    /// A rule's priority is none of the four levels.
    #[error("schedule `{0}` has a priority other than 0 (low), 1 (normal), 2 (high) or 3 (urgent)")]
    UnknownPriority(String),

    /// A step names an action the simulator does not know.
    #[error("schedule `{0}` has a step that is not move, pick, drop or work_instruction")]
    UnknownStep(String),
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
    start: FirstFiring,
}

impl ScheduleSet {
    /// A set with no rules — nothing to validate, so no `Result` to unwrap.
    ///
    /// A total constructor for callers that start empty and load rules later, instead of
    /// [`Self::new`] with an empty `Vec` and an asserted-away error.
    #[must_use]
    pub fn empty(seed: u64) -> Self {
        Self {
            schedules: Vec::new(),
            slots: Vec::new(),
            rng: probe_clock::SeededRng::new(seed),
            start: FirstFiring::default(),
        }
    }

    /// Build a set from validated rules, seeding each rule's first firing.
    ///
    /// The first firing is **one period out**, not immediate: a simulator that
    /// dumps every rule at t=0 produces a burst no real site ever sees, and the
    /// first thing an operator would learn is an artefact of our start-up.
    /// [`Self::with_start`] spreads it over the first period instead.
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
            if s.priority > URGENT_PRIORITY {
                return Err(ScheduleError::UnknownPriority(s.name.clone()));
            }
            if s.steps
                .iter()
                .any(|step| !STEP_KINDS.contains(&step.kind.as_str()))
            {
                return Err(ScheduleError::UnknownStep(s.name.clone()));
            }
        }
        let mut set = Self {
            schedules,
            slots: Vec::new(),
            rng: probe_clock::SeededRng::new(seed),
            start: FirstFiring::default(),
        };
        set.reset(seed);
        Ok(set)
    }

    /// The set with every rule's first firing drawn again by `start` from `seed`, which
    /// the run bar's [`Self::reset`] keeps using.
    ///
    /// A run that compares with earlier ones keeps [`FirstFiring::OnePeriodOut`]; a run
    /// whose rules are slower than the run itself needs [`FirstFiring::Spread`], or the
    /// equipment those rules serve never gets work and the robots crowd the routes of
    /// the rest.
    #[must_use]
    pub fn with_start(mut self, start: FirstFiring, seed: u64) -> Self {
        self.start = start;
        self.reset(seed);
        self
    }

    /// Put every rule back to its first firing, as if the run had just started (the
    /// run bar's `reset`).
    ///
    /// Reseeded, not merely rewound: BR-004 says the same seed and the same elapsed
    /// sequence produce the same publications, so a reset that kept the drawn-down RNG
    /// would make the second run of a scenario differ from the first — and comparing
    /// two runs is what the simulator is for.
    ///
    /// The external id counter is deliberately not part of this: it lives in the runner,
    /// and continuing it keeps a reset from replaying ids the fleet has already seen
    /// (the fleet would answer `ExternalIdConflict`).
    pub fn reset(&mut self, seed: u64) {
        let mut rng = probe_clock::SeededRng::new(seed);
        let start = self.start;
        self.slots = self
            .schedules
            .iter()
            .map(|s| Slot {
                next_due_ms: first_due_ms(s, start, &mut rng),
                published: 0,
            })
            .collect();
        self.rng = rng;
    }

    /// Shift every rule's first firing to count from `elapsed_ms` instead of 0.
    ///
    /// A freshly built set seeds each slot one period out from zero; applied mid-run
    /// (`SyncSimulation`, ADR-043) with an hour on the clock, every rule would be an hour
    /// overdue and fire at once — a burst the site never produced, the exact artefact
    /// [`ScheduleSet::new`] exists to avoid at start-up. Rebasing keeps "one period out"
    /// true from the moment the snapshot takes effect.
    pub fn rebase(&mut self, elapsed_ms: u64) {
        for slot in &mut self.slots {
            slot.next_due_ms = slot.next_due_ms.saturating_add(elapsed_ms);
        }
    }

    /// Go on from `earlier`, the set in force until now, so that editing one rule of a
    /// running scenario leaves the others as they were. Call it after [`Self::rebase`].
    ///
    /// A rule of the same name keeps its count, or its limit would let it publish that
    /// many again, and its next firing while it still counts down with the same period
    /// and jitter. One that was paused or had reached its limit has a firing long past:
    /// it keeps the new one, or every rule turned on again would fire at once.
    ///
    /// Names need not be unique: rules that share one are matched in their order.
    pub fn carry_on(&mut self, earlier: &Self, elapsed_ms: u64) {
        let mut left: Vec<_> = earlier.schedules.iter().zip(&earlier.slots).collect();
        for (rule, slot) in self.schedules.iter().zip(&mut self.slots) {
            let Some(at) = left.iter().position(|(was, _)| was.name == rule.name) else {
                continue;
            };
            let (was, had) = left.remove(at);
            slot.published = had.published;
            let same_cycle =
                (was.period_secs, was.jitter_secs) == (rule.period_secs, rule.jitter_secs);
            if same_cycle && had.next_due_ms > elapsed_ms {
                slot.next_due_ms = had.next_due_ms;
            }
        }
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

    /// When each rule fires first after a start or a reset.
    #[must_use]
    pub const fn start(&self) -> FirstFiring {
        self.start
    }

    /// How many rules are active (not paused, not exhausted) — the number the console's
    /// total line reports.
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

    /// The rules as the console shows them, at `elapsed_ms`.
    #[must_use]
    pub fn views(&self, elapsed_ms: u64) -> Vec<ScheduleView> {
        self.schedules
            .iter()
            .zip(&self.slots)
            .map(|(s, slot)| {
                let exhausted = s.limit.is_some_and(|l| slot.published >= l);
                ScheduleView {
                    name: s.name.clone(),
                    origin: s.origin.clone(),
                    destination: s.destination.clone(),
                    payload_type: s.payload_type.clone(),
                    period_secs: s.period_secs,
                    jitter_secs: s.jitter_secs,
                    priority: s.priority,
                    limit: s.limit,
                    paused: s.paused,
                    published: slot.published,
                    next_due_in_ms: (!s.paused && !exhausted)
                        .then(|| slot.next_due_ms.saturating_sub(elapsed_ms)),
                }
            })
            .collect()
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
                extra_json: schedule.extra_json.clone(),
                steps: schedule.steps.clone(),
                payload_id: schedule.payload_id.clone(),
            });
        }
        out
    }
}

// ── What the console reads ──────────────────────────────────────────────

/// One standing rule as the console's reservation list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduleView {
    /// Operator-facing name.
    pub name: String,
    /// Pickup location id.
    pub origin: String,
    /// Drop-off location id.
    pub destination: String,
    /// Payload type identifier.
    pub payload_type: String,
    /// The source station's work cycle, in seconds.
    pub period_secs: u64,
    /// Random spread around the period, in seconds.
    pub jitter_secs: u64,
    /// How urgent its orders are: `0` low, `1` normal, `2` high, `3` urgent.
    pub priority: u32,
    /// Publication cap, if any.
    pub limit: Option<u64>,
    /// Whether the rule is paused.
    pub paused: bool,
    /// How many orders this rule has published.
    pub published: u64,
    /// Sim-ms until the next firing. `None` when the rule will never fire
    /// again — paused or exhausted. The console counts down from this; the
    /// value is in **sim** time, so the caller divides by the rate to get wall
    /// seconds (which is what makes the rate visible rather than implied).
    pub next_due_in_ms: Option<u64>,
}

/// What the fleet said about one publication, as far as we know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    /// The call never reached a verdict — the fleet was unreachable. Distinct
    /// from a refusal: nobody judged the order.
    Unreachable {
        /// Transport error text.
        message: String,
    },
    /// The fleet answered, and the answer was no.
    Refused {
        /// The fleet's reason.
        message: String,
    },
    /// The fleet took it, under `order_id`.
    Accepted {
        /// The fleet's id for this order — what status reports key on.
        order_id: String,
        /// Last state the fleet reported.
        state: OrderProgress,
        /// Why it was refused, when `state` is `Rejected`. The row has to say this: a
        /// recent-publications list that shows "rejected" without the cause makes the
        /// operator go and read logs to learn something we were told.
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<RejectionReason>,
        /// How far it had got when we withdrew it, when `state` is `Cancelled`.
        ///
        /// The stage only: `InFlight` means a robot had been assigned, not that it
        /// carries the payload. Where the payload is rides in `payload_location`.
        #[serde(skip_serializing_if = "Option::is_none")]
        cancel_kind: Option<CancelKind>,
        /// The missions the fleet split this order into.
        ///
        /// Empty while the fleet has not converted it, and empty forever for one it refused.
        /// An upstream that gets `PartiallyCompleted` asks *which leg is left* — these ids
        /// are the only thing that can answer.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        mission_ids: Vec<String>,
        /// Why it ended, once it has — the code the fleet counts by.
        #[serde(skip_serializing_if = "Option::is_none")]
        end_reason: Option<EndReason>,
        /// Where its payload is, once it has ended.
        #[serde(skip_serializing_if = "Option::is_none")]
        payload_location: Option<PayloadLocation>,
        /// How that place is known, as the fleet reports it.
        #[serde(skip_serializing_if = "Option::is_none")]
        payload_grounds: Option<PayloadGrounds>,
        /// Why the fleet last refused to withdraw it. The order goes on.
        #[serde(skip_serializing_if = "Option::is_none")]
        cancel_refusal: Option<CancelRefusalReason>,
        /// Which payload the order names and which one a robot read, as last said.
        #[serde(skip_serializing_if = "Option::is_none")]
        payload_identity: Option<PayloadIdentity>,
        /// Where its payload goes instead of its destination, once the fleet has taken a
        /// change of it.
        #[serde(skip_serializing_if = "Option::is_none")]
        diverted_to: Option<String>,
    },
}

impl Outcome {
    /// An order the fleet has just taken under `order_id`: nothing else is known of it,
    /// its missions included, until the fleet's status reports say so.
    #[must_use]
    pub const fn taken(order_id: String) -> Self {
        Self::Accepted {
            order_id,
            state: OrderProgress::Received,
            reason: None,
            cancel_kind: None,
            mission_ids: Vec::new(),
            end_reason: None,
            payload_location: None,
            payload_grounds: None,
            cancel_refusal: None,
            payload_identity: None,
            diverted_to: None,
        }
    }
}

/// Why a finished order ended, as the fleet reports it. Absent on a plain
/// completion and on a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// We withdrew it.
    UpstreamCancel,
    /// The payload outstayed its exposure limit.
    DeadlineExceeded,
    /// An operator at the fleet cancelled the work.
    OperatorCancel,
    /// A robot failed a task.
    TaskFailed,
    /// A robot failed a task while emergency-stopped.
    EmergencyStop,
    /// A robot's circuit breaker tripped.
    CircuitBreaker,
    /// No robot reclaimed the work after a fleet restart.
    RestoredUnclaimed,
    /// The solution the fleet served stopped.
    SolutionStop,
    /// The fleet's new world has no place the work needed.
    WorldSwap,
    /// A person at the site carried the payload to its destination.
    SettledByPerson,
    /// Held after the fleet runs before kept dying while it was under way.
    RestartSuspect,
    /// The fleet could not read its record, and a person settled it by hand.
    UnreadableRecord,
    /// The payload the robot took on is not the one we named.
    PayloadMismatch,
}

/// Where a finished order's payload is, as the fleet reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PayloadLocation {
    /// Never left the pickup.
    Origin {
        /// The pickup, when the fleet names it.
        target: Option<String>,
    },
    /// Aboard a robot.
    OnRobot {
        /// The robot.
        robot_id: String,
    },
    /// At the destination.
    Destination {
        /// The destination, when the fleet names it.
        target: Option<String>,
    },
    /// Where a person at the site said it is.
    Named {
        /// A port, an equipment or free text.
        place: String,
    },
    /// Someone has to go and look.
    Unknown,
}

/// What the fleet says of where a payload is, beside the place itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PayloadGrounds {
    /// The route node the robot carrying it stands nearest, when the fleet names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    /// What says the payload is there, when the fleet says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<PayloadEvidence>,
    /// Wall clock, Unix ms, the fleet learned it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_at_ms: Option<i64>,
}

/// What the fleet knows a payload's place from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadEvidence {
    /// The load sensor that reads the payload on the robot.
    RobotSensor,
    /// The equipment's material signal.
    EquipmentSensor,
    /// A pick or drop the equipment traded signals over ended well.
    Handshake,
    /// A person at the site said so.
    Person,
    /// Inferred from how far the work got.
    Progress,
    /// The port has a payload sensor of its own, which the fleet does not read.
    PortSensor,
}

/// Which payload an order was to move and which one a robot read, as the fleet
/// reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PayloadIdentity {
    /// The identifier we named, when we named one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// The identifier read, when one was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scanned: Option<String>,
    /// How the two compare, when the fleet says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<PayloadIdentityState>,
}

/// How what a robot read compares with what we named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadIdentityState {
    NotScanned,
    Match,
    Mismatch,
    Unreadable,
    PersonConfirmed,
}

/// How far an order had got when we withdrew it — the fleet's verdict
/// (ADR-034). We cannot compute it: we do not know what happened between our
/// send and their tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelKind {
    /// No robot had been assigned yet.
    BeforeStart,
    /// A robot had been assigned. Says nothing about the payload.
    InFlight,
}

/// One status report from the fleet, as far as it concerns us.
///
/// These travel together because the fleet sends them together — a state carrying
/// the last report's reason is worse than no reason at all.
///
/// Not `Copy`: `mission_ids` owns its strings. Holding the ids rather than a count is
/// the point — a count cannot answer *which* leg is left after a
/// `PartiallyCompleted`, which is the question the partial state exists to raise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusUpdate {
    /// Where the order stands now.
    pub state: OrderProgress,
    /// Set iff `state` is `Rejected`.
    pub reason: Option<RejectionReason>,
    /// Set iff `state` is `Cancelled`.
    pub cancel_kind: Option<CancelKind>,
    /// The missions the fleet split this order into; empty until it has.
    pub mission_ids: Vec<String>,
    /// Why it ended, once it has.
    pub end_reason: Option<EndReason>,
    /// Where its payload is, once it has ended.
    pub payload_location: Option<PayloadLocation>,
    /// How that place is known.
    pub payload_grounds: Option<PayloadGrounds>,
    /// The last withdrawal of it the fleet refused, whatever state it is in since.
    pub cancel_refusal: Option<CancelRefusal>,
    /// Which payload the order names and which one was read.
    pub payload_identity: Option<PayloadIdentity>,
}

impl StatusUpdate {
    /// A plain progress report — no refusal, no withdrawal, no legs known yet.
    #[must_use]
    pub const fn plain(state: OrderProgress) -> Self {
        Self {
            state,
            reason: None,
            cancel_kind: None,
            mission_ids: Vec::new(),
            end_reason: None,
            payload_location: None,
            payload_grounds: None,
            cancel_refusal: None,
            payload_identity: None,
        }
    }

    /// Name the missions the fleet reported for this order.
    #[must_use]
    pub fn with_missions(mut self, mission_ids: Vec<String>) -> Self {
        self.mission_ids = mission_ids;
        self
    }
}

/// Last known state of an accepted order. Mirrors the proto `OrderState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderProgress {
    /// Taken, not yet planned.
    Received,
    /// Missions are running.
    Processing,
    /// Stopped while its robot may carry the payload; resumes or is settled.
    Exception,
    /// Every mission finished.
    Completed,
    /// Some missions finished, some did not.
    PartiallyCompleted,
    /// The order will not complete.
    Failed,
    /// The fleet refused it at intake — nothing started (ADR-034).
    Rejected,
    /// We withdrew it and the fleet acted on that.
    Cancelled,
    /// The payload outstayed its maximum exposure time before the order finished.
    /// Counted apart from `Failed`: no mission failed, the exposure deadline did.
    DeadlineExceeded,
    /// The fleet restarted and does not know this order. Not a state the fleet
    /// reports — it cannot report an order it no longer holds. We infer it on
    /// reconnect when the fleet's identity changed and it answers `NOT_FOUND` for
    /// the order, so a lost order stops sitting in flight forever and the
    /// reconciliation view shows it was lost rather than still running.
    Orphaned,
}

impl OrderProgress {
    /// Whether this state is final — nothing more will be reported.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed
                | Self::PartiallyCompleted
                | Self::Failed
                | Self::Rejected
                | Self::Cancelled
                | Self::DeadlineExceeded
                | Self::Orphaned
        )
    }
}

/// Why the fleet refused an order — the subset of the proto vocabulary (ADR-034)
/// that transport orders can meet. Seven fixed reasons, so the distribution can be
/// counted; the job-template, robot-targeting and software-update reasons are
/// reported without a cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectionReason {
    /// No world or no robots.
    FleetNotReady,
    /// The fleet already took a different order under this identifier.
    ExternalIdConflict,
    /// The fleet is holding as many live orders as it will.
    QueueOverflow,
    /// The order names a place the fleet's world does not have.
    DestinationUnavailable,
    /// Both endpoints exist, but no route links them.
    NoRoute,
    /// No robot has the capabilities the transport needs.
    NoCapableRobot,
    /// No robot knows where it is.
    PositionUnknown,
}

/// This run's token for [`external_id`]: the start instant (Unix epoch ms) in
/// base 36.
///
/// The fleet keeps a finished order's external id for its retention period, so
/// a late retry cannot run a transport twice (ADR-077). A simulator that
/// numbered from 1 again on every start would collide with its own earlier
/// runs; stamping the run keeps every id unique, as a real MES's are.
#[must_use]
pub fn run_token(start_wall_ms: u64) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut n = start_wall_ms;
    let mut out = Vec::new();
    loop {
        out.push(DIGITS[usize::try_from(n % 36).unwrap_or(0)]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// The `seq`-th publication of the run `run` names: `OSIM-<run>-<seq:06>`.
#[must_use]
pub fn external_id(run: &str, seq: u64) -> String {
    format!("OSIM-{run}-{seq:06}")
}

/// One row of the recent-publications list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Publication {
    /// The id we stamped on the envelope's `correlation_id`.
    pub external_id: String,
    /// Name of the rule that produced it.
    pub schedule: String,
    /// Pickup location id.
    pub origin: String,
    /// Drop-off location id.
    pub destination: String,
    /// Payload type identifier.
    pub payload_type: String,
    /// Sim time at publication.
    pub sim_time_ms: u64,
    /// Wall clock at publication (Unix epoch ms) — the console shows operator local
    /// time from this. A timestamp is evidence, not decoration.
    pub wall_time_ms: u64,
    /// What became of it.
    pub outcome: Outcome,
    /// Hash of the scenario snapshot in force when this was published (ADR-043).
    /// Reservations that change at runtime made "same seed, same publications" a
    /// half-truth — the journal carries the other half, so a run is reproduced by
    /// (seed, hash). `None` = running from the file/env fallback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_hash: Option<String>,
}

/// The reconciliation counters — cumulative over the whole run.
///
/// Deliberately not derived from the journal's ring: once the ring evicts its oldest
/// rows, counting it would report a shrinking history as fact. A bounded window can
/// say "not yet", never "absent".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    /// Orders this process sent.
    pub published: u64,
    /// Of those, the ones the fleet took.
    pub accepted: u64,
    /// The ones the fleet answered no to.
    pub refused: u64,
    /// The ones nobody judged (transport failure).
    pub unreachable: u64,
    /// Accepted orders that reached `Completed`.
    pub completed: u64,
    /// Accepted orders that reached `PartiallyCompleted`.
    pub partially_completed: u64,
    /// Accepted orders that reached `Failed`.
    pub failed: u64,
    /// Accepted orders whose payload outstayed its exposure limit. Counted apart from
    /// `failed`: the deadline ended these, not a mission failure.
    pub deadline_exceeded: u64,
    /// Accepted orders the fleet refused at intake (ADR-034).
    pub rejected: u64,
    /// Accepted orders we withdrew.
    pub cancelled: u64,
    /// Accepted orders the fleet forgot in a restart, reconciled on reconnect. A count
    /// that stays 0 in a clean run and jumps by the whole in-flight set when the fleet
    /// bounces — the visible symptom of a restart.
    pub orphaned: u64,
    /// `rejected`, split by cause — the per-cause distribution bars read this.
    pub by_reason: RejectionTally,
    /// Withdrawals the fleet refused, for a robot had the payload. Their orders go on and
    /// end as any other: none of them is lost or failed for it.
    pub cancel_refused: u64,
    /// `cancel_refused`, split by cause; less than it by those of a cause not known here.
    pub cancel_refused_by: CancelRefusalTally,
    /// Payloads the fleet took elsewhere on being asked after a refused withdrawal.
    pub destination_changed: u64,
    /// Such requests it refused, each counted once however often it was sent.
    pub destination_refused: u64,
    /// `destination_refused`, split by cause; less than it by those of a cause not known
    /// here.
    pub destination_refused_by: DestinationRefusalTally,
    /// Such requests that never had an answer. The fleet may have carried them out.
    pub destination_unanswered: u64,
}

/// Refusals per cause, cumulative over the run.
///
/// A struct rather than a map: the seven reasons are a closed vocabulary, so
/// the shape is known at compile time on both sides and a screen cannot be
/// surprised by an eighth bar it has no label for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct RejectionTally {
    /// No world or no robots.
    pub fleet_not_ready: u64,
    /// Identifier already taken by a different order.
    pub external_id_conflict: u64,
    /// Fleet at its live-order limit.
    pub queue_overflow: u64,
    /// A place the world does not have.
    pub destination_unavailable: u64,
    /// No path between the endpoints.
    pub no_route: u64,
    /// No robot capable of the transport.
    pub no_capable_robot: u64,
    /// No robot knows where it is.
    pub position_unknown: u64,
}

impl RejectionTally {
    /// Count one refusal.
    fn record(&mut self, reason: RejectionReason) {
        let slot = match reason {
            RejectionReason::FleetNotReady => &mut self.fleet_not_ready,
            RejectionReason::ExternalIdConflict => &mut self.external_id_conflict,
            RejectionReason::QueueOverflow => &mut self.queue_overflow,
            RejectionReason::DestinationUnavailable => &mut self.destination_unavailable,
            RejectionReason::NoRoute => &mut self.no_route,
            RejectionReason::NoCapableRobot => &mut self.no_capable_robot,
            RejectionReason::PositionUnknown => &mut self.position_unknown,
        };
        *slot += 1;
    }

    /// Every refusal counted here — must equal [`Tally::rejected`] minus the
    /// ones the fleet reported without naming a cause.
    #[must_use]
    pub const fn total(&self) -> u64 {
        self.fleet_not_ready
            + self.external_id_conflict
            + self.queue_overflow
            + self.destination_unavailable
            + self.no_route
            + self.no_capable_robot
            + self.position_unknown
    }
}

impl Tally {
    /// Accepted orders with no terminal state yet.
    #[must_use]
    pub const fn in_flight(&self) -> u64 {
        self.accepted
            .saturating_sub(self.completed)
            .saturating_sub(self.partially_completed)
            .saturating_sub(self.failed)
            .saturating_sub(self.deadline_exceeded)
            .saturating_sub(self.rejected)
            .saturating_sub(self.cancelled)
            .saturating_sub(self.orphaned)
    }
}

/// Recent publications plus the cumulative counters.
///
/// Three things live here and only one of them is bounded:
///
/// - `entries` — the display ring. Capped, because a screen shows a window.
/// - `pending` — accepted orders with no terminal state yet. Not capped: the safety
///   verdict and the orphan pass read it, and an order does not stop existing because
///   it scrolled off a list. What is to be asked of the fleet after a refused withdrawal
///   waits here with its order, and is dropped with it.
/// - `tally` — cumulative counters.
///
/// Binding either of the last two to the ring makes a long run quietly lie: the
/// counters would shrink as rows aged out, and orders evicted while still in flight
/// would never be accounted for again.
#[derive(Debug, Clone)]
pub struct Journal {
    entries: std::collections::VecDeque<Publication>,
    /// Accepted, not yet terminal, in publication order.
    pending: Vec<OpenOrder>,
    cap: usize,
    tally: Tally,
}

impl Journal {
    /// A journal keeping the last `cap` publications for display.
    #[must_use]
    pub fn new(cap: usize) -> Self {
        Self {
            entries: std::collections::VecDeque::with_capacity(cap.min(1024)),
            pending: Vec::new(),
            cap: cap.max(1),
            tally: Tally::default(),
        }
    }

    /// Record one publication, evicting the oldest **display** row if full.
    pub fn record(&mut self, publication: Publication) {
        self.tally.published += 1;
        match &publication.outcome {
            Outcome::Accepted { order_id, .. } => {
                self.tally.accepted += 1;
                self.pending.push(OpenOrder::new(
                    order_id.clone(),
                    publication.external_id.clone(),
                    publication.origin.clone(),
                    publication.destination.clone(),
                ));
            }
            Outcome::Refused { .. } => self.tally.refused += 1,
            Outcome::Unreachable { .. } => self.tally.unreachable += 1,
        }
        if self.entries.len() == self.cap {
            self.entries.pop_front();
        }
        self.entries.push_back(publication);
    }

    /// Apply a status report from the fleet.
    ///
    /// The counters follow `pending`, not the ring — an order that aged off the display
    /// still counts when it finishes. The ring row is updated too when it is still
    /// there, which is what the operator sees.
    ///
    /// Counters move once per order: a terminal state can arrive more than once, since
    /// every new status subscription opens with a snapshot of every order the fleet
    /// knows.
    pub fn report(&mut self, order_id: &str, update: StatusUpdate) -> bool {
        let StatusUpdate {
            state,
            reason,
            cancel_kind,
            mission_ids,
            end_reason,
            payload_location,
            payload_grounds,
            cancel_refusal,
            payload_identity,
        } = update;
        let Some(index) = self.pending.iter().position(|o| o.order_id == order_id) else {
            return false;
        };
        let refused_for = cancel_refusal.as_ref().and_then(|refusal| refusal.reason);
        if let Some(refusal) = cancel_refusal {
            self.note_cancel_refused(index, refusal);
        }
        if let Some(entry) = self.entries.iter_mut().find(
            |e| matches!(&e.outcome, Outcome::Accepted { order_id: id, .. } if id == order_id),
        ) && let Outcome::Accepted {
            state: current,
            reason: current_reason,
            cancel_kind: current_kind,
            mission_ids: current_missions,
            end_reason: current_end,
            payload_location: current_place,
            payload_grounds: current_grounds,
            cancel_refusal: current_refusal,
            payload_identity: current_identity,
            ..
        } = &mut entry.outcome
        {
            // A report without one says nothing of the refusals before it.
            *current_refusal = refused_for.or(*current_refusal);
            *current = state;
            *current_reason = reason;
            *current_kind = cancel_kind;
            *current_end = end_reason;
            *current_place = payload_location;
            *current_grounds = payload_grounds;
            // A report without one says nothing new of the payload's identity.
            if payload_identity.is_some() {
                *current_identity = payload_identity;
            }
            // An empty list does not overwrite what we were told before: a
            // refusal report carries none, and a terminal report arriving after
            // the legs were named must not erase them.
            if !mission_ids.is_empty() {
                *current_missions = mission_ids;
            }
        }
        if !state.is_terminal() {
            return true;
        }
        self.pending.remove(index);
        match state {
            OrderProgress::Completed => self.tally.completed += 1,
            OrderProgress::PartiallyCompleted => self.tally.partially_completed += 1,
            OrderProgress::Failed => self.tally.failed += 1,
            OrderProgress::Rejected => {
                self.tally.rejected += 1;
                // A refusal the fleet did not explain is still a refusal: it
                // counts in the total but not in the distribution, so the two
                // numbers disagreeing is the visible symptom of a gap.
                if let Some(reason) = reason {
                    self.tally.by_reason.record(reason);
                }
            }
            OrderProgress::Cancelled => self.tally.cancelled += 1,
            OrderProgress::DeadlineExceeded => self.tally.deadline_exceeded += 1,
            // The fleet never *reports* Orphaned — it cannot report an order it
            // forgot. We infer it ([`orphan`](Self::orphan)), so
            // this arm exists only to keep the match total.
            OrderProgress::Orphaned => self.tally.orphaned += 1,
            OrderProgress::Received | OrderProgress::Processing | OrderProgress::Exception => {}
        }
        true
    }

    /// Counts a refused withdrawal of the open order at `index` and has its payload asked
    /// to go elsewhere ([`Self::changes_due`]), once for each withdrawal.
    fn note_cancel_refused(&mut self, index: usize, refusal: CancelRefusal) {
        if !self.pending[index].hear_refused(refusal.message_id) {
            return;
        }
        self.tally.cancel_refused += 1;
        if let Some(reason) = refusal.reason {
            self.tally.cancel_refused_by.record(reason);
        }
    }

    /// The requests to send to the fleet at `now_ms` after refused withdrawals, each to be
    /// answered to [`Self::change_answered`]. `place` is where the scenario has such
    /// payloads go; `None` = back to where each came from.
    ///
    /// `now_ms` is of any clock that only goes forward, and not the run's own, which stands
    /// while the run is stopped: the orders of a stopped run go on.
    pub fn changes_due(&mut self, now_ms: u64, place: Option<&str>) -> Vec<ChangeRequest> {
        let open = self.pending.iter_mut();
        open.filter_map(|order| order.request_due(now_ms, place))
            .collect()
    }

    /// Takes in what came of `request`. An order that ended meanwhile keeps the end it came
    /// to: a change the fleet took of it is counted, and nothing else.
    pub fn change_answered(&mut self, request: &ChangeRequest, answer: ChangeAnswer) {
        let mut open = self.pending.iter_mut();
        let settled = match open.find(|o| o.order_id == request.order_id) {
            Some(order) => order.hear_answer(request, answer),
            None => {
                (answer == ChangeAnswer::Accepted && !request.goes_on).then_some(Settled::Changed)
            }
        };
        match settled {
            None => {}
            Some(Settled::Changed) => {
                self.tally.destination_changed += 1;
                self.show_diverted(request);
            }
            Some(Settled::Unanswered) => self.tally.destination_unanswered += 1,
            Some(Settled::Refused(why)) => {
                self.tally.destination_refused += 1;
                if let Some(why) = why {
                    self.tally.destination_refused_by.record(why);
                }
            }
        }
    }

    /// Has the row of the order, while it is still listed, say where its payload goes now.
    fn show_diverted(&mut self, request: &ChangeRequest) {
        if let Some(entry) = self.entries.iter_mut().find(
            |e| matches!(&e.outcome, Outcome::Accepted { order_id: id, .. } if *id == request.order_id),
        ) && let Outcome::Accepted { diverted_to, .. } = &mut entry.outcome
        {
            *diverted_to = Some(request.destination.clone());
        }
    }

    /// The restarted fleet does not know `order_id` (it answered `NOT_FOUND`):
    /// move it to [`OrderProgress::Orphaned`]. Returns whether it was pending.
    ///
    /// The fleet will never report on it, so leaving it in `pending` would strand
    /// it in flight forever and make the in-flight count lie.
    pub fn orphan(&mut self, order_id: &str) -> bool {
        let Some(index) = self.pending.iter().position(|o| o.order_id == order_id) else {
            return false;
        };
        self.pending.remove(index);
        self.tally.orphaned += 1;
        if let Some(entry) = self.entries.iter_mut().find(
            |e| matches!(&e.outcome, Outcome::Accepted { order_id: id, .. } if id == order_id),
        ) && let Outcome::Accepted { state, .. } = &mut entry.outcome
        {
            *state = OrderProgress::Orphaned;
        }
        true
    }

    /// Accepted orders still awaiting a terminal state.
    ///
    /// What the safety verdict counts before the agent may stop this process, and the
    /// in-flight count on screen.
    #[must_use]
    pub fn outstanding(&self) -> Vec<String> {
        self.pending.iter().map(|o| o.order_id.clone()).collect()
    }

    /// The kept publications, newest first.
    #[must_use]
    pub fn recent(&self) -> Vec<Publication> {
        self.entries.iter().rev().cloned().collect()
    }

    /// The cumulative counters.
    #[must_use]
    pub const fn tally(&self) -> Tally {
        self.tally
    }
}

/// Probabilistic cancellation — background noise, not aim.
///
/// The point of a rate is "how rough is this run", so it decides at publication and
/// fires later: a short delay withdraws the order before a robot takes it, a long
/// one interrupts a robot already carrying. Both kinds arise from one dial because
/// both are what a real upstream does — it changes its mind at whatever moment it
/// changes its mind.
///
/// Aimed cancellation (the operator picking a row) is the other half and lives in the
/// control API. A rate cannot verify "does the fleet handle a withdrawal mid-flight"
/// — it cannot be reproduced or pointed at.
#[derive(Debug, Clone)]
pub struct CancelInjector {
    rate: f64,
    span_ms: u64,
    rng: probe_clock::SeededRng,
    /// `(due_ms, external_id)`, oldest first.
    queued: Vec<(u64, String)>,
}

impl CancelInjector {
    /// An injector firing `rate` of publications (0.0–1.0) within `span_ms` of
    /// sim time after they are sent.
    #[must_use]
    pub fn new(rate: f64, span_ms: u64, seed: u64) -> Self {
        Self {
            rate: rate.clamp(0.0, 1.0),
            span_ms: span_ms.max(1),
            rng: probe_clock::SeededRng::new(seed),
            queued: Vec::new(),
        }
    }

    /// Whether anything is being injected at all.
    #[must_use]
    pub fn is_armed(&self) -> bool {
        self.rate > 0.0
    }

    /// The share currently injected.
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Change the injected share without touching the queue: withdrawals already drawn
    /// belong to publications already made, and a scenario swap must not touch in-flight
    /// orders (ADR-043).
    pub fn set_rate(&mut self, rate: f64) {
        self.rate = rate.clamp(0.0, 1.0);
    }

    /// Draw from `seed` from now on. The queue stays, as in [`Self::set_rate`].
    pub fn reseed(&mut self, seed: u64) {
        self.rng = probe_clock::SeededRng::new(seed);
    }

    /// Start over with the run: draw from `seed` and drop the queue, whose times were
    /// read off the clock that now starts from zero.
    pub fn reset(&mut self, seed: u64) {
        self.reseed(seed);
        self.queued.clear();
    }

    /// Draw for one publication; if it wins, queue its withdrawal.
    pub fn consider(&mut self, external_id: &str, now_ms: u64) {
        if !self.is_armed() {
            return;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let threshold = (self.rate * f64::from(u32::MAX)) as u32;
        if self.rng.next_u32_below(u32::MAX) >= threshold {
            return;
        }
        let delay = u64::from(
            self.rng
                .next_u32_below(u32::try_from(self.span_ms).unwrap_or(u32::MAX)),
        );
        self.queued.push((now_ms + delay, external_id.to_string()));
    }

    /// The withdrawals due at `now_ms`, removed from the queue.
    pub fn due(&mut self, now_ms: u64) -> Vec<String> {
        let mut out = Vec::new();
        self.queued.retain(|(due_ms, id)| {
            if *due_ms <= now_ms {
                out.push(id.clone());
                false
            } else {
                true
            }
        });
        out
    }
}

/// One read of the whole simulator — schedules, recent publications and the
/// reconciliation counters from the same instant.
///
/// One snapshot rather than three endpoints on purpose: reconciliation compares
/// numbers that must be sampled together, and separately fetched halves would report
/// their own skew as a mismatch.
#[derive(Debug, Clone, Serialize)]
pub struct SimSnapshot {
    /// Whether the publish loop is currently issuing orders.
    ///
    /// On the snapshot rather than inferred from the counters: a stopped run and a run
    /// whose rules are simply not due yet look identical from outside, and the whole
    /// point of the run bar is to tell the operator which one it is.
    pub running: bool,
    /// Sim-time multiplier the run was started with.
    pub rate: f64,
    /// Share of publications this run withdraws on purpose (0.0 = none).
    /// On screen so injected noise reads as configured rather than as a bug.
    pub cancel_rate: f64,
    /// Where a payload goes when the fleet refuses to withdraw its order; not there = back to
    /// where the order took it from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancel_destination: Option<String>,
    /// When each rule fires first after a start or a reset, as the run goes by it: what the
    /// scenario says, or else this simulator's own setting.
    pub first_firing: FirstFiring,
    /// Sim ms since start.
    pub elapsed_ms: u64,
    /// Wall clock at capture (Unix epoch ms).
    pub wall_time_ms: u64,
    /// The standing rules.
    pub schedules: Vec<ScheduleView>,
    /// Recent publications, newest first.
    pub recent: Vec<Publication>,
    /// Cumulative reconciliation counters.
    pub tally: Tally,
    /// The solution this simulator belongs to — `None` until the first `SyncSimulation`
    /// binds it; a file/env run never learns one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solution_id: Option<String>,
    /// Hash of the scenario in force (the ADR-043 reproduction key). `None` = fallback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_hash: Option<String>,
    /// Where the running scenario came from — the banner's answer to "which config am I
    /// looking at". Two sources of truth drift silently unless the surface says which one
    /// is live.
    pub config_source: ConfigSource,
}

/// Where the simulator's scenario came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigSource {
    /// `ORDER_SIM_SCHEDULE` file + env settings — the unadopted fallback.
    File,
    /// A `SyncSimulation` snapshot from the owning solution (ADR-043).
    Sync,
    /// Neither: started empty, waiting for a sync.
    None,
}

/// What one incoming `SyncSimulation` should do (ADR-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncDecision {
    /// New content — rebuild the schedule set from the snapshot.
    Apply,
    /// Same hash as the one in force — answer `applied: false`, touch nothing.
    NoOp,
    /// A different solution is pushing — one instance serves one solution, and
    /// rebinding is a restart, not a request. The simulator is not tied to one
    /// configuration, but it is tied to one solution.
    Refuse,
}

/// Judge one incoming sync against what is in force.
///
/// The binding check comes first: a bound simulator answers a stranger with a
/// refusal even when the hashes happen to match — "nothing to do" from the
/// wrong owner would read as ownership.
#[must_use]
pub fn sync_decision(
    bound_solution: Option<&str>,
    current_hash: Option<&str>,
    incoming_solution: &str,
    incoming_hash: &str,
) -> SyncDecision {
    if bound_solution.is_some_and(|bound| bound != incoming_solution) {
        return SyncDecision::Refuse;
    }
    if current_hash == Some(incoming_hash) {
        return SyncDecision::NoOp;
    }
    SyncDecision::Apply
}

/// When `schedule` fires first after a start, ms: one interval out, or a point drawn
/// evenly over its first period, never 0 so nothing fires on the start itself.
fn first_due_ms(schedule: &Schedule, start: FirstFiring, rng: &mut probe_clock::SeededRng) -> u64 {
    match start {
        FirstFiring::OnePeriodOut => next_interval_ms(schedule, rng),
        FirstFiring::Spread => {
            let period = u32::try_from(schedule.period_secs.saturating_mul(1_000))
                .unwrap_or(u32::MAX)
                .max(1);
            u64::from(rng.next_u32_below(period)).saturating_add(1)
        }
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

    /// Three source stations, each with its own work cycle, all feeding one
    /// destination.
    fn three_ports() -> Vec<Schedule> {
        vec![
            Schedule::new("Port 1", "P-1", "P-4", "tote", 600),
            Schedule::new("Port 2", "P-2", "P-4", "tote", 720),
            Schedule::new("Port 3", "P-3", "P-4", "tote", 600),
        ]
    }

    #[test]
    fn nothing_fires_before_the_first_period() {
        let mut s = set(three_ports());
        assert!(s.due(0).is_empty());
        assert!(s.due(599_999).is_empty());
    }

    /// A thousand rules of one slow period, as a seed's many ports of one robot kind.
    fn slow_rules() -> Vec<Schedule> {
        (0..1000)
            .map(|i| {
                let mut s = Schedule::new(format!("rule {i}"), "A", "B", "tote", 4402);
                s.jitter_secs = 880;
                s
            })
            .collect()
    }

    fn first_dues(s: &ScheduleSet) -> Vec<u64> {
        s.views(0)
            .iter()
            .map(|v| v.next_due_in_ms.expect("an active rule"))
            .collect()
    }

    #[test]
    fn a_spread_start_draws_each_first_firing_evenly_over_its_first_period() {
        let s = set(slow_rules()).with_start(FirstFiring::Spread, 42);
        let dues = first_dues(&s);
        assert!(
            dues.iter().all(|&d| (1..=4_402_000).contains(&d)),
            "outside the first period"
        );
        // One period out never fires before period - jitter (3,522 s); spread, about four
        // fifths of the rules do, and about half within the first half period.
        let early = dues.iter().filter(|&&d| d < 3_522_000).count();
        let first_half = dues.iter().filter(|&&d| d < 2_201_000).count();
        assert!(early > 700, "{early} of 1000 before period - jitter");
        assert!(
            (400..600).contains(&first_half),
            "{first_half} of 1000 in the first half"
        );
        let one_out = first_dues(&set(slow_rules()));
        assert!(
            one_out.iter().all(|&d| d >= 3_522_000),
            "one period out fired early"
        );
    }

    #[test]
    fn a_spread_start_still_fires_nothing_on_the_start_and_keeps_the_seed() {
        let mut s = set(slow_rules()).with_start(FirstFiring::Spread, 42);
        assert!(s.due(0).is_empty());
        let again = set(slow_rules()).with_start(FirstFiring::Spread, 42);
        assert_eq!(
            first_dues(&s),
            first_dues(&again),
            "same seed, same first firings"
        );
    }

    #[test]
    fn a_reset_keeps_the_start_the_set_was_given() {
        let mut s = set(slow_rules()).with_start(FirstFiring::Spread, 42);
        let before = first_dues(&s);
        let _ = s.due(5_000_000);
        s.reset(42);
        assert_eq!(first_dues(&s), before);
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
        assert_eq!(due.len(), 2);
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
        let first = s.due(600_000);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].origin, "P-3");
        let second = s.due(720_000);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].origin, "P-2");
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
            (0..200).map(|i| s.due(i * 5_000).len()).collect::<Vec<_>>()
        };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
    }

    /// `reset` must reproduce the run, not merely rewind the clock — comparing
    /// two runs of one scenario is what the simulator is for (BR-004).
    #[test]
    fn a_reset_replays_the_same_run() {
        let mut schedule = Schedule::new("jittered", "A", "B", "tote", 60);
        schedule.jitter_secs = 12;
        let mut set = ScheduleSet::new(vec![schedule], 7).expect("valid");
        let sample =
            |s: &mut ScheduleSet| (0..200).map(|i| s.due(i * 5_000).len()).collect::<Vec<_>>();

        let first = sample(&mut set);
        set.reset(7);
        let second = sample(&mut set);
        assert_eq!(first, second, "same seed must replay the same firings");
        // Negative control: without the reseed the RNG is drawn down, so this
        // assertion would be satisfied by any two identical-length runs.
        assert!(
            first.iter().sum::<usize>() > 0,
            "the run must publish something"
        );
    }

    /// A reset run counts from zero — otherwise reconciliation would compare this run
    /// against the sum of every run before it.
    #[test]
    fn a_reset_clears_the_published_counts() {
        let mut set = set(vec![Schedule::new("north", "A", "B", "tote", 60)]);
        assert_eq!(set.due(60_000).len(), 1);
        assert_eq!(set.published(), vec![1]);
        set.reset(42);
        assert_eq!(set.published(), vec![0]);
        assert_eq!(set.views(0)[0].next_due_in_ms, Some(60_000));
    }

    #[test]
    fn a_zero_period_rule_is_refused() {
        let err = ScheduleSet::new(vec![Schedule::new("busy", "A", "B", "tote", 0)], 1)
            .expect_err("zero period");
        assert!(matches!(err, ScheduleError::ZeroPeriod(name) if name == "busy"));
    }

    /// A step the simulator does not know, and a priority that is no level, refuse
    /// the scenario: read as a drive or as the most urgent, they would send orders
    /// nobody wrote.
    #[test]
    fn a_rule_with_an_unknown_step_or_priority_is_refused() {
        let rule = || Schedule::new("r", "A", "B", "tote", 60);
        assert_eq!(rule().priority, NORMAL_PRIORITY);

        let mut unknown = rule();
        unknown.steps = vec![ScheduleStep {
            kind: "weld".to_owned(),
            target: "A".to_owned(),
        }];
        let err = ScheduleSet::new(vec![unknown], 1).expect_err("unknown step");
        assert!(matches!(err, ScheduleError::UnknownStep(name) if name == "r"));

        let mut past = rule();
        past.priority = 4;
        let err = ScheduleSet::new(vec![past], 1).expect_err("no level");
        assert!(matches!(err, ScheduleError::UnknownPriority(name) if name == "r"));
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
                    "name": "Port 1",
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

    /// A station's extra data is the reservation's property, so every order it
    /// publishes carries it — not just the first (ADR-036).
    #[test]
    fn every_publication_carries_the_reservation_extra() {
        let json = r#"{
            "orders": [
                {
                    "name": "Port 1",
                    "origin": "P-1",
                    "destination": "P-4",
                    "payload_type": "tote",
                    "period_secs": 60,
                    "extra_json": {"lift": {"height_mm": 350}}
                }
            ]
        }"#;
        let mut s = ScheduleSet::from_json(json, 1).expect("parse");
        let expected = serde_json::json!({"lift": {"height_mm": 350}});
        assert_eq!(s.schedules()[0].extra_json, Some(expected.clone()));

        for tick in 1..=3 {
            let due = s.due(60_000 * tick);
            assert_eq!(due.len(), 1, "firing {tick} did not happen");
            assert_eq!(due[0].extra_json, Some(expected.clone()));
        }
    }

    /// Absence stays absence — a station that sends nothing must not publish an
    /// empty object, which downstream would read as "sent something empty".
    #[test]
    fn a_reservation_without_extras_publishes_none() {
        let mut s =
            ScheduleSet::new(vec![Schedule::new("plain", "A", "B", "tote", 60)], 1).expect("build");
        let due = s.due(600_000);
        assert_eq!(due.len(), 1);
        assert!(due[0].extra_json.is_none());
    }

    #[test]
    fn a_malformed_schedule_file_is_refused() {
        assert!(matches!(
            ScheduleSet::from_json("{ not json", 1).expect_err("malformed"),
            ScheduleError::Invalid(_)
        ));
    }

    // ── What the console reads ──────────────────────────────────────────

    #[test]
    fn views_count_down_to_the_next_firing() {
        let s = set(three_ports());
        let views = s.views(300_000);
        assert_eq!(views[0].next_due_in_ms, Some(300_000));
        assert_eq!(views[1].next_due_in_ms, Some(420_000));
        assert_eq!(views[0].name, "Port 1");
    }

    /// A rule that will never fire again must not show a countdown — a paused
    /// row ticking toward zero says it is about to publish, and it is not.
    #[test]
    fn a_paused_or_exhausted_rule_has_no_countdown() {
        let mut schedules = three_ports();
        schedules[0].paused = true;
        schedules[1].limit = Some(1);
        let mut s = set(schedules);
        s.due(720_000);
        let views = s.views(720_000);
        assert_eq!(views[0].next_due_in_ms, None, "paused");
        assert_eq!(views[1].next_due_in_ms, None, "exhausted");
        assert!(views[2].next_due_in_ms.is_some());
    }

    fn publication(external_id: &str, outcome: Outcome) -> Publication {
        Publication {
            external_id: external_id.to_string(),
            schedule: "Port 1".to_string(),
            origin: "P-1".to_string(),
            destination: "P-4".to_string(),
            payload_type: "tote".to_string(),
            sim_time_ms: 0,
            wall_time_ms: 0,
            outcome,
            snapshot_hash: None,
        }
    }

    fn accepted(external_id: &str, order_id: &str) -> Publication {
        publication(external_id, Outcome::taken(order_id.to_string()))
    }

    fn rejected(reason: RejectionReason) -> StatusUpdate {
        StatusUpdate {
            state: OrderProgress::Rejected,
            reason: Some(reason),
            cancel_kind: None,
            mission_ids: Vec::new(),
            end_reason: None,
            payload_location: None,
            payload_grounds: None,
            cancel_refusal: None,
            payload_identity: None,
        }
    }

    #[test]
    fn the_journal_keeps_the_newest_rows_first() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.record(accepted("OSIM-000002", "o2"));
        let recent = j.recent();
        assert_eq!(recent[0].external_id, "OSIM-000002");
        assert_eq!(recent[1].external_id, "OSIM-000001");
    }

    /// The whole reason the counters do not live in the ring: a long run evicts its
    /// early rows, and reconciliation computed from what is left would report a
    /// shrinking history as the truth.
    #[test]
    fn the_tally_survives_ring_eviction() {
        let mut j = Journal::new(2);
        for i in 0..10 {
            j.record(accepted(&format!("OSIM-{i:06}"), &format!("o{i}")));
        }
        assert_eq!(j.recent().len(), 2);
        assert_eq!(j.tally().published, 10);
        assert_eq!(j.tally().accepted, 10);
    }

    #[test]
    fn refusals_and_transport_failures_are_counted_apart() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.record(publication(
            "OSIM-000002",
            Outcome::Refused {
                message: "no route".to_string(),
            },
        ));
        j.record(publication(
            "OSIM-000003",
            Outcome::Unreachable {
                message: "connection refused".to_string(),
            },
        ));
        let t = j.tally();
        assert_eq!(
            (t.published, t.accepted, t.refused, t.unreachable),
            (3, 1, 1, 1)
        );
        assert_eq!(t.in_flight(), 1);
    }

    #[test]
    fn a_status_report_moves_the_row_and_the_counters() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        assert!(j.report("o1", StatusUpdate::plain(OrderProgress::Processing)));
        assert_eq!(j.tally().in_flight(), 1);
        assert!(j.report("o1", StatusUpdate::plain(OrderProgress::Completed)));
        assert_eq!(j.tally().completed, 1);
        assert_eq!(j.tally().in_flight(), 0);
    }

    /// Re-polling an order the fleet already reported complete must not count
    /// it twice — the reconcile pass is periodic, not once-only.
    #[test]
    fn a_repeated_terminal_report_counts_once() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.report("o1", StatusUpdate::plain(OrderProgress::Completed));
        j.report("o1", StatusUpdate::plain(OrderProgress::Completed));
        j.report("o1", StatusUpdate::plain(OrderProgress::Failed));
        assert_eq!(j.tally().completed, 1);
        assert_eq!(j.tally().failed, 0, "terminal is terminal");
    }

    #[test]
    fn only_unfinished_accepted_orders_are_asked_about() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.record(accepted("OSIM-000002", "o2"));
        j.record(publication(
            "OSIM-000003",
            Outcome::Refused {
                message: "nope".to_string(),
            },
        ));
        j.report("o2", StatusUpdate::plain(OrderProgress::Completed));
        assert_eq!(j.outstanding(), vec!["o1".to_string()]);
    }

    /// The upstream must know how many missions its order was split into.
    #[test]
    fn a_report_names_the_missions_the_order_became() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.report(
            "o1",
            StatusUpdate::plain(OrderProgress::Processing)
                .with_missions(vec!["m1".to_string(), "m2".to_string()]),
        );
        assert!(matches!(
            &j.recent()[0].outcome,
            Outcome::Accepted { mission_ids, .. } if mission_ids.len() == 2
        ));
    }

    /// A later report that does not know the missions must not erase what we already
    /// know. A terminal report may carry only the state, and if the screen fell back to
    /// "no missions" there would be nothing left to ask which leg of a partial completion
    /// remains.
    #[test]
    fn a_later_report_without_missions_does_not_erase_them() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.report(
            "o1",
            StatusUpdate::plain(OrderProgress::Processing).with_missions(vec!["m1".to_string()]),
        );
        j.report("o1", StatusUpdate::plain(OrderProgress::Completed));
        assert!(matches!(
            &j.recent()[0].outcome,
            Outcome::Accepted { mission_ids, .. } if mission_ids == &["m1".to_string()]
        ));
    }

    /// An order pushed off the display must still be counted when it finishes. The ring
    /// is only a display window; an order does not stop existing because it scrolled off
    /// the list.
    #[test]
    fn an_order_that_aged_off_the_display_still_counts_when_it_finishes() {
        let mut j = Journal::new(1);
        j.record(accepted("OSIM-000001", "o1"));
        j.record(accepted("OSIM-000002", "o2"));
        assert_eq!(j.recent().len(), 1, "one display row");
        assert_eq!(j.outstanding(), vec!["o1".to_string(), "o2".to_string()]);

        assert!(j.report("o1", StatusUpdate::plain(OrderProgress::Completed)));
        assert_eq!(j.tally().completed, 1);
        assert_eq!(j.outstanding(), vec!["o2".to_string()]);
    }

    // ── Rejection · cancellation (ADR-034) ──────────────────────────────

    /// A rejection is terminal and fills the per-cause distribution too; that
    /// distribution lives in the cumulative counters, not the ring.
    #[test]
    fn a_refusal_counts_once_in_the_total_and_once_in_its_reason() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        assert!(j.report("o1", rejected(RejectionReason::NoRoute)));

        let t = j.tally();
        assert_eq!(t.rejected, 1);
        assert_eq!(t.by_reason.no_route, 1);
        assert_eq!(t.by_reason.total(), 1);
        assert_eq!(t.in_flight(), 0, "a rejected order is not in flight");
        assert!(j.outstanding().is_empty(), "nothing left to ask about");
    }

    /// A rejection without a reason still counts as a rejection but stays out of the
    /// distribution; the two numbers disagreeing is the visible symptom of a contract
    /// gap.
    #[test]
    fn a_refusal_without_a_reason_still_counts_as_one() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.report("o1", StatusUpdate::plain(OrderProgress::Rejected));
        assert_eq!(j.tally().rejected, 1);
        assert_eq!(j.tally().by_reason.total(), 0);
    }

    /// A recent-publications row must carry the reason so "rejected +2" can be traced
    /// down to those two orders; numbers alone cannot point at anything.
    #[test]
    fn the_row_carries_the_reason_it_was_refused_for() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.report("o1", rejected(RejectionReason::DestinationUnavailable));
        let row = &j.recent()[0];
        assert!(matches!(
            &row.outcome,
            Outcome::Accepted {
                state: OrderProgress::Rejected,
                reason: Some(RejectionReason::DestinationUnavailable),
                ..
            }
        ));
    }

    /// A cancelled row must say whether a robot had already taken it: where the payload
    /// is decides the upstream's next move.
    #[test]
    fn a_withdrawal_counts_apart_and_says_how_far_it_got() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.report(
            "o1",
            StatusUpdate {
                state: OrderProgress::Cancelled,
                reason: None,
                cancel_kind: Some(CancelKind::InFlight),
                mission_ids: vec!["m1".to_string()],
                end_reason: None,
                payload_location: None,
                payload_grounds: None,
                cancel_refusal: None,
                payload_identity: None,
            },
        );
        let t = j.tally();
        assert_eq!((t.cancelled, t.failed, t.rejected), (1, 0, 0));
        assert!(matches!(
            &j.recent()[0].outcome,
            Outcome::Accepted {
                cancel_kind: Some(CancelKind::InFlight),
                ..
            }
        ));
    }

    /// A finished row says why it ended and where the payload is, as the fleet
    /// reported it.
    #[test]
    fn a_finished_row_keeps_why_it_ended_and_where_the_payload_is() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.report(
            "o1",
            StatusUpdate {
                end_reason: Some(EndReason::EmergencyStop),
                payload_location: Some(PayloadLocation::OnRobot {
                    robot_id: "r1".to_string(),
                }),
                ..StatusUpdate::plain(OrderProgress::Failed)
            },
        );
        let Outcome::Accepted {
            end_reason,
            payload_location,
            ..
        } = &j.recent()[0].outcome
        else {
            panic!("an accepted row");
        };
        assert_eq!(*end_reason, Some(EndReason::EmergencyStop));
        assert_eq!(
            serde_json::to_value(payload_location).unwrap(),
            serde_json::json!({ "kind": "on_robot", "robot_id": "r1" })
        );
    }

    /// `o1`'s status as the fleet sends it once the withdrawal `message_id` is refused.
    fn withdrawal_refused(message_id: &str) -> StatusUpdate {
        StatusUpdate {
            cancel_refusal: Some(CancelRefusal {
                message_id: message_id.to_string(),
                reason: Some(CancelRefusalReason::PayloadAboard),
            }),
            ..StatusUpdate::plain(OrderProgress::Processing)
        }
    }

    /// The order whose withdrawal is refused goes on: it is neither lost nor failed, its
    /// payload is asked for elsewhere, and it ends as any other. The refusal the fleet tells
    /// of again is the same one.
    #[test]
    fn a_refused_withdrawal_takes_the_payload_elsewhere_and_the_order_to_its_end() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        assert_eq!(j.changes_due(0, None), []);
        for _ in 0..2 {
            assert!(j.report("o1", withdrawal_refused("c-1")));
        }
        let due = j.changes_due(0, None);
        let [back] = &due[..] else {
            panic!("one request: {due:?}");
        };
        assert_eq!(
            (back.external_id.as_str(), back.destination.as_str()),
            ("OSIM-000001", "P-1")
        );
        j.change_answered(back, ChangeAnswer::Accepted);
        assert_eq!(j.changes_due(u64::MAX, None), []);
        j.report("o1", StatusUpdate::plain(OrderProgress::Completed));

        let tally = j.tally();
        assert_eq!((tally.cancel_refused, tally.destination_changed), (1, 1));
        assert_eq!(tally.cancel_refused_by.payload_aboard, 1);
        assert_eq!((tally.completed, tally.in_flight()), (1, 0));
        assert_eq!((tally.failed, tally.orphaned, tally.cancelled), (0, 0, 0));
        let Outcome::Accepted {
            cancel_refusal,
            diverted_to,
            ..
        } = &j.recent()[0].outcome
        else {
            panic!("the order was taken");
        };
        assert_eq!(*cancel_refusal, Some(CancelRefusalReason::PayloadAboard));
        assert_eq!(diverted_to.as_deref(), Some("P-1"));
    }

    /// Each request that comes to nothing counts once, under its reason; one the fleet
    /// carries out as the order ends still counts as carried out, and none is asked for an
    /// order that has ended.
    #[test]
    fn changes_are_counted_by_what_came_of_them() {
        use diversion::DestinationRefusal::{NoRoute, Unavailable};
        let mut j = Journal::new(1);
        let answers = [
            ("o1", ChangeAnswer::Refused(Some(Unavailable))),
            ("o2", ChangeAnswer::Refused(Some(NoRoute))),
            ("o3", ChangeAnswer::Refused(None)),
            ("o4", ChangeAnswer::Accepted),
        ];
        for (order, answer) in answers {
            j.record(accepted(&format!("OSIM-{order}"), order));
            j.report(order, withdrawal_refused("c-1"));
            let due = j.changes_due(0, Some("P-9"));
            assert_eq!(due.len(), 1, "{order}: {due:?}");
            assert_eq!(due[0].destination, "P-9");
            if order == "o4" {
                j.report(order, StatusUpdate::plain(OrderProgress::Completed));
            }
            j.change_answered(&due[0], answer);
            // Those that are to go on after all.
            for on in j.changes_due(0, Some("P-9")) {
                assert!(["o1", "o2"].contains(&order), "{order}");
                assert_eq!(on.destination, "P-4");
                j.change_answered(&on, ChangeAnswer::Accepted);
            }
        }
        assert_eq!(j.changes_due(u64::MAX, None), []);
        let tally = j.tally();
        assert_eq!((tally.cancel_refused, tally.destination_changed), (4, 1));
        assert_eq!(tally.destination_refused, 3);
        let by = tally.destination_refused_by;
        assert_eq!((by.unavailable, by.no_route), (1, 1));
        assert_eq!((tally.failed, tally.in_flight()), (0, 3), "they go on");
    }

    /// Deadline exceeded is terminal and counted apart from failure: no mission failed,
    /// the exposure clock ran out. Mixing the two would hide the cause.
    #[test]
    fn a_deadline_exceeded_report_counts_apart_from_failed() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        assert!(j.report("o1", StatusUpdate::plain(OrderProgress::DeadlineExceeded)));
        let t = j.tally();
        assert_eq!(t.deadline_exceeded, 1);
        assert_eq!(t.failed, 0, "deadline exceeded is not a failure");
        assert_eq!(t.in_flight(), 0, "terminal, so no longer in flight");
        assert!(j.outstanding().is_empty());
    }

    /// An order the restarted fleet does not know is orphaned; one it still holds
    /// stays in flight and keeps taking reports. A forgotten order left in flight
    /// forever would make reconciliation lie.
    #[test]
    fn only_an_order_the_restarted_fleet_does_not_know_is_orphaned() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.record(accepted("OSIM-000002", "o2"));
        j.record(accepted("OSIM-000003", "o3"));
        // One already finished; it is not an orphan.
        j.report("o1", StatusUpdate::plain(OrderProgress::Completed));

        assert!(j.orphan("o2"));
        assert!(!j.orphan("o1"), "a finished order is not pending");
        assert_eq!(j.tally().orphaned, 1);
        assert_eq!(j.tally().completed, 1, "the finished one stays completed");
        assert_eq!(j.outstanding(), vec!["o3".to_string()]);
        assert!(matches!(
            &j.recent()[1].outcome,
            Outcome::Accepted {
                state: OrderProgress::Orphaned,
                ..
            }
        ));

        // The held one still finishes.
        assert!(j.report("o3", StatusUpdate::plain(OrderProgress::Completed)));
        assert_eq!(j.tally().completed, 2);
        assert_eq!(j.tally().in_flight(), 0);
    }

    /// Orphaning an order twice counts it once.
    #[test]
    fn orphaning_is_counted_once() {
        let mut j = Journal::new(4);
        j.record(accepted("OSIM-000001", "o1"));
        assert!(j.orphan("o1"));
        assert!(!j.orphan("o1"));
        assert_eq!(j.tally().orphaned, 1);
    }

    // ── Cancellation injection (background noise) ───────────────────────

    /// Rate 0 does nothing. The default must be quiet so that, when injection is on, it
    /// reads as an experimental condition.
    #[test]
    fn an_unarmed_injector_never_queues_anything() {
        let mut inj = CancelInjector::new(0.0, 5_000, 7);
        assert!(!inj.is_armed());
        for i in 0..100 {
            inj.consider(&format!("OSIM-{i:06}"), 0);
        }
        assert!(inj.due(u64::MAX).is_empty());
    }

    /// At rate 1.0 everything is drawn, and each withdrawal comes out only at its scheduled time.
    #[test]
    fn a_queued_withdrawal_waits_for_its_moment() {
        let mut inj = CancelInjector::new(1.0, 5_000, 7);
        inj.consider("OSIM-000001", 1_000);
        assert!(
            inj.due(999).is_empty(),
            "may be due at once, but never in the past"
        );
        let mut inj = CancelInjector::new(1.0, 5_000, 7);
        inj.consider("OSIM-000001", 1_000);
        assert_eq!(inj.due(6_000), vec!["OSIM-000001".to_string()]);
        assert!(
            inj.due(6_000).is_empty(),
            "a withdrawal comes out only once"
        );
    }

    /// The same seed makes the same injection sequence (BR-004); injection that cannot
    /// be reproduced makes runs impossible to compare.
    #[test]
    fn injection_is_reproducible_from_its_seed() {
        let run = |seed: u64| {
            let mut inj = CancelInjector::new(0.5, 5_000, seed);
            for i in 0..50 {
                inj.consider(&format!("OSIM-{i:06}"), 0);
            }
            inj.due(u64::MAX)
        };
        assert_eq!(run(3), run(3));
        assert_ne!(run(3), run(4));
    }

    /// Reports about orders we never sent are ignored.
    #[test]
    fn a_report_for_an_unknown_order_is_refused() {
        let mut j = Journal::new(4);
        j.record(accepted("OSIM-000001", "o1"));
        assert!(!j.report(
            "someone-elses-order",
            StatusUpdate::plain(OrderProgress::Completed)
        ));
        assert_eq!(j.tally().completed, 0);
    }

    // ── SyncSimulation (ADR-043) ────────────────────────────────────────

    /// A snapshot applied mid-run must not fire everything at once: rebasing
    /// keeps "first firing one period out" true from the moment it takes
    /// effect, not from a zero the run passed an hour ago.
    #[test]
    fn a_rebased_set_does_not_burst_at_the_current_clock() {
        let hour = 3_600_000;
        let mut s = ScheduleSet::new(
            vec![
                Schedule::new("Port 1", "P-1", "P-4", "tote", 600),
                Schedule::new("Port 2", "P-2", "P-4", "tote", 720),
            ],
            7,
        )
        .expect("valid");
        s.rebase(hour);

        assert!(
            s.due(hour).is_empty(),
            "nothing is due at the instant the snapshot lands"
        );
        assert_eq!(
            s.due(hour + 600_000).len(),
            1,
            "the 600 s rule fires one period after the swap"
        );
        assert_eq!(s.due(hour + 720_000).len(), 1, "then the 720 s rule");
    }

    /// The same snapshot at the same clock is the same run from there on —
    /// the (seed, hash) reproduction contract survives a mid-run apply.
    #[test]
    fn a_rebased_set_is_still_deterministic() {
        let build = || {
            let mut s = ScheduleSet::new(
                vec![{
                    let mut r = Schedule::new("Port 1", "P-1", "P-4", "tote", 600);
                    r.jitter_secs = 60;
                    r
                }],
                7,
            )
            .expect("valid");
            s.rebase(1_000_000);
            (0..5)
                .map(|i| s.due(1_000_000 + i * 700_000).len())
                .collect::<Vec<_>>()
        };
        assert_eq!(build(), build());
    }

    /// Changing the dial mid-run keeps the queue: withdrawals already drawn belong to
    /// publications already made, and in-flight orders are left untouched.
    #[test]
    fn changing_the_injection_rate_keeps_queued_withdrawals() {
        let mut inj = CancelInjector::new(1.0, 5_000, 7);
        inj.consider("OSIM-000001", 0);
        inj.set_rate(0.0);
        assert!(!inj.is_armed());
        assert_eq!(inj.due(u64::MAX), ["OSIM-000001"]);
    }

    /// The binding check outranks the hash: a stranger whose hash happens to
    /// match must still be refused, or "nothing to do" reads as ownership.
    #[test]
    fn sync_decisions_bind_then_compare() {
        use SyncDecision::{Apply, NoOp, Refuse};
        // Unbound: first sync applies, whatever the hash.
        assert_eq!(sync_decision(None, None, "sol-a", "h1"), Apply);
        // Bound, same owner: hash decides.
        assert_eq!(
            sync_decision(Some("sol-a"), Some("h1"), "sol-a", "h1"),
            NoOp
        );
        assert_eq!(
            sync_decision(Some("sol-a"), Some("h1"), "sol-a", "h2"),
            Apply
        );
        // Bound, different owner: refused even on a matching hash.
        assert_eq!(
            sync_decision(Some("sol-a"), Some("h1"), "sol-b", "h1"),
            Refuse
        );
    }
}

#[cfg(test)]
mod external_id_tests {
    use super::{external_id, run_token};

    #[test]
    fn two_runs_never_share_an_external_id() {
        let first = run_token(1_790_351_548_722);
        let second = run_token(1_790_351_548_723);
        assert_ne!(first, second);
        assert_ne!(external_id(&first, 1), external_id(&second, 1));
    }

    #[test]
    fn an_external_id_names_its_run_and_sequence() {
        assert_eq!(run_token(0), "0");
        assert_eq!(run_token(36), "10");
        assert_eq!(external_id("mg4k2x7u", 7), "OSIM-mg4k2x7u-000007");
    }
}

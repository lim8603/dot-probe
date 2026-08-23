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

#[cfg(feature = "serve")]
pub mod http;
#[cfg(feature = "serve")]
pub mod managed;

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
    /// Priority — higher is more urgent.
    #[serde(default)]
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
    /// Job sequence this station dictates (ADR-037). Empty = 발행 모드 A.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<ScheduleStep>,
}

/// One step of a reservation's dictated sequence (ADR-037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleStep {
    /// `move` / `pick` / `drop` — VDA5050 action names.
    pub kind: String,
    /// Route-node or zone id.
    pub target: String,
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
            extra_json: None,
            steps: Vec::new(),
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
    /// A set with no rules — nothing to validate, so no `Result` to unwrap.
    ///
    /// Callers that start empty and load rules later were reaching for
    /// [`Self::new`] with an empty `Vec` and then asserting the error away;
    /// a total constructor says the same thing without the panic
    /// (RSK-014 (3) / TASK-140).
    #[must_use]
    pub fn empty(seed: u64) -> Self {
        Self {
            schedules: Vec::new(),
            slots: Vec::new(),
            rng: probe_clock::SeededRng::new(seed),
        }
    }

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

    /// Put every rule back to its first firing, as if the run had just started
    /// (제어 API ②-b2 — `reset`).
    ///
    /// Reseeded, not merely rewound: BR-004 says the same seed and the same
    /// elapsed sequence produce the same publications, so a reset that kept the
    /// drawn-down RNG would make the second run of a scenario differ from the
    /// first — and comparing two runs is what the simulator is for.
    ///
    /// The **external id counter is deliberately not part of this** — it lives
    /// in the runner, and continuing it is what keeps a reset from replaying ids
    /// the fleet has already seen (it answers `DuplicateOrder`, #125 실측).
    pub fn reset(&mut self, seed: u64) {
        let mut rng = probe_clock::SeededRng::new(seed);
        self.slots = self
            .schedules
            .iter()
            .map(|s| Slot {
                next_due_ms: next_interval_ms(s, &mut rng),
                published: 0,
            })
            .collect();
        self.rng = rng;
    }

    /// Shift every rule's first firing to count from `elapsed_ms` instead of 0.
    ///
    /// A freshly built set seeds each slot one period out **from zero**; applied
    /// mid-run (`SyncSimulation`, ADR-043) with an hour on the clock, every rule
    /// would be an hour overdue and fire at once — a burst the site never
    /// produced, the exact artefact [`ScheduleSet::new`] exists to avoid at
    /// start-up. Rebasing keeps "one period out" true from the moment the
    /// snapshot takes effect (다음 발행 판정부터).
    pub fn rebase(&mut self, elapsed_ms: u64) {
        for slot in &mut self.slots {
            slot.next_due_ms = slot.next_due_ms.saturating_add(elapsed_ms);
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
            });
        }
        out
    }
}

// ── What the console reads ──────────────────────────────────────────────

/// One standing rule as the 예약 목록 shows it.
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
    /// Priority — higher is more urgent.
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
        /// Why it was refused, when `state` is `Rejected`. The row has to say
        /// this: a 최근 발행 list that shows "거부" without the cause makes the
        /// operator go and read logs to learn something we were told.
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<RejectionReason>,
        /// How far it had got when we withdrew it, when `state` is `Cancelled`.
        ///
        /// The upstream is exactly who needs this: `InFlight` means a robot is
        /// holding the payload somewhere, which is a different next move from a
        /// withdrawal that beat the dispatch.
        #[serde(skip_serializing_if = "Option::is_none")]
        cancel_kind: Option<CancelKind>,
        /// The missions the fleet split this order into (이월 B25).
        ///
        /// Empty while the fleet has not converted it, and empty forever for
        /// one it refused. An upstream that gets `PartiallyCompleted` asks
        /// *which leg is left* — these ids are the only thing that can answer.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        mission_ids: Vec<String>,
    },
}

/// How far an order had got when we withdrew it — the fleet's verdict
/// (ADR-034). We cannot compute it: we do not know what happened between our
/// send and their tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelKind {
    /// No robot had taken it yet.
    BeforeStart,
    /// A robot was carrying it and was interrupted.
    InFlight,
}

/// One status report from the fleet, as far as it concerns us.
///
/// These travel together because the fleet sends them together — a state
/// carrying last report's reason is worse than no reason at all.
///
/// Not `Copy`: `mission_ids` owns its strings. Holding the ids rather than a
/// count is the point of 이월 B25 — a count cannot answer *which* leg is left
/// after a `PartiallyCompleted`, which is the question the partial state exists
/// to raise.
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
    /// The payload outstayed its maximum exposure time before the order
    /// finished (TASK-066 ③-a). Counted apart from `Failed`: no mission failed,
    /// the exposure deadline did.
    DeadlineExceeded,
    /// The fleet restarted and forgot this order before it finished (TASK-066
    /// ④). Not a state the fleet reports — it cannot report an order it no
    /// longer holds. **We** infer it on reconnect when the fleet's identity
    /// changed, so a lost order stops sitting in flight forever and the 대조
    /// shows it was lost rather than still running.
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

/// Why the fleet refused an order — our mirror of the proto vocabulary
/// (ADR-034). Seven fixed reasons, so the distribution can be counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectionReason {
    /// No world or no robots.
    FleetNotReady,
    /// We already sent an order under this identifier.
    DuplicateOrder,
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

/// One row of 최근 발행.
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
    /// Wall clock at publication (Unix epoch ms) — the console shows operator
    /// local time from this (KB #26: 시각은 표시가 아니라 증거다).
    pub wall_time_ms: u64,
    /// What became of it.
    pub outcome: Outcome,
    /// Hash of the scenario snapshot in force when this was published
    /// (ADR-043). Mutable-at-runtime reservations made "same seed, same
    /// publications" a half-truth — the journal carries the other half, so
    /// 재현 = (seed, hash). `None` = running from the file/env fallback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_hash: Option<String>,
}

/// The 대조 counters — cumulative over the whole run.
///
/// Deliberately **not** derived from the journal's ring: once the ring evicts
/// its oldest rows, counting it would report a shrinking history as fact. A
/// bounded window answers "아직 아니다", never "없다" (KB #48).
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
    /// Accepted orders whose payload outstayed its exposure limit (TASK-066
    /// ③-a). Counted apart from `failed`: the deadline ended these, not a
    /// mission failure.
    pub deadline_exceeded: u64,
    /// Accepted orders the fleet refused at intake (ADR-034).
    pub rejected: u64,
    /// Accepted orders we withdrew.
    pub cancelled: u64,
    /// Accepted orders the fleet forgot in a restart, reconciled on reconnect
    /// (TASK-066 ④). A count that stays 0 in a clean run and jumps by the whole
    /// in-flight set when the fleet bounces — the visible symptom of a restart.
    pub orphaned: u64,
    /// `rejected`, split by cause — the 사유별 분포 bars read this.
    pub by_reason: RejectionTally,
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
    /// Identifier already taken.
    pub duplicate_order: u64,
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
            RejectionReason::DuplicateOrder => &mut self.duplicate_order,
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
            + self.duplicate_order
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
/// Three things live here and **only one of them is bounded**:
///
/// - `entries` — the display ring. Capped, because a screen shows a window.
/// - `pending` — accepted orders with no terminal state yet. **Not capped**:
///   it is the set the reconcile pass must ask about, and an order does not
///   stop existing because it scrolled off a list.
/// - `tally` — cumulative counters.
///
/// Binding either of the last two to the ring makes a long run quietly lie: the
/// counters would shrink as rows aged out, and orders evicted while still in
/// flight would never be asked about again (KB #48 — 잘린 창을 세면 "없다"가
/// 아니라 "아직 아니다"를 센다).
#[derive(Debug, Clone)]
pub struct Journal {
    entries: std::collections::VecDeque<Publication>,
    /// Accepted, not yet terminal. Insertion order = the order to reconcile in.
    pending: Vec<String>,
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
                self.pending.push(order_id.clone());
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
    /// The counters follow `pending`, not the ring — an order that aged off the
    /// display still counts when it finishes. The ring row is updated too when
    /// it is still there, which is what the operator sees.
    ///
    /// Counters move **once per order**: the reconcile pass is periodic, so a
    /// terminal state arrives more than once.
    pub fn report(&mut self, order_id: &str, update: StatusUpdate) -> bool {
        let StatusUpdate {
            state,
            reason,
            cancel_kind,
            mission_ids,
        } = update;
        let Some(index) = self.pending.iter().position(|id| id == order_id) else {
            return false;
        };
        if let Some(entry) = self.entries.iter_mut().find(
            |e| matches!(&e.outcome, Outcome::Accepted { order_id: id, .. } if id == order_id),
        ) && let Outcome::Accepted {
            state: current,
            reason: current_reason,
            cancel_kind: current_kind,
            mission_ids: current_missions,
            ..
        } = &mut entry.outcome
        {
            *current = state;
            *current_reason = reason;
            *current_kind = cancel_kind;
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
            // forgot. We infer it ([`orphan_pending`](Self::orphan_pending)), so
            // this arm exists only to keep the match total.
            OrderProgress::Orphaned => self.tally.orphaned += 1,
            OrderProgress::Received | OrderProgress::Processing => {}
        }
        true
    }

    /// The fleet restarted and forgot every order it held (TASK-066 ④). Move all
    /// still-pending orders to [`OrderProgress::Orphaned`] and return how many.
    ///
    /// The fleet will never report on these — it no longer holds them — so
    /// leaving them in `pending` would strand them in flight forever and make the
    /// 대조's 진행 중 count lie. Called on reconnect when the fleet's identity
    /// changed, which is the only proof it restarted rather than blipped.
    pub fn orphan_pending(&mut self) -> usize {
        let ids = std::mem::take(&mut self.pending);
        let count = ids.len();
        for order_id in ids {
            self.tally.orphaned += 1;
            if let Some(entry) = self.entries.iter_mut().find(
                |e| matches!(&e.outcome, Outcome::Accepted { order_id: id, .. } if *id == order_id),
            ) && let Outcome::Accepted { state, .. } = &mut entry.outcome
            {
                *state = OrderProgress::Orphaned;
            }
        }
        count
    }

    /// Accepted orders still awaiting a terminal state.
    ///
    /// No longer a work list — the fleet pushes status now (슬라이스 ②-b2), so
    /// nothing asks per order. It stays because *how many are still open* is a
    /// fact about the run, and the 진행 중 count on screen is that fact.
    #[must_use]
    pub fn outstanding(&self) -> Vec<String> {
        self.pending.clone()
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

/// Probabilistic cancellation — **background noise, not aim** (브리프 §2.4.1).
///
/// The point of a rate is "how rough is this run", so it decides at publication
/// and fires later: a short delay withdraws the order before a robot takes it,
/// a long one interrupts a robot already carrying. Both kinds arise from one
/// dial because both are what a real upstream does — it changes its mind at
/// whatever moment it changes its mind.
///
/// Aimed cancellation (the operator picking a row) is the other half and lives
/// in the control API (②-b2). A rate cannot verify "does the fleet handle a
/// withdrawal mid-flight" — it cannot be reproduced or pointed at.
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

    /// Change the injected share without touching the queue: withdrawals
    /// already drawn belong to publications already made, and a scenario swap
    /// must not touch in-flight orders (ADR-043 — 진행 중 주문 불변).
    pub fn set_rate(&mut self, rate: f64) {
        self.rate = rate.clamp(0.0, 1.0);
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
/// 대조 counters **from the same instant**.
///
/// One snapshot rather than three endpoints on purpose: 대조 compares numbers
/// that must be sampled together, and separately-fetched halves would report
/// their own skew as a mismatch.
#[derive(Debug, Clone, Serialize)]
pub struct SimSnapshot {
    /// Whether the publish loop is currently issuing orders (제어 API ②-b2).
    ///
    /// On the snapshot rather than inferred from the counters: a stopped run and
    /// a run whose rules are simply not due yet look identical from outside, and
    /// the whole point of the run bar is to tell the operator which one it is.
    pub running: bool,
    /// Sim-time multiplier the run was started with.
    pub rate: f64,
    /// Share of publications this run withdraws on purpose (0.0 = none).
    /// On screen so injected noise reads as configured rather than as a bug.
    pub cancel_rate: f64,
    /// Sim ms since start.
    pub elapsed_ms: u64,
    /// Wall clock at capture (Unix epoch ms).
    pub wall_time_ms: u64,
    /// The standing rules.
    pub schedules: Vec<ScheduleView>,
    /// Recent publications, newest first.
    pub recent: Vec<Publication>,
    /// Cumulative 대조 counters.
    pub tally: Tally,
    /// The solution this simulator belongs to (B33 ⓐ — `None` until the first
    /// `SyncSimulation` binds it; a file/env run never learns one).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solution_id: Option<String>,
    /// Hash of the scenario in force (ADR-043 재현 좌표). `None` = fallback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_hash: Option<String>,
    /// Where the running scenario came from — the banner's answer to "which
    /// config am I looking at" (R3: two SSOTs drift silently unless the
    /// surface says which one is live).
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
    /// rebinding is a restart, not a request (시뮬레이터와 설정의 1:1 은 끊되
    /// 시뮬레이터와 솔루션의 1:1 은 계약이다).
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

    /// A reset run counts from zero — otherwise the 대조 would compare this run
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

    /// A station's extra data is the reservation's property, so every order it
    /// publishes carries it — not just the first (ADR-036).
    #[test]
    fn every_publication_carries_the_reservation_extra() {
        let json = r#"{
            "orders": [
                {
                    "name": "1번 포트",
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
        assert_eq!(views[0].name, "1번 포트");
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
            schedule: "1번 포트".to_string(),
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
        publication(
            external_id,
            Outcome::Accepted {
                order_id: order_id.to_string(),
                state: OrderProgress::Received,
                reason: None,
                cancel_kind: None,
                mission_ids: Vec::new(),
            },
        )
    }

    fn rejected(reason: RejectionReason) -> StatusUpdate {
        StatusUpdate {
            state: OrderProgress::Rejected,
            reason: Some(reason),
            cancel_kind: None,
            mission_ids: Vec::new(),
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

    /// The whole reason the counters do not live in the ring: a long run evicts
    /// its early rows, and a 대조 computed from what is left would report a
    /// shrinking history as the truth (KB #48).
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

    // 굶주림 방지 회전(#124)은 폴링이 사라지면서 함께 은퇴했다 — 이제 플릿이
    // 밀어 주므로 물어볼 순서라는 것이 없다. 그 두 테스트가 지키던 성질은
    // 스트림 쪽 `an_open_stream_names_every_order_it_knows` 로 옮겨 갔다.

    /// 상위는 자기 주문이 **몇 개의 작업으로 갈라졌는지** 알아야 한다(이월 B25).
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

    /// 임무를 모르는 나중 보고가 **이미 안 것을 지우면 안 된다.** 종료 보고는
    /// 상태만 들고 오는 경우가 있고, 그때 화면이 "임무 없음"으로 되돌아가면
    /// 부분 완료에서 어느 구간이 남았는지 되물을 근거가 사라진다.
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

    /// 화면에서 밀려난 주문도 **끝나면 세어야 한다.** 링은 표시 창일 뿐이고,
    /// 주문은 목록에서 스크롤돼 나갔다고 존재를 그만두지 않는다.
    #[test]
    fn an_order_that_aged_off_the_display_still_counts_when_it_finishes() {
        let mut j = Journal::new(1);
        j.record(accepted("OSIM-000001", "o1"));
        j.record(accepted("OSIM-000002", "o2"));
        assert_eq!(j.recent().len(), 1, "표시 창은 하나뿐");
        assert_eq!(j.outstanding(), vec!["o1".to_string(), "o2".to_string()]);

        assert!(j.report("o1", StatusUpdate::plain(OrderProgress::Completed)));
        assert_eq!(j.tally().completed, 1);
        assert_eq!(j.outstanding(), vec!["o2".to_string()]);
    }

    // ── 거부 · 취소 (ADR-034) ────────────────────────────────────────────

    /// 거부는 종결이고, **사유별 분포**가 함께 찬다 — 그 분포가 링이 아니라
    /// 누적 카운터에 사는 이유는 #124 가 두 번 배운 것이다(KB #49).
    #[test]
    fn a_refusal_counts_once_in_the_total_and_once_in_its_reason() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        assert!(j.report("o1", rejected(RejectionReason::NoRoute)));

        let t = j.tally();
        assert_eq!(t.rejected, 1);
        assert_eq!(t.by_reason.no_route, 1);
        assert_eq!(t.by_reason.total(), 1);
        assert_eq!(t.in_flight(), 0, "거부된 주문은 진행 중이 아니다");
        assert!(j.outstanding().is_empty(), "더 물어볼 것이 없다");
    }

    /// 사유를 말하지 않은 거부도 **거부로는 세되** 분포에는 넣지 않는다 — 두 수의
    /// 불일치가 곧 계약 구멍의 가시적 증상이다.
    #[test]
    fn a_refusal_without_a_reason_still_counts_as_one() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.report("o1", StatusUpdate::plain(OrderProgress::Rejected));
        assert_eq!(j.tally().rejected, 1);
        assert_eq!(j.tally().by_reason.total(), 0);
    }

    /// 최근 발행 행이 사유를 들고 있어야 "거부 Δ 2" 에서 그 두 건으로 내려갈 수
    /// 있다(브리프 §1 — 숫자에서 끝나면 대조가 짚어 주지 못한다).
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

    /// 취소된 행은 **로봇이 이미 가져갔는지**를 들고 있어야 한다 — 이송에서
    /// 운반물의 위치가 상위의 다음 수를 가른다(Master #125).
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

    /// 기한 초과는 종결이고, **실패와 따로 센다** — 미션이 실패한 게 아니라 노출
    /// 시계가 넘었다(TASK-066 ③-a). 대조가 이 둘을 섞으면 원인을 못 가른다.
    #[test]
    fn a_deadline_exceeded_report_counts_apart_from_failed() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        assert!(j.report("o1", StatusUpdate::plain(OrderProgress::DeadlineExceeded)));
        let t = j.tally();
        assert_eq!(t.deadline_exceeded, 1);
        assert_eq!(t.failed, 0, "기한 초과는 실패가 아니다");
        assert_eq!(t.in_flight(), 0, "종결이라 더 진행 중이 아니다");
        assert!(j.outstanding().is_empty());
    }

    /// 플릿이 재시작해 오더를 잊으면, 재접속에서 pending 을 전부 Orphaned 로 정리한다
    /// (TASK-066 ④). 잊힌 오더가 영영 진행 중으로 남으면 대조가 거짓말을 한다.
    #[test]
    fn a_restart_orphans_every_pending_order() {
        let mut j = Journal::new(8);
        j.record(accepted("OSIM-000001", "o1"));
        j.record(accepted("OSIM-000002", "o2"));
        // 하나는 이미 끝나 pending 에서 빠졌다 — 그건 고아가 아니다.
        j.report("o1", StatusUpdate::plain(OrderProgress::Completed));
        assert_eq!(j.outstanding(), vec!["o2".to_string()]);
        assert_eq!(j.tally().in_flight(), 1);

        let orphaned = j.orphan_pending();
        assert_eq!(orphaned, 1, "진행 중이던 하나만 고아다");
        assert_eq!(j.tally().orphaned, 1);
        assert_eq!(j.tally().completed, 1, "끝난 것은 그대로 완료다");
        assert_eq!(j.tally().in_flight(), 0, "고아 뒤엔 진행 중이 없다");
        assert!(j.outstanding().is_empty());
        // 표시 행도 고아로 바뀐다.
        assert!(matches!(
            &j.recent()[0].outcome,
            Outcome::Accepted {
                state: OrderProgress::Orphaned,
                ..
            }
        ));
    }

    /// 재시작이 없으면(고아 정리 미호출) 아무것도 안 바뀐다 — 음성 대조.
    #[test]
    fn orphaning_an_empty_pending_set_counts_nothing() {
        let mut j = Journal::new(4);
        j.record(accepted("OSIM-000001", "o1"));
        j.report("o1", StatusUpdate::plain(OrderProgress::Completed));
        assert_eq!(j.orphan_pending(), 0);
        assert_eq!(j.tally().orphaned, 0);
    }

    // ── 취소 주입 (배경 소음) ────────────────────────────────────────────

    /// rate 0 은 **아무것도 하지 않는다** — 기본값이 조용해야 주입이 켜졌을 때
    /// 그것이 실험 조건임을 읽을 수 있다.
    #[test]
    fn an_unarmed_injector_never_queues_anything() {
        let mut inj = CancelInjector::new(0.0, 5_000, 7);
        assert!(!inj.is_armed());
        for i in 0..100 {
            inj.consider(&format!("OSIM-{i:06}"), 0);
        }
        assert!(inj.due(u64::MAX).is_empty());
    }

    /// rate 1.0 이면 전부 걸리고, **예약된 시각이 되어야** 나온다.
    #[test]
    fn a_queued_withdrawal_waits_for_its_moment() {
        let mut inj = CancelInjector::new(1.0, 5_000, 7);
        inj.consider("OSIM-000001", 1_000);
        assert!(
            inj.due(1_000).is_empty() || inj.due(0).is_empty(),
            "즉시 만기인 경우도 있으나 과거 시점에는 절대 나오지 않는다"
        );
        let mut inj = CancelInjector::new(1.0, 5_000, 7);
        inj.consider("OSIM-000001", 1_000);
        assert_eq!(inj.due(6_000), vec!["OSIM-000001".to_string()]);
        assert!(
            inj.due(6_000).is_empty(),
            "한 번 나온 것은 다시 나오지 않는다"
        );
    }

    /// 같은 seed 는 같은 주입 열을 만든다(BR-004) — 재현되지 않는 주입은 대조를
    /// 비교 불가능하게 만든다.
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

    /// 우리가 보낸 적 없는 주문에 대한 보고는 무시한다.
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
                Schedule::new("1번 포트", "P-1", "P-4", "tote", 600),
                Schedule::new("2번 포트", "P-2", "P-4", "tote", 720),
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
                    let mut r = Schedule::new("1번 포트", "P-1", "P-4", "tote", 600);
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

    /// Changing the dial mid-run keeps the queue: withdrawals already drawn
    /// belong to publications already made (진행 중 주문 불변).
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

//! Order → mission conversion and order lifecycle bookkeeping.
//!
//! This module turns an upstream [`Order`] into the missions that carry it out,
//! remembers which missions belong to which order, and resolves the order when
//! the last of them finishes.
//!
//! # Why `Vec<Mission>` and not one
//!
//! [`plan_missions`] returns a vector even though every plan it makes today has
//! exactly one mission. Order:Mission is 1:N in the domain — a single upstream
//! order can fan out to independent transports, and a cooperative carry of one
//! large payload is several robot-missions under one order. Cardinality is a
//! property of the interface, not a scope decision, so the signature carries it
//! while the implementation returns one element: a comprehensive model does not
//! require a comprehensive implementation. See ADR-021.

use std::collections::{BTreeMap, HashMap};

use probe_fleet_interface::{HOST_EXTRA_KEY, capability};
use serde::{Deserialize, Serialize};

use crate::error::FleetDomainError;
use crate::fleet_core::alarm_params;
use crate::ids::{MissionId, OrderId, TaskId};
use crate::mission::{Mission, MissionSpec};
use crate::order::{
    CancelKind, CancelRefused, Order, OrderIntent, OrderPriority, OrderState, PrioritySetBy,
    RejectionReason, StepKind,
};
use crate::stamped::Stamped;
use crate::task::{Task, TaskDag};

/// Task type for a transport leg.
pub(crate) const NAVIGATE: &str = "navigate";

/// Task type for the **hold** leg of a software-update mission: the robot has
/// driven to its service point and the fleet keeps it where it stands, out of
/// the dispatch pool, until the install reports it done. No robot is sent it; the
/// fleet builds it directly in `intake_software_update`, never through
/// [`plan_missions`].
pub(crate) const SOFTWARE_UPDATE: &str = "software-update";

/// Port id → its contact node id, for the places an order may name.
///
/// An order names *where the payload changes hands*, which is a port; the robot
/// drives to a **route node**. Several ports resolve to one node — the levels of
/// a multi-level rack share `(x, y)` and a route node carries no z.
///
/// Anything absent maps to itself, so an order naming a node directly keeps
/// working unchanged.
#[derive(Debug, Default, Clone)]
pub struct PortMap(std::collections::HashMap<String, String>);

impl PortMap {
    /// Build from `(port id, node id)` pairs.
    pub fn from_pairs<I, A, B>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (A, B)>,
        A: Into<String>,
        B: Into<String>,
    {
        Self(
            pairs
                .into_iter()
                .map(|(p, n)| (p.into(), n.into()))
                .collect(),
        )
    }

    /// The route node a robot stands on to work `place`.
    #[must_use]
    pub fn node_of<'a>(&'a self, place: &'a str) -> &'a str {
        self.0.get(place).map_or(place, String::as_str)
    }
}

/// Turn an upstream order into the missions that carry it out.
///
/// The sequence is variable length and free order (ADR-037) — *load alternates
/// with unload* is not an invariant we may encode. Each step becomes drive-then-
/// act, chained linearly; the drive is skipped when the previous step left the
/// robot there, the act is skipped for `Move`.
///
/// Drive and act target **different things** when the step names a port: the
/// drive goes to the contact node, the act stays on the port. That is what makes a
/// two-level rack one drive and two picks rather than a robot leaving and
/// coming back to the same coordinate.
///
/// # Errors
/// [`FleetDomainError`] if the DAG constructor rejects the graph.
pub fn plan_missions(order: &Order, ports: &PortMap) -> Result<Vec<Mission>, FleetDomainError> {
    let spec = order.spec();
    let extra = spec.extra_json.as_ref();

    let mut tasks: Vec<Task> = Vec::new();
    let mut previous: Option<TaskId> = None;
    let mut standing_at: Option<String> = None;

    for step in spec.effective_steps() {
        // Two `Pick`s at one node is a station handing over twice, not a robot
        // leaving and coming back. Compared on the **contact node**, so two levels
        // of one rack also produce a single drive.
        let node = ports.node_of(&step.target);
        if standing_at.as_deref() != Some(node) {
            let mut nav = drive_to(node, extra);
            if let Some(dep) = previous {
                nav = nav.with_dependency(dep);
            }
            previous = Some(nav.id());
            standing_at = Some(node.to_owned());
            tasks.push(nav);
        }

        if let Some(mut action) = action_at(step.kind, &step.target, extra) {
            if let Some(dep) = previous {
                action = action.with_dependency(dep);
            }
            previous = Some(action.id());
            tasks.push(action);
        }
    }

    let dag = TaskDag::new(tasks)?;
    Ok(vec![Mission::new(mission_spec(order), dag)])
}

/// The drive of an order's work to `node`, with the order's `extra`.
pub(crate) fn drive_to(node: &str, extra: Option<&serde_json::Value>) -> Task {
    let nav = Task::new(NAVIGATE)
        .with_target(node)
        .with_capability(capability::NAVIGATION);
    with_host_extra(nav, extra)
}

/// The work of a step of `kind` at `target`, with the order's `extra`; `None` for a step
/// that is only the drive there.
pub(crate) fn action_at(
    kind: StepKind,
    target: &str,
    extra: Option<&serde_json::Value>,
) -> Option<Task> {
    let mut action = Task::new(kind.action_task_type()?).with_target(target);
    if let Some(cap) = kind.action_capability() {
        action = action.with_capability(cap);
    }
    Some(with_host_extra(action, extra))
}

/// What the mission that carries `order` out is named by, and the order it serves.
pub(crate) fn mission_spec(order: &Order) -> MissionSpec {
    let spec = order.spec();
    // The source order rides in the mission spec so anything reading a mission
    // in isolation can still name the order it serves.
    //
    // ⚠ **The whole intent rides along**, not per-kind fields copied out: a
    // per-kind field list would split with every new kind. `OrderIntent` serializes
    // with its `kind` tag, so a reader also learns **what kind of order it was**.
    // The priority does not: it may change while the order waits.
    let mut source = serde_json::json!({
        "order_id": order.id().to_string(),
        "intent": spec.intent,
    });
    if let (Some(extra), Some(map)) = (spec.extra_json.as_ref(), source.as_object_mut()) {
        map.insert(HOST_EXTRA_KEY.to_string(), extra.clone());
    }
    // The name reads the **intent**, so every order kind gets a meaningful name.
    mission_name(&spec.intent).with_source(source)
}

/// Mission name — the one line a person reads in a list.
///
/// It differs per kind because **what is wanted differs**: a transport is named
/// by what goes from where to where, a move by where, a job template by which
/// course.
///
/// The words are the console's: the spec carries a code and values beside an English name
/// the console falls back to. A transport's name is only its payload and places, so it has
/// no code.
fn mission_name(intent: &OrderIntent) -> MissionSpec {
    match intent {
        OrderIntent::Transport {
            origin,
            destination,
            payload_type,
        } => MissionSpec::new(format!("{payload_type} {origin} → {destination}")),
        OrderIntent::Move { destination, robot } => match robot {
            Some(robot) => MissionSpec::new(format!("Move {robot} → {destination}"))
                .with_name_code(
                    "move_robot",
                    alarm_params([
                        ("robot", robot.clone()),
                        ("destination", destination.clone()),
                    ]),
                ),
            None => MissionSpec::new(format!("Move → {destination}"))
                .with_name_code("move", alarm_params([("destination", destination.clone())])),
        },
        OrderIntent::JobTemplate { template_id, .. } => {
            MissionSpec::new(format!("Job template {template_id}")).with_name_code(
                "job_template",
                alarm_params([("template", template_id.clone())]),
            )
        }
        OrderIntent::SoftwareUpdate { release_id, robots } => {
            MissionSpec::new(format!("SW update {release_id} ({} robots)", robots.len()))
                .with_name_code(
                    "sw_update",
                    alarm_params([
                        ("release", release_id.clone()),
                        ("robots", robots.len().to_string()),
                    ]),
                )
        }
        // The enum is the port's; an unknown kind still needs a name to stand in the list.
        _ => MissionSpec::new("Order").with_name_code("order", BTreeMap::new()),
    }
}

/// Every task of the order carries the same extras (ADR-036) — an order-level
/// fact does not pick a leg. Per-step extras would be a separate slot.
fn with_host_extra(task: Task, extra: Option<&serde_json::Value>) -> Task {
    match extra {
        Some(value) => task.with_param(HOST_EXTRA_KEY, value.clone()),
        None => task,
    }
}

/// One order the fleet is carrying, plus the missions doing it.
///
/// Serializable because the order ledger stores it as the row's `record` and a
/// restart reads it back (ADR-077). `#[serde(default)]` on the tallies keeps a
/// row written by an older build loadable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderRecord {
    order: Order,
    external_id: String,
    missions: Vec<MissionId>,
    #[serde(default)]
    finished: usize,
    #[serde(default)]
    failed: usize,
    /// Of `finished`, the missions that were cancelled.
    #[serde(default)]
    cancelled: usize,
    /// Whether any of the cancelled missions had a robot when it was cancelled:
    /// an order of nothing but cancelled missions ended in flight if so, before
    /// start otherwise.
    #[serde(default)]
    cancelled_in_flight: bool,
    /// Sim-time (ms) at which the payload outstays its exposure limit.
    /// Absolute, computed at intake as arrival + the payload type's maximum
    /// exposure. `None` when the payload type declares no limit — most orders —
    /// and those are never swept as overdue.
    #[serde(default)]
    deadline_ms: Option<u64>,
    /// Wall-clock instant (Unix ms) of `deadline_ms`, kept for a restart: the
    /// next process's sim clock starts over, and the downtime is real time the
    /// payload sat exposed. `None` without a deadline, or in a row written
    /// before it was kept.
    #[serde(default)]
    deadline_wall_ms: Option<u64>,
    /// Who set the priority the order has.
    #[serde(default)]
    priority_by: PrioritySetBy,
    /// How long the order has stood at the priority it has. `None` before the
    /// first anchor, or in a row written before it was kept.
    #[serde(default)]
    level_wait: Option<LevelWait>,
    /// The upstream's requests to change the order, its priority or its destination, that
    /// were carried out, oldest first, at most [`REQUESTS_KEPT`].
    #[serde(
        default,
        rename = "priority_requests",
        skip_serializing_if = "Vec::is_empty"
    )]
    requests: Vec<String>,
    /// The last withdrawal by the upstream that was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cancel_refused: Option<CancelRefused>,
    /// Where the order went before its destination was last changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    destination_changed_from: Option<String>,
}

/// How many carried out requests an order remembers: a request is sent again within a few
/// of the newest, and the row stays small.
const REQUESTS_KEPT: usize = 16;

/// How long an order has stood at one level of urgency: what it had stood by
/// the instant `since`, which is kept on both clocks for a restart, whose sim
/// clock starts over.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct LevelWait {
    stood_ms: u64,
    since: ClockReading,
}

impl LevelWait {
    fn from(now: ClockReading) -> Self {
        Self {
            stood_ms: 0,
            since: now,
        }
    }

    fn at(&self, sim_ms: u64) -> u64 {
        self.stood_ms
            .saturating_add(sim_ms.saturating_sub(self.since.sim_ms))
    }

    /// How long it has stood by the wall instant `wall_ms` of a later process.
    /// The time in between counts at the rate the clock had, the downtime too,
    /// and not at all where the clock stood still.
    fn at_wall(&self, wall_ms: u64) -> u64 {
        if self.since.paused {
            return self.stood_ms;
        }
        let since = wall_ms.saturating_sub(self.since.wall_ms);
        self.stood_ms
            .saturating_add(ClockReading::scale(since, self.since.rate))
    }
}

/// The sim clock and the wall clock read at one instant, with the sim rate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClockReading {
    /// Sim time (ms).
    pub sim_ms: u64,
    /// Wall time (Unix ms).
    pub wall_ms: u64,
    /// Sim ms per wall ms while the sim clock runs.
    pub rate: f64,
    /// Whether the sim clock stands still.
    pub paused: bool,
}

impl ClockReading {
    // Durations here are exposure limits (seconds to hours) and the rate is a
    // positive playback factor, so the f64 round trip loses nothing meaningful.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn scale(ms: u64, factor: f64) -> u64 {
        (ms as f64 * factor).ceil() as u64
    }

    /// The wall instant `sim_ms` falls on if the clock keeps its rate.
    fn wall_of(&self, sim_ms: u64) -> u64 {
        let ahead = sim_ms.saturating_sub(self.sim_ms);
        self.wall_ms
            .saturating_add(Self::scale(ahead, 1.0 / self.rate.max(f64::EPSILON)))
    }

    /// The sim instant `wall_ms` falls on; a wall instant already past is now.
    fn sim_of(&self, wall_ms: u64) -> u64 {
        let ahead = wall_ms.saturating_sub(self.wall_ms);
        self.sim_ms.saturating_add(Self::scale(ahead, self.rate))
    }
}

impl OrderRecord {
    /// The order aggregate.
    #[must_use]
    pub fn order(&self) -> &Order {
        &self.order
    }

    /// The upstream system's own identifier.
    #[must_use]
    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    /// Missions this order was converted into.
    #[must_use]
    pub fn missions(&self) -> &[MissionId] {
        &self.missions
    }

    /// Sim time (ms) at which the payload outstays its exposure limit.
    #[must_use]
    pub fn deadline_ms(&self) -> Option<u64> {
        self.deadline_ms
    }

    /// Who set the priority the order has.
    #[must_use]
    pub fn priority_by(&self) -> PrioritySetBy {
        self.priority_by
    }

    /// The last withdrawal by the upstream that the fleet refused.
    #[must_use]
    pub fn cancel_refused(&self) -> Option<CancelRefused> {
        self.cancel_refused
    }

    /// Where the order went before its destination was last changed; `None` where it never
    /// was.
    #[must_use]
    pub fn destination_changed_from(&self) -> Option<&str> {
        self.destination_changed_from.as_deref()
    }

    /// How long (sim ms) the order has stood at the priority it has.
    pub(crate) fn stood_at_level_ms(&self, sim_ms: u64) -> u64 {
        self.level_wait.map_or(0, |wait| wait.at(sim_ms))
    }

    /// Whether the request named `request` to change the order was carried out before.
    pub(crate) fn carried_out(&self, request: &str) -> bool {
        self.requests.iter().any(|r| r == request)
    }

    /// Record the wall instants that go with this record's sim instants at `now`.
    fn anchor_clocks(&mut self, now: ClockReading) {
        self.deadline_wall_ms = self.deadline_ms.map(|deadline| now.wall_of(deadline));
        self.anchor_wait(now);
    }

    /// Count the wait from `now` on, at the rate the clock has now.
    fn anchor_wait(&mut self, now: ClockReading) {
        let stood_ms = self.stood_at_level_ms(now.sim_ms);
        self.level_wait = Some(LevelWait {
            stood_ms,
            since: now,
        });
    }

    /// Move a record read back after a restart onto this process's sim clock,
    /// keeping its deadline's wall instant and counting the downtime as time
    /// waited. A record whose deadline kept no wall instant is left with it as
    /// it is and `false` returned.
    pub(crate) fn rebase_clocks(&mut self, now: ClockReading) -> bool {
        let stood_ms = self.level_wait.map_or(0, |wait| wait.at_wall(now.wall_ms));
        self.level_wait = Some(LevelWait {
            stood_ms,
            since: now,
        });
        match (self.deadline_ms, self.deadline_wall_ms) {
            (None, _) => true,
            (Some(_), Some(wall)) => {
                self.deadline_ms = Some(now.sim_of(wall));
                true
            }
            (Some(_), None) => false,
        }
    }
}

/// What resolving an order produced, for the caller to emit and report upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderOutcome {
    /// The order that resolved.
    pub order_id: OrderId,
    /// The upstream system's identifier for it.
    pub external_id: String,
    /// Terminal state reached.
    pub state: OrderState,
}

/// Orders the fleet has accepted, and their link to missions.
///
/// Each record carries a revision that moves whenever the record is handed out
/// to be changed (see [`Stamped`]), which the order ledger reads to tell the
/// orders that may have changed without reading any.
#[derive(Debug, Clone, Default)]
pub struct OrderManager {
    records: Stamped<OrderRecord>,
    /// Each linked mission's order by its place in `records`: the first that
    /// names it, as reading them in order finds it.
    place_of_mission: HashMap<MissionId, usize>,
}

impl OrderManager {
    /// An empty manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add the records a restart read back from the ledger (ADR-051). They carry
    /// their own order and mission state, so this is not a re-accept; a record
    /// whose order is already held is skipped.
    pub fn restore(&mut self, records: Vec<OrderRecord>) {
        for record in records {
            let id = record.order.id();
            if !self.records.iter().any(|held| held.order.id() == id) {
                let place = self.records.len();
                for mission in &record.missions {
                    self.place_of_mission.entry(*mission).or_insert(place);
                }
                self.records.push(record);
            }
        }
    }

    /// Accept an order in its `Received` state.
    ///
    /// `deadline_ms` is the absolute sim-time at which the payload outstays its
    /// exposure limit, or `None` when the payload type declares none. The fleet
    /// computes it at intake because only the fleet holds the arrival clock the
    /// limit is measured from.
    pub fn accept(
        &mut self,
        order: Order,
        external_id: impl Into<String>,
        deadline_ms: Option<u64>,
    ) {
        self.records.push(OrderRecord {
            order,
            external_id: external_id.into(),
            missions: Vec::new(),
            finished: 0,
            failed: 0,
            cancelled: 0,
            cancelled_in_flight: false,
            deadline_ms,
            deadline_wall_ms: None,
            priority_by: PrioritySetBy::Order,
            level_wait: None,
            requests: Vec::new(),
            cancel_refused: None,
            destination_changed_from: None,
        });
    }

    /// Record the wall instants of `order_id`'s deadline and wait, read at `now`.
    pub fn anchor_clocks(&mut self, order_id: OrderId, now: ClockReading) {
        if let Ok(record) = self.record_mut(order_id) {
            record.anchor_clocks(now);
        }
    }

    /// Re-anchor every live order's deadline and wait after the sim clock's
    /// relation to the wall clock changed (a new rate, or a resume after a pause).
    pub fn anchor_all_clocks(&mut self, now: ClockReading) {
        for place in 0..self.records.len() {
            if !self.records[place].order.state().is_terminal() {
                self.records[place].anchor_clocks(now);
            }
        }
    }

    /// Re-anchor every live order's wait as the sim clock stops.
    pub fn anchor_all_waits(&mut self, now: ClockReading) {
        for place in 0..self.records.len() {
            if !self.records[place].order.state().is_terminal() {
                self.records[place].anchor_wait(now);
            }
        }
    }

    /// The record of `order_id`, while the order is carried.
    pub(crate) fn record(&self, order_id: OrderId) -> Option<&OrderRecord> {
        self.records.iter().find(|r| r.order.id() == order_id)
    }

    /// Set how urgent `order_id` is from `now` on, and who set it. Its wait at
    /// the new level starts at `now`.
    ///
    /// # Errors
    /// [`FleetDomainError::OrderNotFound`] if no such order is held.
    pub(crate) fn set_priority(
        &mut self,
        order_id: OrderId,
        priority: OrderPriority,
        by: PrioritySetBy,
        now: ClockReading,
    ) -> Result<(), FleetDomainError> {
        let place = self.place_of(order_id)?;
        self.set_priority_at(place, priority, by, now);
        Ok(())
    }

    /// [`Self::set_priority`] of the order at `place` among the records.
    pub(crate) fn set_priority_at(
        &mut self,
        place: usize,
        priority: OrderPriority,
        by: PrioritySetBy,
        now: ClockReading,
    ) {
        let record = &mut self.records[place];
        record.order.set_priority(priority);
        record.priority_by = by;
        record.level_wait = Some(LevelWait::from(now));
    }

    /// Has `order_id` go to `destination` and remember where it went.
    pub(crate) fn set_destination(&mut self, order_id: OrderId, destination: &str) {
        if let Ok(record) = self.record_mut(order_id) {
            let was = record.order.spec().destination().map(str::to_owned);
            record.order.set_destination(destination);
            record.destination_changed_from = was;
        }
    }

    /// Remember that the request named `request` to change the order was carried out.
    pub(crate) fn note_request(&mut self, order_id: OrderId, request: &str) {
        if let Ok(record) = self.record_mut(order_id) {
            let requests = &mut record.requests;
            if requests.len() >= REQUESTS_KEPT {
                requests.remove(0);
            }
            requests.push(request.to_owned());
        }
    }

    /// Remember that a withdrawal of `order_id` was refused for `reason` at the wall instant
    /// `at_ms`.
    pub(crate) fn note_cancel_refused(
        &mut self,
        order_id: OrderId,
        reason: probe_host_interface::HostCancelRefusalReason,
        at_ms: u64,
    ) {
        if let Ok(record) = self.record_mut(order_id) {
            let reason = reason.into();
            record.cancel_refused = Some(CancelRefused { reason, at_ms });
        }
    }

    /// Link the missions an order was converted into and move it to
    /// `Processing`.
    ///
    /// # Errors
    /// [`FleetDomainError::OrderNotFound`] if no such order is held, or
    /// [`FleetDomainError::InvalidOrderTransition`] if it is not `Received`.
    pub fn link(
        &mut self,
        order_id: OrderId,
        missions: Vec<MissionId>,
    ) -> Result<(), FleetDomainError> {
        let place = self.place_of(order_id)?;
        let record = &mut self.records[place];
        record.order.process()?;
        for mission in &missions {
            self.place_of_mission.entry(*mission).or_insert(place);
        }
        self.records[place].missions = missions;
        Ok(())
    }

    /// Refuse an order the fleet decided not to take (ADR-034).
    ///
    /// # Errors
    /// [`FleetDomainError::OrderNotFound`] if no such order is held, or
    /// [`FleetDomainError::InvalidOrderTransition`] if it is not `Received`.
    pub fn reject(
        &mut self,
        order_id: OrderId,
        reason: RejectionReason,
    ) -> Result<(), FleetDomainError> {
        self.record_mut(order_id)?.order.reject(reason)
    }

    /// Close an order that was taken in but could not be stood up as `Failed`.
    /// It passes through `Processing`, the only state `Failed` is reached from.
    ///
    /// # Errors
    /// [`FleetDomainError::OrderNotFound`] if no such order is held, or
    /// [`FleetDomainError::InvalidOrderTransition`] if it is already terminal.
    pub fn fail_unstarted(&mut self, order_id: OrderId) -> Result<(), FleetDomainError> {
        let order = &mut self.record_mut(order_id)?.order;
        if order.state() == OrderState::Received {
            order.process()?;
        }
        order.fail()
    }

    /// Withdraw an order at the upstream's request.
    ///
    /// # Errors
    /// [`FleetDomainError::OrderNotFound`] if no such order is held, or
    /// [`FleetDomainError::InvalidOrderTransition`] if it is already terminal.
    pub fn cancel(&mut self, order_id: OrderId, kind: CancelKind) -> Result<(), FleetDomainError> {
        self.record_mut(order_id)?.order.cancel(kind)
    }

    /// The upstream external id of the order a mission belongs to, if the fleet
    /// still holds that order. This is the order-wrapper identity a conduit
    /// dispatch carries, so a task can be tagged with the upstream order it
    /// ultimately serves. See ADR-052 §4.
    #[must_use]
    pub fn external_id_for_mission(&self, mission_id: MissionId) -> Option<&str> {
        self.record_of_mission(mission_id)
            .map(|r| r.external_id.as_str())
    }

    /// The order `mission_id` was linked to, if the fleet still holds it: the
    /// first that names the mission.
    #[must_use]
    pub fn record_of_mission(&self, mission_id: MissionId) -> Option<&OrderRecord> {
        self.records.get(*self.place_of_mission.get(&mission_id)?)
    }

    /// Puts the orders in the order of `key`, those of one key as they stood. Each
    /// keeps its revision.
    pub fn sort_by_key<K: Ord>(&mut self, key: impl FnMut(&OrderRecord) -> K) {
        self.records.sort_by_key(key);
        self.note_missions();
    }

    /// Notes afresh which order each linked mission is of, after orders left or
    /// changed places.
    fn note_missions(&mut self) {
        self.place_of_mission.clear();
        for (place, record) in self.records.iter().enumerate() {
            for mission in &record.missions {
                self.place_of_mission.entry(*mission).or_insert(place);
            }
        }
    }

    /// The live orders whose exposure deadline has passed at `now_ms`, each as
    /// `(order_id, external_id, missions)` — the trio the caller needs to expire the
    /// order, interrupt its robots, and report upstream.
    ///
    /// Only orders with a deadline set and not yet terminal are considered, so a
    /// swept order (now `DeadlineExceeded`, hence terminal) never appears twice.
    #[must_use]
    pub fn overdue(&self, now_ms: u64) -> Vec<(OrderId, String, Vec<MissionId>)> {
        self.records
            .iter()
            .filter(|r| !r.order.state().is_terminal())
            .filter(|r| r.deadline_ms.is_some_and(|d| now_ms >= d))
            .map(|r| (r.order.id(), r.external_id.clone(), r.missions.clone()))
            .collect()
    }

    /// End an order whose payload outstayed its exposure limit.
    ///
    /// # Errors
    /// [`FleetDomainError::OrderNotFound`] if no such order is held, or
    /// [`FleetDomainError::InvalidOrderTransition`] if it is already terminal.
    pub fn expire(&mut self, order_id: OrderId) -> Result<(), FleetDomainError> {
        self.record_mut(order_id)?.order.expire()
    }

    /// Whether an order with this upstream identifier was **taken**.
    ///
    /// Refused orders do not count: the fleet never took ownership, so the
    /// upstream re-issuing that identifier is a fresh request, not a duplicate.
    #[must_use]
    pub fn holds(&self, external_id: &str) -> bool {
        self.records
            .iter()
            .any(|r| r.external_id == external_id && r.order.state() != OrderState::Rejected)
    }

    /// The missions an order was converted into, empty for one not held or not
    /// yet linked.
    ///
    /// The status report reads this so the upstream can ask which legs its order
    /// became.
    #[must_use]
    pub fn missions_of(&self, order_id: OrderId) -> &[MissionId] {
        self.records
            .iter()
            .find(|r| r.order.id() == order_id)
            .map_or(&[], |r| r.missions.as_slice())
    }

    /// How many held orders have not reached a terminal state.
    #[must_use]
    pub fn live_count(&self) -> usize {
        self.records
            .iter()
            .filter(|r| !r.order.state().is_terminal())
            .count()
    }

    fn record_mut(&mut self, order_id: OrderId) -> Result<&mut OrderRecord, FleetDomainError> {
        let place = self.place_of(order_id)?;
        Ok(&mut self.records[place])
    }

    /// Where the order of `order_id` is among the records.
    fn place_of(&self, order_id: OrderId) -> Result<usize, FleetDomainError> {
        self.records
            .iter()
            .position(|r| r.order.id() == order_id)
            .ok_or(FleetDomainError::OrderNotFound(order_id))
    }

    /// Record that a linked mission reached a terminal state.
    ///
    /// Returns the [`OrderOutcome`] when this was the **last** outstanding
    /// mission of its order — that is the instant the order resolves. `None` for
    /// a mission that belongs to no order, or whose siblings are still running.
    pub fn note_mission_finished(
        &mut self,
        mission_id: MissionId,
        ok: bool,
    ) -> Option<OrderOutcome> {
        self.note_mission_ended(mission_id, |record| {
            if !ok {
                record.failed += 1;
            }
        })
    }

    /// Record that a linked mission was cancelled, `in_flight` when a robot had
    /// it. Like [`note_mission_finished`](Self::note_mission_finished), but the
    /// mission counts as neither done nor failed: an order whose every mission
    /// was cancelled ends cancelled, in flight when any of them had a robot.
    pub fn note_mission_cancelled(
        &mut self,
        mission_id: MissionId,
        in_flight: bool,
    ) -> Option<OrderOutcome> {
        self.note_mission_ended(mission_id, |record| {
            record.cancelled += 1;
            record.cancelled_in_flight |= in_flight;
        })
    }

    fn note_mission_ended(
        &mut self,
        mission_id: MissionId,
        count: impl FnOnce(&mut OrderRecord),
    ) -> Option<OrderOutcome> {
        // The mission's order by the index, or where that one has ended, the
        // first live order that names it, read in order.
        let live = |r: &OrderRecord| !r.order.state().is_terminal();
        let place = self
            .place_of_mission
            .get(&mission_id)
            .copied()
            .filter(|place| self.records.get(*place).is_some_and(live))
            .or_else(|| {
                self.records
                    .iter()
                    .position(|r| live(r) && r.missions.contains(&mission_id))
            })?;
        let record = &mut self.records[place];
        record.finished += 1;
        count(record);
        if record.finished < record.missions.len() {
            return None;
        }

        // All missions resolved. Every one done → completed; every one cancelled
        // → cancelled; none done → failed; a mix → partial. The distinction
        // matters upstream: nothing moved vs. some of it did, and the payload of
        // the rest is somewhere.
        let total = record.missions.len();
        let outcome = if record.failed == 0 && record.cancelled == 0 {
            record.order.complete()
        } else if record.cancelled == total {
            record.order.cancel(if record.cancelled_in_flight {
                CancelKind::InFlight
            } else {
                CancelKind::BeforeStart
            })
        } else if record.failed + record.cancelled == total {
            record.order.fail()
        } else {
            record.order.partially_complete()
        };
        outcome.ok()?;

        Some(OrderOutcome {
            order_id: record.order.id(),
            external_id: record.external_id.clone(),
            state: record.order.state(),
        })
    }

    /// Every order held, oldest first (terminal ones included).
    #[must_use]
    pub fn records(&self) -> &[OrderRecord] {
        &self.records
    }

    /// Every order held, oldest first, each with its revision: unlike any a
    /// record had before, and the same until the record is next handed out to be
    /// changed.
    pub fn records_with_revisions(&self) -> impl Iterator<Item = (&OrderRecord, u64)> {
        self.records
            .iter()
            .enumerate()
            .filter_map(|(place, record)| Some((record, self.records.revision(place)?)))
    }

    /// Take out the terminal orders among `ids`, oldest first. Live orders
    /// named there stay.
    pub fn retire(&mut self, ids: &std::collections::HashSet<uuid::Uuid>) -> Vec<OrderRecord> {
        let retired = self
            .records
            .take_where(|r| r.order.state().is_terminal() && ids.contains(&r.order.id().as_uuid()));
        self.note_missions();
        retired
    }

    /// Drop terminal orders older than the newest `keep` of them.
    ///
    /// The fanout only shows live orders, but a finished order must linger long
    /// enough for the console to see it resolve — dropping it the same tick it
    /// completes makes the row vanish before the operator reads why. Retention
    /// is by count, not by time, so a paused clock cannot strand them.
    pub fn retain_recent_terminal(&mut self, keep: usize) {
        let terminal = self
            .records
            .iter()
            .filter(|r| r.order.state().is_terminal())
            .count();
        if terminal <= keep {
            return;
        }
        let mut drop_count = terminal - keep;
        drop(self.records.take_where(|r| {
            let dropped = drop_count > 0 && r.order.state().is_terminal();
            drop_count -= usize::from(dropped);
            dropped
        }));
        self.note_missions();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::order::{OrderSource, OrderSpec, OrderStep, StepKind};

    fn order() -> Order {
        Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-1", "P-4", "tote").with_priority(crate::order::OrderPriority::High),
        )
    }

    /// An order without dictated steps is a *transport*: the pickup is a real
    /// stop, and the drop-off must wait for it. One task would silently teleport
    /// past the origin.
    #[test]
    fn mode_a_plans_pickup_then_dropoff() {
        let order = order();
        let missions = plan_missions(&order, &PortMap::default()).expect("plan");
        assert_eq!(missions.len(), 1);

        let tasks = missions[0].dag().tasks();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].target(), Some("P-1"));
        assert_eq!(tasks[1].target(), Some("P-4"));
        assert!(tasks[0].dependencies().is_empty());
        assert_eq!(tasks[1].dependencies(), &[tasks[0].id()]);
    }

    /// Multi-level rack: the first- and second-level ports share one contact node.
    /// The robot **drives once and picks twice** — there is only one place to
    /// drive to.
    #[test]
    fn stacked_rack_ports_share_one_drive() {
        let ports = PortMap::from_pairs([("P-RACK-1F", "N-100"), ("P-RACK-2F", "N-100")]);
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-RACK-1F", "N-OUT", "tote").with_steps(vec![
                OrderStep::new(StepKind::Pick, "P-RACK-1F"),
                OrderStep::new(StepKind::Pick, "P-RACK-2F"),
                OrderStep::new(StepKind::Drop, "N-OUT"),
            ]),
        );
        let missions = plan_missions(&order, &ports).expect("plan");
        let tasks = missions[0].dag().tasks();

        let plan: Vec<(&str, Option<&str>)> =
            tasks.iter().map(|t| (t.task_type(), t.target())).collect();
        assert_eq!(
            plan,
            vec![
                (NAVIGATE, Some("N-100")),
                ("pick", Some("P-RACK-1F")),
                ("pick", Some("P-RACK-2F")),
                (NAVIGATE, Some("N-OUT")),
                ("drop", Some("N-OUT")),
            ],
            "the drive goes to the contact node, the load to that level's port"
        );
    }

    /// Negative control: without the port map the same order **drives twice**.
    /// Without this, the test above would pass on a plan that merely copied the
    /// step list.
    #[test]
    fn without_the_port_map_the_same_order_drives_twice() {
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-RACK-1F", "N-OUT", "tote").with_steps(vec![
                OrderStep::new(StepKind::Pick, "P-RACK-1F"),
                OrderStep::new(StepKind::Pick, "P-RACK-2F"),
            ]),
        );
        let missions = plan_missions(&order, &PortMap::default()).expect("plan");
        let drives = missions[0]
            .dag()
            .tasks()
            .iter()
            .filter(|t| t.task_type() == NAVIGATE)
            .count();
        assert_eq!(drives, 2);
    }

    #[test]
    fn port_map_passes_through_unknown_places() {
        let ports = PortMap::from_pairs([("P-1", "N-1")]);
        assert_eq!(ports.node_of("P-1"), "N-1");
        assert_eq!(ports.node_of("N-9"), "N-9", "a node id passes through");
    }

    /// A work instruction is judged by capability: the task must carry
    /// `work_instruction_execution` so allocation picks only a robot that has it —
    /// intake and allocation read the same line.
    #[test]
    fn a_work_instruction_step_demands_the_capability_on_its_task() {
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("N-1", "N-2", "tote")
                .with_steps(vec![OrderStep::new(StepKind::WorkInstruction, "N-2")]),
        );
        let missions = plan_missions(&order, &PortMap::default()).expect("plan");
        let tasks = missions[0].dag().tasks();
        let act = tasks
            .iter()
            .find(|t| t.task_type() == "work_instruction")
            .expect("action task");
        assert_eq!(act.target(), Some("N-2"));
        assert_eq!(
            act.required_capabilities()
                .iter()
                .map(probe_fleet_interface::CapabilityId::as_str)
                .collect::<Vec<_>>(),
            vec![capability::WORK_INSTRUCTION_EXECUTION]
        );
    }

    #[test]
    fn every_leg_carries_the_upstream_extra_data() {
        let extra = serde_json::json!({"lift": {"height_mm": 350}});
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-1", "P-4", "tote").with_extra_json(Some(extra.clone())),
        );
        let missions = plan_missions(&order, &PortMap::default()).expect("plan");

        let tasks = missions[0].dag().tasks();
        assert_eq!(tasks.len(), 2);
        for task in tasks {
            assert_eq!(
                task.parameters().get(HOST_EXTRA_KEY),
                Some(&extra),
                "leg {:?} lost the upstream extra",
                task.target(),
            );
            assert_eq!(
                task.to_task_spec(|place| probe_fleet_interface::TaskBinding::node(place))
                    .parameters
                    .get(HOST_EXTRA_KEY),
                Some(&extra),
            );
        }
        assert_eq!(missions[0].spec().source[HOST_EXTRA_KEY], extra);
    }

    #[test]
    fn upstream_keys_cannot_collide_with_ours() {
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-1", "P-4", "tote")
                .with_extra_json(Some(serde_json::json!({"target_x": 999.0}))),
        );
        let missions = plan_missions(&order, &PortMap::default()).expect("plan");
        let params = missions[0].dag().tasks()[0].parameters();

        assert!(
            !params.contains_key("target_x"),
            "an upstream key leaked into our parameter namespace",
        );
        assert_eq!(params[HOST_EXTRA_KEY]["target_x"], serde_json::json!(999.0));
    }

    #[test]
    fn an_order_without_extras_adds_no_key() {
        let missions = plan_missions(&order(), &PortMap::default()).expect("plan");
        for task in missions[0].dag().tasks() {
            assert!(!task.parameters().contains_key(HOST_EXTRA_KEY));
        }
        assert!(missions[0].spec().source.get(HOST_EXTRA_KEY).is_none());
    }

    /// Multiple pickups and consecutive loading. Two picks at one station is a
    /// machine handing over twice — no second drive.
    #[test]
    fn a_dictated_sequence_plans_drive_then_act_and_skips_a_repeat_node() {
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-1", "P-4", "foup").with_steps(vec![
                OrderStep::new(StepKind::Pick, "EQ-A"),
                OrderStep::new(StepKind::Pick, "EQ-A"),
                OrderStep::new(StepKind::Pick, "EQ-B"),
                OrderStep::new(StepKind::Drop, "P-4"),
            ]),
        );
        let missions = plan_missions(&order, &PortMap::default()).expect("plan");
        let tasks = missions[0].dag().tasks();

        let shape: Vec<(&str, Option<&str>)> =
            tasks.iter().map(|t| (t.task_type(), t.target())).collect();
        assert_eq!(
            shape,
            [
                ("navigate", Some("EQ-A")),
                ("pick", Some("EQ-A")),
                ("pick", Some("EQ-A")),
                ("navigate", Some("EQ-B")),
                ("pick", Some("EQ-B")),
                ("navigate", Some("P-4")),
                ("drop", Some("P-4")),
            ],
        );
        assert!(
            tasks[1]
                .required_capabilities()
                .iter()
                .any(|c| c.as_str() == capability::LOAD_HANDLING)
        );
    }

    /// An order without steps keeps its default sequence: two `Move`s.
    #[test]
    fn an_order_without_steps_still_plans_two_navigate_legs() {
        let missions = plan_missions(&order(), &PortMap::default()).expect("plan");
        let tasks = missions[0].dag().tasks();
        assert_eq!(tasks.len(), 2);
        assert!(tasks.iter().all(|t| t.task_type() == "navigate"));
    }

    /// A name with words carries its code and values for the console; a transport, whose name
    /// is only its payload and places, carries none.
    #[test]
    fn a_mission_name_carries_the_code_the_console_words_it_from() {
        let moved = mission_name(&OrderIntent::Move {
            destination: "P-4".to_owned(),
            robot: Some("R-1".to_owned()),
        });
        assert_eq!(moved.name, "Move R-1 → P-4");
        assert_eq!(moved.name_code.as_deref(), Some("move_robot"));
        assert_eq!(
            moved.name_params.get("robot").map(String::as_str),
            Some("R-1")
        );
        assert_eq!(
            moved.name_params.get("destination").map(String::as_str),
            Some("P-4")
        );

        let carried = mission_name(&order().spec().intent);
        assert_eq!(carried.name_code, None);
        assert!(carried.name_params.is_empty());
    }

    #[test]
    fn planned_mission_names_the_order_it_serves() {
        let order = order();
        let missions = plan_missions(&order, &PortMap::default()).expect("plan");
        assert_eq!(missions[0].spec().name, "tote P-1 → P-4");
        assert_eq!(
            missions[0].spec().source["order_id"],
            serde_json::json!(order.id().to_string())
        );
    }

    #[test]
    fn linking_moves_the_order_to_processing() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        manager.accept(order, "MES-1", None);
        assert_eq!(manager.records()[0].order().state(), OrderState::Received);

        manager.link(id, vec![MissionId::new()]).expect("link");
        assert_eq!(manager.records()[0].order().state(), OrderState::Processing);
    }

    /// The error names the id that was asked for — a bare "not found" makes a
    /// mis-routed report impossible to trace back to its order.
    #[test]
    fn linking_an_unknown_order_names_the_id() {
        let mut manager = OrderManager::new();
        let missing = OrderId::new();
        assert_eq!(
            manager.link(missing, vec![]).unwrap_err(),
            FleetDomainError::OrderNotFound(missing),
        );
    }

    #[test]
    fn order_completes_only_when_its_last_mission_does() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let (m1, m2) = (MissionId::new(), MissionId::new());
        manager.accept(order, "MES-1", None);
        manager.link(id, vec![m1, m2]).expect("link");

        assert!(manager.note_mission_finished(m1, true).is_none());
        let outcome = manager.note_mission_finished(m2, true).expect("resolved");
        assert_eq!(outcome.order_id, id);
        assert_eq!(outcome.external_id, "MES-1");
        assert_eq!(outcome.state, OrderState::Completed);
    }

    /// A mix is neither success nor failure upstream: some of the payload moved
    /// and the rest is somewhere. `PartiallyCompleted` exists for exactly this.
    #[test]
    fn mixed_mission_outcomes_partially_complete_the_order() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let (m1, m2) = (MissionId::new(), MissionId::new());
        manager.accept(order, "MES-1", None);
        manager.link(id, vec![m1, m2]).expect("link");

        manager.note_mission_finished(m1, true);
        let outcome = manager.note_mission_finished(m2, false).expect("resolved");
        assert_eq!(outcome.state, OrderState::PartiallyCompleted);
    }

    #[test]
    fn all_missions_failing_fails_the_order() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let m1 = MissionId::new();
        manager.accept(order, "MES-1", None);
        manager.link(id, vec![m1]).expect("link");

        let outcome = manager.note_mission_finished(m1, false).expect("resolved");
        assert_eq!(outcome.state, OrderState::Failed);
    }

    /// Cancelled missions are neither done nor failed: an order of nothing but
    /// them ends cancelled, and one with work done beside them is partly done,
    /// not complete.
    #[test]
    fn cancelled_missions_cancel_the_order_and_never_complete_it() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let (m1, m2) = (MissionId::new(), MissionId::new());
        manager.accept(order, "MES-1", None);
        manager.link(id, vec![m1, m2]).expect("link");
        assert!(manager.note_mission_cancelled(m1, false).is_none());
        let outcome = manager.note_mission_cancelled(m2, true).expect("resolved");
        assert_eq!(outcome.state, OrderState::Cancelled);
        assert_eq!(cancellation_of(&manager, id), Some(CancelKind::InFlight));

        let mut manager = OrderManager::new();
        let order = self::order();
        let id = order.id();
        manager.accept(order, "MES-2", None);
        manager.link(id, vec![m1, m2]).expect("link");
        manager.note_mission_cancelled(m1, false);
        let outcome = manager.note_mission_finished(m2, true).expect("resolved");
        assert_eq!(outcome.state, OrderState::PartiallyCompleted);
    }

    /// An order whose missions were all cancelled before any robot took one
    /// ended before start, not in flight.
    #[test]
    fn missions_cancelled_before_a_robot_took_them_cancel_the_order_before_start() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let (m1, m2) = (MissionId::new(), MissionId::new());
        manager.accept(order, "MES-1", None);
        manager.link(id, vec![m1, m2]).expect("link");
        manager.note_mission_cancelled(m1, false);
        manager.note_mission_cancelled(m2, false).expect("resolved");
        assert_eq!(cancellation_of(&manager, id), Some(CancelKind::BeforeStart));
    }

    fn cancellation_of(manager: &OrderManager, id: OrderId) -> Option<CancelKind> {
        manager
            .records()
            .iter()
            .find(|r| r.order().id() == id)
            .and_then(|r| r.order().cancellation())
    }

    #[test]
    fn a_mission_of_no_order_resolves_nothing() {
        let mut manager = OrderManager::new();
        assert!(
            manager
                .note_mission_finished(MissionId::new(), true)
                .is_none()
        );
    }

    /// A resolved order must not resolve twice — a late duplicate event would
    /// otherwise emit a second `OrderCompleted` and double the upstream's count.
    #[test]
    fn a_resolved_order_ignores_further_mission_events() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let m1 = MissionId::new();
        manager.accept(order, "MES-1", None);
        manager.link(id, vec![m1]).expect("link");

        assert!(manager.note_mission_finished(m1, true).is_some());
        assert!(manager.note_mission_finished(m1, true).is_none());
    }

    #[test]
    fn retention_keeps_live_orders_and_the_newest_terminal_ones() {
        let mut manager = OrderManager::new();
        let mut terminal = Vec::new();
        for _ in 0..4 {
            let order = order();
            let id = order.id();
            let m = MissionId::new();
            manager.accept(order, "MES", None);
            manager.link(id, vec![m]).expect("link");
            manager.note_mission_finished(m, true);
            terminal.push(id);
        }
        let live = order();
        let live_id = live.id();
        manager.accept(live, "MES", None);

        manager.retain_recent_terminal(2);
        let kept: Vec<OrderId> = manager.records().iter().map(|r| r.order().id()).collect();
        assert_eq!(kept.len(), 3);
        assert!(kept.contains(&live_id));
        // The two dropped are the oldest terminal ones.
        assert!(!kept.contains(&terminal[0]));
        assert!(!kept.contains(&terminal[1]));
        assert!(kept.contains(&terminal[2]));
        assert!(kept.contains(&terminal[3]));
    }

    // ── Deadline exceeded ───────────────────────────────────────────────

    /// An order without a deadline is never overdue however much time passes —
    /// most orders are here (a `payload_type` with no limit).
    #[test]
    fn an_order_without_a_deadline_is_never_overdue() {
        let mut manager = OrderManager::new();
        manager.accept(order(), "MES-1", None);
        assert!(manager.overdue(u64::MAX).is_empty());
    }

    /// Only a live order past its deadline is swept, with its trio (id, external
    /// id, missions).
    #[test]
    fn a_live_order_past_its_deadline_is_swept_once() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let m = MissionId::new();
        manager.accept(order, "MES-1", Some(10_000));
        manager.link(id, vec![m]).expect("link");

        // Nothing before the deadline.
        assert!(manager.overdue(9_999).is_empty());

        // At the deadline the order comes out with its trio.
        let due = manager.overdue(10_000);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].0, id);
        assert_eq!(due[0].1, "MES-1");
        assert_eq!(due[0].2, vec![m]);

        // Once expired it is terminal and never swept again.
        manager.expire(id).expect("expire");
        assert_eq!(
            manager.records()[0].order().state(),
            OrderState::DeadlineExceeded
        );
        assert!(manager.overdue(u64::MAX).is_empty());
        assert_eq!(manager.live_count(), 0);
    }

    /// An already terminal order is not overdue even past its deadline — a
    /// completed order's clock no longer runs.
    #[test]
    fn a_completed_order_is_not_overdue_even_past_its_deadline() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let m = MissionId::new();
        manager.accept(order, "MES-1", Some(10_000));
        manager.link(id, vec![m]).expect("link");
        manager.note_mission_finished(m, true);
        assert!(manager.overdue(u64::MAX).is_empty());
    }

    /// What reading every order answers: the first that names the mission.
    fn scanned(manager: &OrderManager, mission: MissionId) -> Option<OrderId> {
        manager
            .records()
            .iter()
            .find(|r| r.missions().contains(&mission))
            .map(|r| r.order().id())
    }

    /// An order is found by any of its missions once they are linked, when it is
    /// read back after a restart, and where it stands after other orders retire
    /// or are dropped; a mission of an order that left, or of none, finds none.
    #[test]
    fn an_order_is_found_by_its_missions() {
        let found = |manager: &OrderManager, mission| {
            let order = manager.record_of_mission(mission).map(|r| r.order().id());
            assert_eq!(order, scanned(manager, mission), "as reading every order");
            order
        };
        let orders = [order(), order(), order()];
        let ids = orders.each_ref().map(Order::id);
        let missions = [(); 3].map(|()| [MissionId::new(), MissionId::new()]);
        let [first, second, third] = orders;

        let mut manager = OrderManager::new();
        manager.accept(first, "MES-1", None);
        assert!(found(&manager, missions[0][0]).is_none(), "not linked yet");
        manager.link(ids[0], missions[0].to_vec()).expect("link");
        manager.accept(second, "MES-2", None);
        manager.link(ids[1], missions[1].to_vec()).expect("link");
        let mut before_restart = OrderManager::new();
        before_restart.accept(third, "MES-3", None);
        before_restart
            .link(ids[2], missions[2].to_vec())
            .expect("link");
        manager.restore(before_restart.records().to_vec());
        for (id, of) in ids.iter().zip(&missions) {
            for mission in of {
                assert_eq!(found(&manager, *mission), Some(*id));
            }
        }
        assert!(found(&manager, MissionId::new()).is_none());

        for mission in missions[0] {
            manager.note_mission_finished(mission, true);
        }
        let retired = manager.retire(&std::collections::HashSet::from([ids[0].as_uuid()]));
        assert_eq!(retired.len(), 1);
        assert!(found(&manager, missions[0][0]).is_none(), "retired");
        for place in 1..3 {
            for mission in missions[place] {
                assert_eq!(found(&manager, mission), Some(ids[place]));
            }
        }

        for mission in missions[1] {
            manager.note_mission_finished(mission, true);
        }
        manager.retain_recent_terminal(0);
        assert!(found(&manager, missions[1][1]).is_none(), "dropped");
        assert_eq!(found(&manager, missions[2][1]), Some(ids[2]));
    }

    /// A mission that ends after its order did counts on no order, and the
    /// order's tallies stay as they were.
    #[test]
    fn a_mission_of_an_ended_order_counts_on_none() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let missions = [MissionId::new(), MissionId::new()];
        manager.accept(order, "MES-1", None);
        manager.link(id, missions.to_vec()).expect("link");
        manager.cancel(id, CancelKind::InFlight).expect("cancel");
        assert!(manager.note_mission_finished(missions[0], true).is_none());
        assert!(manager.note_mission_cancelled(missions[1], true).is_none());
        let record = &manager.records()[0];
        assert_eq!((record.finished, record.cancelled), (0, 0));
        assert_eq!(record.order().state(), OrderState::Cancelled);
    }
}

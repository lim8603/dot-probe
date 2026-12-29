//! Task entity, its state machine, and the acyclic dependency graph.

use std::collections::{HashMap, HashSet, VecDeque};

use probe_fleet_interface::{
    CapabilityId, LayoutRef, TaskBinding, TaskSpec, capability, route_hash,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::error::FleetDomainError;
use crate::ids::TaskId;

/// Lifecycle state of a [`Task`].
///
/// ```text
/// Pending -> Assigned -> Dispatched -> InProgress -> Completed
///                                                 -> Failed -> Assigned (reassign)
/// Assigned   -> Cancelled  (via interrupt)
/// InProgress -> Cancelled  (via interrupt)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TaskState {
    /// Created, not yet allocated to a robot.
    Pending,
    /// Allocated to a robot (Capability-matched) but not dispatched.
    Assigned,
    /// Dispatched to the robot adapter, awaiting execution start.
    Dispatched,
    /// The robot reported the task started.
    InProgress,
    /// Finished successfully.
    Completed,
    /// Execution failed; may be reassigned to another robot.
    Failed,
    /// Cancelled via an interrupt.
    Cancelled,
}

impl TaskState {
    /// Whether no further transition is possible from this state.
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }

    /// Whether `to` is a legal next state from `self`.
    #[must_use]
    pub fn can_transition_to(self, to: Self) -> bool {
        matches!(
            (self, to),
            (Self::Pending | Self::Failed, Self::Assigned)
                | (Self::Assigned, Self::Dispatched | Self::Cancelled)
                // A robot may refuse or fail a task, or be cancelled, before it
                // reports starting it — and a start report can be lost.
                | (
                    Self::Dispatched,
                    Self::InProgress | Self::Completed | Self::Failed | Self::Cancelled
                )
                | (
                    Self::InProgress,
                    Self::Completed | Self::Failed | Self::Cancelled
                )
        )
    }
}

/// What a route was sent with beside its nodes: the layout it was planned on
/// and what its first node means. With the nodes it gives the route's name
/// ([`route_hash`]), which a robot gives back for the route it holds. See
/// ADR-113.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteSent {
    /// The dispatch's [`TaskSpec::layout`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutRef>,
    /// The dispatch's [`TaskSpec::starts_on_link`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starts_on_link: bool,
    /// The dispatch's [`TaskSpec::rejoin`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rejoin: bool,
}

impl RouteSent {
    /// What `spec` sends its route with.
    #[must_use]
    pub fn of(spec: &TaskSpec) -> Self {
        Self {
            layout: spec.layout.clone(),
            starts_on_link: spec.starts_on_link,
            rejoin: spec.rejoin,
        }
    }

    /// The name of the route `nodes` sent this way.
    #[must_use]
    pub fn hash(&self, nodes: &[String]) -> String {
        route_hash(
            self.layout.as_ref(),
            self.starts_on_link,
            self.rejoin,
            nodes,
        )
    }

    /// Whether this is a route that names no layout and starts at its first
    /// node: what a route stored before this was kept reads back as.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// The minimal unit of execution within a [`Mission`](crate::mission::Mission).
///
/// A task carries *what* to do (`task_type`, `target`, required capabilities,
/// parameters) and its dependencies, but never *who* or *how* — robot, route,
/// and algorithm are decided by plugins. The one exception is
/// [`route`](Self::route): not a decision but a record of the route the robot
/// accepted, kept so a restarted fleet arbitrates traffic on the path the robot
/// actually drives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(
    clippy::struct_field_names,
    reason = "`task_type` is the canonical field name shared with `TaskSpec` and domain_model"
)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own, kept by its name in the ledger"
)]
pub struct Task {
    id: TaskId,
    task_type: String,
    target: Option<String>,
    required_capabilities: Vec<CapabilityId>,
    parameters: HashMap<String, Value>,
    depends_on: Vec<TaskId>,
    state: TaskState,
    /// Route node ids the robot accepted with this task; empty until dispatched
    /// with one. Absent from older stored tasks, which read back empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    route: Vec<String>,
    /// What [`route`](Self::route) was sent with. Absent from older stored tasks,
    /// which read back as a route that names no layout and starts at its first
    /// node.
    #[serde(default, skip_serializing_if = "RouteSent::is_plain")]
    route_sent: RouteSent,
    /// Which try of this task the next dispatch is: 1 the first, raised each time
    /// the task goes out again after it went out once. Kept with the task, so a
    /// restart numbers on. Older stored tasks read back as their first try.
    #[serde(default = "first_attempt")]
    attempt: u32,
    /// The tasks that went out before this one in its place, to another target. See
    /// [`TaskDag::replace`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    instead_of: Vec<TaskId>,
    /// Whether the equipment trades signals with the robot over this pick or drop, as it
    /// went out last. Absent from older stored tasks, which read back as one it does not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    signalled: bool,
    /// Whether the port of this pick or drop had a payload sensor of its own as it went
    /// out last.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    port_senses: bool,
    /// Whether the robot's load sensor bore this pick or drop out as it was taken for done:
    /// aboard after a pick, empty after a drop.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    load_agreed: bool,
    /// Whether this pick, as it went out last, asked the robot to read the payload. One that
    /// never went out and is done by a person's word counts as one that did, where the type is
    /// read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    scan_asked: bool,
    /// Whether this pick or drop goes out to finish a payload stuck between the robot and
    /// the equipment, as a person found it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    midway: bool,
    /// Whether the payload of this pick or drop is aboard as it goes out again, by the word
    /// it was resumed on. `None` = nobody could tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aboard_again: Option<bool>,
    /// Wall clock, Unix ms, the fleet learned that this pick or drop was done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    done_at_ms: Option<u64>,
    /// Whether a person, not the robot's report, said that this pick or drop was done.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    said_done: bool,
    /// Whether the fleet took this pick or drop, which had stopped, for done by what it knew
    /// of the payload: neither the robot nor a person said that it was.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    taken_for_done: bool,
    /// The robot this pick or drop was done by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    done_by: Option<Uuid>,
    /// Whether the fleet reads payloads of the type this pick takes on, as it went out last.
    /// Unlike [`scan_asked`](Self::scan_asked) it holds for a robot that reads unasked too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    type_read: bool,
    /// Whether this pick or drop goes to a port, not to a node, as it went out last.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    at_port: bool,
    /// The identifier of the payload this drop put down, where the robot came to the mission
    /// with it aboard and it is known.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::persist::read_payload_id_if_any"
    )]
    brought: Option<String>,
    /// Whether a try of this pick or drop before this one was taken for done.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    done_before: bool,
    /// Whether the task was called off while its answer was still to come, and its robot turned
    /// out not to have taken it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    never_had: bool,
    /// The slot of the robot's payload deck this pick or drop works, as it went out last.
    /// `None` = the robot was told none, as one of one slot always is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    slot: Option<String>,
}

const fn first_attempt() -> u32 {
    1
}

impl Task {
    /// Create a `Pending` task of the given type with a fresh [`TaskId`].
    #[must_use]
    pub fn new(task_type: impl Into<String>) -> Self {
        Self {
            id: TaskId::new(),
            task_type: task_type.into(),
            target: None,
            required_capabilities: Vec::new(),
            parameters: HashMap::new(),
            depends_on: Vec::new(),
            state: TaskState::Pending,
            route: Vec::new(),
            route_sent: RouteSent::default(),
            attempt: first_attempt(),
            instead_of: Vec::new(),
            signalled: false,
            port_senses: false,
            load_agreed: false,
            scan_asked: false,
            midway: false,
            aboard_again: None,
            done_at_ms: None,
            said_done: false,
            taken_for_done: false,
            done_by: None,
            type_read: false,
            at_port: false,
            brought: None,
            done_before: false,
            never_had: false,
            slot: None,
        }
    }

    /// A task that does what this one was to do under a name of its own, `Pending` and never
    /// sent. It waits for nothing until it is put in a graph.
    #[must_use]
    pub(crate) fn anew(&self) -> Self {
        Self {
            id: TaskId::new(),
            depends_on: Vec::new(),
            state: TaskState::Pending,
            route: Vec::new(),
            route_sent: RouteSent::default(),
            attempt: first_attempt(),
            instead_of: Vec::new(),
            signalled: false,
            port_senses: false,
            load_agreed: false,
            scan_asked: false,
            midway: false,
            aboard_again: None,
            done_at_ms: None,
            said_done: false,
            taken_for_done: false,
            done_by: None,
            brought: None,
            never_had: false,
            slot: None,
            ..self.clone()
        }
    }

    /// [`Self::anew`] as the next try of this pick or drop, which was taken for done and is
    /// not: nothing is left on it of how that ended.
    ///
    /// It takes a name of its own, unlike a step that stopped: a robot's word that it
    /// finished names the task and not the try, so one of the try before would end this one.
    #[must_use]
    pub(crate) fn not_done_after_all(&self) -> Self {
        Self {
            attempt: self.attempt + 1,
            done_before: true,
            // Where its payload is by what it did, until it goes out again.
            slot: self.slot.clone(),
            ..self.anew()
        }
    }

    /// Override the generated id (e.g. when rehydrating from storage).
    #[must_use]
    pub fn with_id(mut self, id: TaskId) -> Self {
        self.id = id;
        self
    }

    /// Set the navigation/work target node.
    #[must_use]
    pub fn with_target(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }

    /// Point the task at another target.
    pub fn retarget(&mut self, target: impl Into<String>) {
        self.target = Some(target.into());
    }

    /// Require a capability for allocation.
    #[must_use]
    pub fn with_capability(mut self, capability: impl Into<String>) -> Self {
        self.required_capabilities
            .push(CapabilityId::new(capability));
        self
    }

    /// Attach a task-specific parameter.
    #[must_use]
    pub fn with_param(mut self, key: impl Into<String>, value: Value) -> Self {
        self.parameters.insert(key.into(), value);
        self
    }

    /// Declare that this task depends on `dependency` completing first.
    #[must_use]
    pub fn with_dependency(mut self, dependency: TaskId) -> Self {
        self.depends_on.push(dependency);
        self
    }

    /// This task's id.
    #[must_use]
    pub fn id(&self) -> TaskId {
        self.id
    }

    /// The task type identifier (e.g. `"navigate"`, `"dock"`).
    #[must_use]
    pub fn task_type(&self) -> &str {
        &self.task_type
    }

    /// The target node, if any.
    #[must_use]
    pub fn target(&self) -> Option<&str> {
        self.target.as_deref()
    }

    /// Capabilities required to allocate this task.
    #[must_use]
    pub fn required_capabilities(&self) -> &[CapabilityId] {
        &self.required_capabilities
    }

    /// Task-specific parameters.
    #[must_use]
    pub fn parameters(&self) -> &HashMap<String, Value> {
        &self.parameters
    }

    /// Ids of tasks that must complete before this one may start.
    #[must_use]
    pub fn dependencies(&self) -> &[TaskId] {
        &self.depends_on
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn state(&self) -> TaskState {
        self.state
    }

    /// The route node ids the robot accepted with this task, empty if none.
    #[must_use]
    pub fn route(&self) -> &[String] {
        &self.route
    }

    /// What [`route`](Self::route) was sent with.
    #[must_use]
    pub fn route_sent(&self) -> &RouteSent {
        &self.route_sent
    }

    /// Record the route the robot accepted with this task, as one that names no
    /// layout and starts at its first node.
    pub fn record_route(&mut self, route: Vec<String>) {
        self.record_sent_route(route, RouteSent::default());
    }

    /// Record the route the robot accepted with this task and what it was sent
    /// with, so a restart computes the name the robot gives for it.
    pub fn record_sent_route(&mut self, route: Vec<String>, sent: RouteSent) {
        self.route = route;
        self.route_sent = sent;
    }

    /// Build the dispatch payload sent to a robot adapter. See ADR-001.
    ///
    /// The orchestration `Task` is the durable entity; [`TaskSpec`] is the
    /// transport DTO derived from it at dispatch time. `bind` types the target's
    /// place id against the world in force now, so the binding and the rest of
    /// what the dispatch resolves come from the same world. See ADR-085.
    #[must_use]
    pub fn to_task_spec(&self, bind: impl FnOnce(&str) -> TaskBinding) -> TaskSpec {
        TaskSpec {
            doors: Vec::new(),
            released_until: None,
            released_beyond_mm: 0,
            task_id: self.id.as_uuid(),
            task_type: self.task_type.clone(),
            target: self.target.as_deref().map(bind),
            required_capabilities: self.required_capabilities.clone(),
            // The task does not know its mission; the dispatch path sets the mission
            // grouping, source, and upstream external id from the mission and order that
            // own it. The dependencies it does know. See ADR-052 §4.
            mission_id: None,
            depends_on: self.depends_on.iter().map(TaskId::as_uuid).collect(),
            mission_source: None,
            external_id: None,
            parameters: self.parameters.clone(),
            equipment: None,
            attempt: self.attempt,
            // The dispatch path adds the route and the layout it planned on.
            route: Vec::new(),
            layout: None,
            stay_docked: false,
            starts_on_link: false,
            rejoin: false,
            // The robot's load is the fleet's to know, not the task's.
            load: probe_fleet_interface::LoadAboard::Unknown,
            // Nor is the payload type: the order names it.
            payload: None,
            // What a pick reads is for the dispatch path to say.
            scan: None,
        }
    }

    /// The tasks that went out before this one in its place. A robot may still be on one,
    /// or say later how it ended.
    #[must_use]
    pub fn instead_of(&self) -> &[TaskId] {
        &self.instead_of
    }

    /// Which try of this task the next dispatch is.
    #[must_use]
    pub fn attempt(&self) -> u32 {
        self.attempt
    }

    /// Whether the task went out before it was put back to go out again, under this name or
    /// as one it stands [instead of](Self::instead_of).
    #[must_use]
    pub fn went_out_before(&self) -> bool {
        self.attempt > 1 || !self.instead_of.is_empty()
    }

    /// Whether some of it went to a robot: it did, or was sent to one before. One called off
    /// that its robot never took did not.
    #[must_use]
    pub(crate) fn went_out(&self) -> bool {
        let never = match self.state {
            TaskState::Pending => true,
            TaskState::Cancelled => self.never_had,
            _ => false,
        };
        self.went_out_before() || !never
    }

    /// Notes whether the robot it was sent to never took it.
    pub(crate) const fn note_never_had(&mut self, never_had: bool) {
        self.never_had = never_had;
    }

    /// The slot of the robot's payload deck this pick or drop works, as it went out last.
    #[must_use]
    pub(crate) fn slot(&self) -> Option<&str> {
        self.slot.as_deref()
    }

    /// Notes the slot the robot is told to work as the pick or drop goes out.
    pub(crate) fn note_slot(&mut self, slot: Option<String>) {
        self.slot = slot;
    }

    /// Whether the equipment confirms this pick or drop: it went out to a port that trades
    /// signals over it, whatever that port runs since.
    #[must_use]
    pub(crate) fn is_signalled(&self) -> bool {
        self.signalled
    }

    /// Notes whether the equipment trades signals over the pick or drop as it goes out.
    pub(crate) fn note_signalled(&mut self, signalled: bool) {
        self.signalled = signalled;
    }

    /// Whether the port of this pick or drop had a payload sensor of its own as it went out.
    #[must_use]
    pub(crate) fn port_senses(&self) -> bool {
        self.port_senses
    }

    /// Notes whether the port has a payload sensor as the pick or drop goes out.
    pub(crate) fn note_port_senses(&mut self, senses: bool) {
        self.port_senses = senses;
    }

    /// Whether the robot's load sensor bore this pick or drop out as it was taken for done.
    #[must_use]
    pub(crate) fn load_agreed(&self) -> bool {
        self.load_agreed
    }

    /// Notes whether the robot's load sensor bears this pick or drop out.
    pub(crate) fn note_load_agreed(&mut self, agreed: bool) {
        self.load_agreed = agreed;
    }

    /// Notes that neither the equipment's signals nor a sensor bears this pick or drop out.
    pub(crate) fn note_borne_out_by_nothing(&mut self) {
        self.signalled = false;
        self.port_senses = false;
        self.load_agreed = false;
    }

    /// Whether this pick, as it went out last, asked the robot to read the payload.
    #[must_use]
    pub(crate) fn scan_asked(&self) -> bool {
        self.scan_asked
    }

    /// Notes whether this pick asks the robot to read the payload as it goes out.
    pub(crate) fn note_scan_asked(&mut self, asked: bool) {
        self.scan_asked = asked;
    }

    /// When the fleet learned that this pick or drop was done (wall clock, Unix ms).
    #[must_use]
    pub(crate) fn done_at_ms(&self) -> Option<u64> {
        self.done_at_ms
    }

    /// Whether a person said that this pick or drop was done.
    #[must_use]
    pub(crate) fn is_said_done(&self) -> bool {
        self.said_done
    }

    /// Whether this pick or drop was taken for done with no word of the robot's: a person said
    /// so, or the fleet knew where the payload was.
    #[must_use]
    pub(crate) fn is_done_unreported(&self) -> bool {
        self.said_done || self.taken_for_done
    }

    /// Notes that the fleet learned at `at_ms` that this pick or drop was done. The first
    /// word of it stands.
    pub(crate) fn note_done(&mut self, at_ms: u64) {
        self.done_at_ms.get_or_insert(at_ms);
    }

    /// Notes that it is a person who says this pick or drop was done.
    pub(crate) fn note_said_done(&mut self) {
        self.said_done = true;
    }

    /// Notes that the fleet takes this pick or drop for done by what it knows of the payload.
    pub(crate) fn note_taken_for_done(&mut self) {
        self.taken_for_done = true;
    }

    /// The robot this pick or drop was done by.
    #[must_use]
    pub(crate) const fn done_by(&self) -> Option<Uuid> {
        self.done_by
    }

    /// Notes which robot did this pick or drop. The first word of it stands.
    pub(crate) fn note_done_by(&mut self, robot: Uuid) {
        self.done_by.get_or_insert(robot);
    }

    /// Whether the fleet read payloads of the type this pick takes on as it went out.
    #[must_use]
    pub(crate) const fn is_type_read(&self) -> bool {
        self.type_read
    }

    /// Notes whether the fleet reads payloads of the type this pick takes on as it goes out.
    pub(crate) const fn note_type_read(&mut self, read: bool) {
        self.type_read = read;
    }

    /// Whether this pick or drop went to a port, not to a node.
    #[must_use]
    pub(crate) const fn is_at_port(&self) -> bool {
        self.at_port
    }

    /// Notes whether this pick or drop goes to a port as it goes out.
    pub(crate) const fn note_at_port(&mut self, at_port: bool) {
        self.at_port = at_port;
    }

    /// The identifier of the payload this drop put down, where that was aboard before the
    /// mission and is known.
    #[must_use]
    pub(crate) fn brought(&self) -> Option<&str> {
        self.brought.as_deref()
    }

    /// Notes which payload, aboard since before the mission, this drop put down.
    pub(crate) fn note_brought(&mut self, payload_id: Option<String>) {
        self.brought = payload_id;
    }

    /// Whether this pick or drop was taken for done on a try before this one.
    #[must_use]
    pub(crate) const fn is_done_before(&self) -> bool {
        self.done_before
    }

    /// Whether the robot is to finish this pick or drop from midway.
    #[must_use]
    pub(crate) fn is_midway(&self) -> bool {
        self.midway
    }

    /// Notes whether a person has the robot finish this pick or drop from midway.
    pub(crate) fn note_midway(&mut self, midway: bool) {
        self.midway = midway;
    }

    /// Whether the payload of this pick or drop is aboard as it goes out again, where that
    /// is known.
    #[must_use]
    pub(crate) const fn aboard_again(&self) -> Option<bool> {
        self.aboard_again
    }

    /// Notes whether the payload of this pick or drop is aboard as it goes out again.
    pub(crate) const fn note_aboard_again(&mut self, aboard: Option<bool>) {
        self.aboard_again = aboard;
    }

    /// Put the task back to `Pending` to go out again. A task that had gone out
    /// takes the next attempt, so a late report about the last one is told from a
    /// report about this one.
    pub fn go_again(&mut self) {
        if self.state != TaskState::Pending {
            self.attempt += 1;
        }
        self.state = TaskState::Pending;
    }

    /// Allocate a `Pending` task to a robot, or re-allocate a `Failed` one.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidTaskTransition`] unless the task is
    /// `Pending` or `Failed`.
    pub fn assign(&mut self) -> Result<(), FleetDomainError> {
        let again = self.state == TaskState::Failed;
        self.transition(TaskState::Assigned)?;
        if again {
            self.attempt += 1;
        }
        Ok(())
    }

    /// Dispatch an `Assigned` task to its robot adapter.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidTaskTransition`] unless the task is
    /// `Assigned`.
    pub fn dispatch(&mut self) -> Result<(), FleetDomainError> {
        self.transition(TaskState::Dispatched)
    }

    /// Mark a `Dispatched` task as started by the robot.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidTaskTransition`] unless the task is
    /// `Dispatched`.
    pub fn start(&mut self) -> Result<(), FleetDomainError> {
        self.transition(TaskState::InProgress)
    }

    /// Complete an `InProgress` task.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidTaskTransition`] unless the task is
    /// `InProgress`.
    pub fn complete(&mut self) -> Result<(), FleetDomainError> {
        self.transition(TaskState::Completed)
    }

    /// Fail an `InProgress` task (it may later be reassigned via [`assign`]).
    ///
    /// [`assign`]: Self::assign
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidTaskTransition`] unless the task is
    /// `InProgress`.
    pub fn fail(&mut self) -> Result<(), FleetDomainError> {
        self.transition(TaskState::Failed)
    }

    /// Cancel an `Assigned` or `InProgress` task via an interrupt.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidTaskTransition`] unless the task is
    /// `Assigned` or `InProgress`.
    pub fn cancel(&mut self) -> Result<(), FleetDomainError> {
        self.transition(TaskState::Cancelled)
    }

    /// Force this task's state from a robot's recovery report, bypassing the
    /// transition FSM. See ADR-051.
    ///
    /// The normal `assign`/`dispatch`/`start`/`complete` methods gate on
    /// [`TaskState::can_transition_to`] because the fleet is *choosing* the move.
    /// A restart recovery is different: the robot holds the execution ground truth
    /// the fleet lost, so its report is authoritative, not a step to validate. A
    /// robot that comes back reporting a task done, or in progress, may have
    /// skipped the intermediate states the fleet never saw (it was down). The caller
    /// ([`FleetCore::reconcile_mission_progress`]) keeps this forward-only — it
    /// never un-completes a task — so bypassing the FSM here cannot rewind state.
    ///
    /// [`FleetCore::reconcile_mission_progress`]: crate::fleet_core::FleetCore::reconcile_mission_progress
    pub fn reconcile_state(&mut self, state: TaskState) {
        self.set_state(state);
    }

    /// Takes `state`. A task that is out, or done, is with a robot whatever its last try came
    /// to.
    fn set_state(&mut self, state: TaskState) {
        self.never_had &= matches!(state, TaskState::Pending | TaskState::Cancelled);
        self.state = state;
    }

    fn transition(&mut self, to: TaskState) -> Result<(), FleetDomainError> {
        if self.state.can_transition_to(to) {
            self.set_state(to);
            Ok(())
        } else {
            Err(FleetDomainError::InvalidTaskTransition {
                from: self.state,
                to,
            })
        }
    }
}

/// A directed acyclic graph of [`Task`]s with their dependency edges.
///
/// Acyclicity, dependency-reference validity, id uniqueness, and non-emptiness
/// are enforced at construction, so any `TaskDag` value is well-formed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskDag {
    tasks: Vec<Task>,
}

impl TaskDag {
    /// Build a validated DAG from `tasks` (each task carries its own
    /// dependencies via [`Task::with_dependency`]).
    ///
    /// # Errors
    /// - [`FleetDomainError::EmptyTaskDag`] if `tasks` is empty.
    /// - [`FleetDomainError::DuplicateTask`] if two tasks share an id.
    /// - [`FleetDomainError::UnknownDependency`] if a dependency id is not in
    ///   the task set.
    /// - [`FleetDomainError::TaskDagCycle`] if the dependencies form a cycle.
    pub fn new(tasks: Vec<Task>) -> Result<Self, FleetDomainError> {
        if tasks.is_empty() {
            return Err(FleetDomainError::EmptyTaskDag);
        }

        let mut ids = HashSet::with_capacity(tasks.len());
        for task in &tasks {
            if !ids.insert(task.id()) {
                return Err(FleetDomainError::DuplicateTask(task.id()));
            }
        }

        for task in &tasks {
            for dep in task.dependencies() {
                if !ids.contains(dep) {
                    return Err(FleetDomainError::UnknownDependency(*dep));
                }
            }
        }

        let mut dag = Self { tasks };
        // Validate acyclicity; the order itself is discarded here.
        dag.topological_order()?;
        // A non-linear DAG can only run on a robot that executes an arbitrary
        // dependency graph — VDA5050's linear `sequenceId` cannot carry fan-in or
        // fan-out. The structure declares the requirement: stamp `dag_execution` so the
        // capability matcher refuses a VDA5050-tier robot that lacks it. A linear chain
        // stays unstamped and attaches to any capable robot. See ADR-052.
        if dag.is_nonlinear() {
            let cap = CapabilityId::new(capability::DAG_EXECUTION);
            for task in &mut dag.tasks {
                if !task.required_capabilities.contains(&cap) {
                    task.required_capabilities.push(cap.clone());
                }
            }
        }
        Ok(dag)
    }

    /// Whether this DAG is more than a linear chain — some task has more than
    /// one dependency (fan-in) or is a dependency of more than one task
    /// (fan-out). A linear chain is exactly what VDA5050's `sequenceId` can
    /// express; anything beyond needs a robot that runs an arbitrary graph
    /// ([`capability::DAG_EXECUTION`], ADR-052).
    #[must_use]
    pub fn is_nonlinear(&self) -> bool {
        // fan-in: any task with more than one dependency.
        if self.tasks.iter().any(|t| t.dependencies().len() > 1) {
            return true;
        }
        // fan-out: any task that more than one task depends on.
        let mut out_degree: HashMap<TaskId, usize> = HashMap::new();
        for task in &self.tasks {
            for dep in task.dependencies() {
                *out_degree.entry(*dep).or_default() += 1;
            }
        }
        out_degree.values().any(|&d| d > 1)
    }

    /// All tasks, in insertion order.
    #[must_use]
    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    /// Number of tasks.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Always `false` — a valid DAG has at least one task.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// Borrow a task by id.
    #[must_use]
    pub fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id() == id)
    }

    /// Mutably borrow a task by id (e.g. to drive a state transition).
    #[must_use]
    pub fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id() == id)
    }

    /// Puts `new` in the place of `old`: it waits for what `old` waited for, and what waited
    /// for `old` waits for it. Returns whether `old` was there.
    ///
    /// A drive that went out is replaced, not pointed at another target nor sent again as it
    /// was: a robot's word that it finished names the task, and says neither where to nor
    /// when. One that comes late would be taken for the new one's.
    pub(crate) fn replace(&mut self, old: TaskId, mut new: Task) -> bool {
        let Some(place) = self.tasks.iter().position(|t| t.id == old) else {
            return false;
        };
        let was = &self.tasks[place];
        new.depends_on.clone_from(&was.depends_on);
        new.instead_of.clone_from(&was.instead_of);
        new.instead_of.push(old);
        let new_id = new.id;
        self.tasks[place] = new;
        let waiting = self.tasks.iter_mut().flat_map(|t| &mut t.depends_on);
        for waited_for in waiting.filter(|id| **id == old) {
            *waited_for = new_id;
        }
        true
    }

    /// Puts `new` between `before` and what `before` waits for. Returns whether `before`
    /// was there.
    pub(crate) fn insert_before(&mut self, before: TaskId, mut new: Task) -> bool {
        let Some(place) = self.tasks.iter().position(|t| t.id == before) else {
            return false;
        };
        let waits = &mut self.tasks[place].depends_on;
        new.depends_on = std::mem::replace(waits, vec![new.id]);
        self.tasks.insert(place, new);
        true
    }

    /// Takes `task` out: what waited for it waits for what it waited for.
    pub(crate) fn remove(&mut self, task: TaskId) {
        let Some(place) = self.tasks.iter().position(|t| t.id == task) else {
            return;
        };
        let gone = self.tasks.remove(place);
        for waiting in &mut self.tasks {
            if let Some(at) = waiting.depends_on.iter().position(|id| *id == task) {
                let waits = gone.depends_on.iter().copied();
                waiting.depends_on.splice(at..=at, waits);
            }
        }
    }

    /// Adds `new`, to be done after `after`.
    pub(crate) fn append_after(&mut self, after: TaskId, new: Task) {
        self.tasks.push(new.with_dependency(after));
    }

    /// Tasks with no dependencies — the entry points of the graph.
    #[must_use]
    pub fn roots(&self) -> Vec<TaskId> {
        self.tasks
            .iter()
            .filter(|t| t.dependencies().is_empty())
            .map(Task::id)
            .collect()
    }

    /// Tasks whose dependencies are all in `completed` and which are not
    /// themselves in `completed` — the set eligible to run next.
    #[must_use]
    pub fn ready_tasks(&self, completed: &HashSet<TaskId>) -> Vec<TaskId> {
        self.tasks
            .iter()
            .filter(|t| !completed.contains(&t.id()))
            .filter(|t| t.dependencies().iter().all(|d| completed.contains(d)))
            .map(Task::id)
            .collect()
    }

    /// A dependency-respecting linear order via Kahn's algorithm.
    ///
    /// Deterministic: ties are broken by insertion order.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::TaskDagCycle`] if no such order exists.
    pub fn topological_order(&self) -> Result<Vec<TaskId>, FleetDomainError> {
        let mut in_degree: HashMap<TaskId, usize> = self
            .tasks
            .iter()
            .map(|t| (t.id(), t.dependencies().len()))
            .collect();

        // dependency -> tasks that depend on it
        let mut dependents: HashMap<TaskId, Vec<TaskId>> = HashMap::new();
        for task in &self.tasks {
            for dep in task.dependencies() {
                dependents.entry(*dep).or_default().push(task.id());
            }
        }

        // Seed with zero-dependency tasks in insertion order (determinism).
        let mut queue: VecDeque<TaskId> = self
            .tasks
            .iter()
            .map(Task::id)
            .filter(|id| in_degree[id] == 0)
            .collect();

        let mut order = Vec::with_capacity(self.tasks.len());
        while let Some(id) = queue.pop_front() {
            order.push(id);
            if let Some(children) = dependents.get(&id) {
                for child in children {
                    if let Some(degree) = in_degree.get_mut(child) {
                        *degree -= 1;
                        if *degree == 0 {
                            queue.push_back(*child);
                        }
                    }
                }
            }
        }

        if order.len() == self.tasks.len() {
            Ok(order)
        } else {
            Err(FleetDomainError::TaskDagCycle)
        }
    }
}

#[cfg(test)]
mod tests {
    /// That a robot never took a task is said of its last try: sent once more it is not known
    /// again. It is kept with the task.
    #[test]
    fn a_task_sent_again_may_be_had_again() {
        let mut task = Task::new("navigate");
        let mut called_off = task.clone();
        called_off.assign().unwrap();
        called_off.cancel().unwrap();
        assert!(called_off.went_out(), "its answer is yet to come");
        called_off.note_never_had(true);
        let kept = serde_json::to_value(&called_off).unwrap();
        let kept: Task = serde_json::from_value(kept).unwrap();
        assert!(!kept.went_out());

        task.note_never_had(true);
        let mut again = task.clone();
        again.assign().unwrap();
        again.cancel().unwrap();
        assert!(again.went_out(), "counted as sent");
        let mut runs = task;
        runs.reconcile_state(TaskState::InProgress);
        runs.cancel().unwrap();
        assert!(runs.went_out(), "its robot was heard on it");
    }

    /// The next dispatch is the next try only once the task went out: a task put
    /// back before it ever went keeps its first, and reassigning a failed one
    /// takes the next.
    #[test]
    fn a_task_takes_the_next_try_only_after_it_went_out() {
        let mut task = Task::new("navigate");
        assert_eq!(task.attempt(), 1);
        task.go_again();
        assert_eq!(task.attempt(), 1, "never went out");

        task.assign().unwrap();
        task.dispatch().unwrap();
        task.go_again();
        assert_eq!(task.attempt(), 2);
        assert_eq!(task.state(), TaskState::Pending);

        task.assign().unwrap();
        task.dispatch().unwrap();
        task.fail().unwrap();
        task.assign().unwrap();
        assert_eq!(task.attempt(), 3, "a failed task given out again");
        assert_eq!(task.to_task_spec(|p| TaskBinding::node(p)).attempt, 3);
    }

    use super::*;

    #[test]
    fn task_happy_path_transitions() {
        let mut task = Task::new("navigate").with_target("NODE-7");
        assert_eq!(task.state(), TaskState::Pending);
        task.assign().unwrap();
        task.dispatch().unwrap();
        task.start().unwrap();
        task.complete().unwrap();
        assert_eq!(task.state(), TaskState::Completed);
        assert!(task.state().is_terminal());
    }

    #[test]
    fn task_rejects_illegal_transition() {
        let mut task = Task::new("dock");
        let err = task.start().unwrap_err();
        assert_eq!(
            err,
            FleetDomainError::InvalidTaskTransition {
                from: TaskState::Pending,
                to: TaskState::InProgress,
            }
        );
    }

    #[test]
    fn failed_task_can_be_reassigned() {
        let mut task = Task::new("navigate");
        task.assign().unwrap();
        task.dispatch().unwrap();
        task.start().unwrap();
        task.fail().unwrap();
        assert_eq!(task.state(), TaskState::Failed);
        // Reassign: Failed -> Assigned.
        task.assign().unwrap();
        assert_eq!(task.state(), TaskState::Assigned);
    }

    #[test]
    fn task_can_be_cancelled_in_progress() {
        let mut task = Task::new("navigate");
        task.assign().unwrap();
        task.dispatch().unwrap();
        task.start().unwrap();
        task.cancel().unwrap();
        assert_eq!(task.state(), TaskState::Cancelled);
    }

    /// A recorded route is stored with the task, and a task stored before routes
    /// were recorded reads back with none.
    #[test]
    fn a_recorded_route_is_stored_and_an_older_task_reads_back_without_one() {
        let mut task = Task::new("navigate").with_target("B");
        let bare = serde_json::to_value(&task).unwrap();
        assert!(bare.get("route").is_none(), "nothing written while empty");
        assert!(
            serde_json::from_value::<Task>(bare)
                .unwrap()
                .route()
                .is_empty()
        );

        task.record_route(vec!["A".into(), "B".into()]);
        let stored = serde_json::to_value(&task).unwrap();
        assert_eq!(serde_json::from_value::<Task>(stored).unwrap(), task);
    }

    /// What a route was sent with is stored with it, and a task stored before
    /// that reads back as a route that names no layout and starts at its first
    /// node: the name computed for it may then not be the robot's, and the
    /// robot is asked.
    #[test]
    fn what_a_route_was_sent_with_is_stored_and_an_older_task_reads_back_plain() {
        let mut task = Task::new("navigate").with_target("B");
        let nodes: Vec<String> = vec!["A".into(), "B".into()];
        task.record_route(nodes.clone());
        let older = serde_json::to_value(&task).unwrap();
        assert!(
            older.get("route_sent").is_none(),
            "nothing written while plain"
        );
        let read = serde_json::from_value::<Task>(older).unwrap();
        assert!(read.route_sent().is_plain());
        assert_eq!(
            read.route_sent().hash(&nodes),
            route_hash(None, false, false, &nodes)
        );

        let sent = RouteSent {
            layout: Some(LayoutRef {
                map: "plant".into(),
                hash: "ab12".into(),
            }),
            starts_on_link: true,
            rejoin: false,
        };
        task.record_sent_route(nodes.clone(), sent.clone());
        let stored = serde_json::to_value(&task).unwrap();
        let read = serde_json::from_value::<Task>(stored).unwrap();
        assert_eq!(read.route_sent(), &sent);
        assert_eq!(
            read.route_sent().hash(&nodes),
            route_hash(sent.layout.as_ref(), true, false, &nodes)
        );
    }

    #[test]
    fn to_task_spec_preserves_identity_and_fields() {
        let task = Task::new("dock")
            .with_target("DOCK-1")
            .with_capability("docking")
            .with_param("slot", serde_json::json!(3));
        let spec = task.to_task_spec(|place| TaskBinding::node(place));
        assert_eq!(spec.task_id, task.id().as_uuid());
        assert_eq!(spec.task_type, "dock");
        assert_eq!(spec.target.as_ref().map(TaskBinding::place), Some("DOCK-1"));
        assert_eq!(spec.required_capabilities, task.required_capabilities());
        assert_eq!(spec.parameters["slot"], serde_json::json!(3));
    }

    #[test]
    fn dag_rejects_empty() {
        assert_eq!(
            TaskDag::new(vec![]).unwrap_err(),
            FleetDomainError::EmptyTaskDag
        );
    }

    #[test]
    fn dag_rejects_duplicate_ids() {
        let a = Task::new("a");
        let dup = Task::new("b").with_id(a.id());
        assert_eq!(
            TaskDag::new(vec![a.clone(), dup]).unwrap_err(),
            FleetDomainError::DuplicateTask(a.id())
        );
    }

    #[test]
    fn dag_rejects_unknown_dependency() {
        let ghost = TaskId::new();
        let a = Task::new("a").with_dependency(ghost);
        assert_eq!(
            TaskDag::new(vec![a]).unwrap_err(),
            FleetDomainError::UnknownDependency(ghost)
        );
    }

    #[test]
    fn dag_detects_cycle() {
        // a -> b -> a
        let a = Task::new("a");
        let b = Task::new("b");
        let a = a.clone().with_dependency(b.id());
        let b = b.with_dependency(a.id());
        assert_eq!(
            TaskDag::new(vec![a, b]).unwrap_err(),
            FleetDomainError::TaskDagCycle
        );
    }

    #[test]
    fn dag_topological_order_respects_dependencies() {
        // root -> mid -> leaf
        let root = Task::new("root");
        let mid = Task::new("mid").with_dependency(root.id());
        let leaf = Task::new("leaf").with_dependency(mid.id());
        let (rid, midd, lid) = (root.id(), mid.id(), leaf.id());
        // Provide out of order to prove the sort works.
        let dag = TaskDag::new(vec![leaf, mid, root]).unwrap();
        assert_eq!(dag.topological_order().unwrap(), vec![rid, midd, lid]);
        assert_eq!(dag.roots(), vec![rid]);
        assert_eq!(dag.len(), 3);
    }

    #[test]
    fn dag_ready_tasks_tracks_completion_frontier() {
        let root = Task::new("root");
        let a = Task::new("a").with_dependency(root.id());
        let b = Task::new("b").with_dependency(root.id());
        let (rid, aid, bid) = (root.id(), a.id(), b.id());
        let dag = TaskDag::new(vec![root, a, b]).unwrap();

        // Nothing done yet: only the root is ready.
        assert_eq!(dag.ready_tasks(&HashSet::new()), vec![rid]);

        // Root done: a and b unblocked.
        let mut completed = HashSet::new();
        completed.insert(rid);
        let mut ready = dag.ready_tasks(&completed);
        ready.sort();
        let mut expected = vec![aid, bid];
        expected.sort();
        assert_eq!(ready, expected);
    }

    #[test]
    fn dag_serde_roundtrip() {
        let root = Task::new("root");
        let leaf = Task::new("leaf").with_dependency(root.id());
        let dag = TaskDag::new(vec![root, leaf]).unwrap();
        let json = serde_json::to_string(&dag).unwrap();
        let parsed: TaskDag = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, dag);
    }

    #[test]
    fn a_nonlinear_dag_requires_dag_execution_on_every_task() {
        // fan-in: a join task depends on two branches — VDA5050's linear
        // sequenceId cannot express this.
        let left = Task::new("navigate");
        let right = Task::new("navigate");
        let (l, r) = (left.id(), right.id());
        let join = Task::new("navigate").with_dependency(l).with_dependency(r);
        let dag = TaskDag::new(vec![left, right, join]).unwrap();

        assert!(dag.is_nonlinear());
        let dag_exec = CapabilityId::new(capability::DAG_EXECUTION);
        for task in dag.tasks() {
            assert!(
                task.required_capabilities().contains(&dag_exec),
                "the structure should have declared dag_execution on every task"
            );
        }
    }

    #[test]
    fn a_linear_chain_stays_unstamped() {
        // root -> mid -> leaf: a plain sequence any capable robot can run.
        let root = Task::new("navigate");
        let mid = Task::new("navigate").with_dependency(root.id());
        let leaf = Task::new("navigate").with_dependency(mid.id());
        let dag = TaskDag::new(vec![root, mid, leaf]).unwrap();

        assert!(!dag.is_nonlinear());
        let dag_exec = CapabilityId::new(capability::DAG_EXECUTION);
        assert!(
            dag.tasks()
                .iter()
                .all(|t| !t.required_capabilities().contains(&dag_exec)),
            "a linear chain must not demand a DAG-capable robot"
        );
    }

    /// The slot a step went out to is kept with it and left out where there is none, and a
    /// version that does not know a field reads past it.
    #[test]
    fn a_slot_is_kept_with_its_step_and_an_unknown_field_is_read_past() {
        let mut step = Task::new("pick");
        let bare = serde_json::to_value(&step).unwrap();
        assert!(bare.get("slot").is_none(), "{bare}");
        step.note_slot(Some("A1".to_owned()));
        let mut kept = serde_json::to_value(&step).unwrap();
        assert_eq!(kept["slot"], "A1");
        kept["of_a_later_version"] = serde_json::json!("x");
        assert_eq!(serde_json::from_value::<Task>(kept).unwrap(), step);

        assert_eq!(step.not_done_after_all().slot(), Some("A1"));
        assert_eq!(step.anew().slot(), None, "for whichever robot has it next");
    }
}

//! Fleet decision core — the I/O-free heart of the Dual-Loop tick (ADR-015 §1).
//!
//! [`FleetCore`] owns the orchestration brain (missions, the three plugins, the
//! event log, and the sim clock) and performs the *decision* half of a tick:
//! fold in robot events, allocate ready tasks to available robots, and decide
//! what to dispatch. It deliberately owns **no** robot sessions and touches
//! **no** channels — the caller gathers [`RobotInput`]s from wherever the
//! sessions live and applies the resulting [`TickDecision`].
//!
//! Two callers share this core (so the decision logic lives in exactly one place):
//!
//! - [`FleetServer`](crate::server::FleetServer) — synchronous, single-threaded,
//!   owns the sessions directly and drives the core from one thread.
//! - [`FleetRuntime`](crate::runtime::FleetRuntime) — asynchronous, one tokio
//!   Actor per robot feeding the core over channels (ADR-015 §2–§5).

use std::collections::{HashMap, HashSet};

use probe_clock::{DeterminismLevel, SimClock};
use probe_event::types::{EventEnvelope, SimTime};
use probe_event::{EventLog, ProbeEvent};
use probe_fleet_interface::{Capabilities, Interrupt, RobotTaskEvent, TaskSpec};
use probe_orchestration::{
    AllocationContext, ExecutionPlan, PlanError, PlanRequest, PlannerPort, RobotView,
    SchedulerPort, TaskView, TrafficContext, TrafficDecision, TrafficPort, ZoneOccupancy,
    ZoneRequest,
};
use probe_world::{Pose, RouteGraph, Zone};
use uuid::Uuid;

use crate::ids::{MissionId, TaskId};
use crate::mission::{Mission, MissionState};
use crate::task::{Task, TaskState};

/// Default Fleet tick period — 5 Hz (ADR-015 §1).
pub const DEFAULT_TICK_DT_MS: u64 = 200;

/// The Fleet's topological view of the site: the route graph (snap a robot pose
/// to a node, route between nodes) plus the zones (per-hop traffic arbitration).
///
/// Optional on [`FleetCore`] — with no world configured the tick skips planner /
/// traffic auto-wiring and behaves as a pure allocator + dispatcher (preserving
/// the pre-world behaviour and tests).
#[derive(Debug, Clone)]
pub struct WorldContext {
    graph: RouteGraph,
    zones: Vec<Zone>,
}

impl WorldContext {
    /// Build a world view from a route graph and its zones.
    #[must_use]
    pub fn new(graph: RouteGraph, zones: Vec<Zone>) -> Self {
        Self { graph, zones }
    }

    /// The id of the zone whose polygon contains `(x, y)`, if any (first match).
    fn zone_of(&self, x: f64, y: f64) -> Option<&str> {
        self.zones
            .iter()
            .find(|z| z.polygon.contains_point(x, y))
            .map(|z| z.id.as_str())
    }

    /// The graph node id nearest to `(x, y)`.
    fn nearest_node_id(&self, x: f64, y: f64) -> Option<&str> {
        self.graph.nearest_node(x, y).map(|n| n.id.as_str())
    }

    /// The next zone along `route` a robot at `(x, y)` would enter: the first
    /// route node, at or beyond the robot's current position, whose zone differs
    /// from `cur_zone`. `None` if the robot is already in its final zone.
    fn next_hop_zone(
        &self,
        route: &[String],
        x: f64,
        y: f64,
        cur_zone: Option<&str>,
    ) -> Option<String> {
        let here = Pose::new(x, y, 0.0);
        let start = route
            .iter()
            .enumerate()
            .filter_map(|(i, id)| self.graph.get_node(id).map(|n| (i, n)))
            .min_by(|(_, a), (_, b)| {
                a.position
                    .distance_to(&here)
                    .total_cmp(&b.position.distance_to(&here))
            })
            .map_or(0, |(i, _)| i);

        route[start..].iter().find_map(|node_id| {
            let node = self.graph.get_node(node_id)?;
            let zone = self.zone_of(node.position.x, node.position.y);
            (zone != cur_zone).then(|| zone.map(str::to_string))?
        })
    }
}

/// Producer label for emitted events.
const PRODUCER: &str = "fleet";

/// Summary of one tick's effects (observability / tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TickReport {
    /// Simulated time after this tick (ms).
    pub sim_time_ms: u64,
    /// Allocations the scheduler produced.
    pub allocations: usize,
    /// Tasks actually dispatched (adapter accepted).
    pub dispatched: usize,
    /// Missions that completed this tick.
    pub missions_completed: usize,
}

/// One robot's contribution to a tick, gathered by the I/O layer before the
/// core decides. Equivalent to what the synchronous tick used to read inline
/// from each [`RobotSession`](crate::session::RobotSession).
#[derive(Debug, Clone)]
pub struct RobotInput {
    /// Robot identifier (boundary `Uuid`).
    pub robot_id: Uuid,
    /// The robot's declared capabilities.
    pub capabilities: Capabilities,
    /// Whether the robot can take new work right now (healthy + idle).
    pub available: bool,
    /// Whether the circuit breaker has tripped this robot (excluded from dispatch).
    pub tripped: bool,
    /// The robot's latest 2D position (metres) — used to snap to a route node
    /// and to compute zone occupancy for per-hop traffic.
    pub position: (f64, f64),
    /// Task events drained from the robot since the last tick.
    pub task_events: Vec<RobotTaskEvent>,
}

/// A task the core decided to dispatch this tick, for the I/O layer to deliver.
#[derive(Debug, Clone)]
pub struct DispatchIntent {
    /// Robot to receive the task.
    pub robot_id: Uuid,
    /// The task's boundary id (for [`FleetCore::confirm_dispatch`]).
    pub task_uuid: Uuid,
    /// The dispatch DTO to hand to the robot's interface.
    pub spec: TaskSpec,
}

/// An interrupt the core decided to send this tick (per-hop traffic gating:
/// `Pause` a robot held at a zone boundary, `Resume` one that was granted).
#[derive(Debug, Clone)]
pub struct InterruptIntent {
    /// Robot to receive the interrupt.
    pub robot_id: Uuid,
    /// The interrupt to deliver.
    pub interrupt: Interrupt,
}

/// What the core decided this tick: time advanced, allocation count, the
/// dispatch intents the I/O layer must deliver (then confirm those accepted),
/// and the traffic-gating interrupts to deliver.
#[derive(Debug, Clone)]
pub struct TickDecision {
    /// Simulated time after this tick (ms).
    pub sim_time_ms: u64,
    /// Allocations the scheduler produced.
    pub allocations: usize,
    /// Tasks to dispatch; deliver each, then [`FleetCore::confirm_dispatch`] the accepted ones.
    pub dispatches: Vec<DispatchIntent>,
    /// Traffic-gating interrupts (Pause/Resume) to deliver to robots.
    pub interrupts: Vec<InterruptIntent>,
}

/// The Fleet decision core: orchestration plugins + missions + event log.
pub struct FleetCore {
    scheduler: Box<dyn SchedulerPort>,
    planner: Box<dyn PlannerPort>,
    traffic: Box<dyn TrafficPort>,
    missions: Vec<Mission>,
    event_log: EventLog,
    /// Simulation clock — the sim-time authority (ADR-015 §1). Supports rate
    /// scaling and pause for accelerated / frozen operation.
    clock: SimClock,
    /// Topology for planner/traffic auto-wiring; `None` disables both.
    world: Option<WorldContext>,
    /// Planned route (node ids) per robot with an in-flight task; drives per-hop
    /// traffic and is cleared when the task resolves.
    routes: HashMap<Uuid, Vec<String>>,
    /// Robots currently paused by traffic gating (so we only Pause/Resume on edges).
    paused: HashSet<Uuid>,
    /// The zone each robot was most recently granted entry to, so a `Grant` is
    /// recorded once per zone-entry rather than every tick it re-requests.
    last_grant: HashMap<Uuid, String>,
    /// Which robot each in-flight task was dispatched to (task uuid → robot
    /// uuid), so a hard cancel can interrupt the executing robot.
    task_robot: HashMap<Uuid, Uuid>,
}

impl std::fmt::Debug for FleetCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FleetCore")
            .field("missions", &self.missions.len())
            .field("sim_time_ms", &self.clock.sim_time_ms())
            .finish_non_exhaustive()
    }
}

impl FleetCore {
    /// Build a decision core from its three orchestration plugins.
    #[must_use]
    pub fn new(
        scheduler: Box<dyn SchedulerPort>,
        planner: Box<dyn PlannerPort>,
        traffic: Box<dyn TrafficPort>,
    ) -> Self {
        Self {
            scheduler,
            planner,
            traffic,
            missions: Vec::new(),
            event_log: EventLog::new(),
            clock: SimClock::new(DeterminismLevel::FullyDeterministic, DEFAULT_TICK_DT_MS),
            world: None,
            routes: HashMap::new(),
            paused: HashSet::new(),
            last_grant: HashMap::new(),
            task_robot: HashMap::new(),
        }
    }

    /// Configure the topology (route graph + zones) that enables in-tick
    /// planner routing and per-hop traffic gating. Without it the tick is a
    /// pure allocator + dispatcher.
    ///
    /// The caller should pass the same graph used to build the planner plugin
    /// (a single-world-source unification is a follow-up).
    #[must_use]
    pub fn with_world(mut self, graph: RouteGraph, zones: Vec<Zone>) -> Self {
        self.set_world(graph, zones);
        self
    }

    /// Configure (or replace) the topology in place. See [`with_world`](Self::with_world).
    pub fn set_world(&mut self, graph: RouteGraph, zones: Vec<Zone>) {
        self.world = Some(WorldContext::new(graph, zones));
    }

    /// Active missions.
    #[must_use]
    pub fn missions(&self) -> &[Mission] {
        &self.missions
    }

    /// The recorded event log.
    #[must_use]
    pub fn event_log(&self) -> &EventLog {
        &self.event_log
    }

    /// Simulated time so far (ms).
    #[must_use]
    pub fn sim_time_ms(&self) -> u64 {
        self.clock.sim_time_ms()
    }

    /// The sim-clock tick interval (ms) — the per-tick sim-time step.
    #[must_use]
    pub fn tick_interval_ms(&self) -> u64 {
        self.clock.tick_interval_ms()
    }

    /// The clock playback rate (advisory; the runtime loop paces wall-time by it).
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.clock.rate()
    }

    /// Whether the sim clock is paused (the runtime loop freezes ticking).
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.clock.is_paused()
    }

    /// Set the clock playback rate (e.g. 2.0 = twice real-time).
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] for a non-positive rate.
    pub fn set_rate(&mut self, rate: f64) -> Result<(), probe_clock::ClockError> {
        self.clock.set_rate(rate)
    }

    /// Pause the sim clock.
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] if already paused.
    pub fn pause(&mut self) -> Result<(), probe_clock::ClockError> {
        self.clock.pause()
    }

    /// Resume the sim clock.
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] if not paused.
    pub fn resume(&mut self) -> Result<(), probe_clock::ClockError> {
        self.clock.resume()
    }

    /// Accept and start a mission.
    ///
    /// # Errors
    /// Returns the domain error if the mission cannot transition to `Running`.
    pub fn submit_mission(&mut self, mut mission: Mission) -> Result<(), crate::FleetDomainError> {
        mission.start()?;
        let event = ProbeEvent::MissionStarted {
            envelope: self.envelope(),
            mission_id: mission.id().to_string(),
        };
        self.append(event);
        self.missions.push(mission);
        Ok(())
    }

    /// Cancel an active mission (operator request, ADR-015 §10): mark it
    /// `Cancelled` so it is no longer allocated, cancel its in-flight tasks, and
    /// return the `(robot_uuid, task_uuid)` pairs the I/O layer should interrupt
    /// (`CancelTask`) for a hard cancel — robots stop their current task instead
    /// of finishing it.
    ///
    /// # Errors
    /// [`FleetDomainError::MissionNotFound`] if no active mission has that id, or
    /// [`FleetDomainError::InvalidMissionTransition`] if it is already terminal.
    pub fn cancel_mission(
        &mut self,
        mission_uuid: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, crate::FleetDomainError> {
        let mission_id = MissionId::from_uuid(mission_uuid);
        let idx = self
            .missions
            .iter()
            .position(|m| m.id() == mission_id)
            .ok_or(crate::FleetDomainError::MissionNotFound(mission_id))?;
        self.missions[idx].cancel()?;

        let task_uuids: Vec<Uuid> = {
            let mission = &mut self.missions[idx];
            let in_flight: Vec<TaskId> = mission
                .dag()
                .tasks()
                .iter()
                .filter(|t| !t.state().is_terminal())
                .map(Task::id)
                .collect();
            for task_id in &in_flight {
                if let Some(task) = mission.dag_mut().task_mut(*task_id) {
                    let _ = task.cancel();
                }
            }
            in_flight.iter().map(TaskId::as_uuid).collect()
        };

        let interrupts: Vec<(Uuid, Uuid)> = task_uuids
            .into_iter()
            .filter_map(|task| self.task_robot.remove(&task).map(|robot| (robot, task)))
            .collect();
        // Drop the cancelled robots' route / pause / grant state so the next
        // tick doesn't run phantom per-hop traffic for a robot with no task
        // (parity with the TaskCompleted / TaskFailed paths).
        for (robot, _) in &interrupts {
            self.clear_route(*robot);
        }
        Ok(interrupts)
    }

    /// Plan a route via the held planner plugin (Tier 1 routing).
    ///
    /// # Errors
    /// Propagates [`PlanError`] from the planner.
    pub fn plan_route(&mut self, req: &PlanRequest) -> Result<ExecutionPlan, PlanError> {
        self.planner.plan(req)
    }

    /// Arbitrate zone entry via the held traffic plugin.
    pub fn evaluate_traffic(&mut self, ctx: &TrafficContext) -> Vec<TrafficDecision> {
        self.traffic.evaluate(ctx)
    }

    // ── Tick (decision half) ────────────────────────────────────────────

    /// Decision half of a tick (ADR-015 §1): advance the clock, fold robot
    /// events into the mission domain (Reconcile), arbitrate per-hop traffic for
    /// robots already en route, then allocate ready tasks to available robots
    /// (Decide), planning a route for each new dispatch. Returns the
    /// [`TickDecision`] for the I/O layer to dispatch and to deliver the gating
    /// interrupts; tasks are *not* marked dispatched until the caller confirms
    /// acceptance via [`confirm_dispatch`](Self::confirm_dispatch).
    pub fn begin_tick(&mut self, inputs: &[RobotInput]) -> TickDecision {
        // Advance sim time by one tick. A paused clock returns `Err` and does
        // not advance: the fleet is frozen — no reconcile, decide, or dispatch
        // this tick (so pause() freezes every driver, not just the serve loop).
        if self.clock.tick().is_err() {
            return TickDecision {
                sim_time_ms: self.clock.sim_time_ms(),
                allocations: 0,
                dispatches: Vec::new(),
                interrupts: Vec::new(),
            };
        }

        for input in inputs {
            for event in &input.task_events {
                self.apply_robot_event(event);
            }
        }

        // Per-hop traffic gating for robots already moving along a route.
        let interrupts = self.gate_traffic(inputs);

        let context = AllocationContext {
            tasks: self.gather_task_views(),
            robots: Self::gather_robot_views(inputs),
        };
        let allocations = self.scheduler.allocate(&context);

        let dispatches = allocations
            .iter()
            .filter_map(|allocation| {
                let spec = self.pending_task_spec(allocation.task_id)?;
                // Plan a route for the new dispatch (stores it for per-hop gating
                // and attaches the waypoints to the dispatched spec).
                let spec = self.plan_and_attach_route(allocation.robot_id, spec, inputs);
                Some(DispatchIntent {
                    robot_id: allocation.robot_id,
                    task_uuid: allocation.task_id,
                    spec,
                })
            })
            .collect();

        TickDecision {
            sim_time_ms: self.clock.sim_time_ms(),
            allocations: allocations.len(),
            dispatches,
            interrupts,
        }
    }

    /// Per-hop traffic gating (ADR-015 §1, only when a world is configured):
    /// each robot occupies the zone under its pose and requests the next zone
    /// along its route. The traffic plugin arbitrates; a `Wait`/`Deny` `Pause`s
    /// the robot at the boundary, a `Grant` `Resume`s a previously-paused one.
    fn gate_traffic(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        if self.world.is_none() {
            return Vec::new();
        }

        // Phase 1 — build occupancy + per-hop requests (immutable world borrow).
        let (occupancy, requests) = {
            let world = self.world.as_ref().expect("world present");
            let mut occupancy = Vec::new();
            let mut requests = Vec::new();
            for input in inputs {
                let (x, y) = input.position;
                let cur_zone = world.zone_of(x, y);
                if let Some(zone_id) = cur_zone {
                    occupancy.push(ZoneOccupancy {
                        zone_id: zone_id.to_string(),
                        robot_id: input.robot_id,
                    });
                }
                if let Some(route) = self.routes.get(&input.robot_id)
                    && let Some(next_zone) = world.next_hop_zone(route, x, y, cur_zone)
                {
                    requests.push(ZoneRequest {
                        robot_id: input.robot_id,
                        zone_id: next_zone,
                    });
                }
            }
            (occupancy, requests)
        };

        if requests.is_empty() {
            return Vec::new();
        }

        // Phase 2 — arbitrate and turn verdicts into Pause/Resume edges + events.
        let decisions = self.traffic.evaluate(&TrafficContext {
            occupancy,
            requests,
        });
        let mut interrupts = Vec::new();
        for decision in decisions {
            match decision {
                TrafficDecision::Grant { robot_id, zone_id } => {
                    // Record the grant once per new zone-entry (it re-requests
                    // the same next zone every tick until it physically crosses).
                    if self.last_grant.get(&robot_id) != Some(&zone_id) {
                        let envelope = self.envelope();
                        self.append(ProbeEvent::ZoneEntryGranted {
                            envelope,
                            robot_id: robot_id.to_string(),
                            zone_id: zone_id.clone(),
                        });
                        self.last_grant.insert(robot_id, zone_id);
                    }
                    if self.paused.remove(&robot_id) {
                        interrupts.push(InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::Resume,
                        });
                    }
                }
                TrafficDecision::Wait { robot_id, .. } => {
                    if self.paused.insert(robot_id) {
                        interrupts.push(InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::Pause,
                        });
                    }
                }
                TrafficDecision::Deny {
                    robot_id,
                    zone_id,
                    reason,
                } => {
                    let envelope = self.envelope();
                    self.append(ProbeEvent::ZoneEntryDenied {
                        envelope,
                        robot_id: robot_id.to_string(),
                        zone_id,
                        reason,
                    });
                    if self.paused.insert(robot_id) {
                        interrupts.push(InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::Pause,
                        });
                    }
                }
            }
        }
        interrupts
    }

    /// Plan a route for a freshly-allocated task (when a world is configured):
    /// snap the robot pose to an origin node, route to the task's target node,
    /// store the waypoints for per-hop gating, and attach them to the dispatched
    /// spec. On no world / no target / planner failure the spec passes through
    /// unchanged (pre-world behaviour).
    fn plan_and_attach_route(
        &mut self,
        robot_id: Uuid,
        mut spec: TaskSpec,
        inputs: &[RobotInput],
    ) -> TaskSpec {
        let endpoints = {
            let Some(world) = self.world.as_ref() else {
                return spec;
            };
            let Some(target) = spec.target.clone() else {
                return spec;
            };
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot_id) else {
                return spec;
            };
            world
                .nearest_node_id(input.position.0, input.position.1)
                .map(|origin| (origin.to_string(), target))
        };
        let Some((origin, destination)) = endpoints else {
            return spec;
        };

        let req = PlanRequest {
            task_id: spec.task_id,
            robot_id,
            origin,
            destination,
        };
        if let Ok(plan) = self.planner.plan(&req) {
            self.routes.insert(robot_id, plan.waypoints.clone());
            spec.parameters
                .insert("route".to_string(), serde_json::json!(plan.waypoints));
        }
        spec
    }

    /// Confirm a dispatched task was accepted: move it `Pending → Assigned →
    /// Dispatched` and record which robot is executing it (for hard cancel).
    pub fn confirm_dispatch(&mut self, task_uuid: Uuid, robot_id: Uuid) {
        if let Some(task) = self.find_task_mut(task_uuid)
            && task.assign().is_ok()
        {
            let _ = task.dispatch();
            self.task_robot.insert(task_uuid, robot_id);
        }
    }

    /// Finish half of a tick: complete any missions whose tasks are all done,
    /// emitting `MissionCompleted`. Returns how many completed.
    pub fn finish_tick(&mut self) -> usize {
        let mut completed = 0;
        for i in 0..self.missions.len() {
            if self.missions[i].state() == MissionState::Running
                && self.missions[i].is_completable()
                && self.missions[i].complete().is_ok()
            {
                completed += 1;
                let event = ProbeEvent::MissionCompleted {
                    envelope: self.envelope(),
                    mission_id: self.missions[i].id().to_string(),
                };
                self.append(event);
            }
        }
        completed
    }

    // ── Helpers ─────────────────────────────────────────────────────────

    fn gather_task_views(&self) -> Vec<TaskView> {
        let mut views = Vec::new();
        for mission in &self.missions {
            if mission.state() != MissionState::Running {
                continue;
            }
            let completed: HashSet<TaskId> = mission
                .dag()
                .tasks()
                .iter()
                .filter(|t| t.state() == TaskState::Completed)
                .map(Task::id)
                .collect();
            for task_id in mission.dag().ready_tasks(&completed) {
                if let Some(task) = mission.dag().task(task_id)
                    && task.state() == TaskState::Pending
                {
                    views.push(TaskView {
                        task_id: task.id().as_uuid(),
                        required_capabilities: task.required_capabilities().to_vec(),
                    });
                }
            }
        }
        views
    }

    /// Drop a robot's stored route and traffic-gating state when its task resolves.
    fn clear_route(&mut self, robot_id: Uuid) {
        self.routes.remove(&robot_id);
        self.paused.remove(&robot_id);
        self.last_grant.remove(&robot_id);
    }

    fn gather_robot_views(inputs: &[RobotInput]) -> Vec<RobotView> {
        inputs
            .iter()
            .filter(|input| !input.tripped)
            .map(|input| RobotView {
                robot_id: input.robot_id,
                capabilities: input.capabilities.clone(),
                available: input.available,
            })
            .collect()
    }

    fn apply_robot_event(&mut self, event: &RobotTaskEvent) {
        let robot_uuid = event.robot_id();
        let robot_id = robot_uuid.to_string();
        match event {
            RobotTaskEvent::TaskStarted { task_id, .. } => {
                if let Some(task) = self.find_task_mut(*task_id) {
                    let _ = task.start();
                }
                let envelope = self.envelope();
                self.append(ProbeEvent::TaskStarted {
                    envelope,
                    task_id: task_id.to_string(),
                    robot_id,
                });
            }
            RobotTaskEvent::TaskCompleted { task_id, .. } => {
                if let Some(task) = self.find_task_mut(*task_id) {
                    let _ = task.complete();
                }
                self.task_robot.remove(task_id);
                self.clear_route(robot_uuid);
                let envelope = self.envelope();
                self.append(ProbeEvent::TaskCompleted {
                    envelope,
                    task_id: task_id.to_string(),
                    robot_id,
                });
            }
            RobotTaskEvent::TaskFailed { task_id, error, .. } => {
                if let Some(task) = self.find_task_mut(*task_id) {
                    let _ = task.fail();
                }
                self.task_robot.remove(task_id);
                self.clear_route(robot_uuid);
                let envelope = self.envelope();
                self.append(ProbeEvent::TaskFailed {
                    envelope,
                    task_id: task_id.to_string(),
                    robot_id,
                    error: error.clone(),
                });
            }
            RobotTaskEvent::TaskProgress { .. } => {}
        }
    }

    fn pending_task_spec(&self, task_uuid: Uuid) -> Option<TaskSpec> {
        let task_id = TaskId::from_uuid(task_uuid);
        for mission in &self.missions {
            if let Some(task) = mission.dag().task(task_id) {
                return (task.state() == TaskState::Pending).then(|| task.to_task_spec());
            }
        }
        None
    }

    fn find_task_mut(&mut self, task_uuid: Uuid) -> Option<&mut Task> {
        let task_id = TaskId::from_uuid(task_uuid);
        for mission in &mut self.missions {
            if mission.dag().task(task_id).is_some() {
                return mission.dag_mut().task_mut(task_id);
            }
        }
        None
    }

    fn envelope(&self) -> EventEnvelope {
        EventEnvelope::new(SimTime::from_ms(self.clock.sim_time_ms()), PRODUCER)
    }

    fn append(&mut self, event: ProbeEvent) {
        // EventLog only rejects out-of-order sim times; the fleet emits
        // monotonically per tick, so this cannot fail in practice.
        let _ = self.event_log.append(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::{Capabilities, capability};
    use probe_router_astar::AstarRouter;
    use probe_scheduler_greedy::GreedyScheduler;
    use probe_traffic_basic::BasicTrafficManager;
    use probe_world::{Direction, Polygon, RouteLink, RouteNode, Zone};

    use crate::mission::{Mission, MissionSpec};
    use crate::task::{Task, TaskDag};

    fn node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            id: id.to_string(),
            label: None,
            position: Pose::new(x, y, 0.0),
            constraints: vec![],
        }
    }

    fn link(id: &str, from: &str, to: &str) -> RouteLink {
        RouteLink {
            id: id.to_string(),
            from: from.to_string(),
            to: to.to_string(),
            direction: Direction::Bidirectional,
            speed_limit: None,
            cost: None,
        }
    }

    fn square_zone(id: &str, x0: f64, x1: f64) -> Zone {
        Zone {
            id: id.to_string(),
            label: None,
            polygon: Polygon::new(vec![[x0, -5.0], [x1, -5.0], [x1, 5.0], [x0, 5.0]]),
            tags: vec![],
            rules_ref: None,
            work_instruction_ref: None,
        }
    }

    /// A line A(0)—M(10)—B(20) with one zone per node, so a hop A→M→B crosses
    /// ZA → ZM → ZB.
    fn line_world() -> (RouteGraph, Vec<Zone>) {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
        ];
        let graph =
            RouteGraph::from_nodes_and_links(nodes, &[link("AM", "A", "M"), link("MB", "M", "B")]);
        let zones = vec![
            square_zone("ZA", -5.0, 5.0),
            square_zone("ZM", 5.0, 15.0),
            square_zone("ZB", 15.0, 25.0),
        ];
        (graph, zones)
    }

    fn nav_caps() -> Capabilities {
        let mut c = Capabilities::new();
        c.add(capability::NAVIGATION);
        c
    }

    fn core_with_world() -> FleetCore {
        let (graph, zones) = line_world();
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
    }

    fn nav_mission_to(target: &str) -> (Mission, Uuid) {
        let task = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target(target);
        let task_uuid = task.id().as_uuid();
        let dag = TaskDag::new(vec![task]).unwrap();
        (Mission::new(MissionSpec::new("m"), dag), task_uuid)
    }

    fn input(robot_id: Uuid, x: f64, y: f64, available: bool) -> RobotInput {
        RobotInput {
            robot_id,
            capabilities: nav_caps(),
            available,
            tripped: false,
            position: (x, y),
            task_events: Vec::new(),
        }
    }

    fn event_names(core: &FleetCore) -> Vec<&'static str> {
        core.event_log()
            .events()
            .iter()
            .map(ProbeEvent::type_name)
            .collect()
    }

    #[test]
    fn dispatch_plans_and_attaches_a_route() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();

        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1);
        let route = decision.dispatches[0].spec.parameters.get("route").unwrap();
        assert_eq!(route, &serde_json::json!(["A", "M", "B"]));
        // Gating ran before allocation, so the first tick issues no interrupts.
        assert!(decision.interrupts.is_empty());
    }

    #[test]
    fn two_robots_contend_a_zone_one_waits() {
        let mut core = core_with_world();
        let (m1, _) = nav_mission_to("B"); // robot 1 at A heads A→M→B
        let (m2, _) = nav_mission_to("A"); // robot 2 at B heads B→M→A
        core.submit_mission(m1).unwrap();
        core.submit_mission(m2).unwrap();
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();

        // Tick 1: both idle at opposite ends → allocate + dispatch (routes planned).
        let d1 = core.begin_tick(&[input(r1, 0.0, 0.0, true), input(r2, 20.0, 0.0, true)]);
        assert_eq!(d1.dispatches.len(), 2);
        for intent in &d1.dispatches {
            core.confirm_dispatch(intent.task_uuid, intent.robot_id);
        }
        assert!(d1.interrupts.is_empty());

        // Tick 2: both still at their ends, now routed, both want the middle zone
        // ZM. The basic manager grants the first (r1) and makes r2 wait → Pause r2.
        let d2 = core.begin_tick(&[input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, false)]);
        assert_eq!(d2.interrupts.len(), 1);
        assert_eq!(d2.interrupts[0].robot_id, r2);
        assert!(matches!(d2.interrupts[0].interrupt, Interrupt::Pause));
        assert!(event_names(&core).contains(&"ZoneEntryGranted"));
    }

    #[test]
    fn no_world_means_no_gating_or_routing() {
        // Same plugins but no world configured: pure allocator/dispatcher.
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(RouteGraph::default())),
            Box::new(BasicTrafficManager::new()),
        );
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();

        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1);
        assert!(!decision.dispatches[0].spec.parameters.contains_key("route"));
        assert!(decision.interrupts.is_empty());
        assert!(!event_names(&core).contains(&"ZoneEntryGranted"));
    }
}

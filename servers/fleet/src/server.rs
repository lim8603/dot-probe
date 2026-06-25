//! Fleet Server runtime core — the 5 Hz tick that orchestrates robots
//! (ADR-015 §1 Dual-Loop, tick path).
//!
//! This is the synchronous heart of the Dual-Loop. The MVP wires the
//! Gather → Reconcile → Decide(allocate) → Dispatch → Record stages over
//! registered [`RobotSession`]s and active [`Mission`]s, driving task lifecycle
//! from robot events and emitting [`ProbeEvent`]s to an [`EventLog`].
//!
//! Deferred to follow-ups (kept out of the MVP core, per TASK-049 scope):
//! the Fast Path (immediate safety events), the per-robot tokio Actor + async
//! run loop, auto-invocation of the planner/traffic plugins in-tick (they are
//! held and exercised via [`FleetServer::plan_route`] /
//! [`FleetServer::evaluate_traffic`] until their tick inputs — node-mapped
//! origins and zone requests — are modelled), and the WebSocket/gRPC/Redis
//! edges (TASK-050+).

use std::collections::HashSet;

use probe_event::types::{EventEnvelope, SimTime};
use probe_event::{EventLog, ProbeEvent};
use probe_fleet_interface::RobotTaskEvent;
use probe_orchestration::{
    AllocationContext, ExecutionPlan, PlanError, PlanRequest, PlannerPort, RobotView,
    SchedulerPort, TaskView, TrafficContext, TrafficDecision, TrafficPort,
};
use uuid::Uuid;

use crate::ids::TaskId;
use crate::mission::{Mission, MissionState};
use crate::session::RobotSession;
use crate::supervisor::RobotSupervisor;
use crate::task::{Task, TaskState};

/// Default Fleet tick period — 5 Hz (ADR-015 §1).
pub const DEFAULT_TICK_DT_MS: u64 = 200;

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

/// The Fleet Server runtime: supervisor + orchestration plugins + missions.
pub struct FleetServer {
    supervisor: RobotSupervisor,
    scheduler: Box<dyn SchedulerPort>,
    planner: Box<dyn PlannerPort>,
    traffic: Box<dyn TrafficPort>,
    missions: Vec<Mission>,
    event_log: EventLog,
    sim_time_ms: u64,
    tick_dt_ms: u64,
}

impl std::fmt::Debug for FleetServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FleetServer")
            .field("robots", &self.supervisor.len())
            .field("missions", &self.missions.len())
            .field("sim_time_ms", &self.sim_time_ms)
            .finish_non_exhaustive()
    }
}

impl FleetServer {
    /// Build a Fleet Server from its three orchestration plugins.
    #[must_use]
    pub fn new(
        scheduler: Box<dyn SchedulerPort>,
        planner: Box<dyn PlannerPort>,
        traffic: Box<dyn TrafficPort>,
    ) -> Self {
        Self {
            supervisor: RobotSupervisor::default(),
            scheduler,
            planner,
            traffic,
            missions: Vec::new(),
            event_log: EventLog::new(),
            sim_time_ms: 0,
            tick_dt_ms: DEFAULT_TICK_DT_MS,
        }
    }

    /// Register a robot session.
    pub fn register_robot(&mut self, session: RobotSession) {
        self.supervisor.register(session);
    }

    /// The robot supervisor.
    #[must_use]
    pub fn supervisor(&self) -> &RobotSupervisor {
        &self.supervisor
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

    /// Run one Fleet tick (ADR-015 §1):
    /// Reconcile → Gather → Decide(allocate) → Dispatch → complete missions.
    pub fn tick(&mut self) -> TickReport {
        self.sim_time_ms += self.tick_dt_ms;

        self.reconcile();

        let context = AllocationContext {
            tasks: self.gather_task_views(),
            robots: self.gather_robot_views(),
        };
        let allocations = self.scheduler.allocate(&context);

        let mut dispatched = 0;
        for allocation in &allocations {
            let Some(spec) = self.pending_task_spec(allocation.task_id) else {
                continue;
            };
            if self.dispatch_to(allocation.robot_id, &spec) {
                self.mark_dispatched(allocation.task_id, allocation.robot_id);
                dispatched += 1;
            }
        }

        let missions_completed = self.complete_finished_missions();

        TickReport {
            sim_time_ms: self.sim_time_ms,
            allocations: allocations.len(),
            dispatched,
            missions_completed,
        }
    }

    // ── Tick stages ─────────────────────────────────────────────────────

    /// Reconcile: drain robot channels and fold their task events into the
    /// mission domain.
    fn reconcile(&mut self) {
        let mut events: Vec<RobotTaskEvent> = Vec::new();
        for session in self.supervisor.sessions_mut() {
            events.extend(session.reconcile());
        }
        for event in &events {
            self.apply_robot_event(event);
        }
    }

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

    fn gather_robot_views(&self) -> Vec<RobotView> {
        self.supervisor
            .sessions()
            .iter()
            .filter(|s| !self.supervisor.is_tripped(s))
            .map(|s| RobotView {
                robot_id: s.robot_id(),
                capabilities: s.capabilities().clone(),
                available: s.snapshot().is_available(),
            })
            .collect()
    }

    fn complete_finished_missions(&mut self) -> usize {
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

    fn apply_robot_event(&mut self, event: &RobotTaskEvent) {
        let robot_id = event.robot_id().to_string();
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

    fn pending_task_spec(&self, task_uuid: Uuid) -> Option<probe_fleet_interface::TaskSpec> {
        let task_id = TaskId::from_uuid(task_uuid);
        for mission in &self.missions {
            if let Some(task) = mission.dag().task(task_id) {
                return (task.state() == TaskState::Pending).then(|| task.to_task_spec());
            }
        }
        None
    }

    fn dispatch_to(&mut self, robot_uuid: Uuid, spec: &probe_fleet_interface::TaskSpec) -> bool {
        self.supervisor
            .session_mut(robot_uuid)
            .and_then(|session| session.dispatch(spec).ok())
            .unwrap_or(false)
    }

    /// Move a freshly-dispatched task `Pending → Assigned → Dispatched`.
    fn mark_dispatched(&mut self, task_uuid: Uuid, _robot_uuid: Uuid) {
        if let Some(task) = self.find_task_mut(task_uuid)
            && task.assign().is_ok()
        {
            let _ = task.dispatch();
        }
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
        EventEnvelope::new(SimTime::from_ms(self.sim_time_ms), PRODUCER)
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
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Arc, Mutex};

    use probe_fleet_interface::{
        AdapterAck, AdapterError, Capabilities, FleetInterfacePort, Interrupt, RobotOperatingMode,
        RobotStateUpdated, TaskSpec, capability,
    };
    use probe_router_astar::AstarRouter;
    use probe_scheduler_greedy::GreedyScheduler;
    use probe_traffic_basic::BasicTrafficManager;
    use probe_world::RouteGraph;

    use crate::mission::MissionSpec;
    use crate::task::{Task, TaskDag};

    /// Test-controllable robot interface: the test keeps the tx handles to
    /// inject state/events, and a shared log of dispatched task ids.
    struct ScriptedPort {
        adapter_id: Uuid,
        robot_id: Uuid,
        caps: Capabilities,
        state_rx: Mutex<Option<Receiver<RobotStateUpdated>>>,
        event_rx: Mutex<Option<Receiver<RobotTaskEvent>>>,
        dispatched: Arc<Mutex<Vec<Uuid>>>,
    }

    struct PortHandles {
        state_tx: Sender<RobotStateUpdated>,
        event_tx: Sender<RobotTaskEvent>,
        dispatched: Arc<Mutex<Vec<Uuid>>>,
    }

    fn scripted_port(robot_id: Uuid, caps: Capabilities) -> (ScriptedPort, PortHandles) {
        let (state_tx, state_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let dispatched = Arc::new(Mutex::new(Vec::new()));
        let port = ScriptedPort {
            adapter_id: Uuid::new_v4(),
            robot_id,
            caps,
            state_rx: Mutex::new(Some(state_rx)),
            event_rx: Mutex::new(Some(event_rx)),
            dispatched: Arc::clone(&dispatched),
        };
        let handles = PortHandles {
            state_tx,
            event_tx,
            dispatched,
        };
        (port, handles)
    }

    impl FleetInterfacePort for ScriptedPort {
        fn adapter_id(&self) -> Uuid {
            self.adapter_id
        }
        fn robot_id(&self) -> Uuid {
            self.robot_id
        }
        fn capabilities(&self) -> &Capabilities {
            &self.caps
        }
        fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
            self.dispatched.lock().unwrap().push(task.task_id);
            Ok(AdapterAck::Accepted)
        }
        fn interrupt(&mut self, _interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
            Ok(AdapterAck::Accepted)
        }
        fn subscribe_state(&self) -> Receiver<RobotStateUpdated> {
            self.state_rx.lock().unwrap().take().unwrap()
        }
        fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
            self.event_rx.lock().unwrap().take().unwrap()
        }
    }

    fn nav_caps() -> Capabilities {
        let mut c = Capabilities::new();
        c.add(capability::NAVIGATION);
        c
    }

    fn fleet() -> FleetServer {
        FleetServer::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(RouteGraph::default())),
            Box::new(BasicTrafficManager::new()),
        )
    }

    fn idle_state(robot_id: Uuid) -> RobotStateUpdated {
        RobotStateUpdated::new(robot_id, 0.0, 0.0, 0.0, RobotOperatingMode::Idle)
    }

    fn one_nav_mission() -> (Mission, Uuid) {
        let task = Task::new("navigate").with_capability(capability::NAVIGATION);
        let task_uuid = task.id().as_uuid();
        let dag = TaskDag::new(vec![task]).unwrap();
        (Mission::new(MissionSpec::new("m"), dag), task_uuid)
    }

    #[test]
    fn full_mission_lifecycle_through_ticks() {
        let robot_id = Uuid::new_v4();
        let (port, handles) = scripted_port(robot_id, nav_caps());
        let mut server = fleet();
        server.register_robot(RobotSession::new(Box::new(port)));

        // Robot reports Idle so it is available.
        handles.state_tx.send(idle_state(robot_id)).unwrap();

        let (mission, task_uuid) = one_nav_mission();
        let mission_id = mission.id();
        server.submit_mission(mission).unwrap();

        // Tick 1: reconcile Idle → allocate → dispatch.
        let report = server.tick();
        assert_eq!(report.allocations, 1);
        assert_eq!(report.dispatched, 1);
        assert_eq!(handles.dispatched.lock().unwrap().as_slice(), &[task_uuid]);

        // Robot reports the task started, then completed.
        handles
            .event_tx
            .send(RobotTaskEvent::TaskStarted {
                robot_id,
                task_id: task_uuid,
            })
            .unwrap();
        let report = server.tick();
        assert_eq!(report.dispatched, 0); // already in-flight, nothing new
        assert_eq!(report.missions_completed, 0);

        handles
            .event_tx
            .send(RobotTaskEvent::TaskCompleted {
                robot_id,
                task_id: task_uuid,
            })
            .unwrap();
        let report = server.tick();
        assert_eq!(report.missions_completed, 1);

        // Mission is Completed and the event log tells the story.
        let mission = server
            .missions()
            .iter()
            .find(|m| m.id() == mission_id)
            .unwrap();
        assert_eq!(mission.state(), MissionState::Completed);

        let types: Vec<&str> = server
            .event_log()
            .events()
            .iter()
            .map(ProbeEvent::type_name)
            .collect();
        assert_eq!(
            types,
            vec![
                "MissionStarted",
                "TaskStarted",
                "TaskCompleted",
                "MissionCompleted"
            ]
        );
    }

    #[test]
    fn no_capable_robot_means_no_dispatch() {
        let robot_id = Uuid::new_v4();
        // Robot has no NAVIGATION capability.
        let (port, handles) = scripted_port(robot_id, Capabilities::new());
        let mut server = fleet();
        server.register_robot(RobotSession::new(Box::new(port)));
        handles.state_tx.send(idle_state(robot_id)).unwrap();

        let (mission, _) = one_nav_mission();
        server.submit_mission(mission).unwrap();

        let report = server.tick();
        assert_eq!(report.allocations, 0);
        assert_eq!(report.dispatched, 0);
        assert!(handles.dispatched.lock().unwrap().is_empty());
    }

    #[test]
    fn offline_robot_is_not_allocated() {
        let robot_id = Uuid::new_v4();
        let (port, _handles) = scripted_port(robot_id, nav_caps());
        let mut server = fleet();
        server.register_robot(RobotSession::new(Box::new(port)));
        // No state report → robot stays offline/unavailable.

        let (mission, _) = one_nav_mission();
        server.submit_mission(mission).unwrap();

        let report = server.tick();
        assert_eq!(report.dispatched, 0);
    }

    #[test]
    fn plan_route_uses_held_planner() {
        // Wire a tiny graph into the planner and route over it.
        use probe_world::{Direction, Pose, RouteLink, RouteNode};
        let nodes = vec![
            RouteNode {
                id: "A".into(),
                label: None,
                position: Pose::new(0.0, 0.0, 0.0),
                constraints: vec![],
            },
            RouteNode {
                id: "B".into(),
                label: None,
                position: Pose::new(1.0, 0.0, 0.0),
                constraints: vec![],
            },
        ];
        let links = vec![RouteLink {
            id: "L1".into(),
            from: "A".into(),
            to: "B".into(),
            direction: Direction::Bidirectional,
            speed_limit: None,
            cost: None,
        }];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut server = FleetServer::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph)),
            Box::new(BasicTrafficManager::new()),
        );
        let plan = server
            .plan_route(&PlanRequest {
                task_id: Uuid::new_v4(),
                robot_id: Uuid::new_v4(),
                origin: "A".into(),
                destination: "B".into(),
            })
            .unwrap();
        assert_eq!(plan.waypoints, vec!["A", "B"]);
    }
}

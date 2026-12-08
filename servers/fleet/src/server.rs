//! Fleet Server (synchronous): the single-threaded driver of the Dual-Loop
//! tick. See ADR-015.
//!
//! [`FleetServer`] owns the robot [`RobotSession`]s directly and drives the
//! [`FleetCore`] from one thread: each tick it reconciles every session
//! synchronously into [`RobotInput`]s, lets the core decide, dispatches the
//! decided tasks, and confirms the accepted ones. The decision logic lives in
//! [`FleetCore`]; this type only owns the synchronous session I/O.
//!
//! The asynchronous variant with one Actor per robot ([`FleetRuntime`]) shares
//! the same [`FleetCore`] and adds the Fast Path for safety interrupts; see
//! [`crate::runtime`]. The gRPC, WebSocket, and Redis edges are wired around that
//! runtime by the `serve` module.
//!
//! [`FleetRuntime`]: crate::runtime::FleetRuntime

use std::sync::Arc;
use std::time::Instant;

use uuid::Uuid;

use probe_fleet_interface::{AdapterAck, RobotTaskEvent, TaskSpec};
use probe_orchestration::{ExecutionPlan, PlanError, PlanRequest, TrafficContext, TrafficDecision};

use crate::bundle_shelf::BundleShelf;
use crate::comms_config::CommsConfig;
use crate::fleet_core::{FleetCore, RobotInput};
use crate::mission::Mission;
use crate::session::RobotSession;
use crate::supervisor::RobotSupervisor;

pub use crate::fleet_core::{DEFAULT_TICK_DT_MS, TickReport};

/// The synchronous Fleet Server: a [`FleetCore`] plus the robot supervisor.
pub struct FleetServer {
    core: FleetCore,
    supervisor: RobotSupervisor,
    comms: Arc<CommsConfig>,
    /// This fleet run, for the handovers it sends. See ADR-088.
    fleet_epoch: String,
    /// The layouts the handovers name. Nothing serves their bytes from this
    /// driver, so the notices carry no URL.
    bundles: BundleShelf,
}

impl std::fmt::Debug for FleetServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FleetServer")
            .field("robots", &self.supervisor.len())
            .field("missions", &self.core.missions().len())
            .field("sim_time_ms", &self.core.sim_time_ms())
            .finish_non_exhaustive()
    }
}

impl FleetServer {
    /// Build a Fleet Server from its three orchestration plugins.
    #[must_use]
    pub fn new(
        scheduler: Box<dyn probe_orchestration::SchedulerPort>,
        planner: Box<dyn probe_orchestration::PlannerPort>,
        traffic: Box<dyn probe_orchestration::TrafficPort>,
    ) -> Self {
        Self {
            core: FleetCore::new(scheduler, planner, traffic),
            supervisor: RobotSupervisor::default(),
            comms: Arc::new(CommsConfig::default()),
            fleet_epoch: Uuid::new_v4().to_string(),
            bundles: BundleShelf::default(),
        }
    }

    /// Configure the topology (route graph + zones) that enables in-tick
    /// planner routing and per-hop traffic gating ([`FleetCore::with_world`]).
    #[must_use]
    pub fn with_world(
        mut self,
        graph: probe_world::RouteGraph,
        zones: Vec<probe_world::Zone>,
    ) -> Self {
        self.core.set_world(graph, zones);
        self
    }

    /// Register a charge station the energy policy can reserve.
    #[must_use]
    pub fn with_charger(mut self, charger: Box<dyn probe_charger::ChargerPort>) -> Self {
        self.core.register_charger(charger);
        self
    }

    /// Register a charge station in place.
    pub fn register_charger(&mut self, charger: Box<dyn probe_charger::ChargerPort>) {
        self.core.register_charger(charger);
    }

    /// Set the energy-policy `SoC` thresholds (charge at/below `low_soc`, stop at
    /// `target_soc`).
    #[must_use]
    pub fn with_energy_policy(mut self, low_soc: f64, target_soc: f64) -> Self {
        self.core.set_energy_policy(low_soc, target_soc);
        self
    }

    /// Snapshot of every registered charger (id + readout) — for status/fanout.
    #[must_use]
    pub fn charger_readouts(
        &self,
    ) -> Vec<(probe_charger::ChargerId, probe_charger::ChargerReadout)> {
        self.core.charger_readouts()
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

    /// The offline threshold the tick judges silence by.
    #[must_use]
    pub fn comms(&self) -> Arc<CommsConfig> {
        Arc::clone(&self.comms)
    }

    /// Active missions.
    #[must_use]
    pub fn missions(&self) -> &[Mission] {
        self.core.missions()
    }

    /// The recorded event log.
    #[must_use]
    pub fn event_log(&self) -> &probe_event::EventLog {
        self.core.event_log()
    }

    /// Accept and start a mission.
    ///
    /// # Errors
    /// Returns the domain error if the mission cannot transition to `Running`.
    pub fn submit_mission(&mut self, mission: Mission) -> Result<(), crate::FleetDomainError> {
        self.core.submit_mission(mission)
    }

    /// Cancel an active mission (ADR-015 §10), interrupting (`CancelTask`) any
    /// robots executing its tasks (hard cancel).
    ///
    /// # Errors
    /// Propagates [`crate::FleetDomainError`] (not found / already terminal).
    pub fn cancel_mission(&mut self, mission_uuid: Uuid) -> Result<(), crate::FleetDomainError> {
        for (robot, task) in self.core.cancel_mission(mission_uuid)? {
            if let Some(session) = self.supervisor.session_mut(robot) {
                let cancel = probe_fleet_interface::Interrupt::CancelTask { task_id: task };
                if !matches!(session.interrupt(&cancel), Ok(true)) {
                    tracing::warn!(%robot, %task, "cancel not carried out by the robot");
                }
            }
        }
        Ok(())
    }

    /// Plan a route via the held planner plugin (Tier 1 routing).
    ///
    /// # Errors
    /// Propagates [`PlanError`] from the planner.
    pub fn plan_route(&mut self, req: &PlanRequest) -> Result<ExecutionPlan, PlanError> {
        self.core.plan_route(req)
    }

    /// Arbitrate zone entry via the held traffic plugin.
    pub fn evaluate_traffic(&mut self, ctx: &TrafficContext) -> Vec<TrafficDecision> {
        self.core.evaluate_traffic(ctx)
    }

    /// Run one Fleet tick (ADR-015 §1):
    /// Reconcile → Gather → Decide(allocate) → Dispatch → complete missions.
    pub fn tick(&mut self) -> TickReport {
        let threshold = self.supervisor.circuit_breaker_threshold();
        let offline_after = self.comms.offline_after();
        let inputs: Vec<RobotInput> = self
            .supervisor
            .sessions_mut()
            .iter_mut()
            .map(|session| {
                let task_events = session.reconcile();
                session.judge_silence(Instant::now(), offline_after);
                robot_input(session, task_events, threshold)
            })
            .collect();

        // This driver keeps no ledger: what an ending order left aboard a robot
        // stays in the core's memory alone.
        drop(self.core.take_payload_marks());
        let decision = self.core.begin_tick(&inputs);
        for (robot, task) in &decision.released {
            if let Some(session) = self.supervisor.session_mut(*robot) {
                session.forget_task(*task);
            }
        }

        // This driver keeps no emergency stop latch and takes no roster, so no
        // handover carries a stop or robot settings.
        let clock = i64::try_from(self.core.wall_ms()).unwrap_or(i64::MAX);
        let core = &self.core;
        self.bundles
            .refresh(core.layout(), core.reserved_layout(), |hash| {
                core.layout_bundle(hash).map(|b| b.to_bytes())
            });
        let layout = self.bundles.notices();
        for intent in &decision.inits {
            let init = intent.clone().into_init(
                &self.fleet_epoch,
                false,
                clock,
                layout.clone(),
                crate::robot_handover::SettingsNotice::default(),
            );
            if let Some(session) = self.supervisor.session_mut(intent.robot_id)
                && !matches!(session.init(&init), Ok(true))
            {
                tracing::warn!(robot = %intent.robot_id, "handover not delivered; sent again later");
            }
        }

        for intent in &decision.interrupts {
            if let Some(session) = self.supervisor.session_mut(intent.robot_id)
                && !matches!(session.interrupt(&intent.interrupt), Ok(true))
            {
                tracing::warn!(
                    robot = %intent.robot_id, interrupt = ?intent.interrupt,
                    "interrupt not carried out by the robot",
                );
                self.core
                    .interrupt_undelivered(intent.robot_id, &intent.interrupt);
            }
        }

        let mut dispatched = 0;
        for intent in &decision.dispatches {
            match self.dispatch_to(intent.robot_id, &intent.spec) {
                Some(AdapterAck::Accepted) => {
                    self.core
                        .confirm_dispatch(intent.task_uuid, intent.robot_id);
                    dispatched += 1;
                }
                Some(AdapterAck::Rejected { reason }) => {
                    self.core
                        .refuse_dispatch(intent.task_uuid, intent.robot_id, &reason);
                }
                _ => self
                    .core
                    .dispatch_not_taken(intent.task_uuid, intent.robot_id),
            }
        }

        let missions_completed = self.core.finish_tick();
        for robot in self.core.take_mission_successes() {
            if let Some(session) = self.supervisor.session_mut(robot) {
                session.reset_failures();
            }
        }

        TickReport {
            sim_time_ms: decision.sim_time_ms,
            allocations: decision.allocations,
            dispatched,
            missions_completed,
        }
    }

    fn dispatch_to(&mut self, robot_uuid: Uuid, spec: &TaskSpec) -> Option<AdapterAck> {
        self.supervisor
            .session_mut(robot_uuid)
            .and_then(|session| session.dispatch_answer(spec).ok())
    }
}

/// What the core reads of one robot this tick: its session's latest report,
/// with the endings reconciled from it.
fn robot_input(
    session: &RobotSession,
    task_events: Vec<RobotTaskEvent>,
    threshold: u32,
) -> RobotInput {
    let snapshot = session.snapshot();
    RobotInput {
        robot_id: session.robot_id(),
        serial_number: session.serial_number().map(str::to_string),
        capabilities: session.capabilities().clone(),
        available: snapshot.is_available(),
        silent: snapshot.silent,
        settling: snapshot.settling,
        heard: snapshot.reported,
        link: crate::session::LinkMarks::default(),
        tripped: session.consecutive_failures() >= threshold,
        battery: snapshot.known_battery(),
        position: (snapshot.x, snapshot.y),
        localized: snapshot.localized,
        paused: snapshot.paused,
        task_events,
        reported_task: snapshot.current_task,
        reported_executing: snapshot.reported_executing,
        route_next: snapshot.route_next.and_then(|n| usize::try_from(n).ok()),
        drive: crate::drive_shadow::DriveNow::of(snapshot.velocity, snapshot.drive_limits.as_ref()),
        released_until: snapshot
            .released_until
            .and_then(|n| usize::try_from(n).ok()),
        speed_cap: snapshot.speed_cap,
        theta: snapshot.theta,
        run_state: snapshot.run_state,
        reported_mission: snapshot.reported_mission,
        reported_completed: snapshot.reported_completed.clone(),
        reported_alarms: snapshot.reported_alarms.clone(),
        frame_alarms: snapshot.frame_alarms().to_vec(),
        reported_fault: snapshot.fault,
        reported_load: snapshot.load,
        doors_left_open: snapshot.doors_left_open.clone(),
        system_reset_refusals: snapshot.system_reset_refusals.clone(),
        ending_for_system_reset: snapshot.ending_for_system_reset,
        field_violation: snapshot.field_violation,
        automatic: snapshot.mode.is_automatic(),
        longer_side_m: None,
        footprint: None,
        model_id: None,
        handover: snapshot.handover.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Arc, Mutex};

    use probe_event::ProbeEvent;
    use probe_fleet_interface::{
        AdapterAck, AdapterError, Capabilities, FleetInterfacePort, Interrupt, RobotRunState,
        RobotStateUpdated, RobotTaskEvent, TaskSpec, capability,
    };
    use probe_router_astar::AstarRouter;
    use probe_scheduler_greedy::GreedyScheduler;
    use probe_traffic_basic::BasicTrafficManager;
    use probe_world::RouteGraph;

    use crate::mission::{MissionSpec, MissionState};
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
            self.state_rx
                .lock()
                .unwrap()
                .take()
                .expect("subscribe_state called twice (exactly-once contract)")
        }
        fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
            self.event_rx
                .lock()
                .unwrap()
                .take()
                .expect("subscribe_events called twice (exactly-once contract)")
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
        RobotStateUpdated::new(robot_id, 0.0, 0.0, 0.0, RobotRunState::Idle)
    }

    fn one_nav_mission() -> (Mission, Uuid) {
        let task = Task::new("navigate").with_capability(capability::NAVIGATION);
        let task_uuid = task.id().as_uuid();
        let dag = TaskDag::new(vec![task]).unwrap();
        (Mission::new(MissionSpec::new("m"), dag), task_uuid)
    }

    /// A robot whose report channel closed reads as silent on the next tick,
    /// so it takes no new work: the same rule the async runtime applies.
    #[test]
    fn a_closed_report_channel_reads_silent_on_the_next_tick() {
        let robot = Uuid::new_v4();
        let (port, handles) = scripted_port(robot, nav_caps());
        let mut fleet = fleet();
        fleet.register_robot(RobotSession::new(Box::new(port)));
        handles.state_tx.send(idle_state(robot)).unwrap();
        fleet.tick();
        assert!(
            fleet
                .supervisor()
                .session(robot)
                .unwrap()
                .snapshot()
                .is_available()
        );

        drop(handles);
        fleet.tick();
        let snapshot = fleet.supervisor().session(robot).unwrap().snapshot();
        assert!(snapshot.silent);
        assert!(!snapshot.is_available());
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

    /// A robot that reports progress only on the state stream, as a conduit robot
    /// does, becomes assignable again once it lists its task as completed.
    #[test]
    fn a_state_only_robot_is_reassigned_after_reporting_completion() {
        let robot_id = Uuid::new_v4();
        let (port, handles) = scripted_port(robot_id, nav_caps());
        let mut server = fleet();
        server.register_robot(RobotSession::new(Box::new(port)));
        handles.state_tx.send(idle_state(robot_id)).unwrap();

        let (first, first_task) = one_nav_mission();
        server.submit_mission(first).unwrap();
        assert_eq!(server.tick().dispatched, 1);

        let mut done = idle_state(robot_id);
        done.completed_tasks = vec![first_task];
        handles.state_tx.send(done).unwrap();
        server.tick();

        let (second, second_task) = one_nav_mission();
        server.submit_mission(second).unwrap();
        server.tick();
        assert_eq!(
            handles.dispatched.lock().unwrap().as_slice(),
            &[first_task, second_task],
            "the second mission reaches the same robot"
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
        use probe_world::{Pose, RouteLink, RouteNode};
        let nodes = vec![
            RouteNode {
                enabled: true,
                id: "A".into(),
                label: None,
                position: Pose::new(0.0, 0.0, 0.0),
                constraints: vec![],
                service_point: false,
                wait_models: Vec::new(),
                arrival_radius: None,
            },
            RouteNode {
                enabled: true,
                id: "B".into(),
                label: None,
                position: Pose::new(1.0, 0.0, 0.0),
                constraints: vec![],
                service_point: false,
                wait_models: Vec::new(),
                arrival_radius: None,
            },
        ];
        let links = vec![RouteLink {
            trajectory: None,
            enabled: true,
            id: "L1".into(),
            from: "A".into(),
            to: "B".into(),
            speed_limit: None,
            cost: None,
            drive: None,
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
                closed_nodes: Vec::new(),
                closed_links: Vec::new(),
                travel: None,
                busy: probe_orchestration::Busy::default(),
                arriving_from: None,
            })
            .unwrap();
        assert_eq!(plan.waypoints, vec!["A", "B"]);
    }
}

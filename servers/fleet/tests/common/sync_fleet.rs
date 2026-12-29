//! A single-threaded driver of [`FleetCore`] for tests that script robots by
//! hand: each tick it reads every session into a [`RobotInput`], lets the core
//! decide, and delivers what it decided. Nothing advances the robots; real
//! adapters are I/O-driven, so the test injects their state and events through
//! a [`ScriptedPort`](super::scripted::ScriptedPort).
//!
//! No robot here announces itself, so no handover is sent, and no ledger or
//! emergency stop latch exists.

use std::time::Instant;

use probe_fleet_interface::{AdapterAck, Interrupt, RobotTaskEvent};
use probe_fleet_server::comms_config::CommsConfig;
use probe_fleet_server::drive_shadow::DriveNow;
use probe_fleet_server::session::LinkMarks;
use probe_fleet_server::{
    DEFAULT_CIRCUIT_BREAKER_THRESHOLD, FleetCore, FleetDomainError, Mission, RobotInput,
    RobotSession, RouteAnswer, TickReport,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteGraph, Zone};
use uuid::Uuid;

pub struct SyncFleet {
    pub core: FleetCore,
    sessions: Vec<RobotSession>,
    comms: CommsConfig,
}

impl SyncFleet {
    /// A fleet on the world `graph` + `zones` with the greedy scheduler, the A*
    /// planner and the basic traffic manager.
    pub fn new(graph: RouteGraph, zones: Vec<Zone>) -> Self {
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        );
        core.set_world(graph, zones);
        Self {
            core,
            sessions: Vec::new(),
            comms: CommsConfig::default(),
        }
    }

    pub fn register_robot(&mut self, session: RobotSession) {
        self.sessions.push(session);
    }

    fn session_mut(&mut self, robot: Uuid) -> Option<&mut RobotSession> {
        self.sessions.iter_mut().find(|s| s.robot_id() == robot)
    }

    pub fn submit_mission(&mut self, mission: Mission) -> Result<(), FleetDomainError> {
        self.core.submit_mission(mission)
    }

    /// Cancel a mission and send a `CancelTask` to every robot executing it.
    pub fn cancel_mission(&mut self, mission: Uuid) -> Result<(), FleetDomainError> {
        for (robot, task) in self.core.cancel_mission(mission)? {
            if let Some(session) = self.session_mut(robot) {
                let cancel = Interrupt::CancelTask { task_id: task };
                assert!(
                    matches!(session.interrupt(&cancel), Ok(true)),
                    "cancel not carried out by the robot"
                );
            }
        }
        Ok(())
    }

    /// One tick: reconcile → decide → deliver interrupts and dispatches → finish.
    pub fn tick(&mut self) -> TickReport {
        let offline_after = self.comms.offline_after();
        let inputs: Vec<RobotInput> = self
            .sessions
            .iter_mut()
            .map(|session| {
                let mut task_events = Vec::new();
                let mut route_answers = Vec::new();
                for event in session.reconcile() {
                    match RouteAnswer::of(event) {
                        Ok(answer) => route_answers.push(answer),
                        Err(event) => task_events.push(event),
                    }
                }
                session.judge_silence(Instant::now(), offline_after);
                RobotInput {
                    route_answers,
                    ..robot_input(session, task_events)
                }
            })
            .collect();

        let decision = self.core.begin_tick(&inputs);
        for (robot, task) in &decision.released {
            if let Some(session) = self.session_mut(*robot) {
                session.forget_task(*task);
            }
        }

        for intent in &decision.interrupts {
            if let Some(session) = self.session_mut(intent.robot_id)
                && !matches!(session.interrupt(&intent.interrupt), Ok(true))
            {
                self.core
                    .interrupt_undelivered(intent.robot_id, &intent.interrupt);
            }
        }

        let mut dispatched = 0;
        for intent in &decision.dispatches {
            let answer = self.session_mut(intent.robot_id).and_then(|session| {
                let answer = session.send_dispatch(&intent.spec).wait();
                session.take_dispatch_answer(&intent.spec, answer).ok()
            });
            match answer {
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
            if let Some(session) = self.session_mut(robot) {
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
}

/// What the core reads of one robot this tick: its session's latest report,
/// with the endings reconciled from it.
fn robot_input(session: &RobotSession, task_events: Vec<RobotTaskEvent>) -> RobotInput {
    let snapshot = session.snapshot();
    RobotInput {
        robot_id: session.robot_id(),
        serial_number: session.serial_number().map(str::to_string),
        capabilities: session.capabilities().clone(),
        available: snapshot.is_available(),
        silent: snapshot.silent,
        settling: snapshot.settling,
        carried_off: false,
        heard: snapshot.reported,
        link: LinkMarks::default(),
        signal: None,
        tripped: session.consecutive_failures() >= DEFAULT_CIRCUIT_BREAKER_THRESHOLD,
        battery: snapshot.known_battery(),
        battery_said: snapshot.health.battery.is_some() && !snapshot.charge_old,
        position: (snapshot.x, snapshot.y),
        localized: snapshot.localized,
        last_place: snapshot.last_place,
        placing: snapshot.placing.clone(),
        paused: snapshot.paused,
        task_events,
        reported_task: snapshot.current_task,
        reported_executing: snapshot.reported_executing,
        answered: snapshot.answered,
        route_next: snapshot.route_next.and_then(|n| usize::try_from(n).ok()),
        drive: DriveNow::of(snapshot.velocity, snapshot.drive_limits.as_ref()),
        release: snapshot.release,
        held_route: snapshot.held_route.clone(),
        route_answers: Vec::new(),
        speed_cap: snapshot.speed_cap,
        theta: snapshot.theta,
        run_state: snapshot.run_state,
        reported_mission: snapshot.reported_mission,
        reported_completed: snapshot.reported_completed.clone(),
        reported_alarms: snapshot.reported_alarms.clone(),
        frame_alarms: snapshot.frame_alarms().to_vec(),
        reported_fault: snapshot.fault,
        reported_load: snapshot.load,
        reported_slot_loads: snapshot.slot_loads.clone(),
        last_scan: snapshot.last_scan.clone(),
        doors_left_open: snapshot.doors_left_open.clone(),
        system_reset_refusals: snapshot.system_reset_refusals.clone(),
        ending_for_system_reset: snapshot.ending_for_system_reset,
        awaits_route: snapshot.awaits_route,
        work_left: snapshot.work_left,
        field_violation: snapshot.field_violation,
        automatic: snapshot.mode.is_automatic(),
        mode_unsaid: snapshot.mode == probe_fleet_interface::RobotModeState::Unknown,
        longer_side_m: None,
        footprint: None,
        model_id: None,
        handover: snapshot.handover.clone(),
    }
}

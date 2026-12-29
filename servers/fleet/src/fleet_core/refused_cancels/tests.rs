use super::super::tests::{
    declare_pallet, fake_wall, handed_over, handshake_report, line_world, link, loader, node,
    order_alarm_on, order_state, pinned_steps_order, set_wall, through_the_ledger, tick,
    with_serial,
};
use super::super::{
    DispatchIntent, EndReason, ExceptionReport, FleetCore, HeldOutcome, HoldError, HostOrderState,
    Interrupt, LadenCancel, OrderState, PayloadJudgement, PayloadPlace, RobotInput, Settlement,
    SitePolicy, TaskState, TickDecision, Uuid, WAIT_RETRY_MS, order_alarm,
};
use crate::host_queue::QueuedHost;
use crate::order::{CancelRefusalReason, CancelRefused};
use crate::template::{JobTemplate, TemplateRegistry};
use probe_fleet_interface::LoadAboard;
use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
use probe_fleet_interface::handover::features;
use probe_fleet_interface::{CONTRACT_VERSION, RobotTaskEvent, capability};
use probe_host_interface::HostStepKind::{Drop, Move, Pick};
use probe_host_interface::{
    HostCancelRefusal, HostCancelRefusalReason, HostEndReason, HostOrder, HostOrderStep,
    HostPayloadLocation, HostStepKind, HostSystem, HostWithdrawal, OrderIntent, OrderStatusReport,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;

pub(in crate::fleet_core) const ORDER: &str = "MES-H";

/// One robot at an order it picks up at `P-SRC` (node M) and drops at `P-DST` (node B). It
/// does what it is sent once the test lets it.
pub(in crate::fleet_core) struct Run {
    pub(in crate::fleet_core) core: FleetCore,
    pub(in crate::fleet_core) host: QueuedHost,
    pub(in crate::fleet_core) robot: Uuid,
    /// Where it stands (m).
    pub(in crate::fleet_core) at: (f64, f64),
    /// The task it is on, and its kind.
    pub(in crate::fleet_core) on: Option<(Uuid, String)>,
    /// What it says with its next report.
    pub(in crate::fleet_core) says: Vec<RobotTaskEvent>,
    heard: tokio::sync::broadcast::Receiver<crate::host_queue::Published>,
    /// The reading it repeats in every report, as a robot does until its next.
    pub(in crate::fleet_core) reads: Option<probe_fleet_interface::ScanReport>,
    /// What its load sensor reads; `None` for a robot without one.
    pub(in crate::fleet_core) load: Option<bool>,
    /// Whether it says that it reads payloads, and so is asked to.
    pub(in crate::fleet_core) reads_labels: bool,
}

/// The line A(0) – M(10) – B(20), with W(10, 5) off M: a wait node where `waits`.
pub(in crate::fleet_core) fn floor(waits: bool) -> RouteGraph {
    let (line, _) = line_world();
    let mut nodes: Vec<_> = line.nodes().cloned().collect();
    let mut w = node("W", 10.0, 5.0);
    w.service_point = waits;
    nodes.push(w);
    let mut links = line.links().to_vec();
    links.extend([link("MW", "M", "W"), link("WM", "W", "M")]);
    RouteGraph::from_nodes_and_links(nodes, &links)
}

pub(in crate::fleet_core) fn port(id: &str, node: &str) -> probe_world::Port {
    let mut port = super::super::tests::labelled_port(id, id);
    port.node_id = node.to_owned();
    port
}

pub(in crate::fleet_core) fn core_of(on_cancel: LadenCancel, waits: bool) -> FleetCore {
    let graph = floor(waits);
    let ports = [port("P-SRC", "M"), port("P-DST", "B")];
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    );
    core.set_world_with_ports(graph, Vec::new(), &ports);
    core.wall_clock = fake_wall;
    core.set_site_policy(SitePolicy {
        on_cancel,
        ..SitePolicy::default()
    });
    core
}

impl Run {
    pub(in crate::fleet_core) fn new(on_cancel: LadenCancel) -> Self {
        Self::of(
            core_of(on_cancel, true),
            &[(Pick, "P-SRC"), (Drop, "P-DST")],
        )
    }

    pub(in crate::fleet_core) fn of(core: FleetCore, steps: &[(HostStepKind, &str)]) -> Self {
        Self::naming(core, steps, None)
    }

    /// [`Self::of`] with an order that names `payload_id`.
    pub(in crate::fleet_core) fn naming(
        core: FleetCore,
        steps: &[(HostStepKind, &str)],
        payload_id: Option<&str>,
    ) -> Self {
        let host = QueuedHost::new("mes", HostSystem::Mes);
        let steps = steps
            .iter()
            .map(|(kind, at)| HostOrderStep::new(*kind, *at));
        let order = HostOrder::new(ORDER, "P-SRC", "P-DST", "pallet")
            .with_payload_id(payload_id.map(str::to_owned))
            .with_steps(steps.collect());
        host.submit(order);
        Self::over(core, host)
    }

    /// [`Self::naming`] with an order of a job template that has `steps` and carries pallets.
    pub(in crate::fleet_core) fn by_template(
        mut core: FleetCore,
        steps: &[(HostStepKind, &str)],
        payload_id: Option<&str>,
    ) -> Self {
        let steps = steps
            .iter()
            .map(|(kind, at)| HostOrderStep::new(*kind, *at));
        let template =
            JobTemplate::new(steps.collect()).with_payload_type(Some("pallet".to_owned()));
        let held = [("JT-01".to_owned(), template)];
        core.set_templates(TemplateRegistry::from_templates(held));
        let intent = OrderIntent::JobTemplate {
            template_id: "JT-01".to_owned(),
            bindings: std::collections::BTreeMap::new(),
        };
        let host = QueuedHost::new("mes", HostSystem::Mes);
        let order = HostOrder::from_intent(ORDER, intent);
        host.submit(order.with_payload_id(payload_id.map(str::to_owned)));
        Self::over(core, host)
    }

    /// One robot at what `host` has asked for.
    pub(in crate::fleet_core) fn over(mut core: FleetCore, host: QueuedHost) -> Self {
        core.set_host(Box::new(host.clone()));
        Self {
            core,
            heard: host.subscribe_status(),
            host,
            robot: Uuid::new_v4(),
            at: (0.0, 0.0),
            on: None,
            says: Vec::new(),
            reads: None,
            load: None,
            reads_labels: false,
        }
    }

    pub(in crate::fleet_core) fn input(&mut self) -> RobotInput {
        let on = self.on.as_ref().map(|(task, _)| *task);
        let mut robot = with_serial(loader(self.robot, 0.0), "R-1");
        if self.reads_labels {
            let fitted = [capability::NAVIGATION, capability::LOAD_HANDLING];
            robot = handed_over(robot, CONTRACT_VERSION, &fitted);
            let announce = robot.handover.announce.as_mut().expect("announced");
            announce.software_features = vec![features::PAYLOAD_SCAN.to_owned()];
        }
        RobotInput {
            position: self.at,
            available: on.is_none(),
            reported_task: on,
            reported_executing: on,
            task_events: std::mem::take(&mut self.says),
            last_scan: self.reads.clone(),
            reported_load: self.load.or(robot.reported_load),
            ..robot
        }
    }

    /// A tick. The robot starts what it is sent, and lets go of a drive it is told to stop;
    /// a pick or drop it goes on with.
    pub(in crate::fleet_core) fn tick(&mut self) -> TickDecision {
        let input = self.input();
        let decision = tick(&mut self.core, &[input]);
        for stop in &decision.interrupts {
            let Interrupt::CancelTask { task_id } = stop.interrupt else {
                continue;
            };
            if self
                .on
                .take_if(|(on, kind)| *on == task_id && kind == "navigate")
                .is_some()
            {
                self.fails(task_id, probe_fleet_interface::CANCELLED, None);
            }
        }
        for sent in &decision.dispatches {
            self.core.confirm_dispatch(sent.task_uuid, self.robot);
            self.on = Some((sent.task_uuid, sent.spec.task_type.clone()));
            let (robot_id, task_id) = (self.robot, sent.task_uuid);
            self.says
                .push(RobotTaskEvent::TaskStarted { robot_id, task_id });
        }
        decision
    }

    pub(in crate::fleet_core) fn fails(
        &mut self,
        task_id: Uuid,
        error: &str,
        handshake: Option<probe_fleet_interface::equipment::HandshakeFailure>,
    ) {
        self.says.push(RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: self.robot,
            task_id,
            error: error.to_owned(),
            handshake,
            attempt: 0,
        });
    }

    /// The robot does what it is on to its end.
    pub(in crate::fleet_core) fn does_it(&mut self) {
        let (task_id, kind) = self.on.take().expect("it is on something");
        if kind == "navigate" {
            let to = self
                .core
                .drive_target(self.robot, task_id)
                .expect("a drive");
            let world = self.core.world.as_ref().expect("a world");
            let to = world.graph.get_node(&to).expect("a node").position.clone();
            self.at = (to.x, to.y);
        }
        let robot_id = self.robot;
        self.says
            .push(RobotTaskEvent::TaskCompleted { robot_id, task_id });
    }

    /// Goes on until the robot is on its `nth` step of `kind`, and that is known.
    pub(in crate::fleet_core) fn until(&mut self, kind: &str, nth: usize) {
        let mut met = 0;
        let mut last = None;
        for _ in 0..40 {
            self.tick();
            if let Some((task, on)) = &self.on
                && last != Some(*task)
            {
                last = Some(*task);
                met += usize::from(on == kind);
                if on == kind && met == nth {
                    self.tick();
                    return;
                }
                self.tick();
                self.does_it();
            }
        }
        panic!("it never came to its {nth}. {kind}");
    }

    /// Goes on until the order has ended, the robot doing all it is sent.
    pub(in crate::fleet_core) fn runs_to_its_end(&mut self) -> OrderStatusReport {
        for _ in 0..40 {
            if self.on.is_some() {
                self.tick();
                if self.on.is_some() {
                    self.does_it();
                }
            }
            self.tick();
            if let Some(told) = self.host.status_of(ORDER).filter(|r| r.state.is_final()) {
                return told;
            }
        }
        panic!("the order does not end: {:?}", self.core.held());
    }

    /// The upstream withdraws the order by `request`. Returns what the tick decided and what
    /// the upstream heard in it.
    pub(in crate::fleet_core) fn withdraw(
        &mut self,
        request: &str,
    ) -> (TickDecision, Vec<OrderStatusReport>) {
        while self.heard.try_recv().is_ok() {}
        self.host.cancel_request(ORDER, request);
        let decision = self.tick();
        (decision, self.hears())
    }

    pub(in crate::fleet_core) fn hears(&mut self) -> Vec<OrderStatusReport> {
        std::iter::from_fn(|| self.heard.try_recv().ok())
            .map(|told| told.report)
            .collect()
    }

    pub(in crate::fleet_core) fn mission(&self) -> Uuid {
        self.core.missions()[0].id().as_uuid()
    }

    /// Whether the robot is on its way to the wait node.
    pub(in crate::fleet_core) fn goes_to_wait(&self) -> bool {
        let wait = self.core.wait_moves.get(&self.robot);
        wait.is_some_and(|wait| wait.node == "W")
    }

    pub(in crate::fleet_core) fn sets_off_to_wait(&mut self) {
        for _ in 0..10 {
            if self.goes_to_wait() && self.on.is_some() {
                return;
            }
            self.tick();
        }
        panic!("it does not go to wait: {:?}", self.core.held());
    }

    pub(in crate::fleet_core) fn stands_held_at_the_wait_node(&mut self) {
        for _ in 0..6 {
            self.tick();
            if self.goes_to_wait() && self.on.is_some() {
                self.does_it();
            }
        }
        assert_eq!(self.at, (10.0, 5.0), "{:?}", self.core.held());
        assert!(self.on.is_none(), "it stays there");
        assert_eq!(self.core.held().len(), 1);
    }
}

fn refusal(request: &str, reason: HostCancelRefusalReason) -> HostCancelRefusal {
    let request = HostWithdrawal::new(ORDER, request);
    HostCancelRefusal::new(request.message_id, reason)
}

const ABOARD: HostCancelRefusalReason = HostCancelRefusalReason::PayloadAboard;
const MAY_BE: HostCancelRefusalReason = HostCancelRefusalReason::PayloadMayBeAboard;
const REFUSING: [LadenCancel; 2] = [LadenCancel::RefuseContinue, LadenCancel::RefuseWait];

fn on_the_robot(run: &Run) -> HostPayloadLocation {
    let robot_id = run.robot;
    HostPayloadLocation::OnRobot { robot_id }
}

/// With nothing aboard the order is withdrawn whatever the site says of one that is loaded:
/// no robot has it, or one is still on its way to the payload.
#[test]
fn an_order_with_nothing_aboard_is_withdrawn() {
    for on_cancel in [
        LadenCancel::RefuseContinue,
        LadenCancel::RefuseWait,
        LadenCancel::AcceptHold,
    ] {
        for robot_has_it in [false, true] {
            let mut run = Run::new(on_cancel);
            if robot_has_it {
                run.until("navigate", 1);
            } else {
                // Known to be there and busy, or the order would be refused.
                let mut busy = run.input();
                busy.available = false;
                tick(&mut run.core, &[busy]);
            }
            run.withdraw("m-1");
            run.tick();
            let told = run.host.status_of(ORDER).expect("told");
            assert_eq!(told.state, HostOrderState::Cancelled, "{on_cancel:?}");
            assert_eq!(told.end_reason, Some(HostEndReason::UpstreamCancel));
            assert_eq!(told.cancel_refusal, None);
        }
    }
}

/// While the robot picks nobody knows where the payload is. The pick goes on, and so does
/// the order, to its end: the refusal is still on the last the upstream hears.
#[test]
fn a_withdrawal_mid_pick_is_refused_and_the_pick_goes_on() {
    let mut run = Run::new(LadenCancel::RefuseContinue);
    run.until("pick", 1);
    let (decision, told) = run.withdraw("m-1");
    assert!(decision.interrupts.is_empty(), "{:?}", decision.interrupts);
    let [answer] = &told[..] else {
        panic!("one answer: {told:?}");
    };
    assert_eq!(answer.state, HostOrderState::Processing);
    assert_eq!(answer.cancel_refusal, Some(refusal("m-1", MAY_BE)));
    assert_eq!(answer.payload_location, Some(HostPayloadLocation::Unknown));
    assert_eq!(answer.end_reason, None);

    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Completed);
    assert_eq!(end.end_reason, None);
    assert_eq!(end.cancel_refusal, Some(refusal("m-1", MAY_BE)));
}

/// The pick a withdrawal was refused for fails, and leaves the payload where it was. The
/// order ends for the pick: the withdrawal does not come back.
#[test]
fn a_refused_withdrawal_does_not_come_back_with_the_pick_failed() {
    for on_cancel in REFUSING {
        let mut run = Run::new(on_cancel);
        run.until("pick", 1);
        run.withdraw("m-1");
        let (pick, _) = run.on.take().expect("the pick");
        let report = handshake_report(TransferPhase::Before, PayloadHolder::Equipment);
        run.fails(pick, probe_fleet_interface::HANDSHAKE, Some(report));
        run.tick();
        let end = run.host.status_of(ORDER).expect("told");
        assert_eq!(end.state, HostOrderState::Failed, "{on_cancel:?}");
        assert_eq!(end.end_reason, Some(HostEndReason::TaskFailed));
        assert!(run.core.held().is_empty() && run.core.to_wait.is_empty());
    }
}

/// Loaded, the robot goes on as if nobody had asked, and nothing is sent to it for it.
#[test]
fn a_withdrawal_of_a_loaded_order_is_refused_and_the_robot_goes_on() {
    set_wall(1_700_000_000_000);
    let mut run = Run::new(LadenCancel::RefuseContinue);
    run.until("navigate", 2);
    let (decision, told) = run.withdraw("m-1");
    assert!(decision.interrupts.is_empty() && decision.dispatches.is_empty());
    let [answer] = &told[..] else {
        panic!("one answer: {told:?}");
    };
    assert_eq!(answer.state, HostOrderState::Processing);
    assert_eq!(answer.cancel_refusal, Some(refusal("m-1", ABOARD)));
    assert_eq!(answer.payload_location, Some(on_the_robot(&run)));
    let noted = CancelRefused {
        reason: CancelRefusalReason::PayloadAboard,
        at_ms: 1_700_000_000_000,
    };
    assert_eq!(run.core.orders()[0].cancel_refused(), Some(noted));
    assert!(run.core.held().is_empty());

    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Completed);
    let there = Some("P-DST".to_owned());
    let there = HostPayloadLocation::Destination { target: there };
    assert_eq!(end.payload_location, Some(there));
}

/// The payload put down, there is nothing to refuse for: what is left of the order is
/// withdrawn.
#[test]
fn an_order_is_withdrawn_once_its_payload_is_put_down() {
    let steps = [(Pick, "P-SRC"), (Drop, "P-DST"), (Move, "A")];
    let mut run = Run::of(core_of(LadenCancel::RefuseContinue, true), &steps);
    run.until("navigate", 3);
    let (_, told) = run.withdraw("m-1");
    assert!(told.iter().all(|t| t.cancel_refusal.is_none()), "{told:?}");
    run.tick();
    let end = run.host.status_of(ORDER).expect("told");
    assert_eq!(end.state, HostOrderState::Cancelled);
    let there = Some("P-DST".to_owned());
    let there = HostPayloadLocation::Destination { target: there };
    assert_eq!(end.payload_location, Some(there));
}

/// Each request is answered by its own id, those of one tick too, and a request made again
/// is not judged again. One with no id is judged each time.
#[test]
fn each_request_is_answered_once() {
    let mut run = Run::new(LadenCancel::RefuseContinue);
    run.until("navigate", 2);
    run.host.cancel_request(ORDER, "m-1");
    let (_, told) = run.withdraw("m-2");
    let answers: Vec<_> = told.into_iter().map(|t| t.cancel_refusal).collect();
    assert_eq!(
        answers,
        [Some(refusal("m-1", ABOARD)), Some(refusal("m-2", ABOARD))]
    );
    for (request, answers) in [("m-1", 0), ("m-3", 1), ("", 1), ("", 1)] {
        let (_, told) = run.withdraw(request);
        assert_eq!(told.len(), answers, "{request:?}: {told:?}");
        assert!(
            told.iter()
                .all(|t| t.cancel_refusal == Some(refusal(request, ABOARD)))
        );
    }
}

/// The robot goes to the wait node and is held there. The order is still under way for the
/// upstream, a person has it go on, and it ends where it was to go.
#[test]
fn a_refused_order_waits_at_a_wait_node_until_a_person_has_it_go_on() {
    let mut run = Run::new(LadenCancel::RefuseWait);
    run.until("navigate", 2);
    let (decision, told) = run.withdraw("m-1");
    assert_eq!(decision.interrupts.len(), 1, "it lets go of its drive");
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].cancel_refusal, Some(refusal("m-1", ABOARD)));
    let hold = run.core.held().values().next().expect("held").clone();
    assert_eq!(hold.cause, EndReason::UpstreamCancel);
    assert_eq!(hold.outcome, HeldOutcome::MissionFailed);
    assert_eq!(hold.judgement, PayloadJudgement::Present);
    let mission = run.mission();
    run.stands_held_at_the_wait_node();
    assert!(order_alarm_on(&run.core, order_alarm::HELD_CODE, mission).is_some());
    assert_eq!(order_state(&run.core, ORDER), OrderState::Processing);

    // Asked again, the hold stands.
    let (_, told) = run.withdraw("m-2");
    assert_eq!(told[0].cancel_refusal, Some(refusal("m-2", ABOARD)));
    assert_eq!(told[0].payload_location, Some(on_the_robot(&run)));
    run.tick();
    assert_eq!(run.core.held().len(), 1);

    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
}

/// A person ends the hold with the robot still on its way to the wait node: it turns back to
/// the order's work at once.
#[test]
fn a_person_has_the_order_go_on_with_its_robot_on_the_way_to_wait() {
    let mut run = Run::new(LadenCancel::RefuseWait);
    run.until("navigate", 2);
    run.withdraw("m-1");
    run.sets_off_to_wait();
    run.tick();
    let mission = run.mission();
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    let called = run.tick();
    assert_eq!(called.interrupts.len(), 1, "it is called back");
    run.tick();
    assert!(!run.goes_to_wait());
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
}

/// A person says where the payload went. The order ends as withdrawn, which is what the
/// upstream asked for, and not as failed.
#[test]
fn a_person_settles_an_order_that_waits() {
    let mut run = Run::new(LadenCancel::RefuseWait);
    run.until("navigate", 2);
    run.withdraw("m-1");
    let place = "the shelf".to_owned();
    let settled = Settlement::Elsewhere {
        place: place.clone(),
    };
    let mission = run.mission();
    run.core.settle_held(mission, &settled).expect("held");
    let end = run.host.status_of(ORDER).expect("told");
    assert_eq!(end.state, HostOrderState::Cancelled);
    assert_eq!(end.end_reason, Some(HostEndReason::UpstreamCancel));
    assert_eq!(
        end.payload_location,
        Some(HostPayloadLocation::Named { place })
    );
}

/// With no wait node to go to the robot stands where it stopped, held all the same, and goes
/// to one once there is one.
#[test]
fn a_refused_order_waits_where_its_robot_stopped_with_no_wait_node() {
    let steps = [(Pick, "P-SRC"), (Drop, "P-DST")];
    let mut run = Run::of(core_of(LadenCancel::RefuseWait, false), &steps);
    run.until("navigate", 2);
    run.withdraw("m-1");
    for _ in 0..20 {
        assert!(run.tick().dispatches.is_empty());
    }
    assert_eq!(run.core.held().len(), 1);
    assert_eq!(run.at, (10.0, 0.0));

    let ports = [port("P-SRC", "M"), port("P-DST", "B")];
    run.core
        .set_world_with_ports(floor(true), Vec::new(), &ports);
    let wait = WAIT_RETRY_MS / run.core.tick_interval_ms();
    for _ in 0..=wait {
        if run.goes_to_wait() {
            break;
        }
        run.tick();
    }
    run.stands_held_at_the_wait_node();
}

/// The hold does not hang on the drive to the wait node: it stands with that failed, and
/// with the robot out of reach.
#[test]
fn a_refused_order_stays_held_whatever_becomes_of_the_way_to_wait() {
    for goes_out_of_reach in [false, true] {
        let mut run = Run::new(LadenCancel::RefuseWait);
        run.until("navigate", 2);
        run.withdraw("m-1");
        run.sets_off_to_wait();
        if goes_out_of_reach {
            for _ in 0..200 {
                let mut unheard = run.input();
                unheard.silent = true;
                tick(&mut run.core, &[unheard]);
            }
        } else {
            let (drive, _) = run.on.take().expect("the drive");
            run.fails(drive, "blocked", None);
            run.tick();
        }
        assert_eq!(run.core.held().len(), 1, "{goes_out_of_reach}");
        assert_eq!(order_state(&run.core, ORDER), OrderState::Processing);
    }
}

/// A pick under way when the withdrawal is refused is not stopped. The robot goes to wait
/// once it has the payload, over a restart of the fleet too.
#[test]
fn a_withdrawal_mid_pick_has_the_robot_wait_once_it_has_the_payload() {
    for restarts in [false, true] {
        let mut run = Run::new(LadenCancel::RefuseWait);
        run.until("pick", 1);
        let (decision, told) = run.withdraw("m-1");
        assert!(decision.interrupts.is_empty(), "{:?}", decision.interrupts);
        assert_eq!(told[0].cancel_refusal, Some(refusal("m-1", MAY_BE)));
        run.tick();
        assert!(run.core.held().is_empty());
        if restarts {
            let input = run.input();
            let snapshot = through_the_ledger(&run.core, &[input]);
            run.core = core_of(LadenCancel::RefuseWait, true);
            run.core.set_host(Box::new(run.host.clone()));
            run.core.restore(snapshot);
            run.tick();
            assert!(run.core.orders()[0].cancel_refused().is_some());
        }
        run.does_it();
        run.tick();
        let hold = run.core.held().values().next().expect("held");
        assert_eq!(hold.judgement, PayloadJudgement::Present, "{restarts}");
        run.stands_held_at_the_wait_node();
        let mission = run.mission();
        run.core.resume_held(mission).expect("it goes on");
        assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
    }
}

/// The robot has come to where the payload goes, with the drop not sent yet: the payload is
/// aboard, and is taken to the wait node. The robot is brought back before it drops.
#[test]
fn a_robot_stopped_short_of_its_drop_drives_there_again() {
    let mut run = Run::new(LadenCancel::RefuseWait);
    run.until("navigate", 2);
    run.does_it();
    let (decision, told) = run.withdraw("m-1");
    assert_eq!(told[0].cancel_refusal, Some(refusal("m-1", ABOARD)));
    let drops = |sent: &&DispatchIntent| sent.spec.task_type == "drop";
    assert!(decision.dispatches.iter().find(drops).is_none());
    let hold = run.core.held().values().next().expect("held");
    assert_eq!(hold.judgement, PayloadJudgement::Present);
    run.stands_held_at_the_wait_node();
    let mission = run.mission();
    run.core.resume_held(mission).expect("it goes on");
    let sent = run.tick();
    assert_eq!(sent.dispatches[0].spec.task_type, "navigate");
    run.does_it();
    assert_eq!(run.at, (20.0, 0.0));
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
}

/// A drop under way is not stopped either, and its end is the order's: nothing is left to
/// wait with.
#[test]
fn a_withdrawal_mid_drop_is_refused_and_the_order_completes() {
    for on_cancel in REFUSING {
        let mut run = Run::new(on_cancel);
        run.until("drop", 1);
        let (decision, told) = run.withdraw("m-1");
        assert!(decision.interrupts.is_empty(), "{:?}", decision.interrupts);
        assert_eq!(told[0].cancel_refusal, Some(refusal("m-1", MAY_BE)));
        assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
        run.tick();
        assert!(run.core.to_wait.is_empty() && run.core.held().is_empty());
    }
}

/// A person sent the payload on from where the robot waited: that is where it goes, though
/// the upstream asks again. Stopped on the way, it waits for a place again.
#[test]
fn an_order_a_person_sent_on_goes_on_when_asked_for_again() {
    let mut run = Run::of(core_of(LadenCancel::RefuseWait, true), &[]);
    run.until("navigate", 2);
    run.withdraw("m-1");
    let mission = run.mission();
    assert_eq!(
        run.core.redirect_held(mission, "A", None, &[]),
        Ok(run.robot)
    );
    run.tick();
    let (decision, told) = run.withdraw("m-2");
    assert!(decision.interrupts.is_empty(), "{:?}", decision.interrupts);
    assert!(told[0].cancel_refusal.is_some());
    assert!(run.core.held().is_empty() && run.core.to_wait.is_empty());
    let (drive, _) = run.on.take().expect("it is on its way");
    run.fails(drive, "blocked", None);
    run.tick();
    let hold = run.core.held().values().next().expect("held again");
    assert!(hold.waits_for_place(), "{hold:?}");
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
}

/// An order held for something else: the hold stays as it is, and the withdrawal is refused.
/// Where the robot is to wait, it does once that hold has cleared by itself; once a person
/// has the work go on, it goes on.
#[test]
fn an_order_held_for_a_failure_is_refused_and_stays_held() {
    for (on_cancel, by_person) in [
        (LadenCancel::RefuseContinue, true),
        (LadenCancel::RefuseWait, true),
        (LadenCancel::RefuseWait, false),
    ] {
        let mut run = Run::new(on_cancel);
        run.until("navigate", 2);
        let (drive, _) = run.on.take().expect("the drive");
        run.fails(drive, "blocked", None);
        run.tick();
        let before = run.core.held().clone();
        assert_eq!(before.len(), 1);
        for request in ["m-1", "m-2"] {
            let (_, told) = run.withdraw(request);
            assert_eq!(told[0].cancel_refusal, Some(refusal(request, ABOARD)));
            assert_eq!(told[0].state, HostOrderState::Processing);
        }
        let hold = run.core.held().values().next().expect("held");
        assert_eq!(hold.cause, EndReason::TaskFailed);
        assert!(!hold.withdrawn);
        let mission = run.mission();
        if by_person {
            run.core.resume_held(mission).expect("it goes on");
            assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
            continue;
        }
        run.core.site.min_grade = super::super::EvidenceGrade::L3;
        run.tick();
        run.tick();
        let hold = run.core.held().values().next().expect("held to wait");
        assert!(hold.waits_for_place(), "{hold:?}");
        run.stands_held_at_the_wait_node();
    }
}

/// On a site that has the upstream hear of holds, it hears that the robot waits, and an
/// answer given meanwhile does not say that the work runs again.
#[test]
fn a_site_that_tells_of_holds_tells_of_a_refused_one() {
    let mut run = Run::new(LadenCancel::RefuseWait);
    run.core.site.exception_report = ExceptionReport::Notify;
    run.until("navigate", 2);
    let (_, told) = run.withdraw("m-1");
    let states: Vec<_> = told.iter().map(|t| t.state).collect();
    assert_eq!(
        states,
        [HostOrderState::Processing, HostOrderState::Exception]
    );
    let (_, told) = run.withdraw("m-2");
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].state, HostOrderState::Exception);
    assert_eq!(told[0].cancel_refusal, Some(refusal("m-2", ABOARD)));
}

/// On a site that takes the withdrawal, the first holds the order as withdrawn and nobody is
/// told of a refusal.
#[test]
fn a_site_that_takes_the_withdrawal_holds_the_order() {
    let mut run = Run::new(LadenCancel::AcceptHold);
    run.until("navigate", 2);
    let (_, told) = run.withdraw("m-1");
    assert!(told.is_empty(), "{told:?}");
    let hold = run.core.held().values().next().expect("held");
    assert!(matches!(hold.outcome, HeldOutcome::Cancelled { .. }));
    let mission = run.mission();
    assert_eq!(run.core.resume_held(mission), Err(HoldError::NotResumable));
    for _ in 0..5 {
        assert!(run.tick().dispatches.is_empty(), "it stands where it is");
    }
    assert_eq!(run.core.orders()[0].cancel_refused(), None);
}

/// What a person cancels and what outstays its limit is held as ever: the site's word on the
/// upstream's withdrawals is for those alone.
#[test]
fn a_persons_cancel_and_the_exposure_limit_do_not_ask_the_site() {
    for on_cancel in REFUSING {
        for overdue in [false, true] {
            let mut run = Run::new(on_cancel);
            if overdue {
                declare_pallet(&mut run.core, Some(3_600));
            }
            run.until("navigate", 2);
            if overdue {
                run.core.clock.advance(3_600_000).expect("the limit passes");
                run.tick();
            } else {
                let mission = run.mission();
                run.core.cancel_mission(mission).expect("it runs");
            }
            let hold = run.core.held().values().next().expect("held");
            let (cause, outcome) = (hold.cause, hold.outcome);
            if overdue {
                assert_eq!(cause, EndReason::DeadlineExceeded);
                assert_eq!(outcome, HeldOutcome::DeadlineExceeded);
            } else {
                assert_eq!(cause, EndReason::OperatorCancel);
                assert!(matches!(outcome, HeldOutcome::Cancelled { .. }));
            }
            assert_eq!(hold.place, PayloadPlace::OnRobot { robot: run.robot });
            assert_eq!(run.core.orders()[0].cancel_refused(), None);
        }
    }
}

/// A withdrawal no tick had judged before a restart is judged once the site has said what
/// becomes of such: until the handover the fleet does not know.
#[test]
fn a_restored_withdrawal_waits_for_the_sites_word() {
    for on_cancel in [LadenCancel::RefuseContinue, LadenCancel::AcceptHold] {
        let mut run = Run::new(on_cancel);
        run.until("navigate", 2);
        let input = run.input();
        let mut snapshot = through_the_ledger(&run.core, &[input]);
        snapshot.withdrawals = vec![HostWithdrawal::new(ORDER, "m-1")];
        while run.heard.try_recv().is_ok() {}
        run.core = core_of(LadenCancel::default(), true);
        run.core.set_host(Box::new(run.host.clone()));
        run.core.await_handover();
        run.core.restore(snapshot);
        run.tick();
        run.tick();
        assert!(run.hears().is_empty(), "not judged yet");
        run.core.site.on_cancel = on_cancel;
        run.core.end_handover();
        run.tick();
        let refused = on_cancel == LadenCancel::RefuseContinue;
        let told = run.hears();
        let answer = told.first().and_then(|t| t.cancel_refusal.clone());
        assert_eq!(answer.is_some(), refused, "{told:?}");
        assert_eq!(run.core.held().len(), usize::from(!refused));
    }
}

/// Has the solution declare the payload the order carries, its type saying `on_cancel`.
fn declare(core: &mut FleetCore, on_cancel: Option<LadenCancel>) {
    use crate::payload_fit::{DeclaredPayload, PayloadFacts};
    let pallet = DeclaredPayload {
        on_cancel,
        ..DeclaredPayload::default()
    };
    core.set_payload_facts(PayloadFacts {
        declared: Some([("pallet".to_owned(), pallet)].into()),
        ..PayloadFacts::default()
    });
}

/// What became of the last withdrawal: `None` while the robot has it neither refused nor
/// taken.
fn done_with(run: &Run, told: &[OrderStatusReport]) -> Option<LadenCancel> {
    let refused = told.iter().any(|t| t.cancel_refusal.is_some());
    let waits = !run.core.to_wait.is_empty() || run.core.held().len() == 1;
    match (refused, waits) {
        (true, true) => Some(LadenCancel::RefuseWait),
        (true, false) => Some(LadenCancel::RefuseContinue),
        (false, true) => Some(LadenCancel::AcceptHold),
        (false, false) => None,
    }
}

/// The type of the payload says what becomes of a withdrawal while it is aboard, whatever
/// the site says; one that says nothing leaves it to the site.
#[test]
fn a_payload_types_word_stands_above_the_sites() {
    for site in LadenCancel::ALL {
        let of_type = LadenCancel::ALL.into_iter().map(Some);
        for of_type in of_type.chain([None]) {
            let mut run = Run::new(site);
            declare(&mut run.core, of_type);
            run.until("navigate", 2);
            let (_, told) = run.withdraw("m-1");
            let expected = Some(of_type.unwrap_or(site));
            assert_eq!(done_with(&run, &told), expected, "{site:?}, {of_type:?}");
        }
    }
}

/// Each withdrawal is judged by what the type says as it is judged. A robot that is to wait
/// for one refused before does so still, though the type would have it go on by then.
#[test]
fn a_type_changed_since_leaves_a_refused_withdrawal_as_it_was() {
    let mut run = Run::new(LadenCancel::RefuseContinue);
    declare(&mut run.core, Some(LadenCancel::RefuseWait));
    run.until("pick", 1);
    let (_, told) = run.withdraw("m-1");
    assert_eq!(told[0].cancel_refusal, Some(refusal("m-1", MAY_BE)));
    declare(&mut run.core, None);
    run.does_it();
    run.sets_off_to_wait();
    run.stands_held_at_the_wait_node();

    let mut run = Run::new(LadenCancel::AcceptHold);
    declare(&mut run.core, Some(LadenCancel::RefuseContinue));
    run.until("navigate", 2);
    let (_, told) = run.withdraw("m-1");
    assert_eq!(done_with(&run, &told), Some(LadenCancel::RefuseContinue));
    declare(&mut run.core, None);
    let (_, told) = run.withdraw("m-2");
    assert_eq!(done_with(&run, &told), Some(LadenCancel::AcceptHold));
}

/// A withdrawal no tick had judged before a restart is judged by what the payload's type
/// says once the handover has brought it.
#[test]
fn a_restored_withdrawal_is_judged_by_the_payload_types_word() {
    for of_type in LadenCancel::ALL {
        let mut run = Run::new(LadenCancel::default());
        run.until("navigate", 2);
        let input = run.input();
        let mut snapshot = through_the_ledger(&run.core, &[input]);
        snapshot.withdrawals = vec![HostWithdrawal::new(ORDER, "m-1")];
        while run.heard.try_recv().is_ok() {}
        run.core = core_of(LadenCancel::default(), true);
        run.core.set_host(Box::new(run.host.clone()));
        run.core.await_handover();
        run.core.restore(snapshot);
        run.tick();
        assert!(run.hears().is_empty(), "not judged yet");
        declare(&mut run.core, Some(of_type));
        run.core.end_handover();
        run.tick();
        let told = run.hears();
        assert_eq!(done_with(&run, &told), Some(of_type), "{told:?}");
    }
}

/// A robot stopped short of its drop has a drive back to it to do first, and none that is
/// done is done twice.
#[test]
fn only_a_drive_to_the_drop_is_added() {
    use TaskState::{Completed, Pending};
    let mut run = Run::new(LadenCancel::RefuseWait);
    run.until("navigate", 2);
    run.does_it();
    run.withdraw("m-1");
    let states: Vec<TaskState> = run.core.missions()[0]
        .dag()
        .tasks()
        .iter()
        .map(super::Task::state)
        .collect();
    assert_eq!(states[..3], [Completed; 3], "{states:?}");
    assert_eq!(states[3..], [Pending, Pending], "{states:?}");
}

/// A withdrawal refused once is refused for good. A person sends the robot that waits on, and
/// that drive fails: the order waits as it did, wanted still as far as the upstream was told,
/// and no reading of an empty robot ends it as withdrawn.
#[test]
fn a_refused_withdrawal_is_not_taken_once_a_persons_drive_fails() {
    for restarts in [false, true] {
        let mut run = Run::of(core_of(LadenCancel::RefuseWait, true), &[]);
        run.until("navigate", 2);
        run.withdraw("m-1");
        run.stands_held_at_the_wait_node();
        let mission = run.mission();
        let sent = run.core.redirect_held(mission, "A", Some("op"), &[]);
        assert_eq!(sent, Ok(run.robot));
        run.tick();
        run.tick();
        let (drive, _) = run.on.take().expect("on its way");
        run.fails(drive, "blocked", None);
        run.tick();
        let hold = run.core.held().values().next().expect("held again");
        assert!(hold.waits_for_place(), "{hold:?}");
        assert!(!hold.withdrawn, "{hold:?}");
        // Nobody knows where the payload is, and its robot reads empty.
        let hold = run.core.held.values_mut().next().expect("held");
        hold.judgement = PayloadJudgement::Unknown;
        if restarts {
            let input = run.input();
            let snapshot = through_the_ledger(&run.core, &[input]);
            run.core = core_of(LadenCancel::RefuseWait, true);
            run.core.set_host(Box::new(run.host.clone()));
            run.core.restore(snapshot);
        }
        for _ in 0..5 {
            let mut empty = run.input();
            empty.reported_load = Some(false);
            tick(&mut run.core, &[empty]);
        }
        assert_eq!(run.core.held().len(), 1);
        let told = run.host.status_of(ORDER).expect("told");
        assert!(!told.state.is_final(), "{told:?}");
        assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    }
}

/// A robot whose work before ended with it empty, by the equipment's word, and that now has
/// this one's payload aboard.
fn laden_after_an_empty_end() -> Run {
    let mut run = Run::new(LadenCancel::RefuseWait);
    run.core.remember_payload(run.robot, false, None, true);
    run.until("navigate", 2);
    run
}

/// Held with its payload aboard, it is sent to a wait node as one that carries it.
#[test]
fn a_robot_held_with_its_payload_is_not_sent_to_wait_as_an_empty_one() {
    let mut run = laden_after_an_empty_end();
    run.withdraw("m-1");
    let sent = (0..20).find_map(|_| run.tick().dispatches.pop());
    let load = sent.expect("sent to the wait node").spec.load;
    assert!(matches!(load, LoadAboard::Laden(_)), "{load:?}");
}

/// So is one amid its work that is given a move of the fleet's own, as one that brings it back
/// onto the network after people moved it.
#[test]
fn a_move_of_the_fleets_own_amid_work_is_not_sent_as_to_an_empty_robot() {
    let run = laden_after_an_empty_end();
    assert!(run.core.held().is_empty());
    let load = run.core.load_at_start(run.robot, Uuid::new_v4());
    assert!(matches!(load, LoadAboard::Laden(_)), "{load:?}");
}

/// Nor is one before the drop its next order begins with went out: what that puts down is
/// aboard. Not where the drop is of a payload still to be picked up, or the robot reads empty.
#[test]
fn a_move_before_the_drop_of_what_is_aboard_is_not_sent_as_to_an_empty_robot() {
    for (picks_first, load, laden) in [
        (false, None, true),
        (false, Some(true), true),
        (false, Some(false), false),
        (true, None, false),
    ] {
        let mut core = core_of(LadenCancel::RefuseContinue, true);
        let robot = Uuid::new_v4();
        core.remember_payload(robot, false, None, true);
        let busy = RobotInput {
            available: false,
            reported_load: load,
            ..with_serial(loader(robot, 0.0), "R-1")
        };
        if picks_first {
            pinned_steps_order(&mut core, "MES-P", "R-1", vec![(Pick, "P-SRC")]);
            tick(&mut core, std::slice::from_ref(&busy));
        }
        pinned_steps_order(&mut core, ORDER, "R-1", vec![(Drop, "P-DST")]);
        tick(&mut core, &[busy]);
        assert_eq!(core.missions().len(), 1 + usize::from(picks_first));
        let said = core.load_at_start(robot, Uuid::new_v4());
        let case = format!("a pick first: {picks_first}, reads {load:?}: {said:?}");
        assert_eq!(matches!(said, LoadAboard::Laden(_)), laden, "{case}");
        assert_eq!(said == LoadAboard::Empty, !laden, "{case}");
    }
}

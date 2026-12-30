use super::super::tests::{
    alarm_on, core_at_dock, core_at_dock_with, core_with_detour, core_with_ports, core_with_world,
    dispatched_route, driving, event_names, facing_back, handed_over, input, labelled_port, loader,
    move_to, nav_mission_to, node, off_link, refusal, rejoin_core, rejoins_to, square_zone,
    steps_order, task_spec, through_the_ledger, tick, two_way, with_serial, with_upstream,
};
use super::super::{
    CONTRACT_VERSION, CancelKind, DEFAULT_MAX_LIVE_ORDERS, DEFAULT_TICK_DT_MS,
    DISPATCH_REFUSED_CODE, FleetCore, HostOrderState, MissionState, OrderState, Overrides,
    ParkMove, REFUSAL_ALARM_AFTER_MS, REFUSAL_RETRY_FIRST_MS, REFUSAL_RETRY_MAX_MS,
    REJOIN_AFTER_AUTO_MS, Reach, RobotInput, RouteGraph, STRANDED_ON_LINK_CODE, TaskBinding,
    TaskState, TickDecision, Uuid,
};
use crate::order::{Order, OrderSource, OrderSpec, OrderStep, StepKind};
use probe_charger::StubCharger;
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::capability;
use probe_host_interface::{HostCancelKind, HostRejectionReason, HostSystem};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;

fn refused_alarm(core: &FleetCore, robot: Uuid) -> Option<String> {
    core.active_alarms()
        .find(|a| a.code.as_str() == DISPATCH_REFUSED_CODE && a.source == robot.to_string())
        .map(|a| a.params.get("reason").cloned().unwrap_or_default())
}

/// The route the fleet took for work a robot refused or never got goes,
/// while it is still that work's: kept, it holds nodes no robot drives to,
/// or stands in for the route of work the robot runs.
#[test]
fn a_route_taken_for_work_not_taken_goes() {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let idle = input(robot, 0.0, 0.0, true);
    let decision = core.begin_tick(std::slice::from_ref(&idle));
    assert!(decision.dispatches.iter().any(|d| d.task_uuid == task));
    assert!(core.route_of(robot).is_some());
    core.refuse_dispatch(task, robot, "busy");
    assert_eq!(core.route_of(robot), None, "refused");
    core.finish_tick();

    let running = Uuid::new_v4();
    let route: Vec<String> = ["A", "M", "B"].map(str::to_owned).to_vec();
    core.take_route(robot, running, route.clone(), (0.0, 0.0));
    core.dispatch_not_taken(task, robot);
    assert_eq!(
        core.route_of(robot),
        Some(route.as_slice()),
        "another task's route"
    );
}

/// A tick that reads the robot only after its doubt has passed and it is
/// heard steadily again never sees it settling. Its link's marks say it
/// was heard steadily since the doubt the missing answer put on it, so
/// the work goes out again; marks from before that doubt free nothing.
#[test]
fn work_held_for_want_of_an_answer_is_freed_by_the_links_marks_however_late_it_is_read() {
    use crate::session::LinkMarks;
    let robot = Uuid::new_v4();
    let other = Uuid::new_v4();
    let scene = || {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        core.dispatch_unanswered(task, robot);
        core.finish_tick();
        (core, task)
    };
    let marked = |doubted, steady| RobotInput {
        link: LinkMarks { doubted, steady },
        ..input(robot, 0.0, 0.0, true)
    };

    let (mut core, task) = scene();
    let d = core.begin_tick(&[marked(2, 1), input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().all(|d| d.task_uuid != task),
        "steady only since an earlier doubt: {:?}",
        d.dispatches
    );
    core.finish_tick();
    let d = core.begin_tick(&[marked(2, 2), input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().any(|d| d.task_uuid == task),
        "heard steadily since its doubt: out again {:?}",
        d.dispatches
    );

    let (mut core, task) = scene();
    let d = core.begin_tick(&[marked(1, 1), input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().any(|d| d.task_uuid == task),
        "first read already steady since the doubt: {:?}",
        d.dispatches
    );
}

/// Work a robot refuses is offered to it again only once a wait is over, the
/// wait doubling with each refusal up to its cap; a robot that keeps refusing
/// is for a person, and the alarm goes once it takes the work. The work never
/// fails on its own: its order stays open.
#[test]
fn work_a_robot_refuses_is_offered_again_after_a_growing_wait() {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let idle = input(robot, 0.0, 0.0, true);

    let mut sends = Vec::new();
    for tick in 0..(40_000 / DEFAULT_TICK_DT_MS) {
        let decision = core.begin_tick(std::slice::from_ref(&idle));
        if decision.dispatches.iter().any(|d| d.task_uuid == task) {
            sends.push(tick * DEFAULT_TICK_DT_MS);
            core.refuse_dispatch(task, robot, "no_handover");
        }
        core.finish_tick();
    }
    let gaps: Vec<u64> = sends.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(
        gaps.windows(2).all(|w| w[1] >= w[0]),
        "the wait never shrinks: {gaps:?}"
    );
    assert!(gaps[0] >= REFUSAL_RETRY_FIRST_MS, "{gaps:?}");
    assert!(
        gaps.iter()
            .all(|g| *g <= REFUSAL_RETRY_MAX_MS + DEFAULT_TICK_DT_MS)
    );
    assert!(sends.len() <= 8, "sent {} times in 40 s", sends.len());
    assert_eq!(refused_alarm(&core, robot).as_deref(), Some("no_handover"));
    assert_eq!(core.missions()[0].state(), MissionState::Running);

    // Taken at last: the alarm goes.
    for _ in 0..=(REFUSAL_RETRY_MAX_MS / DEFAULT_TICK_DT_MS) {
        let decision = core.begin_tick(std::slice::from_ref(&idle));
        if decision.dispatches.iter().any(|d| d.task_uuid == task) {
            core.confirm_dispatch(task, robot);
        }
        core.finish_tick();
    }
    core.begin_tick(std::slice::from_ref(&idle));
    core.finish_tick();
    assert_eq!(refused_alarm(&core, robot), None);
}

/// A robot that refuses for a moment, as while it takes its handover, takes
/// the work without an alarm.
#[test]
fn a_short_refusal_raises_no_alarm() {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let idle = input(robot, 0.0, 0.0, true);
    let mut refused = 0;
    for _ in 0..(REFUSAL_ALARM_AFTER_MS / DEFAULT_TICK_DT_MS) {
        let decision = core.begin_tick(std::slice::from_ref(&idle));
        if decision.dispatches.iter().any(|d| d.task_uuid == task) {
            if refused < 2 {
                core.refuse_dispatch(task, robot, "layout_mismatch");
                refused += 1;
            } else {
                core.confirm_dispatch(task, robot);
            }
        }
        core.finish_tick();
        assert_eq!(refused_alarm(&core, robot), None);
    }
    assert_eq!(refused, 2);
}

#[test]
fn a_dispatch_is_routed_around_what_is_switched_off() {
    let mut open = core_with_detour(|_| {});
    assert_eq!(
        dispatched_route(&mut open, "B"),
        serde_json::json!(["A", "M", "B"])
    );

    let mut node_off = core_with_detour(|_| {});
    node_off.set_overrides(Overrides::from_wire([("node", "M", false)]));
    assert_eq!(
        dispatched_route(&mut node_off, "B"),
        serde_json::json!(["A", "D", "B"])
    );

    let mut link_off = core_with_detour(|_| {});
    link_off.set_overrides(Overrides::from_wire([("link", "MB", false)]));
    assert_eq!(
        dispatched_route(&mut link_off, "B"),
        serde_json::json!(["A", "D", "B"])
    );

    let mut drawn_off = core_with_detour(|nodes| nodes[1].enabled = false);
    assert_eq!(
        dispatched_route(&mut drawn_off, "B"),
        serde_json::json!(["A", "D", "B"]),
        "a node drawn switched off is off for the planner too"
    );

    let mut back_on = core_with_detour(|nodes| nodes[1].enabled = false);
    back_on.set_overrides(Overrides::from_wire([("node", "M", true)]));
    assert_eq!(
        dispatched_route(&mut back_on, "B"),
        serde_json::json!(["A", "M", "B"]),
        "the live layer switches a drawn-off node back on"
    );
}

/// A wait move sent again after it was not taken keeps off the route ends
/// other robots came to hold since it was chosen, not only the ones it was
/// chosen keeping off. See ADR-103 D5.
#[test]
fn a_wait_move_sent_again_keeps_off_a_route_end_that_came_since() {
    let nodes = vec![
        node("S", 0.0, 0.0),
        node("E", 10.0, 0.0),
        node("W", 20.0, 0.0),
        node("X", 10.0, 10.0),
        node("Y", 0.0, -10.0),
    ];
    let graph = RouteGraph::from_nodes_and_links(
        nodes,
        &[
            two_way("SE", "S", "E"),
            two_way("EW", "E", "W"),
            two_way("SX", "S", "X"),
            two_way("XW", "X", "W"),
            two_way("YE", "Y", "E"),
        ]
        .concat(),
    );
    let mut wait = square_zone("ZW", 15.0, 25.0);
    wait.tags = vec![probe_world::ZoneTaxonomy::Wait];
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, vec![wait]);
    let (done, going) = (Uuid::new_v4(), Uuid::new_v4());
    let route_of = |d: &TickDecision| {
        d.dispatches
            .iter()
            .find(|d| d.robot_id == done)
            .map(|d| (d.task_uuid, d.spec.parameters["route"].clone()))
    };

    let inputs = [input(done, 0.0, 0.0, true), input(going, 0.0, -10.0, false)];
    let d = core.begin_tick(&inputs);
    let (first, route) = route_of(&d).expect("sent to wait");
    assert_eq!(route, serde_json::json!(["S", "E", "W"]), "the short way");
    core.dispatch_not_taken(first, done);
    core.finish_tick();

    core.routes.insert(going, vec!["Y".into(), "E".into()]);
    let d = core.begin_tick(&inputs);
    let (again, route) = route_of(&d).expect("sent again");
    assert_eq!(again, first, "the same move");
    assert_eq!(
        route,
        serde_json::json!(["S", "X", "W"]),
        "not through E, where a route ends now"
    );
}

/// The whole chain: port intake to robot dispatch (ADR-036).
#[test]
fn upstream_extra_data_reaches_the_robot_dispatch() {
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let extra = serde_json::json!({"lift": {"height_mm": 350}, "lot": "L-1"});
    host.submit(
        probe_host_interface::HostOrder::new("MES-EX", "M", "B", "pallet")
            .with_extra_json(extra.clone()),
    );

    let decision = core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

    let dispatched = decision
        .dispatches
        .first()
        .expect("the order produced a dispatch");
    assert_eq!(
        dispatched
            .spec
            .parameters
            .get(probe_fleet_interface::HOST_EXTRA_KEY),
        Some(&extra),
        "the upstream's data did not survive to the robot",
    );
}

/// Steps are what runs, so a typo in them is refused before anything is
/// taken, even when the intent's own ends exist.
#[test]
fn a_step_naming_a_place_the_world_lacks_is_refused() {
    use probe_host_interface::HostStepKind::Move;
    let mut core = core_with_world();
    let host = steps_order(&mut core, "MES-ST", vec![(Move, "A"), (Move, "PLATFORM-9")]);

    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

    assert_eq!(
        refusal(&host, "MES-ST"),
        HostRejectionReason::DestinationUnavailable
    );
    assert!(!event_names(&core).contains(&"OrderReceived"));
    assert!(core.missions().is_empty());
}

/// A template's literal and an order's binding are judged like any step,
/// once expanded.
#[test]
fn a_job_template_naming_nowhere_is_refused_by_literal_or_binding() {
    use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind, OrderIntent};
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    core.set_templates(crate::template::TemplateRegistry::from_templates([
        (
            "JT-TYPO".to_owned(),
            crate::template::JobTemplate::new(vec![HostOrderStep::new(
                HostStepKind::Move,
                "PLATFORM-9",
            )]),
        ),
        (
            "JT-SLOT".to_owned(),
            crate::template::JobTemplate::new(vec![HostOrderStep::new(
                HostStepKind::Move,
                "{waypoint}",
            )]),
        ),
    ]));
    host.submit(HostOrder::from_intent(
        "MES-JL",
        OrderIntent::JobTemplate {
            template_id: "JT-TYPO".to_owned(),
            bindings: std::collections::BTreeMap::new(),
        },
    ));
    let mut bindings = std::collections::BTreeMap::new();
    bindings.insert("waypoint".to_owned(), "PLATFORM-9".to_owned());
    host.submit(HostOrder::from_intent(
        "MES-JB",
        OrderIntent::JobTemplate {
            template_id: "JT-SLOT".to_owned(),
            bindings,
        },
    ));

    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

    for id in ["MES-JL", "MES-JB"] {
        assert_eq!(
            refusal(&host, id),
            HostRejectionReason::DestinationUnavailable,
            "{id}"
        );
    }
    assert!(core.missions().is_empty());
}

/// Under `auto` naming the label of one port is that port: the drive goes to
/// its contact node and the act carries the port's id.
#[test]
fn a_port_label_names_its_port_under_auto_naming() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_with_ports(&[labelled_port("P-RACK", "Rack A")]);
    let host = steps_order(&mut core, "MES-PL", vec![(Pick, "Rack A")]);

    core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

    assert!(
        host.status_of("MES-PL")
            .is_some_and(|r| r.state != HostOrderState::Rejected)
    );
    let plan: Vec<(&str, Option<&str>)> = core.missions()[0]
        .dag()
        .tasks()
        .iter()
        .map(|t| (t.task_type(), t.target()))
        .collect();
    assert_eq!(
        plan,
        vec![("navigate", Some("B")), ("pick", Some("P-RACK"))]
    );
}

/// A dispatch types its target against the world in force: the drive is
/// bound to the contact node, the act to the port and the equipment it
/// belongs to.
#[test]
fn a_dispatch_binds_the_drive_to_a_node_and_the_act_to_a_port() {
    use probe_host_interface::HostStepKind::Pick;
    let mut port = labelled_port("P-RACK", "Rack A");
    port.equip_id = Some("EQ-1".to_owned());
    let mut core = core_with_ports(&[port]);
    steps_order(&mut core, "MES-PB", vec![(Pick, "P-RACK")]);

    core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

    let bound: Vec<Option<TaskBinding>> = core.missions()[0]
        .dag()
        .tasks()
        .iter()
        .map(|t| {
            core.pending_task_spec(t.id().as_uuid())
                .and_then(Result::ok)
                .and_then(|spec| spec.target)
        })
        .collect();
    assert_eq!(
        bound,
        vec![
            Some(TaskBinding::node("B")),
            Some(TaskBinding::Port {
                equipment_id: Some("EQ-1".to_owned()),
                port: "P-RACK".to_owned(),
            }),
        ]
    );
}

/// An order that names a robot binds its mission to that robot **at intake**
/// — before any dispatch — and only that robot is offered the work, even with
/// another free, capable robot standing by.
#[test]
fn a_move_order_naming_a_robot_pins_it_before_dispatch() {
    use probe_host_interface::{HostOrder, OrderIntent};

    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "MES-MV",
        OrderIntent::Move {
            destination: "B".to_owned(),
            robot: Some("AMR-7".to_owned()),
        },
    ));

    let named = Uuid::new_v4();
    let other = Uuid::new_v4();
    let decision = core.begin_tick(&[
        with_serial(input(named, 0.0, 0.0, true), "AMR-7"),
        with_serial(input(other, 0.0, 0.0, true), "AMR-9"),
    ]);

    assert_eq!(core.missions().len(), 1, "the order became one mission");
    let mission_id = core.missions()[0].id();
    assert_eq!(
        core.mission_robot.get(&mission_id),
        Some(&named),
        "the mission was pinned to the named robot at intake"
    );
    assert_eq!(
        decision.dispatches.len(),
        1,
        "only the named robot is dispatched, not the other free one"
    );
    assert_eq!(decision.dispatches[0].robot_id, named);
}

/// The pin is set at intake, not at dispatch: if the named robot is busy, the
/// task **waits** rather than diverting to another free robot — and the
/// binding stands even though no dispatch has confirmed it.
#[test]
fn a_move_order_naming_a_busy_robot_waits_rather_than_diverting() {
    use probe_host_interface::{HostOrder, OrderIntent};

    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "MES-MV-BUSY",
        OrderIntent::Move {
            destination: "B".to_owned(),
            robot: Some("AMR-7".to_owned()),
        },
    ));

    let named = Uuid::new_v4();
    let other = Uuid::new_v4();
    // The named robot is present (admission passes) but not available; a
    // second robot is free and capable and must not be handed the work.
    let decision = core.begin_tick(&[
        with_serial(input(named, 0.0, 0.0, false), "AMR-7"),
        with_serial(input(other, 0.0, 0.0, true), "AMR-9"),
    ]);

    let mission_id = core.missions()[0].id();
    assert_eq!(
        core.mission_robot.get(&mission_id),
        Some(&named),
        "bound at intake, without any dispatch having confirmed it"
    );
    assert!(
        decision.dispatches.is_empty(),
        "the work waits for its robot; it is never diverted to another"
    );
}

/// An order pinning a robot the fleet does not have is refused, not diverted:
/// naming a phantom robot must not silently send a different one — the ledger
/// would then lie about which robot ran.
#[test]
fn a_move_order_naming_an_unknown_robot_is_refused() {
    use probe_host_interface::{HostOrder, OrderIntent};

    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "MES-MV-GHOST",
        OrderIntent::Move {
            destination: "B".to_owned(),
            robot: Some("GHOST".to_owned()),
        },
    ));

    core.begin_tick(&[with_serial(input(Uuid::new_v4(), 0.0, 0.0, true), "AMR-7")]);

    assert_eq!(
        refusal(&host, "MES-MV-GHOST"),
        HostRejectionReason::UnknownRobot
    );
    assert!(core.missions().is_empty());
}

/// A pin on any kind of order names a robot the fleet must have; a serial no
/// connected robot carries is refused rather than handed to another.
#[test]
fn a_transport_pinned_to_an_unknown_robot_is_refused() {
    use probe_host_interface::HostOrder;
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(
        HostOrder::new("MES-T-GHOST", "M", "B", "pallet").pinned_to(Some("GHOST".to_owned())),
    );

    core.begin_tick(&[with_serial(loader(Uuid::new_v4(), 0.0), "R-1")]);

    assert_eq!(
        refusal(&host, "MES-T-GHOST"),
        HostRejectionReason::UnknownRobot
    );
    assert!(core.missions().is_empty());
}

/// An order naming a place this world does not have.
#[test]
fn an_order_to_nowhere_is_refused() {
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(probe_host_interface::HostOrder::new(
        "MES-DU",
        "M",
        "PLATFORM-9",
        "pallet",
    ));

    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
    assert_eq!(
        refusal(&host, "MES-DU"),
        HostRejectionReason::DestinationUnavailable
    );
}

/// No robots at all is a different fault from an unroutable order, and the
/// operator's next move differs: bring the fleet up, not fix the layout.
#[test]
fn an_order_arriving_at_an_empty_fleet_is_refused() {
    let mut core = core_with_world();
    let host = with_upstream(&mut core, "MES-FNR");

    core.begin_tick(&[]);
    assert_eq!(
        refusal(&host, "MES-FNR"),
        HostRejectionReason::FleetNotReady
    );
}

/// A dictated sequence is judged by what it will demand, not by navigation
/// alone.
///
/// Without this, a fleet with no `load_handling` would **take** every `pick`
/// order and then never dispatch one — no refusal, no failure, nothing for
/// the upstream to act on. That is the silence ADR-034 sets out to end,
/// arriving by a different door.
#[test]
fn a_pick_order_is_refused_when_no_robot_can_handle_loads() {
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let mut order = probe_host_interface::HostOrder::new("MES-NCR", "M", "B", "pallet");
    order.steps = vec![
        probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Pick, "M"),
        probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Drop, "B"),
    ];
    host.submit(order);

    // `input` carries navigation only.
    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

    assert_eq!(
        refusal(&host, "MES-NCR"),
        HostRejectionReason::NoCapableRobot
    );
    assert!(core.missions().is_empty());
}

/// The same order is taken once a robot declares the capability — the
/// negative test above is about the fleet, not about pick orders.
#[test]
fn a_pick_order_is_taken_when_a_robot_declares_load_handling() {
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let mut order = probe_host_interface::HostOrder::new("MES-OK", "M", "B", "pallet");
    order.steps = vec![
        probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Pick, "M"),
        probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Drop, "B"),
    ];
    host.submit(order);

    let mut able = input(Uuid::new_v4(), 0.0, 0.0, true);
    able.capabilities.add(capability::LOAD_HANDLING);

    core.begin_tick(&[able]);

    assert_eq!(
        host.status_of("MES-OK").expect("a verdict").state,
        HostOrderState::Processing
    );
    assert_eq!(core.missions().len(), 1);
}

/// A work instruction is judged by capability: even a fleet that can
/// transport is not handed one without `work_instruction_execution`.
#[test]
fn a_work_instruction_order_is_refused_by_a_transport_only_fleet() {
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let mut order = probe_host_interface::HostOrder::new("MES-WI-NCR", "M", "B", "wafer");
    order.steps = vec![probe_host_interface::HostOrderStep::new(
        probe_host_interface::HostStepKind::WorkInstruction,
        "B",
    )];
    host.submit(order);

    // A fully working transport robot — navigation and load handling.
    let mut mover = input(Uuid::new_v4(), 0.0, 0.0, true);
    mover.capabilities.add(capability::LOAD_HANDLING);
    core.begin_tick(&[mover]);

    assert_eq!(
        refusal(&host, "MES-WI-NCR"),
        HostRejectionReason::NoCapableRobot
    );
    assert!(core.missions().is_empty());
}

/// The same order is taken once a robot declares the capability — the
/// humanoid/manipulator the judgment exists to find.
#[test]
fn a_work_instruction_order_is_taken_when_a_robot_declares_it() {
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let mut order = probe_host_interface::HostOrder::new("MES-WI-OK", "M", "B", "wafer");
    order.steps = vec![probe_host_interface::HostOrderStep::new(
        probe_host_interface::HostStepKind::WorkInstruction,
        "B",
    )];
    host.submit(order);

    let mut able = input(Uuid::new_v4(), 0.0, 0.0, true);
    able.capabilities
        .add(capability::WORK_INSTRUCTION_EXECUTION);
    core.begin_tick(&[able]);

    assert_eq!(
        host.status_of("MES-WI-OK").expect("a verdict").state,
        HostOrderState::Processing
    );
    assert_eq!(core.missions().len(), 1);
}

/// A robot that has never localized is not standing at the origin; it is
/// nowhere we can route from.
#[test]
fn an_order_is_refused_while_no_robot_knows_where_it_is() {
    let mut core = core_with_world();
    let host = with_upstream(&mut core, "MES-PU");
    let mut unlocated = input(Uuid::new_v4(), 0.0, 0.0, true);
    unlocated.localized = false;

    core.begin_tick(&[unlocated]);
    assert_eq!(
        refusal(&host, "MES-PU"),
        HostRejectionReason::PositionUnknown
    );
}

/// Re-issuing an id we already took is a duplicate; re-issuing one we
/// **refused** is not, because we never took it — that is exactly the
/// upstream's valid next move after a refusal (ADR-034).
#[test]
fn duplicates_count_taken_orders_but_not_refused_ones() {
    let mut core = core_with_world();
    let host = with_upstream(&mut core, "MES-D");
    let robot = Uuid::new_v4();
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_eq!(core.orders()[0].order().state(), OrderState::Processing);

    host.submit(probe_host_interface::HostOrder::new(
        "MES-D", "M", "B", "pallet",
    ));
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_eq!(
        refusal(&host, "MES-D"),
        HostRejectionReason::ExternalIdConflict
    );

    // Now the same id after a refusal: the second row is refused, and a
    // third submission of it must be judged on its merits, not as a copy.
    host.submit(probe_host_interface::HostOrder::new(
        "MES-D", "M", "B", "pallet",
    ));
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_eq!(
        refusal(&host, "MES-D"),
        HostRejectionReason::ExternalIdConflict,
        "the first one is still live, so this is still a duplicate"
    );

    // An id whose only row is a refusal is taken when it comes again.
    let mut other = core_with_world();
    let host = with_upstream(&mut other, "MES-R");
    let mut unlocated = input(robot, 0.0, 0.0, true);
    unlocated.localized = false;
    other.begin_tick(&[unlocated]);
    assert_eq!(
        refusal(&host, "MES-R"),
        HostRejectionReason::PositionUnknown
    );
    host.submit(probe_host_interface::HostOrder::new(
        "MES-R", "M", "B", "pallet",
    ));
    other.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_eq!(
        host.status_of("MES-R").expect("a verdict").state,
        HostOrderState::Processing,
        "a refused id is free to reuse"
    );
}

/// The intake guard is the runner's to size (ADR-043): a core told to hold
/// one live order refuses the second as `QueueOverflow`, and an identical
/// submission sails in once the guard is raised — a fixed guard smaller than
/// the fleet would refuse ordinary load exactly this way.
#[test]
fn the_live_order_guard_is_sized_by_the_runner() {
    let mut core = core_with_world();
    core.set_max_live_orders(1);
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let robot = Uuid::new_v4();

    host.submit(probe_host_interface::HostOrder::new(
        "MES-Q1", "M", "B", "pallet",
    ));
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    host.submit(probe_host_interface::HostOrder::new(
        "MES-Q2", "M", "B", "pallet",
    ));
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_eq!(refusal(&host, "MES-Q2"), HostRejectionReason::QueueOverflow);
    assert_eq!(
        host.status_of("MES-Q1").expect("a verdict").state,
        HostOrderState::Processing,
        "the guard refuses only new orders"
    );

    // Negative control: raise the guard and the same next order is taken.
    core.set_max_live_orders(DEFAULT_MAX_LIVE_ORDERS);
    host.submit(probe_host_interface::HostOrder::new(
        "MES-Q3", "M", "B", "pallet",
    ));
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_ne!(
        host.status_of("MES-Q3").expect("a verdict").state,
        HostOrderState::Rejected,
        "with the guard sized up, the same load is ordinary"
    );
}

/// Withdrawing an order before any robot took it: the planned mission is
/// cancelled too, and nobody needs interrupting.
#[test]
fn cancelling_before_a_robot_takes_it_needs_no_interrupts() {
    let mut core = core_with_world();
    let host = with_upstream(&mut core, "MES-C1");
    // Cancel arrives in the very same tick the order does — the upstream
    // changed its mind faster than our tick period, which is normal.
    host.cancel("MES-C1");

    let decision = core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

    assert_eq!(core.orders()[0].order().state(), OrderState::Cancelled);
    assert_eq!(
        core.orders()[0].order().cancellation(),
        Some(CancelKind::BeforeStart)
    );
    assert!(decision.interrupts.is_empty());
    assert!(
        core.missions().iter().all(|m| m.state().is_terminal()),
        "a withdrawn order must not leave its work queued"
    );
    let report = host.status_of("MES-C1").expect("status");
    assert_eq!(report.state, HostOrderState::Cancelled);
    assert_eq!(report.cancel_kind, Some(HostCancelKind::BeforeStart));
    assert!(event_names(&core).contains(&"OrderCancelled"));
}

/// A move of the fleet's own is the robot's it was sent to, though no
/// mission pins it: a robot whose answer to a wait move comes a tick late,
/// in the tick the move is offered again, keeps the route taken for it.
/// Told the move was not its own, the robot would drive what it was let on
/// and stand there for good with no route to be let further.
#[test]
fn a_move_answered_late_keeps_its_route() {
    let mut core = core_with_world();
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let task = Uuid::new_v4();
    core.wait_moves.insert(
        robot,
        ParkMove {
            task,
            node: "B".to_owned(),
            accepted: false,
            keeps_off_ends: false,
            aside: false,
        },
    );
    core.take_route(
        robot,
        task,
        vec!["A".to_owned(), "B".to_owned()],
        (0.0, 0.0),
    );
    assert!(core.drives_task(task, robot), "sent, not yet answered");
    core.confirm_dispatch(task, robot);
    // What the runtime does with a dispatch whose answer has come.
    for asked in [robot, other] {
        if !core.drives_task(task, asked) {
            core.dispatch_not_taken(task, asked);
        }
    }
    assert!(core.routes.contains_key(&robot), "the route is kept");
    assert!(!core.drives_task(task, other));
    assert!(!core.drives_task(Uuid::new_v4(), robot));
}

/// A move straight into a dock, by its port or its contact node, as the
/// order's destination or as a step, is refused: it would put the robot in
/// the dock with no handshake. A move to the dock's entry node is taken.
#[test]
fn a_move_into_a_dock_is_refused() {
    use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind};
    let submit = |core: &mut FleetCore, order: HostOrder| {
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(order);
        host
    };
    let mut stepped = HostOrder::new("MES-STEP", "M", "B", "pallet");
    stepped.steps = vec![HostOrderStep::new(HostStepKind::Move, "P-DOCK")];
    for order in [
        HostOrder::moving("MES-PORT", "P-DOCK"),
        HostOrder::moving("MES-NODE", "D"),
        stepped,
    ] {
        let id = order.external_id.clone();
        let mut core = core_at_dock();
        let host = submit(&mut core, order);
        core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
        assert_eq!(
            refusal(&host, &id),
            HostRejectionReason::MoveIntoDock,
            "{id}"
        );
    }

    let mut core = core_at_dock();
    let host = submit(&mut core, HostOrder::moving("MES-ENTRY", "B"));
    core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
    assert!(
        host.status_of("MES-ENTRY")
            .is_some_and(|r| r.state != HostOrderState::Rejected)
    );
}

/// A work instruction at a dock's port, with no pick or drop at that stand, is
/// done at the entry node: nothing there calls for the robot inside the dock.
#[test]
fn a_work_instruction_at_a_dock_port_is_done_at_the_entry_node() {
    use probe_host_interface::HostStepKind::WorkInstruction;
    let mut core = core_at_dock();
    steps_order(&mut core, "MES-WI-DOCK", vec![(WorkInstruction, "P-DOCK")]);
    let mut robot = loader(Uuid::new_v4(), 0.0);
    robot
        .capabilities
        .add(capability::WORK_INSTRUCTION_EXECUTION);
    core.begin_tick(&[robot]);

    let drive = task_spec(&core, 0);
    assert_eq!(drive.target.as_ref().map(TaskBinding::place), Some("B"));
    assert!(drive.equipment.is_none());
}

/// A refused or failed rejoin is not sent again: the alarm stands until a
/// person has put the robot where it can set off, and the robot may be
/// brought back again after that.
#[test]
fn a_refused_rejoin_is_left_to_a_person() {
    for refused in [true, false] {
        let mut core = rejoin_core(None);
        let robot = Uuid::new_v4();
        let at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
        tick(&mut core, std::slice::from_ref(&at));
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let sent = tick(&mut core, std::slice::from_ref(&at));
        let task = sent.dispatches[0].task_uuid;
        if refused {
            core.refuse_dispatch(task, robot, probe_fleet_interface::REJOIN_NEEDS_TURN);
        } else {
            core.confirm_dispatch(task, robot);
            core.apply_robot_event(&RobotTaskEvent::TaskFailed {
                robot_id: robot,
                task_id: task,
                error: "path_deviation".to_owned(),
                attempt: 0,
                handshake: None,
                door: None,
            });
        }
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let again = tick(&mut core, std::slice::from_ref(&at));
        assert!(again.dispatches.is_empty(), "refused {refused}: {again:?}");
        assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
        assert!(!core.routes.contains_key(&robot));

        let on_a = facing_back(robot, (0.0, 0.0), CONTRACT_VERSION);
        tick(&mut core, std::slice::from_ref(&on_a));
        assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
        assert!(core.rejoin_refused.is_empty(), "set off again, it may be");
    }
}

/// A rejoin the robot did not take is not sent again onto its node once
/// another robot stands there: it is withdrawn, and the robot waits under
/// the alarm until the node is free.
#[test]
fn a_rejoin_not_taken_is_not_sent_again_onto_a_held_node() {
    let mut core = rejoin_core(None);
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
    tick(&mut core, std::slice::from_ref(&at));
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, std::slice::from_ref(&at));
    let task = sent.dispatches[0].task_uuid;
    core.dispatch_not_taken(task, robot);
    let holder = handed_over(input(other, 10.0, 0.0, true), CONTRACT_VERSION, &[]);
    let robots = [at, holder];
    let again = tick(&mut core, &robots);
    assert_eq!(rejoins_to(&again, robot), 0, "{again:?}");
    assert!(core.rejoin_moves.is_empty());
    let held = tick(&mut core, &robots);
    assert_eq!(rejoins_to(&held, robot), 0, "{held:?}");
    assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
}

/// The robot at `x` is sent on work and says it drives it before its answer to the
/// dispatch is in: the two travel apart. Returns the task and the route it was sent.
fn at_work_unanswered(core: &mut FleetCore, robot: Uuid, x: f64) -> (Uuid, Vec<String>) {
    let mut sent = core.begin_tick(&[input(robot, x, 0.0, true)]).dispatches;
    core.finish_tick();
    let sent = sent.remove(0);
    core.begin_tick(&[driving(robot, x, sent.task_uuid)]);
    let state = core.find_task(sent.task_uuid).unwrap().state();
    assert_eq!(state, TaskState::InProgress);
    (sent.task_uuid, sent.spec.route)
}

/// The route goes with the work into the ledger all the same, and a restart takes it
/// back rather than call the drive off.
#[test]
fn work_reported_before_its_answer_keeps_the_route_it_was_sent() {
    let mut core = core_with_world();
    let _host = with_upstream(&mut core, "MES-LATE");
    let robot = Uuid::new_v4();
    let (task, route) = at_work_unanswered(&mut core, robot, 0.0);
    core.confirm_dispatch(task, robot);
    core.finish_tick();
    assert_eq!(core.find_task(task).unwrap().route(), route);

    let at_work = driving(robot, 0.0, task);
    let mut after = core_with_world();
    after.restore(through_the_ledger(&core, std::slice::from_ref(&at_work)));
    after.begin_tick(&[at_work]);
    assert_eq!(after.route_of(robot), Some(route.as_slice()));
}

/// Work sent again by another way keeps the way of the try under way, not the first's.
#[test]
fn work_sent_again_and_reported_before_its_answer_keeps_the_route_of_that_try() {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let (_, first) = at_work_unanswered(&mut core, robot, 0.0);
    core.find_task_mut(task)
        .unwrap()
        .record_route(first.clone());
    core.clear_route(robot);
    core.task_robot.remove(&task);
    core.find_task_mut(task).unwrap().go_again();

    let (_, second) = at_work_unanswered(&mut core, robot, 10.0);
    assert_ne!(first, second);
    core.confirm_dispatch(task, robot);
    assert_eq!(core.find_task(task).unwrap().route(), second);
}

/// The fleet ends with work sent again by another way and its answer still out: the
/// ledger has the first way on the task, and the robot drives the second. A robot that
/// does not say what route it holds is taken back on the way it was sent last.
#[test]
fn a_restart_takes_back_the_way_work_was_sent_again_on() {
    let mut core = core_with_world();
    let _host = with_upstream(&mut core, "MES-AGAIN");
    let robot = Uuid::new_v4();
    let (task, first) = at_work_unanswered(&mut core, robot, 0.0);
    core.confirm_dispatch(task, robot);
    core.clear_route(robot);
    core.task_robot.remove(&task);
    core.find_task_mut(task).unwrap().go_again();

    let (_, second) = at_work_unanswered(&mut core, robot, 10.0);
    assert_ne!(first, second);
    assert_eq!(core.find_task(task).unwrap().route(), first);
    let mut at_work = driving(robot, 10.0, task);
    at_work.reported_executing = Some(task);
    let mut after = core_with_world();
    after.restore(through_the_ledger(&core, std::slice::from_ref(&at_work)));
    after.begin_tick(&[at_work]);
    assert_eq!(after.route_of(robot), Some(second.as_slice()));
}

/// An answer that comes late says nothing of work that ended, that another robot has,
/// or that is on another try than the route held is for.
#[test]
fn a_late_answer_leaves_the_route_of_other_work_alone() {
    let robot = Uuid::new_v4();
    for case in ["done", "cancelled", "another robot's", "on its next try"] {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        at_work_unanswered(&mut core, robot, 0.0);
        let kept = vec!["M".to_owned(), "B".to_owned()];
        let held = core.find_task_mut(task).unwrap();
        held.record_route(kept.clone());
        match case {
            "done" => held.reconcile_state(TaskState::Completed),
            "cancelled" => held.reconcile_state(TaskState::Cancelled),
            "on its next try" => {
                held.go_again();
                held.reconcile_state(TaskState::InProgress);
            }
            _ => {
                core.task_robot.insert(task, Uuid::new_v4());
            }
        }
        let state = core.find_task(task).unwrap().state();
        let holder = core.task_robot.get(&task).copied();
        core.confirm_dispatch(task, robot);
        let after = core.find_task(task).unwrap();
        assert_eq!(after.route(), kept, "{case}");
        assert_eq!(after.state(), state, "{case}");
        assert_eq!(core.task_robot.get(&task).copied(), holder, "{case}");
    }
}

/// No answer ever comes, and the robot's reports say it drives the work: the fleet
/// takes it as taken and holds its route at every tick, for traffic to keep others off
/// it, and the ledger holds it too.
#[test]
fn work_reported_and_never_answered_keeps_its_route_to_the_end() {
    let mut core = core_with_world();
    let host = with_upstream(&mut core, "MES-LOST");
    let robot = Uuid::new_v4();
    let (task, route) = at_work_unanswered(&mut core, robot, 0.0);
    core.dispatch_unanswered(task, robot);
    core.finish_tick();
    for x in [0.0, 3.0, 6.0] {
        assert_eq!(core.route_of(robot), Some(route.as_slice()), "at {x}");
        let decision = core.begin_tick(&[driving(robot, x, task)]);
        assert_eq!(core.route_of(robot), Some(route.as_slice()), "at {x}");
        assert!(decision.interrupts.is_empty(), "{decision:?}");
        assert!(decision.dispatches.is_empty(), "{decision:?}");
        core.finish_tick();
    }
    assert_eq!(core.find_task(task).unwrap().route(), route);

    // The transport's next leg is that robot's, sent as it lists the first as done.
    let mut done = input(robot, 10.0, 0.0, true);
    done.reported_completed = vec![task];
    let next = core.begin_tick(&[done]).dispatches;
    assert_eq!(next.len(), 1, "{next:?}");
    let next = next[0].task_uuid;
    core.confirm_dispatch(next, robot);
    core.finish_tick();
    let mut done = input(robot, 20.0, 0.0, true);
    done.reported_completed = vec![task, next];
    core.begin_tick(&[done]);
    core.finish_tick();
    let told = host.status_of("MES-LOST").expect("a report");
    assert_eq!(told.state, HostOrderState::Completed);
}

/// Work ended as failed while its answer was on the way stays ended: brought back, it
/// would keep its mission from ending and bind a robot the fleet took it from.
#[test]
fn a_late_answer_does_not_bring_failed_work_back() {
    let mut core = core_with_world();
    let host = with_upstream(&mut core, "MES-TRIPPED");
    let robot = Uuid::new_v4();
    let (task, _) = at_work_unanswered(&mut core, robot, 0.0);
    core.finish_tick();
    let tripped = RobotInput {
        tripped: true,
        ..driving(robot, 0.0, task)
    };
    core.begin_tick(std::slice::from_ref(&tripped));
    assert_eq!(core.find_task(task).unwrap().state(), TaskState::Failed);
    core.confirm_dispatch(task, robot);
    let ended = core.find_task(task).unwrap();
    assert_eq!((ended.state(), ended.attempt()), (TaskState::Failed, 1));
    assert_eq!(core.task_robot.get(&task), None);
    core.finish_tick();
    let told = host.status_of("MES-TRIPPED").expect("a report");
    assert_eq!(told.state, HostOrderState::Failed);
}

/// A pick at a port goes out with its route to the node the port stands on, whatever the
/// port is named: ports that share a contact node are not all named after it.
#[test]
fn a_pick_goes_out_with_its_route_whatever_its_port_is_named() {
    for port in ["D", "P-DOCK"] {
        let mut named = labelled_port(port, "Dock");
        named.equip_id = Some("EQ-1".to_owned());
        let mut core = core_at_dock_with(named, Vec::new(), 0.0);
        let steps = vec![OrderStep::new(StepKind::Pick, port)];
        let spec = OrderSpec::new(port, "A", "pallet").with_steps(steps);
        core.submit_order(Order::new(OrderSource::OrderSimulator, spec), "R-1")
            .unwrap();
        let robot = Uuid::new_v4();
        let drive = tick(&mut core, &[loader(robot, 0.0)]).dispatches;
        core.confirm_dispatch(drive[0].task_uuid, robot);
        let mut there = loader(robot, 20.0);
        there.task_events = vec![RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: drive[0].task_uuid,
        }];
        let pick = tick(&mut core, &[there]).dispatches;
        assert_eq!(pick[0].spec.route, ["B", "D"], "port {port}");
        assert_eq!(core.route_of(robot), Some(&pick[0].spec.route[..]));
    }
}

/// A line A—M—N—B with C off N, and a charger at N.
fn core_with_a_branch() -> FleetCore {
    let nodes = vec![
        node("A", 0.0, 0.0),
        node("M", 10.0, 0.0),
        node("N", 20.0, 0.0),
        node("B", 30.0, 0.0),
        node("C", 20.0, 10.0),
    ];
    let links = [
        two_way("AM", "A", "M"),
        two_way("MN", "M", "N"),
        two_way("NB", "N", "B"),
        two_way("NC", "N", "C"),
    ];
    let graph = RouteGraph::from_nodes_and_links(nodes, &links.concat());
    FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new())
    .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
    .with_energy_policy(0.3, 0.9)
}

/// Work a robot refused, an order's or a move of the fleet's own, takes no way until it is
/// sent again: no other robot is held for it, one sent off in the same tick among them, and
/// the ledger is told of none.
#[test]
fn what_a_robot_refused_takes_no_way_until_it_is_sent_again() {
    for kind in ["order", "park", "wait", "charge"] {
        let mut core = core_with_a_branch();
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        match kind {
            "order" => {
                let mission = nav_mission_to("N").0;
                core.mission_robot.insert(mission.id(), robot);
                core.submit_mission(mission).unwrap();
            }
            "park" => drop(core.park_moves.insert(robot, move_to("N", false))),
            "wait" => drop(core.wait_moves.insert(robot, move_to("N", false))),
            _ => {}
        }
        let refuses = RobotInput {
            battery: if kind == "charge" { 0.2 } else { 1.0 },
            ..handed_over(
                input(robot, 0.0, 0.0, true),
                CONTRACT_VERSION,
                &[capability::CHARGE_CONTACTOR],
            )
        };
        let sent = tick(&mut core, std::slice::from_ref(&refuses)).dispatches;
        let [sent] = sent.as_slice() else {
            panic!("{kind}: {sent:?}")
        };
        assert_eq!(sent.spec.route, ["A", "M", "N"], "{kind}");
        core.refuse_dispatch(sent.task_uuid, robot, "busy");

        let across = handed_over(input(other, 20.0, 10.0, true), CONTRACT_VERSION, &[]);
        let mut robots = [refuses, across];
        core.submit_mission(nav_mission_to("B").0).unwrap();
        let out = tick(&mut core, &robots).dispatches;
        let [crossing] = out.as_slice() else {
            panic!("{kind}: only the other robot is sent off: {out:?}")
        };
        assert_eq!(crossing.robot_id, other, "{kind}");
        assert_eq!(crossing.spec.released_until, Some(2), "{kind}: held at C");
        assert_eq!(core.route_of(robot), None, "{kind}");
        assert!(!core.releases.contains_key(&robot), "{kind}");
        let told = core.fleet_state_rows();
        let mut told = told.iter().filter(|row| row.robot_id == robot);
        assert!(
            told.all(|row| row.kind != "unheard_way"),
            "{kind}: the ledger is told of a way nobody drives"
        );

        core.dispatch_not_taken(crossing.task_uuid, other);
        robots[1].available = false;
        let mut again = Vec::new();
        for _ in 0..=(REFUSAL_RETRY_FIRST_MS / DEFAULT_TICK_DT_MS) {
            again.extend(tick(&mut core, &robots).dispatches);
        }
        assert!(
            again.iter().any(|d| d.task_uuid == sent.task_uuid),
            "{kind}: it is sent again once the wait is over: {again:?}"
        );
    }
}

/// A robot that refused one order is handed no other while that one waits to be offered to
/// it again: one that refuses all it is sent would else have every order waiting on it.
#[test]
fn a_robot_that_refused_an_order_is_not_given_the_next_meanwhile() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let idle = input(robot, 0.0, 0.0, true);
    let (first, refused) = nav_mission_to("B");
    core.submit_mission(first).unwrap();
    core.submit_mission(nav_mission_to("M").0).unwrap();
    let sent = tick(&mut core, std::slice::from_ref(&idle)).dispatches;
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].task_uuid, refused);
    core.refuse_dispatch(refused, robot, "busy");
    for _ in 1..(REFUSAL_RETRY_FIRST_MS / DEFAULT_TICK_DT_MS) {
        let sent = tick(&mut core, std::slice::from_ref(&idle)).dispatches;
        assert!(sent.is_empty(), "{sent:?}");
    }
}

/// A robot that has yet to say whether it took its work, and drives with no word of it, is
/// sent nothing else, an order's work or a move of the fleet's own: the next would take the
/// place of the way it drives, and other robots be let onto that. Once it stands, the work
/// is settled and goes out again.
#[test]
fn a_robot_that_may_drive_unanswered_work_is_sent_nothing_over_it() {
    for kind in ["order", "charge", "idle"] {
        let mut core = core_with_a_branch();
        let robot = Uuid::new_v4();
        let heard = |x: f64| {
            let robot = input(robot, x, 0.0, true);
            handed_over(robot, CONTRACT_VERSION, &[capability::CHARGE_CONTACTOR])
        };
        let (mission, task) = nav_mission_to("N");
        core.submit_mission(mission).unwrap();
        let sent = tick(&mut core, &[heard(0.0)]).dispatches;
        assert_eq!(sent.len(), 1, "{kind}: {sent:?}");
        core.dispatch_unanswered(task, robot);

        if kind == "order" {
            let next = nav_mission_to("B").0;
            core.mission_robot.insert(next.id(), robot);
            core.submit_mission(next).unwrap();
        }
        let mut drives = RobotInput {
            battery: if kind == "charge" { 0.2 } else { 1.0 },
            link: crate::session::LinkMarks {
                doubted: 1,
                steady: 1,
            },
            ..heard(3.0)
        };
        drives.drive.speed = 0.4;
        for _ in 0..3 {
            let sent = tick(&mut core, std::slice::from_ref(&drives)).dispatches;
            assert!(sent.is_empty(), "{kind}: {sent:?}");
            let way = ["A", "M", "N"].map(str::to_owned);
            assert_eq!(core.route_of(robot), Some(way.as_slice()), "{kind}");
            assert!(core.busy_robots().contains(&robot), "{kind}");
            let in_the_way = core.busy_in_the_way(std::slice::from_ref(&drives));
            assert!(in_the_way.contains(&robot), "{kind}");
        }
        if kind == "idle" {
            drives.drive.speed = 0.0;
            drives.position = (0.0, 0.0);
            let sent = tick(&mut core, std::slice::from_ref(&drives)).dispatches;
            assert!(sent.iter().any(|d| d.task_uuid == task), "{sent:?}");
        }
    }
}

/// A core with a move of the fleet's own of `kind` decided for a robot at M, off that node
/// for a rejoin, and held back for the ledger; with the robot and the move's task.
fn held_for_the_ledger(kind: &str) -> (FleetCore, RobotInput, Uuid) {
    let mut core = core_with_a_branch();
    let robot = Uuid::new_v4();
    match kind {
        "park" => drop(core.park_moves.insert(robot, move_to("N", false))),
        "wait" | "out of the way" => {
            let wait = ParkMove {
                keeps_off_ends: kind == "wait",
                ..move_to("N", false)
            };
            core.wait_moves.insert(robot, wait);
        }
        "rejoin" => drop(core.rejoin_moves.insert(robot, move_to("M", false))),
        _ => {}
    }
    let y = if kind == "rejoin" { 0.6 } else { 0.0 };
    let at = RobotInput {
        battery: if kind == "charge" { 0.2 } else { 1.0 },
        theta: std::f64::consts::FRAC_PI_2,
        ..handed_over(
            input(robot, 10.0, y, true),
            CONTRACT_VERSION,
            &[capability::CHARGE_CONTACTOR],
        )
    };
    let sent = tick(&mut core, std::slice::from_ref(&at)).dispatches;
    let [sent] = sent.as_slice() else {
        panic!("{kind}: {sent:?}")
    };
    let task = sent.task_uuid;
    core.set_awaited_answers([(task, robot)].into());
    let offered = own_move_row(&core, robot);
    core.set_awaited_answers([].into());
    core.hold_for_ledger(task, robot);
    assert_eq!(core.route_of(robot), None, "{kind}: nobody drives it yet");
    assert_eq!(
        own_move_row(&core, robot),
        offered,
        "{kind}: what the ledger was handed stands, or a late one never has it"
    );
    (core, at, task)
}

/// What the ledger is told of the fleet's own moves of `robot`.
fn own_move_row(core: &FleetCore, robot: Uuid) -> Option<serde_json::Value> {
    let mut rows = core.fleet_state_rows().into_iter();
    rows.find(|row| row.robot_id == robot && row.kind == "own_move")
        .map(|row| row.body)
}

/// A move of the fleet's own held back for the ledger is decided again under the same task.
/// Once the fleet stops none is that the stop would only wait for: a robot is moved out of
/// the way of another all the same, whose work the stop waits for.
#[test]
fn a_move_held_back_for_the_ledger_goes_out_later_and_not_once_the_fleet_stops() {
    for kind in ["park", "wait", "out of the way", "charge", "rejoin"] {
        for stops in [false, true] {
            let (mut core, at, task) = held_for_the_ledger(kind);
            let goes = !stops || kind == "out of the way";
            if stops {
                core.begin_stop(false);
            }
            let sent = tick(&mut core, std::slice::from_ref(&at)).dispatches;
            let again = sent.iter().any(|d| d.task_uuid == task);
            assert_eq!(again, goes, "{kind}: {sent:?}");
            if !goes {
                assert!(sent.is_empty(), "{kind}: {sent:?}");
                assert!(!core.busy_robots().contains(&at.robot_id), "{kind}");
                assert!(core.swap_blockers().is_empty(), "{kind}");
            }
        }
    }
}

/// A robot off the network whose rejoin waits for the ledger stands, and its alarm says so
/// until the rejoin goes out.
#[test]
fn a_robot_whose_rejoin_waits_for_the_ledger_stands_under_its_alarm() {
    let (mut core, at, task) = held_for_the_ledger("rejoin");
    let robot = at.robot_id;
    let sent = tick(&mut core, std::slice::from_ref(&at)).dispatches;
    assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
    assert_eq!(sent.len(), 1, "{sent:?}");
    core.forget_held_for_ledger();
    core.confirm_dispatch(task, robot);
    tick(&mut core, std::slice::from_ref(&at));
    assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
}

/// The alarms the fleet tells a robot's own stop by are those the robot has.
#[test]
fn the_alarms_a_robot_stands_by_keep_their_names() {
    use probe_robot::alarm::{AlarmCode, codes};
    let own = super::STOPS_ITSELF_BY.map(|(_, code)| code);
    let robots = [
        codes::PIO_HALTED_IN_DOCK,
        codes::LIFT_HEIGHT_NOT_REACHED,
        codes::TRANSFER_LOAD_MISMATCH,
    ];
    assert_eq!(own, robots.map(AlarmCode::name));
    let stops = [codes::ESTOP_REQUESTED, codes::INTERLOCK_ESTOP_INPUT];
    assert_eq!(super::EMERGENCY_STOPPED_BY, stops.map(AlarmCode::name));
}

/// A robot sent round the link it stands on is not planned on from the far end of it: it would
/// drive that link to get there.
#[test]
fn a_robot_on_the_link_it_is_sent_round_is_not_planned_from_its_far_end() {
    let mut core = core_with_world();
    let (robot, task) = (input(Uuid::new_v4(), 5.0, 0.0, true), Uuid::new_v4());
    core.reroutes
        .insert(task, std::iter::once(off_link("A", "M")).collect());
    for (from, closed) in [("A", true), ("B", false)] {
        let world = core.world.as_ref().expect("a world");
        let (origin, to) = ("M".to_owned(), "B".to_owned());
        let mut req = world.plan_request(task, robot.robot_id, origin, to, &Reach::of(&robot));
        req.arriving_from = Some(from.to_owned());
        let round = core.kept_off_sent_round(task, &req).expect("sent round");
        assert_eq!(
            round.closed_nodes.contains(&"M".to_owned()),
            closed,
            "{from}"
        );
    }
}

use super::super::tests::{
    back_without, cancellation_of, cancelled_by_robot, charge_core, charge_input, core_with_world,
    door_core_sent_to_b, door_graph, event_names, finished, full_fidelity, handed_over,
    handshake_report, held_for_update, holds_when_withdrawn, input, loader, moves_sent,
    nav_mission_to, node, on_its_way, order_state, push_core, released_over, sent_across, sent_to,
    steps_order, stop_sent, task_mismatch, through_the_ledger, tick, transport_past_the_pickup,
    two_way, with_upstream,
};
use super::super::{
    BTreeSet, CancelKind, ChargeStage, DEFAULT_TICK_DT_MS, ENDED_TASK_GRACE_MS, FleetCore, HashMap,
    Interrupt, OrderState, ParkMove, PayloadPlace, RobotInput, RobotRunState, TASK_MISMATCH_CODE,
    TaskState, TickDecision, Uuid, order_alarm,
};
use probe_charger::StubCharger;
use probe_fleet_interface::{CONTRACT_VERSION, RobotTaskEvent, capability};
use probe_host_interface::HostCancelKind;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;

/// Work whose dispatch had no answer is held for its robot until the robot
/// is heard: it may have taken it with the answer lost, and given to
/// another the work would run twice. Heard on it, the robot took it; heard
/// off it, it did not, and the work goes out again.
#[test]
fn work_a_dispatch_had_no_answer_for_waits_for_its_robot_to_be_heard() {
    let robot = Uuid::new_v4();
    let other = Uuid::new_v4();
    let scene = || {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert!(
            d.dispatches
                .iter()
                .any(|d| d.task_uuid == task && d.robot_id == robot)
        );
        core.dispatch_unanswered(task, robot);
        core.finish_tick();
        (core, task)
    };

    let (mut core, task) = scene();
    let silent = RobotInput {
        silent: true,
        ..input(robot, 0.0, 0.0, false)
    };
    let d = core.begin_tick(&[silent, input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().all(|d| d.task_uuid != task),
        "held for it: {:?}",
        d.dispatches
    );
    core.finish_tick();
    let on_it = RobotInput {
        reported_task: Some(task),
        reported_executing: Some(task),
        ..input(robot, 0.0, 0.0, false)
    };
    let d = core.begin_tick(&[on_it, input(other, 0.0, 0.0, true)]);
    assert!(d.dispatches.iter().all(|d| d.task_uuid != task));
    assert_eq!(core.task_robot.get(&task), Some(&robot), "it took it");
    core.finish_tick();

    let (mut core, task) = scene();
    let doubted = RobotInput {
        settling: true,
        ..input(robot, 0.0, 0.0, false)
    };
    core.begin_tick(&[doubted, input(other, 0.0, 0.0, true)]);
    core.finish_tick();
    let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().any(|d| d.task_uuid == task),
        "off it: out again {:?}",
        d.dispatches
    );
}

/// A missing answer puts the robot's link in doubt, which its reports show
/// as settling once its session takes it in. A report from before that,
/// still steady and off the work, may predate the dispatch reaching the
/// robot over a link quiet for less than the offline threshold: it frees
/// nothing. The work goes out again only once the robot has been seen in
/// doubt and then heard steadily off it.
#[test]
fn work_held_for_want_of_an_answer_is_not_freed_by_a_report_from_before_the_doubt() {
    let robot = Uuid::new_v4();
    let other = Uuid::new_v4();
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    core.dispatch_unanswered(task, robot);
    core.finish_tick();

    let held = |d: &TickDecision| d.dispatches.iter().all(|d| d.task_uuid != task);
    let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), input(other, 0.0, 0.0, true)]);
    assert!(held(&d), "a steady report from before: {:?}", d.dispatches);
    core.finish_tick();

    let doubted = RobotInput {
        settling: true,
        ..input(robot, 0.0, 0.0, false)
    };
    let d = core.begin_tick(&[doubted, input(other, 0.0, 0.0, true)]);
    assert!(held(&d), "in doubt: {:?}", d.dispatches);
    core.finish_tick();

    let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().any(|d| d.task_uuid == task),
        "heard steadily off it: out again {:?}",
        d.dispatches
    );
}

/// A robot heard again after going quiet may speak before it has started
/// the work held for it: its first reports come from before. Until it is
/// heard steadily, being off the work says nothing, and the work stays
/// held; given to another it would run twice, split between two robots.
#[test]
fn work_held_for_a_robot_heard_again_waits_until_it_is_heard_steadily() {
    let robot = Uuid::new_v4();
    let other = Uuid::new_v4();
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    core.dispatch_unanswered(task, robot);
    core.finish_tick();
    let silent = RobotInput {
        silent: true,
        ..input(robot, 0.0, 0.0, false)
    };
    core.begin_tick(&[silent, input(other, 0.0, 0.0, true)]);
    core.finish_tick();

    let first_word = RobotInput {
        settling: true,
        ..input(robot, 0.0, 0.0, false)
    };
    let d = core.begin_tick(&[first_word, input(other, 0.0, 0.0, true)]);
    assert!(
        d.dispatches.iter().all(|d| d.task_uuid != task),
        "still held: {:?}",
        d.dispatches
    );
    core.finish_tick();

    let on_it = RobotInput {
        settling: true,
        reported_task: Some(task),
        reported_executing: Some(task),
        ..input(robot, 0.0, 0.0, false)
    };
    let d = core.begin_tick(&[on_it, input(other, 0.0, 0.0, true)]);
    assert!(d.dispatches.iter().all(|d| d.task_uuid != task));
    assert_eq!(core.task_robot.get(&task), Some(&robot), "it took it");
}

/// A robot that says how work ended whose dispatch it never answered took that work: it
/// ended as it says. Left unread, a pick that failed with the payload on the robot would go
/// out again to a robot thought to be empty.
#[test]
fn a_failure_of_work_whose_dispatch_had_no_answer_is_the_end_of_it() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    use probe_host_interface::HostStepKind::{Drop, Pick};
    for restarted in [false, true] {
        let mut core = core_with_world();
        let _host = steps_order(&mut core, "MES-H", vec![(Pick, "M"), (Drop, "B")]);
        let robot = Uuid::new_v4();
        let drive = tick(&mut core, &[loader(robot, 0.0)]).dispatches[0].task_uuid;
        core.confirm_dispatch(drive, robot);
        let mut there = finished(robot, 10.0, drive);
        there.capabilities = loader(robot, 10.0).capabilities;
        let pick = tick(&mut core, &[there]).dispatches[0].task_uuid;
        core.dispatch_unanswered(pick, robot);
        if restarted {
            let snapshot = through_the_ledger(&core, &[loader(robot, 10.0)]);
            core = core_with_world();
            core.restore(snapshot);
            let unheard = RobotInput {
                heard: false,
                ..loader(robot, 10.0)
            };
            tick(&mut core, &[unheard]);
        }

        let mut back = loader(robot, 10.0);
        back.settling = !restarted;
        back.task_events.push(RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: pick,
            error: probe_fleet_interface::HANDSHAKE.into(),
            handshake: Some(handshake_report(TransferPhase::After, PayloadHolder::Robot)),
            attempt: 1,
        });
        tick(&mut core, &[back]);
        let decision = tick(&mut core, &[loader(robot, 10.0)]);
        assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
        let hold = core.held().values().next().expect("held for a person");
        assert_eq!(hold.place, PayloadPlace::OnRobot { robot }, "{restarted}");
    }
}

/// How an earlier try of the work ended says nothing of the one whose dispatch had no answer.
#[test]
fn a_failure_of_an_earlier_try_is_no_answer_to_the_dispatch_out() {
    let robot = Uuid::new_v4();
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    core.confirm_dispatch(task, robot);
    core.goes_again(robot, task);
    let sent = tick(&mut core, &[input(robot, 0.0, 0.0, true)]).dispatches;
    assert_eq!((sent[0].task_uuid, sent[0].spec.attempt), (task, 2));
    core.dispatch_unanswered(task, robot);

    let mut says = cancelled_by_robot(robot, task);
    says.settling = true;
    let first = says.task_events.last_mut().expect("its word");
    if let RobotTaskEvent::TaskFailed { attempt, .. } = first {
        *attempt = 1;
    }
    tick(&mut core, &[says]);
    assert_eq!(core.sent_unanswered(task), Some(robot), "still awaited");
}

/// A robot on a move of the fleet's own from A over M to N, let go to its end, and
/// another at B given work at C, whose way crosses it at N and which is held at B.
struct OwnMoveCrossed {
    core: FleetCore,
    mover: RobotInput,
    sent: Uuid,
    way: Vec<String>,
    across: RobotInput,
}

impl OwnMoveCrossed {
    /// The moves of the fleet's own that drive a way of more than one node.
    const KINDS: [&str; 3] = ["park", "wait", "charge"];

    fn core() -> FleetCore {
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

    fn new(kind: &str) -> Self {
        let mut core = Self::core();
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        let to_n = ParkMove {
            task: Uuid::new_v4(),
            node: "N".to_owned(),
            accepted: false,
            keeps_off_ends: false,
            aside: false,
        };
        match kind {
            "park" => drop(core.park_moves.insert(robot, to_n)),
            "wait" => drop(core.wait_moves.insert(robot, to_n)),
            _ => {}
        }
        let charge = kind == "charge";
        let mover = RobotInput {
            battery: if charge { 0.2 } else { 1.0 },
            ..handed_over(
                input(robot, 0.0, 0.0, charge),
                CONTRACT_VERSION,
                &[capability::CHARGE_CONTACTOR],
            )
        };
        let across = handed_over(input(other, 30.0, 0.0, true), CONTRACT_VERSION, &[]);
        let robots = [mover.clone(), across.clone()];
        let out = tick(&mut core, &robots).dispatches;
        let sent = out.iter().find(|d| d.robot_id == robot).expect("a move");
        let sent = sent.task_uuid;
        let way = core.route_of(robot).expect("a way").to_vec();
        assert_eq!(way, ["A", "M", "N"], "{kind}");
        assert_eq!(core.releases[&robot].until, 2, "{kind}: let go");
        core.set_awaited_answers([(sent, robot)].into());
        let (work, crossing) = nav_mission_to("C");
        core.submit_mission(work).unwrap();
        let out = tick(&mut core, &robots).dispatches;
        assert!(out.iter().any(|d| d.robot_id == other), "{kind}: {out:?}");
        core.confirm_dispatch(crossing, other);
        assert_eq!(core.releases[&other].until, 0, "{kind}: N is the move's");
        let across = RobotInput {
            available: false,
            reported_task: Some(crossing),
            reported_executing: Some(crossing),
            ..across
        };
        Self {
            core,
            mover,
            sent,
            way,
            across,
        }
    }

    /// Ticks with the mover come as far as M, and says whether its move went out again.
    fn tick_at_m(&mut self) -> bool {
        self.mover.position = (10.0, 0.0);
        let robots = [self.mover.clone(), self.across.clone()];
        let out = tick(&mut self.core, &robots).dispatches;
        out.iter().any(|d| d.task_uuid == self.sent)
    }

    fn assert_way_kept(&self, kind: &str) {
        let robot = self.mover.robot_id;
        let way = self.core.route_of(robot);
        assert_eq!(way, Some(self.way.as_slice()), "{kind}");
        assert_eq!(self.core.releases[&robot].until, 2, "{kind}: let go less");
        let until = self.core.releases[&self.across.robot_id].until;
        assert_eq!(until, 0, "{kind}: another robot is let onto N");
    }
}

/// A robot may set off on a move of the fleet's own before its answer is in. The way it
/// was sent on is held as sent until then: planned again from where the robot has come
/// to, it would be let go anew behind the robots waiting for it, and they onto it.
#[test]
fn a_move_of_the_fleets_own_keeps_the_way_it_was_sent_on_until_its_answer() {
    for kind in OwnMoveCrossed::KINDS {
        let mut rig = OwnMoveCrossed::new(kind);
        for _ in 0..3 {
            assert!(!rig.tick_at_m(), "{kind}: sent again");
            rig.assert_way_kept(kind);
        }
        rig.core.set_awaited_answers([].into());
        rig.core.confirm_dispatch(rig.sent, rig.mover.robot_id);
        assert!(!rig.tick_at_m(), "{kind}: sent again once taken");
        rig.assert_way_kept(kind);
    }
}

/// A rejoin whose answer is out is neither sent again nor withdrawn as another robot
/// comes to stand on its node: its robot may be driving onto it.
#[test]
fn a_rejoin_keeps_its_node_until_its_answer() {
    let mut core = OwnMoveCrossed::core();
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let task = Uuid::new_v4();
    let to_m = ParkMove {
        task,
        node: "M".to_owned(),
        accepted: false,
        keeps_off_ends: false,
        aside: false,
    };
    core.rejoin_moves.insert(robot, to_m);
    let mover = handed_over(input(robot, 10.0, 3.0, false), CONTRACT_VERSION, &[]);
    let out = tick(&mut core, std::slice::from_ref(&mover)).dispatches;
    assert!(out.iter().any(|d| d.task_uuid == task), "{out:?}");
    core.set_awaited_answers([(task, robot)].into());
    let on_m = handed_over(input(other, 10.0, 0.0, false), CONTRACT_VERSION, &[]);
    let robots = [mover, on_m];
    for held in ["awaited", "unanswered"] {
        let out = tick(&mut core, &robots).dispatches;
        assert!(out.is_empty(), "{held}: {out:?}");
        assert!(core.rejoin_moves.contains_key(&robot), "{held}: withdrawn");
        let way = core.route_of(robot).map(<[String]>::to_vec);
        assert_eq!(way, Some(vec!["M".to_owned()]), "{held}");
        core.set_awaited_answers([].into());
        core.dispatch_unanswered(task, robot);
    }
}

/// A restart reads back that the answer to a move of the fleet's own was still to come:
/// the move is not sent again before its robot is heard, and only to one without it.
#[test]
fn a_move_of_the_fleets_own_read_back_unanswered_waits_for_its_robot() {
    for kind in OwnMoveCrossed::KINDS {
        for took_it in [true, false] {
            let mut rig = OwnMoveCrossed::new(kind);
            let mut rows = rig.core.fleet_state_rows();
            rows.reverse();
            rig.core = OwnMoveCrossed::core();
            rig.core.restore_fleet_state(rows);
            rig.mover.heard = false;
            assert!(!rig.tick_at_m(), "{kind}: sent before its robot is heard");
            rig.mover.heard = true;
            if took_it {
                rig.mover.reported_task = Some(rig.sent);
                rig.mover.reported_executing = Some(rig.sent);
            }
            assert_eq!(rig.tick_at_m(), !took_it, "{kind}: took it {took_it}");
        }
    }
}

/// No answer to a move of the fleet's own says nothing of whether its robot drives it:
/// the way stays held until the robot is heard. One that runs the move took it; one
/// heard steadily without it did not, and is sent it again.
#[test]
fn a_move_of_the_fleets_own_keeps_its_way_though_no_answer_comes() {
    for kind in OwnMoveCrossed::KINDS {
        for took_it in [true, false] {
            let mut rig = OwnMoveCrossed::new(kind);
            let robot = rig.mover.robot_id;
            rig.core.set_awaited_answers([].into());
            rig.core.dispatch_unanswered(rig.sent, robot);
            for silent in [false, true] {
                rig.mover.silent = silent;
                assert!(!rig.tick_at_m(), "{kind}: sent again");
                rig.assert_way_kept(kind);
            }
            rig.mover.silent = false;
            if took_it {
                rig.mover.reported_task = Some(rig.sent);
                rig.mover.reported_executing = Some(rig.sent);
            }
            assert_eq!(rig.tick_at_m(), !took_it, "{kind}: took it {took_it}");
            if took_it {
                rig.assert_way_kept(kind);
            }
            assert!(!rig.core.unanswered.contains_key(&rig.sent), "{kind}");
        }
    }
}

/// Whether the way `robot` may drive is held for it, its work under way or over.
fn has_a_way(core: &FleetCore, robot: Uuid) -> bool {
    core.route_of(robot).is_some() || core.unheard_ways.contains_key(&robot)
}

/// An order withdrawn while its robot's answer to the dispatch is still to come: the
/// robot may have the work, so it is told to stop, and its answer takes up nothing. The
/// way it was sent is held until it refuses the work or is heard off it.
#[test]
fn an_answer_after_the_order_was_withdrawn_takes_up_no_work() {
    for answered in ["taken", "never", "refused"] {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-W");
        let robot = Uuid::new_v4();
        let idle = input(robot, 0.0, 0.0, true);
        let task = tick(&mut core, std::slice::from_ref(&idle)).dispatches[0].task_uuid;
        core.set_awaited_answers(HashMap::from([(task, robot)]));
        host.cancel("MES-W");
        let waiting = input(robot, 0.0, 0.0, false);
        let withdrawn = tick(&mut core, std::slice::from_ref(&waiting));
        assert!(
            stop_sent(&withdrawn, robot, task),
            "{answered}: {withdrawn:?}"
        );
        assert!(has_a_way(&core, robot), "it may be driving");

        core.begin_tick(std::slice::from_ref(&waiting));
        core.set_awaited_answers(HashMap::new());
        match answered {
            "taken" => core.confirm_dispatch(task, robot),
            "never" => core.dispatch_unanswered(task, robot),
            _ => core.refuse_dispatch(task, robot, "busy"),
        }
        core.finish_tick();
        let took_nothing_up = |core: &FleetCore| {
            assert_eq!(core.find_task(task).unwrap().state(), TaskState::Cancelled);
            assert!(core.task_robot.is_empty(), "{answered}");
            assert!(core.mission_robot.is_empty(), "{answered}");
        };
        took_nothing_up(&core);
        let held = has_a_way(&core, robot);
        assert_eq!(held, answered != "refused", "{answered}");

        if answered != "refused" {
            // Heard on it after all: told to stop whatever became of the first word.
            let on_it = RobotInput {
                reported_task: Some(task),
                reported_executing: Some(task),
                ..waiting.clone()
            };
            let heard = tick(&mut core, std::slice::from_ref(&on_it));
            assert!(stop_sent(&heard, robot, task), "{answered}: {heard:?}");
            took_nothing_up(&core);
            assert!(has_a_way(&core, robot), "{answered}: until it is off it");
            assert_eq!(order_state(&core, "MES-W"), OrderState::Processing);
        }
        let mut off_it = idle.clone();
        off_it.task_events = cancelled_by_robot(robot, task).task_events;
        tick(&mut core, std::slice::from_ref(&off_it));
        assert_eq!(order_state(&core, "MES-W"), OrderState::Cancelled);
        tick(&mut core, std::slice::from_ref(&waiting));
        assert!(!has_a_way(&core, robot), "{answered}: it is off it");
        let (next, next_task) = nav_mission_to("M");
        core.submit_mission(next).unwrap();
        let sent = tick(&mut core, &[idle]).dispatches;
        assert!(sent.iter().any(|d| d.task_uuid == next_task), "{answered}");
    }
}

/// The same for the leg that carries the payload: the order is held for a person, its
/// robot is told to stop, and its answer sets it off on nothing.
#[test]
fn an_answer_after_a_carried_order_was_withdrawn_leaves_it_held() {
    for answered in ["taken", "never"] {
        let mut core = core_with_world();
        holds_when_withdrawn(&mut core);
        let host = with_upstream(&mut core, "MES-W");
        let robot = Uuid::new_v4();
        let pickup = tick(&mut core, &[input(robot, 0.0, 0.0, true)]).dispatches[0].task_uuid;
        core.confirm_dispatch(pickup, robot);
        let delivery = tick(&mut core, &[finished(robot, 10.0, pickup)]).dispatches[0].task_uuid;
        core.set_awaited_answers(HashMap::from([(delivery, robot)]));
        host.cancel("MES-W");
        let waiting = input(robot, 10.0, 0.0, false);
        let withdrawn = tick(&mut core, std::slice::from_ref(&waiting));
        assert_eq!(core.held().len(), 1);
        assert!(
            stop_sent(&withdrawn, robot, delivery),
            "{answered}: {withdrawn:?}"
        );
        assert!(has_a_way(&core, robot), "it may be driving");

        core.begin_tick(std::slice::from_ref(&waiting));
        core.set_awaited_answers(HashMap::new());
        if answered == "taken" {
            core.confirm_dispatch(delivery, robot);
        } else {
            core.dispatch_unanswered(delivery, robot);
        }
        core.finish_tick();
        let on_it = RobotInput {
            reported_task: Some(delivery),
            reported_executing: Some(delivery),
            ..waiting.clone()
        };
        let heard = tick(&mut core, &[on_it]);
        assert!(stop_sent(&heard, robot, delivery), "{answered}: {heard:?}");
        let state = core.find_task(delivery).unwrap().state();
        assert_eq!(state, TaskState::Cancelled, "{answered}");
        assert!(core.task_robot.is_empty(), "{answered}");
        assert!(has_a_way(&core, robot), "{answered}: until it is off it");
        for _ in 0..2 {
            tick(&mut core, std::slice::from_ref(&waiting));
        }
        assert!(!has_a_way(&core, robot), "{answered}: it is off it");
        assert_eq!(core.held().len(), 1, "{answered}");
    }
}

/// A robot moved aside that has turned for the move is not called back for
/// work at the node it was moved aside from, where a second change of
/// course would turn it twice in a row; once at another node, it is, and
/// takes the work once it lets the move go: the work moves it on. Moved
/// aside again first, it would be busy at every allocation, called back and
/// moved aside for good. See ADR-106.
#[test]
fn a_robot_moved_aside_and_called_back_takes_the_work() {
    let (mut core, going) = on_its_way(push_core(), "B");
    let idle = Uuid::new_v4();
    let d = core.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
    let aside = d.dispatches.iter().find(|d| d.robot_id == idle).unwrap();
    let aside = aside.task_uuid;
    core.confirm_dispatch(aside, idle);

    let (mission, _) = nav_mission_to("A");
    core.submit_mission(mission).unwrap();
    let turned = RobotInput {
        theta: 1.0,
        ..input(idle, 10.0, 0.0, false)
    };
    let d = core.begin_tick(&[input(going, 0.0, 0.0, false), turned]);
    assert!(
        !sent_to(&d, idle, &Interrupt::CancelTask { task_id: aside }),
        "not at the node it was moved aside from: {:?}",
        d.interrupts
    );
    let d = core.begin_tick(&[
        input(going, 0.0, 0.0, false),
        input(idle, 10.0, 10.0, false),
    ]);
    assert!(
        sent_to(&d, idle, &Interrupt::CancelTask { task_id: aside }),
        "{:?}",
        d.interrupts
    );

    let let_go = RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: idle,
        task_id: aside,
        error: probe_fleet_interface::CANCELLED.to_owned(),
        handshake: None,
        attempt: 0,
    };
    let d = core.begin_tick(&[
        input(going, 0.0, 0.0, false),
        RobotInput {
            task_events: vec![let_go],
            ..input(idle, 10.0, 0.0, true)
        },
    ]);
    assert_eq!(moves_sent(&d, idle), ["A"]);
}

/// Two robots routed into ZM from opposite ends, after the tick that held the
/// second back. Returns the core, the robot let through and the robot held.
fn contended() -> (FleetCore, Uuid, Uuid) {
    let mut core = core_with_world();
    let ([r1, r2], _) = sent_across(&mut core);
    let d2 = core.begin_tick(&[input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, false)]);
    assert_eq!(d2.interrupts.len(), 1);
    (core, r1, r2)
}

fn sole_interrupt(decision: &TickDecision) -> (Uuid, Interrupt) {
    assert_eq!(decision.interrupts.len(), 1, "{:?}", decision.interrupts);
    let intent = &decision.interrupts[0];
    (intent.robot_id, intent.interrupt.clone())
}

/// Pause goes out once, on the edge. One the robot did not take is sent again
/// on the next tick, or the robot drives on into the zone it was held out of.
#[test]
fn an_undelivered_pause_is_sent_again() {
    let (mut core, r1, r2) = contended();
    let still = [input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, false)];
    assert!(core.begin_tick(&still).interrupts.is_empty());

    core.interrupt_undelivered(r2, &Interrupt::Pause);
    assert_eq!(
        sole_interrupt(&core.begin_tick(&still)),
        (r2, Interrupt::Pause)
    );
}

/// The same for the Resume that releases a robot once its zone is free: lost,
/// it would leave the robot held with no edge left to release it.
#[test]
fn an_undelivered_resume_is_sent_again() {
    let (mut core, r1, r2) = contended();
    // r1 has crossed to B and asks for nothing more; ZM is free for r2.
    let crossed = [input(r1, 20.0, 0.0, false), input(r2, 20.0, 0.0, false)];
    assert_eq!(
        sole_interrupt(&core.begin_tick(&crossed)),
        (r2, Interrupt::Resume)
    );
    assert!(core.begin_tick(&crossed).interrupts.is_empty());

    core.interrupt_undelivered(r2, &Interrupt::Resume);
    assert_eq!(
        sole_interrupt(&core.begin_tick(&crossed)),
        (r2, Interrupt::Resume)
    );
}

/// A robot whose task ends while traffic holds it is let go: its next route
/// may be granted at once, which sends no Resume, and nothing else would
/// release the old Pause.
#[test]
fn a_robot_held_by_traffic_is_released_when_its_task_ends() {
    let mut core = core_with_world();
    let ([r1, r2], [_, m2_id]) = sent_across(&mut core);
    let still = [input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, false)];
    let d2 = core.begin_tick(&still);
    assert_eq!(sole_interrupt(&d2).1, Interrupt::Pause);
    let held = sole_interrupt(&d2).0;
    let held_mission = if held == r2 {
        m2_id
    } else {
        unreachable!("r2 is the one held")
    };

    core.cancel_mission(held_mission).unwrap();
    let resumed = core
        .begin_tick(&still)
        .interrupts
        .iter()
        .any(|i| i.robot_id == held && i.interrupt == Interrupt::Resume);
    assert!(resumed, "the held robot was never released");

    // A release the robot did not take goes out again.
    core.interrupt_undelivered(held, &Interrupt::Resume);
    let again = core
        .begin_tick(&still)
        .interrupts
        .iter()
        .any(|i| i.robot_id == held && i.interrupt == Interrupt::Resume);
    assert!(again, "the lost release was not sent again");
}

/// A Resume lost after the robot's task resolved re-arms nothing: a held edge
/// left behind would swallow the Pause of the robot's next route.
#[test]
fn an_undelivered_resume_after_the_route_ended_arms_nothing() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    core.interrupt_undelivered(robot, &Interrupt::Resume);
    assert!(!core.paused.contains(&robot));
}

#[test]
fn tripped_robot_in_flight_task_is_failed_and_unpinned() {
    let mut core = core_with_world();
    let (mission, task_uuid) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();

    let d1 = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_eq!(d1.dispatches.len(), 1);
    core.confirm_dispatch(task_uuid, robot);

    // Breaker trips with the task still in flight and no terminal event —
    // the sweep must fail the task instead of pinning it forever.
    let mut tripped = input(robot, 0.0, 0.0, false);
    tripped.tripped = true;
    core.begin_tick(&[tripped]);
    assert!(event_names(&core).contains(&"TaskFailed"));

    // The pin is gone — the task resolved (as failed) instead of staying
    // in flight forever behind a robot that will never report it.
    assert!(core.task_robot.is_empty());
}

/// A task the robot reports done over its state stream settles the course
/// change its cancel made, as a `TaskCompleted` event does: a cancel of it
/// that goes undelivered after does not undo the change.
#[test]
fn a_task_reported_done_by_state_settles_its_course_change() {
    let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
    core.note_course_change(&input(carrier, 20.0, 0.0, true), Some(delivery));
    assert!(core.changed_at.contains_key(&carrier));

    core.reconcile_mission_progress(carrier, None, None, &[delivery]);
    core.interrupt_undelivered(carrier, &Interrupt::CancelTask { task_id: delivery });
    assert!(
        core.changed_at.contains_key(&carrier),
        "the change stood once the task ended"
    );
}

/// A person cancelling an order's last mission from the console ends the
/// order cancelled: no failure events, no failure alarm.
#[test]
fn an_operator_cancel_cancels_the_order_rather_than_failing_it() {
    let (mut core, robot, hold, _) = held_for_update();
    let mission = core.missions()[0].id().as_uuid();
    let before = core.event_log().events().len();

    core.cancel_mission(mission).unwrap();
    core.finish_tick();
    core.begin_tick(&[cancelled_by_robot(robot, hold)]);
    core.finish_tick();

    assert_eq!(order_state(&core, "SW-HELD"), OrderState::Cancelled);
    assert_eq!(
        cancellation_of(&core, "SW-HELD"),
        Some(CancelKind::InFlight),
        "a robot had the work"
    );
    let since: Vec<&str> = event_names(&core)[before..].to_vec();
    assert!(since.contains(&"OrderCancelled"), "{since:?}");
    for failure in ["TaskFailed", "MissionFailed", "OrderFailed"] {
        assert!(!since.contains(&failure), "{failure} in {since:?}");
    }
    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == order_alarm::FAILED_CODE),
        "a cancelled order raises no failure alarm"
    );
}

/// A robot that stops a running task as cancelled on its own, with no
/// cancel from the fleet, failed it.
#[test]
fn a_robot_cancelling_running_work_on_its_own_fails_it() {
    let (mut core, robot, hold, _) = held_for_update();
    let before = core.event_log().events().len();

    core.begin_tick(&[cancelled_by_robot(robot, hold)]);
    core.finish_tick();

    assert!(event_names(&core)[before..].contains(&"TaskFailed"));
}

/// A person cancelling an order no robot took yet ends it before start.
#[test]
fn an_operator_cancel_before_any_robot_took_the_order_cancels_it_before_start() {
    let mut core = core_with_world();
    let host = with_upstream(&mut core, "MES-W");
    // A robot that is not free: the order is taken, no robot takes it.
    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, false)]);
    core.finish_tick();
    let mission = core.missions()[0].id();
    assert!(
        !core.mission_robot.contains_key(&mission),
        "nothing dispatched"
    );

    core.cancel_mission(mission.as_uuid()).unwrap();
    core.finish_tick();

    assert_eq!(order_state(&core, "MES-W"), OrderState::Cancelled);
    assert_eq!(
        cancellation_of(&core, "MES-W"),
        Some(CancelKind::BeforeStart)
    );
    assert_eq!(
        host.status_of("MES-W").and_then(|r| r.cancel_kind),
        Some(HostCancelKind::BeforeStart)
    );
}

/// A cancel out when the fleet stopped may never have reached its robot:
/// the word that it was not delivered went with the run. Restored, it goes
/// out once more as the robot is heard, so a robot still on the task does
/// not leave the cancel out for good, keeping the fleet from judging the
/// robot again. Once sent, it is not sent a third time.
#[test]
fn a_cancel_out_restored_goes_out_again_once_its_robot_is_heard() {
    let robot = Uuid::new_v4();
    let mut before = charge_core();
    before.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
    before.finish_tick();
    let cycle = before
        .charge_assignments
        .get_mut(&robot)
        .expect("a charge cycle");
    cycle.stage = ChargeStage::EnRoute;
    let trip = cycle.nav_task;
    before.reroute_cancels.insert(trip, BTreeSet::new());

    let mut core = charge_core();
    core.restore(through_the_ledger(&before, &[]));
    let cancels = |decision: &TickDecision| {
        decision
            .interrupts
            .iter()
            .filter(|i| {
                i.robot_id == robot
                    && matches!(i.interrupt, Interrupt::CancelTask { task_id } if task_id == trip)
            })
            .count()
    };
    let on_the_trip = || RobotInput {
        reported_task: Some(trip),
        reported_executing: Some(trip),
        run_state: RobotRunState::Navigating,
        ..charge_input(robot, 0.0, 0.0, false, 0.2, vec![])
    };
    let registered = RobotInput {
        heard: false,
        ..charge_input(robot, 0.0, 0.0, false, 0.2, vec![])
    };
    let unheard = core.begin_tick(&[registered]);
    core.finish_tick();
    assert_eq!(cancels(&unheard), 0, "{:?}", unheard.interrupts);
    let first = core.begin_tick(&[on_the_trip()]);
    core.finish_tick();
    assert_eq!(cancels(&first), 1, "{:?}", first.interrupts);
    assert!(core.cancel_out(trip), "still out until answered");
    let second = core.begin_tick(&[on_the_trip()]);
    core.finish_tick();
    assert_eq!(cancels(&second), 0, "{:?}", second.interrupts);
}

/// A robot back without its work, the work cancelled before the fleet
/// judges it lost, holds nothing to stop: the robot only ever got the
/// cancel of a task it was not on, so no ending of it comes. The fleet's
/// memory of the task is let go, no alarm stands for it, and the robot
/// takes work again, though it still names the cancelled mission.
#[test]
fn cancelled_work_its_robot_came_back_without_is_forgotten() {
    let mut core = core_with_world();
    core.set_claim_window_ms(600_000);
    let (mission, task) = nav_mission_to("M");
    let mission_uuid = mission.id().as_uuid();
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    core.begin_tick(&[full_fidelity(robot, 0.0)]);
    core.confirm_dispatch(task, robot);
    core.finish_tick();

    let mut back = back_without(robot, task, 0.0);
    back.available = false;
    back.reported_mission = Some(mission_uuid);
    assert!(released_over(&mut core, 3, std::slice::from_ref(&back)).is_empty());
    core.cancel_mission(mission_uuid).unwrap();

    assert_eq!(
        released_over(&mut core, 1, std::slice::from_ref(&back)),
        vec![(robot, task)],
        "the memory of the task is let go"
    );
    for _ in 0..=(ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS) {
        assert!(!stop_sent(
            &core.begin_tick(std::slice::from_ref(&back)),
            robot,
            task
        ));
        core.finish_tick();
    }
    assert_eq!(task_mismatch(&core, robot), None);

    let mut free = full_fidelity(robot, 0.0);
    free.reported_mission = Some(mission_uuid);
    let (next, _) = nav_mission_to("A");
    core.submit_mission(next).unwrap();
    assert_eq!(
        core.begin_tick(&[free]).dispatches.len(),
        1,
        "it takes work again"
    );
}

/// A robot told to stop work at a door clears the door before it says it
/// is done: while its report still names the stopped task it is given no new
/// work and no person is called, and once it reports the cancel it is.
/// See ADR-102.
#[test]
fn a_robot_clearing_a_door_after_a_cancel_takes_no_work_until_it_is_done() {
    let (mut core, robot, task) = door_core_sent_to_b(door_graph());
    let mission = core.missions()[0].id().as_uuid();
    core.cancel_mission(mission).unwrap();
    let (next, next_task) = nav_mission_to("A");
    core.submit_mission(next).unwrap();

    let mut clearing = robot.clone();
    clearing.position = (11.0, 0.0);
    clearing.reported_executing = Some(task);
    clearing.reported_task = None;
    for _ in 0..3 {
        let tick = core.begin_tick(std::slice::from_ref(&clearing));
        assert!(
            tick.dispatches.iter().all(|d| d.task_uuid != next_task),
            "no new work while it clears the door"
        );
        core.finish_tick();
    }
    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == TASK_MISMATCH_CODE),
        "clearing a door is no mismatch"
    );

    let mut done = robot.clone();
    done.position = (12.0, 0.0);
    done.task_events.push(RobotTaskEvent::TaskFailed {
        robot_id: robot.robot_id,
        task_id: task,
        error: probe_fleet_interface::CANCELLED.to_owned(),
        handshake: None,
        door: None,
        attempt: 0,
    });
    core.begin_tick(&[done]);
    core.finish_tick();
    let mut idle = robot.clone();
    idle.position = (12.0, 0.0);
    let tick = core.begin_tick(&[idle]);
    assert!(
        tick.dispatches.iter().any(|d| d.task_uuid == next_task),
        "the next work goes out once it is done"
    );
}

/// A cancel out on a route the fleet holds does not keep the robot in a
/// pause of traffic's: its grants on that route stand, and a robot that
/// must move on to end the cancelled task, as one stopped partway through a
/// turn, would otherwise wait for a Resume that never comes.
#[test]
fn a_robot_on_a_held_route_with_a_cancel_out_is_resumed_as_its_zone_frees() {
    let (mut core, r1, r2) = contended();
    let task = core.route_heads[&r2].task;
    core.switched_off_cancels.insert(task);
    assert!(core.cancel_out(task) && core.route_of(r2).is_some());
    let mut held = input(r2, 20.0, 0.0, false);
    held.reported_task = Some(task);
    held.reported_executing = Some(task);
    held.paused = true;
    let crossed = [input(r1, 20.0, 0.0, false), held];
    let freed = core.begin_tick(&crossed);
    assert!(
        sent_to(&freed, r2, &Interrupt::Resume),
        "{:?}",
        freed.interrupts
    );
}

/// Whether `robot` holds `node` from the others.
fn keeps(core: &mut FleetCore, robot: &RobotInput, node: &str) -> bool {
    let inputs = std::slice::from_ref(robot);
    core.read_spots(inputs);
    let (_, holds) = core.progress_and_holds(inputs);
    let held = holds.nodes.get(node);
    held.is_some_and(|held| held.contains(&robot.robot_id))
}

/// A robot at `A` sent to `N`, its answer still to come, and the work called off and gone
/// from memory meanwhile.
fn sent_and_forgotten() -> (FleetCore, RobotInput, Uuid) {
    let mut core = OwnMoveCrossed::core();
    let (mission, task) = nav_mission_to("N");
    let work = mission.id().as_uuid();
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let mut at_a = handed_over(input(robot, 0.0, 0.0, true), CONTRACT_VERSION, &[]);
    let sent = tick(&mut core, std::slice::from_ref(&at_a)).dispatches;
    assert_eq!(sent[0].task_uuid, task);
    at_a.available = false;
    core.set_awaited_answers([(task, robot)].into());
    assert_eq!(core.cancel_mission(work).unwrap(), [(robot, task)]);
    core.retire_finished(&[]);
    assert!(core.find_task(task).is_none(), "gone from memory");
    tick(&mut core, std::slice::from_ref(&at_a));
    assert!(keeps(&mut core, &at_a, "N"), "its answer is out");
    assert!(core.route_of(robot).is_none(), "it is let drive no further");
    core.set_awaited_answers([].into());
    (core, at_a, task)
}

/// Work called off before its answer is in may be gone from memory by the time the answer
/// is, or is given up on. Its robot may drive the way it was sent all the same: the way is
/// kept until the robot is heard without the work, and no longer, whatever it does next.
#[test]
fn the_way_of_work_gone_from_memory_is_kept_until_its_robot_is_heard_without_it() {
    for answered in ["taken", "never"] {
        let (mut core, at_a, task) = sent_and_forgotten();
        let robot = at_a.robot_id;
        if answered == "taken" {
            core.confirm_dispatch(task, robot);
        } else {
            core.dispatch_unanswered(task, robot);
        }
        assert!(keeps(&mut core, &at_a, "N"), "{answered}: it may drive");
        let on_it = RobotInput {
            settling: true,
            reported_task: Some(task),
            reported_executing: Some(task),
            ..at_a.clone()
        };
        let heard = tick(&mut core, std::slice::from_ref(&on_it));
        assert!(stop_sent(&heard, robot, task), "{answered}: {heard:?}");
        assert!(keeps(&mut core, &on_it, "N"), "{answered}: it drives");
        for _ in 0..2 {
            tick(&mut core, std::slice::from_ref(&at_a));
        }
        assert!(!keeps(&mut core, &at_a, "N"), "{answered}: it is off it");
    }
}

/// The same for a robot that never had the work: heard steadily since the dispatch went
/// unanswered, it says so.
#[test]
fn the_way_of_work_gone_from_memory_is_let_go_once_its_robot_never_had_it() {
    let (mut core, at_a, task) = sent_and_forgotten();
    core.dispatch_unanswered(task, at_a.robot_id);
    let doubted = RobotInput {
        settling: true,
        ..at_a.clone()
    };
    for heard in [&at_a, &doubted, &doubted] {
        tick(&mut core, std::slice::from_ref(heard));
        assert!(keeps(&mut core, heard, "N"), "not heard steadily since");
    }
    for _ in 0..2 {
        tick(&mut core, std::slice::from_ref(&at_a));
    }
    assert!(!keeps(&mut core, &at_a, "N"));
}

/// Work called off between a robot's answer that it takes it and the first report it makes
/// after: its latest report names no task and is from before. The way is kept, and the
/// robot not taken for one that lost the work, for as long as no later report is in. It
/// does not matter whether it drives by releases: one that does not has all of the route.
#[test]
fn a_report_from_before_the_answer_does_not_say_the_robot_is_off_the_work() {
    for by_release in [true, false] {
        let mut core = OwnMoveCrossed::core();
        let (mission, task) = nav_mission_to("N");
        let work = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let mut at_a = full_fidelity(robot, 0.0);
        if by_release {
            at_a = handed_over(at_a, CONTRACT_VERSION, &[]);
        }
        tick(&mut core, std::slice::from_ref(&at_a));
        assert_eq!(core.releases.contains_key(&robot), by_release);
        core.confirm_dispatch(task, robot);
        core.cancel_mission(work).unwrap();
        at_a.available = false;
        let answered = RobotInput {
            reported_task: Some(task),
            answered: Some(task),
            ..at_a.clone()
        };
        for _ in 0..3 {
            assert!(released_over(&mut core, 1, std::slice::from_ref(&answered)).is_empty());
            assert!(keeps(&mut core, &answered, "N"), "{by_release}");
            let other = Uuid::new_v4();
            let sees = std::slice::from_ref(&answered);
            assert!(!core.may_send_own_move(robot, other, sees), "{by_release}");
        }
        let since = RobotInput {
            answered: None,
            ..answered
        };
        let let_go = released_over(&mut core, 1, std::slice::from_ref(&since));
        assert_eq!(let_go, [(robot, task)], "{by_release}: it is off it");
        assert!(!keeps(&mut core, &since, "N"), "{by_release}");
    }
}

/// An answer that finds its work called off or unknown leaves no route behind that would
/// be let on, and keeps the way the robot has set off on. A second send of that work which
/// did not go out says nothing of the first: the way is kept.
#[test]
fn work_taken_that_is_no_longer_wanted_keeps_its_way_and_no_route() {
    for known in [true, false] {
        let mut core = OwnMoveCrossed::core();
        let (mission, mut task) = nav_mission_to("N");
        let work = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let at_a = handed_over(input(robot, 0.0, 0.0, true), CONTRACT_VERSION, &[]);
        tick(&mut core, std::slice::from_ref(&at_a));
        core.cancel_mission(work).unwrap();
        if !known {
            task = Uuid::new_v4();
            core.route_heads.get_mut(&robot).expect("a route").task = task;
        }
        core.confirm_dispatch(task, robot);
        assert!(core.route_of(robot).is_none(), "{known}");
        assert!(keeps(&mut core, &at_a, "N"), "{known}: it has set off");
        core.dispatch_not_taken(task, robot);
        assert!(keeps(&mut core, &at_a, "N"), "{known}: on the first send");
    }
}

use super::super::tests::{
    announcing, back_without, comms_lost_alarm, core_with_service_points, core_with_world,
    declare_pallet, finished, full_fidelity, input, line_world, node, on_boot, order_state,
    parts_of, sent_to, silent, stop_sent, task_mismatch, through_the_ledger, tick,
    transport_past_the_pickup, two_way, with_serial, with_upstream,
};
use super::super::{
    DEFAULT_TICK_DT_MS, ENDED_TASK_GRACE_MS, EndReason, FleetCore, Interrupt, OrderState, ParkMove,
    RobotInput, RobotTaskEvent, TickDecision, Uuid, order_alarm,
};
use crate::host_queue::QueuedHost;
use crate::place_check::PlaceMotion;
use probe_host_interface::{
    HostCancelKind, HostEndReason, HostOrder, HostOrderState, HostPayloadLocation, HostSystem,
    OrderIntent,
};
use probe_world::RouteGraph;

const ORDER: &str = "MES-W";
/// The window lost work is taken for lost after, ms: short, and longer than a robot told
/// to stop may take.
const WINDOW_MS: u64 = 8_000;

/// What takes an order away.
#[derive(Debug, Clone, Copy, PartialEq)]
enum By {
    Upstream,
    Person,
    Deadline,
}

const ALL: [By; 3] = [By::Upstream, By::Person, By::Deadline];

struct Sent {
    core: FleetCore,
    host: QueuedHost,
    robot: Uuid,
    task: Uuid,
}

fn core_of(by: By) -> FleetCore {
    let mut core = core_with_world();
    core.set_claim_window_ms(WINDOW_MS);
    if by == By::Deadline {
        declare_pallet(&mut core, Some(2));
    }
    core
}

/// The transport [`ORDER`] with its robot on the way to the pickup, sent and taken.
fn sent(by: By) -> Sent {
    let mut core = core_of(by);
    let host = with_upstream(&mut core, ORDER);
    let robot = Uuid::new_v4();
    let decision = core.begin_tick(&[full_fidelity(robot, 0.0)]);
    let task = decision.dispatches[0].task_uuid;
    core.confirm_dispatch(task, robot);
    core.finish_tick();
    tick(&mut core, &[on(robot, task)]);
    Sent {
        core,
        host,
        robot,
        task,
    }
}

/// `robot` heard at work on `task`.
fn on(robot: Uuid, task: Uuid) -> RobotInput {
    RobotInput {
        available: false,
        reported_task: Some(task),
        reported_executing: Some(task),
        ..full_fidelity(robot, 5.0)
    }
}

/// `robot` heard on the move, with no word of any work.
fn drives(robot: Uuid) -> RobotInput {
    let mut drives = full_fidelity(robot, 5.0);
    drives.drive.speed = 0.4;
    drives.placing.motion = PlaceMotion::Moves;
    drives
}

/// The transport [`ORDER`] with its robot sent to the pickup and its answer lost.
fn unanswered() -> Sent {
    let mut core = core_of(By::Upstream);
    let host = with_upstream(&mut core, ORDER);
    let robot = Uuid::new_v4();
    let task = core.begin_tick(&[full_fidelity(robot, 0.0)]).dispatches[0].task_uuid;
    core.dispatch_unanswered(task, robot);
    core.finish_tick();
    Sent {
        core,
        host,
        robot,
        task,
    }
}

/// `input` from a robot that runs in `boot` and announced it.
fn heard_in(input: RobotInput, boot: &str) -> RobotInput {
    announcing(on_boot(input, boot, Some(boot)), boot)
}

/// `robot`, last heard on `task` and out of reach.
fn unheard(robot: Uuid, task: Uuid) -> RobotInput {
    RobotInput {
        silent: true,
        ..on(robot, task)
    }
}

/// `robot`, on the roster and not heard since the fleet started.
fn not_heard_yet(robot: Uuid) -> RobotInput {
    RobotInput {
        heard: false,
        localized: false,
        ..input(robot, 0.0, 0.0, false)
    }
}

/// `robot` says that it let `task` go.
fn let_go(robot: Uuid, task: Uuid) -> RobotInput {
    let mut says = full_fidelity(robot, 6.0);
    says.task_events.push(RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: probe_fleet_interface::CANCELLED.into(),
        handshake: None,
        attempt: 0,
    });
    says
}

impl Sent {
    /// Takes the order away, its robot as `input` has it.
    fn take_away(&mut self, by: By, input: &RobotInput) {
        let robots = std::slice::from_ref(input);
        match by {
            By::Upstream => self.host.cancel(ORDER),
            By::Person => {
                let mission = self.core.missions()[0].id().as_uuid();
                let told = self.core.cancel_mission(mission).expect("it runs");
                assert_eq!(told, [(self.robot, self.task)]);
            }
            By::Deadline => {
                while self.core.sim_time_ms() < 2_600 {
                    tick(&mut self.core, robots);
                }
            }
        }
        tick(&mut self.core, robots);
    }

    fn hears(&mut self, input: &RobotInput) -> TickDecision {
        tick(&mut self.core, std::slice::from_ref(input))
    }

    fn hears_for(&mut self, ms: u64, input: &RobotInput) {
        for _ in 0..ms / DEFAULT_TICK_DT_MS {
            self.hears(input);
        }
    }

    /// The order is open, and the upstream was not told of any end.
    fn stays_open(&self, by: By) {
        assert_eq!(order_state(&self.core, ORDER), OrderState::Processing);
        let told = self.host.status_of(ORDER).expect("it was taken in");
        assert_eq!(told.state, HostOrderState::Processing, "{by:?}");
        assert!(self.core.held().is_empty(), "{by:?}");
    }

    /// The order ended as `by` ends one, its payload at `place`.
    fn ended(&self, by: By, place: &HostPayloadLocation) {
        let told = self.host.status_of(ORDER).expect("it was taken in");
        let (state, reason) = match by {
            By::Upstream => (HostOrderState::Cancelled, HostEndReason::UpstreamCancel),
            By::Person => (HostOrderState::Cancelled, HostEndReason::OperatorCancel),
            By::Deadline => (
                HostOrderState::DeadlineExceeded,
                HostEndReason::DeadlineExceeded,
            ),
        };
        assert_eq!((told.state, told.end_reason), (state, Some(reason)));
        assert_eq!(told.payload_location.as_ref(), Some(place), "{by:?}");
    }

    fn deadline_alarm_stands(&self) -> bool {
        let mut alarms = self.core.active_alarms();
        alarms.any(|a| a.code.as_str() == order_alarm::DEADLINE_CODE)
    }
}

fn at_the_pickup() -> HostPayloadLocation {
    HostPayloadLocation::Origin {
        target: Some("M".into()),
    }
}

/// An order taken away while its robot is out of reach stays open: the robot may go on
/// with it. It is told to stop once it is heard, and the order ends as it says it did.
#[test]
fn an_order_taken_away_ends_once_its_robot_says_it_let_go() {
    for by in ALL {
        let mut sent = sent(by);
        let (robot, task) = (sent.robot, sent.task);
        sent.take_away(by, &unheard(robot, task));
        sent.hears_for(2 * WINDOW_MS, &unheard(robot, task));
        sent.stays_open(by);
        assert!(comms_lost_alarm(&sent.core, robot).is_some(), "{by:?}");
        assert_eq!(sent.deadline_alarm_stands(), by == By::Deadline);

        assert!(stop_sent(&sent.hears(&on(robot, task)), robot, task));
        sent.stays_open(by);
        sent.hears(&let_go(robot, task));
        sent.ended(by, &at_the_pickup());
        assert!(!sent.deadline_alarm_stands(), "{by:?}");
    }
}

/// The robot finished its way to the pickup before the cancel reached it: the payload may
/// be on it by now, so the order is held, whether the robot says so by an event or lists
/// the task as finished.
#[test]
fn an_order_taken_away_is_held_where_its_robot_came_to_the_payload_first() {
    for by in ALL {
        for lists in [false, true] {
            let mut sent = sent(by);
            let (robot, task) = (sent.robot, sent.task);
            sent.take_away(by, &unheard(robot, task));
            let done = if lists {
                RobotInput {
                    reported_completed: vec![task],
                    ..full_fidelity(robot, 10.0)
                }
            } else {
                finished(robot, 10.0, task)
            };
            let heard = sent.hears(&done);
            assert!(heard.dispatches.is_empty(), "nothing more of it goes out");
            assert_eq!(order_state(&sent.core, ORDER), OrderState::Processing);
            assert_eq!(sent.core.held().len(), 1, "{by:?} {lists}");
            assert_eq!(sent.deadline_alarm_stands(), by == By::Deadline);
        }
    }
}

/// The robot finished the last of the work before the cancel reached it: it is done.
#[test]
fn an_order_taken_away_that_its_robot_had_done_is_done() {
    let mut core = core_of(By::Upstream);
    let host = QueuedHost::new("mes", HostSystem::Mes);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::moving(ORDER, "M"));
    let robot = Uuid::new_v4();
    let task = core.begin_tick(&[full_fidelity(robot, 0.0)]).dispatches[0].task_uuid;
    core.confirm_dispatch(task, robot);
    core.finish_tick();
    let mut sent = Sent {
        core,
        host,
        robot,
        task,
    };
    sent.take_away(By::Upstream, &unheard(robot, task));
    sent.stays_open(By::Upstream);
    sent.hears(&finished(robot, 10.0, task));
    assert_eq!(order_state(&sent.core, ORDER), OrderState::Completed);
}

/// A robot heard without the task and with no word of its end does not have it: it lost it.
/// That takes the window it takes to tell lost work, as one may not say yet what it did,
/// and no other robot and no other work comes in between.
#[test]
fn an_order_taken_away_ends_where_its_robot_is_heard_without_it() {
    for by in ALL {
        let mut sent = sent(by);
        // A robot heard speaks for itself, however long one not heard is waited for.
        sent.core.set_restart_claim_window_ms(100 * WINDOW_MS);
        let (robot, task) = (sent.robot, sent.task);
        sent.take_away(by, &unheard(robot, task));
        let next = HostOrder::moving("NEXT", "A").pinned_to(Some("R-1".to_owned()));
        sent.host.submit(next);
        let mut without = with_serial(back_without(robot, task, 6.0), "R-1");
        for _ in 0..WINDOW_MS / DEFAULT_TICK_DT_MS - 1 {
            let heard = sent.hears(&without);
            without.reported_task = None;
            assert!(heard.dispatches.is_empty(), "{by:?}: it may have it");
        }
        sent.stays_open(by);
        for _ in 0..3 {
            sent.hears(&without);
        }
        sent.ended(by, &at_the_pickup());
    }
}

/// Work that went out with its answer still to come may be with the robot. A robot that
/// took it is told to stop it, and one that refused it or is heard steadily without it
/// never had it.
#[test]
fn an_order_taken_away_waits_for_the_answer_to_its_dispatch() {
    for answer in ["took", "refused", "none"] {
        let mut core = core_of(By::Upstream);
        let host = with_upstream(&mut core, ORDER);
        let robot = Uuid::new_v4();
        let task = core.begin_tick(&[full_fidelity(robot, 0.0)]).dispatches[0].task_uuid;
        core.set_awaited_answers([(task, robot)].into());
        core.finish_tick();
        let mut sent = Sent {
            core,
            host,
            robot,
            task,
        };
        let busy = RobotInput {
            available: false,
            ..full_fidelity(robot, 0.0)
        };
        sent.take_away(By::Upstream, &busy);
        sent.stays_open(By::Upstream);
        sent.core.set_awaited_answers([].into());
        match answer {
            "took" => {
                sent.core.confirm_dispatch(task, robot);
                assert!(sent.hears(&on(robot, task)).dispatches.is_empty());
                sent.stays_open(By::Upstream);
                sent.hears(&let_go(robot, task));
            }
            "refused" => {
                sent.core.refuse_dispatch(task, robot, "busy");
                sent.hears(&busy);
            }
            _ => {
                sent.core.dispatch_unanswered(task, robot);
                let doubted = RobotInput {
                    settling: true,
                    ..busy.clone()
                };
                sent.hears(&doubted);
                sent.stays_open(By::Upstream);
                sent.hears(&busy);
            }
        }
        sent.ended(By::Upstream, &at_the_pickup());
        let kind = if answer == "took" {
            HostCancelKind::InFlight
        } else {
            HostCancelKind::BeforeStart
        };
        let told = sent.host.status_of(ORDER).expect("it ended");
        assert_eq!(told.cancel_kind, Some(kind), "{answer}");
    }
}

/// A robot taken off the roster unheard never says what it did: the order ends, and nobody
/// is told that the payload is still at the pickup.
#[test]
fn an_order_taken_away_ends_with_its_payload_unknown_where_its_robot_is_gone() {
    for by in ALL {
        let mut sent = sent(by);
        let (robot, task) = (sent.robot, sent.task);
        sent.take_away(by, &unheard(robot, task));
        sent.stays_open(by);
        sent.core.robot_taken_off(robot, 0);
        tick(&mut sent.core, &[]);
        sent.ended(by, &HostPayloadLocation::Unknown);
    }
}

/// Taken away again while it waits for its robot, by whomever, an order waits as it did.
#[test]
fn taking_an_order_away_again_while_it_waits_changes_nothing() {
    for by in ALL {
        for again in [By::Upstream, By::Person] {
            let mut sent = sent(by);
            let (robot, task) = (sent.robot, sent.task);
            sent.take_away(by, &unheard(robot, task));
            if again == By::Upstream {
                sent.host.cancel(ORDER);
            } else {
                let mission = sent.core.missions()[0].id().as_uuid();
                assert_eq!(sent.core.cancel_mission(mission), Ok(Vec::new()));
            }
            sent.hears(&unheard(robot, task));
            sent.stays_open(by);
            sent.hears(&let_go(robot, task));
            sent.ended(by, &at_the_pickup());
        }
    }
}

/// The first to take an order away is why it is held, though another does in the very tick
/// that shows its robot at the payload.
#[test]
fn an_order_taken_away_twice_is_held_for_the_first_reason() {
    for (by, why) in [
        (By::Upstream, EndReason::UpstreamCancel),
        (By::Deadline, EndReason::DeadlineExceeded),
    ] {
        let mut sent = sent(By::Deadline);
        let (robot, task) = (sent.robot, sent.task);
        sent.take_away(by, &unheard(robot, task));
        let at_the_payload = RobotInput {
            reported_completed: vec![task],
            ..full_fidelity(robot, 10.0)
        };
        if by == By::Deadline {
            sent.host.cancel(ORDER);
        } else {
            sent.core.clock.advance(5_000).expect("it runs");
        }
        sent.hears(&at_the_payload);
        let hold = sent.core.held().values().next().expect("held");
        assert_eq!(hold.cause, why);
    }
}

/// Only the robot that may have a task says what became of it.
#[test]
fn another_robots_word_of_work_taken_away_ends_nothing() {
    let mut sent = sent(By::Upstream);
    let (robot, task) = (sent.robot, sent.task);
    sent.take_away(By::Upstream, &unheard(robot, task));
    let other = Uuid::new_v4();
    for says in [finished(other, 10.0, task), let_go(other, task)] {
        tick(&mut sent.core, &[unheard(robot, task), says]);
        sent.stays_open(By::Upstream);
    }
    sent.hears(&let_go(robot, task));
    sent.ended(By::Upstream, &at_the_pickup());
}

/// An update of two robots taken away while one is on its way: nothing of it goes out to
/// the other, and a stop at once ends no more of it than its robots do.
#[test]
fn nothing_more_of_an_order_taken_away_goes_out() {
    let mut core = core_with_service_points();
    let host = QueuedHost::new("mes", HostSystem::Mes);
    core.set_host(Box::new(host.clone()));
    let robots = ["AMR-1".to_owned(), "AMR-2".to_owned()].to_vec();
    let release_id = "rel-9".to_owned();
    let update = OrderIntent::SoftwareUpdate { release_id, robots };
    host.submit(HostOrder::from_intent(ORDER, update));
    let (one, two) = (Uuid::new_v4(), Uuid::new_v4());
    let first = with_serial(full_fidelity(one, 0.0), "AMR-1");
    let second = with_serial(input(two, 20.0, 0.0, false), "AMR-2");
    let task = core.begin_tick(&[first, second]).dispatches[0].task_uuid;
    core.confirm_dispatch(task, one);
    core.finish_tick();

    host.cancel(ORDER);
    let on_its_way = with_serial(on(one, task), "AMR-1");
    let second = with_serial(input(two, 20.0, 0.0, true), "AMR-2");
    for _ in 0..3 {
        let decision = tick(&mut core, &[on_its_way.clone(), second.clone()]);
        assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
    }
    assert_eq!(order_state(&core, ORDER), OrderState::Processing);
    tick(
        &mut core,
        &[with_serial(let_go(one, task), "AMR-1"), second],
    );
    assert_eq!(order_state(&core, ORDER), OrderState::Cancelled);
}

/// A person cancelled the part of an update its robot is on; a stop at once ends the rest.
/// The order ends when that robot has let its part go, not with the stop.
#[test]
fn a_stop_leaves_the_part_of_an_order_that_waits_for_its_robot() {
    let mut core = core_with_service_points();
    let host = QueuedHost::new("mes", HostSystem::Mes);
    core.set_host(Box::new(host.clone()));
    let robots = ["AMR-1".to_owned(), "AMR-2".to_owned()].to_vec();
    let release_id = "rel-9".to_owned();
    let update = OrderIntent::SoftwareUpdate { release_id, robots };
    host.submit(HostOrder::from_intent(ORDER, update));
    let one = Uuid::new_v4();
    let first = with_serial(full_fidelity(one, 0.0), "AMR-1");
    let second = with_serial(input(Uuid::new_v4(), 20.0, 0.0, false), "AMR-2");
    let task = core.begin_tick(&[first, second]).dispatches[0].task_uuid;
    core.confirm_dispatch(task, one);
    core.finish_tick();
    let part = core.mission_of_task(task).expect("its part").as_uuid();
    assert_eq!(core.cancel_mission(part), Ok(vec![(one, task)]));

    core.begin_stop(true);
    tick(&mut core, &[with_serial(on(one, task), "AMR-1")]);
    assert_eq!(order_state(&core, ORDER), OrderState::Processing);
    tick(&mut core, &[with_serial(let_go(one, task), "AMR-1")]);
    assert_eq!(order_state(&core, ORDER), OrderState::Cancelled);
}

/// A robot that took the cancel is not taken to have stopped: while it goes on saying it is
/// on the task it is told again, and past the time it may take to stop a person is called.
/// The order stays open however long that takes.
#[test]
fn a_robot_that_goes_on_with_work_taken_away_is_told_again_and_named() {
    for by in ALL {
        let mut sent = sent(by);
        let (robot, task) = (sent.robot, sent.task);
        sent.take_away(by, &on(robot, task));
        let ticks = 2 * ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS;
        let mut told = 0;
        let mut named_at = None;
        for n in 0..ticks {
            let mut report = on(robot, task);
            report.handover.heard_wall_ms = Some(i64::try_from(n).expect("few"));
            told += u64::from(stop_sent(&sent.hears(&report), robot, task));
            if named_at.is_none() && task_mismatch(&sent.core, robot).is_some() {
                named_at = Some(n * DEFAULT_TICK_DT_MS);
            }
        }
        let named_at = named_at.expect("a person is called");
        assert!(
            named_at.abs_diff(ENDED_TASK_GRACE_MS) <= 1_000,
            "{named_at}"
        );
        assert_eq!(
            task_mismatch(&sent.core, robot).as_deref(),
            Some("ended_kept")
        );
        assert!(told >= ticks * DEFAULT_TICK_DT_MS / 1_000 - 1, "{told}");
        sent.stays_open(by);
        sent.hears(&let_go(robot, task));
        sent.ended(by, &at_the_pickup());
        sent.hears(&full_fidelity(robot, 6.0));
        assert_eq!(task_mismatch(&sent.core, robot), None);
    }
}

/// A robot that said it let the task go and then says it is on it again is told to stop, and
/// a person is called if it does not. The order had ended by then.
#[test]
fn a_robot_back_on_work_it_said_it_let_go_is_told_to_stop_and_named() {
    let mut sent = sent(By::Upstream);
    let (robot, task) = (sent.robot, sent.task);
    sent.take_away(By::Upstream, &on(robot, task));
    sent.hears(&let_go(robot, task));
    sent.ended(By::Upstream, &at_the_pickup());
    sent.hears(&full_fidelity(robot, 6.0));

    assert!(stop_sent(&sent.hears(&on(robot, task)), robot, task));
    assert_eq!(task_mismatch(&sent.core, robot), None, "it may be stopping");
    sent.hears_for(ENDED_TASK_GRACE_MS + 1_000, &on(robot, task));
    assert_eq!(
        task_mismatch(&sent.core, robot).as_deref(),
        Some("ended_kept")
    );
}

/// The fleet is restarted while an order waits for its robot. The next one knows, whoever
/// took it away: it waits on past the window restored work is claimed in, names the robot
/// it waits for, tells it to stop once it is heard and ends the order by its word.
#[test]
fn an_order_taken_away_waits_on_over_a_restart() {
    for by in ALL {
        let mut before = sent(by);
        let (robot, task) = (before.robot, before.task);
        before.take_away(by, &unheard(robot, task));
        let mut snapshot = through_the_ledger(&before.core, &[unheard(robot, task)]);
        // No way of it was kept: the work it may have is enough to wait for it.
        snapshot.fleet_state.clear();

        let mut core = core_of(by);
        let host = QueuedHost::new("mes", HostSystem::Mes);
        core.set_host(Box::new(host.clone()));
        core.restore(snapshot);
        let mut sent = Sent {
            core,
            host,
            robot,
            task,
        };
        tick(&mut sent.core, &[]);
        sent.hears_for(WINDOW_MS + 1_000, &not_heard_yet(robot));
        assert_eq!(order_state(&sent.core, ORDER), OrderState::Processing);
        assert!(sent.host.status_of(ORDER).is_none(), "{by:?}: no word");
        assert!(comms_lost_alarm(&sent.core, robot).is_some(), "{by:?}");
        assert_eq!(sent.deadline_alarm_stands(), by == By::Deadline);

        assert!(stop_sent(&sent.hears(&on(robot, task)), robot, task));
        sent.hears(&let_go(robot, task));
        sent.ended(by, &at_the_pickup());
    }
}

/// An upstream takes back an order whose robot a restarted fleet has yet to hear: what was
/// read back of it may still be with that robot.
#[test]
fn an_order_taken_away_waits_for_a_robot_not_heard_since_a_restart() {
    let before = sent(By::Upstream);
    let (robot, task) = (before.robot, before.task);
    let mut snapshot = through_the_ledger(&before.core, &[on(robot, task)]);
    snapshot.withdrawals.push(ORDER.to_owned());
    snapshot.fleet_state.clear();

    let mut core = core_of(By::Upstream);
    let host = QueuedHost::new("mes", HostSystem::Mes);
    core.set_host(Box::new(host.clone()));
    core.restore(snapshot);
    let mut sent = Sent {
        core,
        host,
        robot,
        task,
    };
    tick(&mut sent.core, &[]);
    sent.hears_for(WINDOW_MS + 1_000, &not_heard_yet(robot));
    assert_eq!(order_state(&sent.core, ORDER), OrderState::Processing);
    assert!(comms_lost_alarm(&sent.core, robot).is_some());
    sent.hears(&finished(robot, 10.0, task));
    assert_eq!(sent.core.held().len(), 1, "the payload may be on it");
}

/// Work that waits for its robot's word keeps no stop from draining: nothing more of it
/// runs, and the robot leaves with the solution.
#[test]
fn an_order_that_waits_for_its_robot_holds_no_stop() {
    let mut sent = sent(By::Upstream);
    let (robot, task) = (sent.robot, sent.task);
    sent.take_away(By::Upstream, &unheard(robot, task));
    sent.core.begin_stop(false);
    sent.hears(&unheard(robot, task));
    assert!(sent.core.stop_drained());
    sent.stays_open(By::Upstream);
}

/// A person who cancels work whose payload may be aboard does not end its order: it is
/// held, as one the upstream withdraws is, and the robot is told to stop.
#[test]
fn work_a_person_cancels_with_its_payload_aboard_is_held() {
    let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
    let mission = core.missions()[0].id();
    let told = core.cancel_mission(mission.as_uuid());
    assert_eq!(told, Ok(vec![(carrier, delivery)]));
    assert!(core.held().contains_key(&mission));
    assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
}

/// A robot heard in another boot than the one it took the task in lost it with its power,
/// and need not be waited for any longer.
#[test]
fn a_robot_back_in_another_boot_does_not_have_the_work_taken_away() {
    for boot in ["one", "two"] {
        let mut core = core_of(By::Upstream);
        let host = with_upstream(&mut core, ORDER);
        let robot = Uuid::new_v4();
        let idle = heard_in(full_fidelity(robot, 0.0), "one");
        let task = core.begin_tick(&[idle]).dispatches[0].task_uuid;
        core.confirm_dispatch(task, robot);
        core.finish_tick();
        let mut sent = Sent {
            core,
            host,
            robot,
            task,
        };
        let out_of_reach = heard_in(unheard(robot, task), "one");
        sent.take_away(By::Upstream, &out_of_reach);
        sent.hears(&heard_in(full_fidelity(robot, 6.0), boot));
        if boot == "one" {
            sent.stays_open(By::Upstream);
        } else {
            sent.ended(By::Upstream, &at_the_pickup());
        }
    }
}

/// Work sent and not answered for, taken away and read back by the next fleet: a robot heard
/// steadily without it says that it never had it.
#[test]
fn a_robot_that_never_had_work_taken_away_says_so_at_once_after_a_restart() {
    let mut before = core_of(By::Upstream);
    let host = with_upstream(&mut before, ORDER);
    let robot = Uuid::new_v4();
    let idle = full_fidelity(robot, 0.0);
    let task = before.begin_tick(std::slice::from_ref(&idle)).dispatches[0].task_uuid;
    before.set_awaited_answers([(task, robot)].into());
    before.finish_tick();
    host.cancel(ORDER);
    tick(&mut before, &[silent(robot)]);
    let snapshot = through_the_ledger(&before, &[]);

    let mut core = core_of(By::Upstream);
    let host = QueuedHost::new("mes", HostSystem::Mes);
    core.set_host(Box::new(host.clone()));
    core.restore(snapshot);
    let mut sent = Sent {
        core,
        host,
        robot,
        task,
    };
    tick(&mut sent.core, &[]);
    assert_eq!(order_state(&sent.core, ORDER), OrderState::Processing);
    for _ in 0..3 {
        sent.hears(&idle);
    }
    sent.ended(By::Upstream, &at_the_pickup());
}

/// A restarted fleet that no roster gives the robot of work taken away waits for it as long
/// as it waits for any. Then nobody will ever say what became of the work.
#[test]
fn an_order_taken_away_ends_where_no_roster_names_its_robot_after_a_restart() {
    let mut before = sent(By::Upstream);
    let (robot, task) = (before.robot, before.task);
    before.take_away(By::Upstream, &unheard(robot, task));
    let snapshot = through_the_ledger(&before.core, &[unheard(robot, task)]);

    let mut core = core_of(By::Upstream);
    let host = QueuedHost::new("mes", HostSystem::Mes);
    core.set_host(Box::new(host.clone()));
    core.restore(snapshot);
    for _ in 0..WINDOW_MS / DEFAULT_TICK_DT_MS - 1 {
        tick(&mut core, &[]);
    }
    assert_eq!(order_state(&core, ORDER), OrderState::Processing);
    for _ in 0..3 {
        tick(&mut core, &[]);
    }
    let sent = Sent {
        core,
        host,
        robot,
        task,
    };
    sent.ended(By::Upstream, &HostPayloadLocation::Unknown);
}

/// Neither a new world that lacks its places, nor a stop at once, nor setting apart the
/// orders the runs before may have died of says what the robot of work taken away did.
#[test]
fn an_order_that_waits_for_its_robot_waits_through_a_swap_a_stop_and_a_quarantine() {
    for what in ["swap", "stop", "quarantine"] {
        let mut sent = sent(By::Upstream);
        let (robot, task) = (sent.robot, sent.task);
        sent.take_away(By::Upstream, &unheard(robot, task));
        match what {
            "swap" => {
                let (_, zones) = line_world();
                let nodes = vec![node("Z1", 0.0, 0.0), node("Z2", 5.0, 0.0)];
                let links = two_way("Z", "Z1", "Z2");
                let graph = RouteGraph::from_nodes_and_links(nodes, &links);
                sent.core.reserve_world(parts_of(graph, zones));
            }
            "stop" => assert!(sent.core.begin_stop(true).is_empty()),
            _ => {
                let order = sent.core.orders()[0].order().id().as_uuid();
                assert_eq!(sent.core.quarantine_order(order), 0);
            }
        }
        sent.hears(&unheard(robot, task));
        assert!(!sent.core.world_reserved(), "{what}: nothing held it back");
        sent.stays_open(By::Upstream);
        sent.hears(&let_go(robot, task));
        sent.ended(By::Upstream, &at_the_pickup());
    }
}

/// A robot that says it has no work and drives on may well be on what was taken away from
/// it: that it says nothing of it settles nothing before it stands. Its order would be said
/// to be over, with the payload where it was.
#[test]
fn an_order_taken_away_stays_open_while_its_robot_drives_on_without_a_word_of_it() {
    for speed_unsaid in [false, true] {
        for by in ALL {
            let mut sent = sent(by);
            let (robot, task) = (sent.robot, sent.task);
            sent.take_away(by, &on(robot, task));
            let mut drives = full_fidelity(robot, 5.0);
            drives.placing.motion = PlaceMotion::MovesUnsaid;
            if !speed_unsaid {
                drives.placing.motion = PlaceMotion::Moves;
                drives.drive.speed = 0.4;
            }
            // Found moving with no order, and told to stand, in the meantime.
            for _ in 0..5 * WINDOW_MS / DEFAULT_TICK_DT_MS {
                drives.position.0 += 0.08;
                sent.hears(&drives);
            }
            assert!(sent.core.is_stray(robot), "{by:?}");
            sent.stays_open(by);

            drives.placing.motion = PlaceMotion::Stands;
            drives.drive.speed = 0.0;
            drives.paused = true;
            sent.hears_for(WINDOW_MS - 2 * DEFAULT_TICK_DT_MS, &drives);
            sent.stays_open(by);
            sent.hears_for(4 * DEFAULT_TICK_DT_MS, &drives);
            sent.ended(by, &at_the_pickup());
        }
    }
}

/// Work taken away is no order to its robot: one that names it and drives on past the time
/// it may take to stop is told to stand, whatever cancels it was sent.
#[test]
fn a_robot_that_drives_on_with_work_taken_away_is_told_to_stand() {
    for by in ALL {
        let mut sent = sent(by);
        let (robot, task) = (sent.robot, sent.task);
        sent.take_away(by, &on(robot, task));
        let mut drives = on(robot, task);
        drives.placing.motion = PlaceMotion::Moves;
        drives.drive.speed = 0.4;
        let mut paused = 0;
        for _ in 0..40_000 / DEFAULT_TICK_DT_MS {
            drives.position.0 += 0.08;
            let decision = sent.hears(&drives);
            paused += usize::from(sent_to(&decision, robot, &Interrupt::Pause));
        }
        assert!(paused >= 5, "{by:?}: {paused}");
        assert!(sent.core.is_stray(robot), "{by:?}");
        assert_eq!(
            task_mismatch(&sent.core, robot).as_deref(),
            Some("ended_kept")
        );
        sent.stays_open(by);
    }
}

/// The way of an order taken away is kept for as long as the order waits for its robot: one
/// that drives on with no word of it drives that way, whether it named the task as the order
/// was taken away or had left it out by then.
#[test]
fn the_way_of_an_order_taken_away_is_kept_for_as_long_as_the_order_waits() {
    for named in [true, false] {
        for by in ALL {
            let mut sent = sent(by);
            let (robot, task) = (sent.robot, sent.task);
            let last = if named {
                on(robot, task)
            } else {
                drives(robot)
            };
            sent.hears(&last);
            sent.take_away(by, &last);
            let mut says = drives(robot);
            for _ in 0..2 * WINDOW_MS / DEFAULT_TICK_DT_MS {
                sent.hears(&says);
                let way = sent.core.unheard_ways.get(&robot);
                assert_eq!(way.map(|way| way.task), Some(task), "{by:?} {named}");
            }
            sent.stays_open(by);
            says.placing.motion = PlaceMotion::Stands;
            says.drive.speed = 0.0;
            sent.hears_for(WINDOW_MS + 2 * DEFAULT_TICK_DT_MS, &says);
            sent.ended(by, &at_the_pickup());
            assert!(sent.core.unheard_ways.is_empty(), "{by:?} {named}");
        }
    }
}

/// The way of work called off is kept past the robot's word that it let the task go until it
/// has come to a stand on it. So is that of work held with its payload aboard, though the
/// robot had left the task out by then.
#[test]
fn the_way_of_work_called_off_is_kept_until_its_robot_stands() {
    let mut sent = sent(By::Upstream);
    let (robot, task) = (sent.robot, sent.task);
    sent.take_away(By::Upstream, &on(robot, task));
    let mut says = drives(robot);
    says.task_events = let_go(robot, task).task_events;
    sent.hears(&says);
    sent.ended(By::Upstream, &at_the_pickup());
    sent.hears(&drives(robot));
    assert!(sent.core.unheard_ways.contains_key(&robot));
    sent.hears(&full_fidelity(robot, 6.0));
    assert!(sent.core.unheard_ways.is_empty());

    let (mut core, host, carrier, delivery) = transport_past_the_pickup();
    tick(&mut core, &[drives(carrier)]);
    host.cancel("MES-H");
    for _ in 0..3 {
        tick(&mut core, &[drives(carrier)]);
        assert_eq!(core.held().len(), 1);
        let way = core.unheard_ways.get(&carrier);
        assert_eq!(way.map(|way| way.task), Some(delivery));
    }
    tick(&mut core, &[full_fidelity(carrier, 12.0)]);
    assert!(core.unheard_ways.is_empty());
}

/// A dispatch whose answer was lost may be what a robot that drives with no word of it is
/// on: its order is not over and no other robot is given it before the robot stands.
#[test]
fn a_robot_that_drives_without_a_word_of_it_may_have_the_dispatch_it_did_not_answer() {
    for taken_away in [true, false] {
        let mut sent = unanswered();
        let (robot, task) = (sent.robot, sent.task);
        let mut says = drives(robot);
        says.available = false;
        if taken_away {
            sent.host.cancel(ORDER);
        }
        let doubted = RobotInput {
            settling: true,
            ..says.clone()
        };
        let other = full_fidelity(Uuid::new_v4(), 0.0);
        let goes_out = |sent: &TickDecision| sent.dispatches.iter().any(|d| d.task_uuid == task);
        tick(&mut sent.core, &[doubted, other.clone()]);
        for _ in 0..2 * WINDOW_MS / DEFAULT_TICK_DT_MS {
            let decision = tick(&mut sent.core, &[says.clone(), other.clone()]);
            assert!(!goes_out(&decision), "{taken_away}: it may be on it");
            assert_eq!(sent.core.sent_unanswered(task), Some(robot));
        }
        sent.stays_open(By::Upstream);

        let stands = full_fidelity(robot, 5.0);
        let decision = tick(&mut sent.core, &[stands, other]);
        assert_eq!(goes_out(&decision), !taken_away, "it never had it");
        if taken_away {
            sent.ended(By::Upstream, &at_the_pickup());
        }
    }
}

/// Work under way, not taken away, of a robot that drives on with no word of it is not taken
/// for lost while it drives. Past the time that takes for one that stands, the robot is told
/// to stand and a person is called; from there the work is lost as any is.
#[test]
fn work_is_not_taken_for_lost_while_its_robot_drives() {
    let mut sent = sent(By::Upstream);
    let robot = sent.robot;
    let mut says = drives(robot);
    says.available = false;
    let mut paused = false;
    for _ in 0..4 * WINDOW_MS / DEFAULT_TICK_DT_MS {
        says.position.0 += 0.02;
        let decision = sent.hears(&says);
        paused |= sent_to(&decision, robot, &Interrupt::Pause);
        sent.stays_open(By::Upstream);
        paused |= sent.core.is_stray(robot);
    }
    assert!(paused, "it is told to stand");
    assert_eq!(
        task_mismatch(&sent.core, robot).as_deref(),
        Some("no_task"),
        "a person is called"
    );
    says.placing.motion = PlaceMotion::Stands;
    says.drive.speed = 0.0;
    says.paused = true;
    sent.hears_for(WINDOW_MS - 2 * DEFAULT_TICK_DT_MS, &says);
    sent.stays_open(By::Upstream);
    sent.hears_for(4 * DEFAULT_TICK_DT_MS, &says);
    let told = sent.host.status_of(ORDER).expect("it ended");
    assert_eq!(told.state, HostOrderState::Failed);
}

/// The same for work a restart read back, its way with it: a robot heard on the move with
/// no word of the work has not left it, whenever the window restored work is claimed in ends.
#[test]
fn restored_work_waits_while_its_robot_drives_without_a_word_of_it() {
    let before = sent(By::Upstream);
    let (robot, task) = (before.robot, before.task);
    let snapshot = through_the_ledger(&before.core, &[on(robot, task)]);
    let mut core = core_of(By::Upstream);
    let host = QueuedHost::new("mes", HostSystem::Mes);
    core.set_host(Box::new(host.clone()));
    core.restore(snapshot);
    let mut sent = Sent {
        core,
        host,
        robot,
        task,
    };
    let mut says = drives(robot);
    says.available = false;
    for _ in 0..2 * WINDOW_MS / DEFAULT_TICK_DT_MS {
        sent.hears(&says);
        assert_eq!(order_state(&sent.core, ORDER), OrderState::Processing);
        assert!(sent.core.unheard_ways.contains_key(&robot));
    }
    says.placing.motion = PlaceMotion::Stands;
    says.drive.speed = 0.0;
    sent.hears_for(WINDOW_MS - 2 * DEFAULT_TICK_DT_MS, &says);
    assert_eq!(order_state(&sent.core, ORDER), OrderState::Processing);
    sent.hears_for(4 * DEFAULT_TICK_DT_MS, &says);
    assert_eq!(order_state(&sent.core, ORDER), OrderState::Failed);
}

/// Only a robot that moves and names no work the fleet has for it may be on work it does not
/// name.
#[test]
fn a_robot_on_the_move_that_names_its_work_leaves_none_out() {
    let mut core = core_with_world();
    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
    let to = ParkMove {
        task,
        node: "B".to_owned(),
        accepted: true,
        keeps_off_ends: false,
        aside: false,
    };
    core.wait_moves.insert(robot, to);
    let names = |task| RobotInput {
        reported_executing: task,
        ..drives(robot)
    };
    assert!(core.may_work_unsaid(&names(None)));
    assert!(core.may_work_unsaid(&names(Some(Uuid::new_v4()))));
    assert!(!core.may_work_unsaid(&names(Some(task))));
    assert!(!core.may_work_unsaid(&full_fidelity(robot, 0.0)));

    core.note_unsaid_drives(&[names(None)]);
    assert!(core.drove_unsaid(robot));
    core.note_unsaid_drives(&[names(Some(task))]);
    assert!(!core.drove_unsaid(robot), "it says what it drives for");
}

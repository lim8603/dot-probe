//! Work at a dock given to a robot that stands on the link into it, as one stopped on its way
//! out does. A robot runs its handshake from the dock's entry node, so it backs out to that
//! node first, by the link back out, and comes in again.

use super::super::tests::{
    announcing_drive, core_at_dock, core_at_dock_with, driving, equipment_port, handed_over, input,
    loader, pinned, pinned_steps_order, standing, tick, ticks_in_limit, with_serial,
};
use super::super::{
    DRIVE_STALLED_CODE, FleetCore, Overrides, ProtocolExecutor, ROUTE_UNAVAILABLE_CODE, RobotInput,
    RobotTaskEvent, TaskSpec, Uuid,
};
use crate::host_queue::QueuedHost;
use probe_charger::StubCharger;
use probe_fleet_interface::{CONTRACT_VERSION, capability};
use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind, HostSystem};

/// Between the entry node `B` (20) and the contact node `D` (21.5).
const PART_WAY: f64 = 20.8;

fn core() -> FleetCore {
    let port = equipment_port(ProtocolExecutor::Robot);
    core_at_dock_with(port, vec![pinned("p-1")], 0.0)
}

/// Past the entry node's arrival radius (0.2 m), by less than what is read as at the node.
const JUST_PAST_ENTRY: f64 = 20.22;

/// Short of the contact node's arrival radius, by less than what is read as at the node.
const JUST_OFF_CONTACT: f64 = 21.28;

/// A robot named `R-1` at `x`, facing into the dock, which sets off from mid-link if it `joins`.
fn robot(x: f64, joins: bool, load: Option<bool>) -> RobotInput {
    let mut robot = announcing_drive(loader(Uuid::from_u128(7), x), false);
    robot.capabilities.add(capability::PIO_RF);
    if let Some(announce) = &mut robot.handover.announce {
        let has = [
            capability::NAVIGATION,
            capability::LOAD_HANDLING,
            capability::PIO_RF,
        ];
        announce.capabilities = has.map(str::to_owned).into();
        if let Some(drive) = &mut announce.drive {
            drive.joins_links = joins;
        }
    }
    robot.reported_load = load;
    with_serial(robot, "R-1")
}

/// What goes out first of an order of one `step` at the port in the dock.
fn first_sent(core: &mut FleetCore, step: HostStepKind, robot: &RobotInput) -> Option<Vec<String>> {
    pinned_steps_order(core, "MES-1", "R-1", vec![(step, "P-RACK")]);
    let robots = std::slice::from_ref(robot);
    let mut sent = tick(core, robots).dispatches;
    sent.extend(tick(core, robots).dispatches);
    let first = sent.into_iter().next()?;
    assert_eq!(first.spec.starts_on_link, first.spec.route.len() == 3);
    Some(first.spec.route)
}

/// A pick and a drop go out by the entry node, the robot backing out to it first. One that
/// does not set off from mid-link docks its own way and drives on.
#[test]
fn work_given_part_way_into_its_dock_goes_out_by_the_entry_node() {
    for (step, load) in [
        (HostStepKind::Pick, Some(false)),
        (HostStepKind::Drop, Some(true)),
    ] {
        let out = first_sent(&mut core(), step, &robot(PART_WAY, true, load));
        assert_eq!(out.expect("it goes out"), ["D", "B", "D"], "{step:?}");
        let out = first_sent(&mut core(), step, &robot(PART_WAY, false, load));
        assert_eq!(out.expect("it goes out"), ["D"], "{step:?}");
    }
}

/// Every way to the dock begins at the entry node, whoever asks for it: a charge, or a robot
/// chosen by how near it is. The way to any other place is out of the dock as it was.
#[test]
fn the_way_to_a_dock_from_within_begins_at_its_entry_node() {
    let core = core_at_dock();
    let world = core.world.as_ref().expect("a world");
    let entry = Some(("B".to_owned(), Some("D".to_owned())));
    for place in ["P-DOCK", "D", "B", "A"] {
        let start = world.start_toward(&robot(PART_WAY, true, None), place);
        assert_eq!(start, entry, "{place}");
    }
    // At the contact node it comes out by itself, and short of the entry node drives on.
    let start = world.start_toward(&robot(21.5, true, None), "P-DOCK");
    assert_eq!(start, Some(("D".to_owned(), None)));
    let start = world.start_toward(&robot(15.0, true, None), "P-DOCK");
    assert_eq!(start, Some(("B".to_owned(), Some("M".to_owned()))));
}

/// With no link back out there is no way to begin the work: nothing is sent that the robot
/// would refuse again and again, and the alarm says that there is no way.
#[test]
fn with_no_way_back_out_the_work_waits_under_the_alarm_of_no_way() {
    for x in [JUST_PAST_ENTRY, PART_WAY, JUST_OFF_CONTACT] {
        let mut core = core();
        core.set_overrides(Overrides::from_wire([("link", "BD~r", false)]));
        let robot = robot(x, true, Some(false));
        let sent = first_sent(&mut core, HostStepKind::Pick, &robot);
        assert_eq!(sent, None, "{x}");
        let mut alarms = core.active_alarms();
        let alarm = alarms.find(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE);
        assert_eq!(alarm.expect("it stands").params["orders"], "MES-1", "{x}");
    }
}

/// In the dock a robot sets off for the dock by the link back out or not at all: turned across
/// that link, or beside the contact node, it is no more at a node than part way in, and the
/// robot says the same of itself. Docked, it starts where it stands.
#[test]
fn a_robot_in_the_dock_that_cannot_back_out_has_no_way_to_begin() {
    let core = core_at_dock();
    let world = core.world.as_ref().expect("a world");
    let at = |x: f64, y: f64, theta: f64| {
        let mut robot = robot(x, true, None);
        robot.position.1 = y;
        robot.theta = theta;
        robot
    };
    for inside in [
        at(JUST_PAST_ENTRY, 0.0, 0.5),
        at(JUST_OFF_CONTACT, 0.0, 0.5),
        at(21.5, 0.22, 0.0),
        at(21.5, 0.0, 0.5),
    ] {
        let stands = (inside.position, inside.theta);
        assert_eq!(world.start_toward(&inside, "P-DOCK"), None, "{stands:?}");
        assert!(world.start_toward(&inside, "A").is_some(), "{stands:?}");
    }
    let contact = Some(("D".to_owned(), None));
    for docked in [at(21.5, 0.0, 0.0), at(21.5, 0.19, 0.08)] {
        assert_eq!(world.start_toward(&docked, "P-DOCK"), contact);
    }
}

/// A way out of the dock is a drive along a link, from beside a node of it as from part way in:
/// it is not sent before it can be told what the robot would meet there.
#[test]
fn a_robot_is_not_backed_out_before_its_way_can_be_judged() {
    for x in [JUST_PAST_ENTRY, PART_WAY, JUST_OFF_CONTACT] {
        let mut core = core();
        let robot = robot(x, true, Some(false));
        let robots = std::slice::from_ref(&robot);
        let worked_out = core.link_stretches_worked_out_again();
        assert_eq!(first_sent(&mut core, HostStepKind::Pick, &robot), None);
        drop(worked_out);
        let sent = (0..3).find_map(|_| tick(&mut core, robots).dispatches.pop());
        assert_eq!(sent.expect("it goes out").spec.route, ["D", "B", "D"]);
    }
}

/// Put down within a hair of the entry node, a robot does not back out onto it while another is
/// let drive there.
#[test]
fn a_robot_beside_the_entry_node_does_not_back_out_onto_one_let_to_another() {
    let mut core = core();
    let at = |x: f64, task: Option<Uuid>| {
        let other = match task {
            Some(task) => driving(Uuid::from_u128(8), x, task),
            None => input(Uuid::from_u128(8), x, 0.0, true),
        };
        with_serial(handed_over(other, CONTRACT_VERSION, &[]), "OTHER")
    };
    pinned_steps_order(&mut core, "MES-2", "OTHER", vec![(HostStepKind::Move, "B")]);
    let mut sent = tick(&mut core, &[at(10.0, None)]).dispatches;
    let drive = sent.pop().expect("it is sent to the entry node");
    core.confirm_dispatch(drive.task_uuid, drive.robot_id);
    let other = at(12.0, Some(drive.task_uuid));
    tick(&mut core, std::slice::from_ref(&other));

    pinned_steps_order(
        &mut core,
        "MES-1",
        "R-1",
        vec![(HostStepKind::Pick, "P-RACK")],
    );
    let within = robot(JUST_PAST_ENTRY, true, Some(false));
    for _ in 0..3 {
        let sent = tick(&mut core, &[within.clone(), other.clone()]).dispatches;
        assert!(sent.is_empty(), "{sent:?}");
    }
}

/// A charger in the dock is no other place: a robot short of its contacts comes in again by the
/// entry node, and only one that stands docked charges where it is.
#[test]
fn a_charge_in_the_dock_begins_where_the_robot_is_docked_only() {
    let routes = [
        (JUST_PAST_ENTRY, true),
        (PART_WAY, true),
        (JUST_OFF_CONTACT, true),
        (21.31, false),
        (21.5, false),
    ];
    for has_way_out in [true, false] {
        for (x, drives) in routes {
            let mut core = core()
                .with_charger(Box::new(StubCharger::new("EQ-1", (21.5, 0.0), 7_000.0)))
                .with_energy_policy(0.3, 0.9);
            if !has_way_out {
                core.set_overrides(Overrides::from_wire([("link", "BD~r", false)]));
            }
            let mut low = robot(x, true, Some(false));
            low.capabilities.add(capability::CHARGE_CONTACTOR);
            let announce = low.handover.announce.as_mut().expect("announced");
            let fitted = capability::CHARGE_CONTACTOR.to_owned();
            announce.capabilities.push(fitted);
            (low.battery, low.battery_said) = (0.2, true);
            let sent = tick(&mut core, std::slice::from_ref(&low)).dispatches.pop();
            if drives && !has_way_out {
                assert!(sent.is_none(), "{x}: {sent:?}");
                continue;
            }
            let sent = sent.expect("it goes to charge").spec;
            let (kind, route) = if drives {
                ("navigate", vec!["D", "B", "D"])
            } else {
                ("charge", Vec::new())
            };
            assert_eq!(sent.task_type, kind, "{x}");
            assert_eq!(sent.route, route, "{x}");
        }
    }
}

/// Another robot at the entry node keeps it in: nothing goes out until that one is gone, and
/// past the stall limit the alarm names it.
#[test]
fn a_robot_kept_from_backing_out_stands_under_the_stall_alarm() {
    let mut core = core();
    let within = robot(PART_WAY, true, Some(false));
    let other = handed_over(
        input(Uuid::from_u128(8), 20.0, 0.0, false),
        CONTRACT_VERSION,
        &[],
    );
    let mut robots = [within, with_serial(other, "OTHER")];
    pinned_steps_order(
        &mut core,
        "MES-1",
        "R-1",
        vec![(HostStepKind::Pick, "P-RACK")],
    );
    core.drive_stall_timeout_ms = 1_000;
    for _ in 0..ticks_in_limit() + 3 {
        assert!(tick(&mut core, &robots).dispatches.is_empty());
    }
    let alarm = standing(&core, DRIVE_STALLED_CODE, robots[0].robot_id).expect("it stands");
    assert_eq!(alarm.params["holders"], "OTHER");
    robots[1].position = (0.0, 0.0);
    let sent = tick(&mut core, &robots).dispatches;
    assert_eq!(sent[0].spec.route, ["D", "B", "D"]);
}

/// What goes out of an order of one `step` at the port in the dock once the drive there has
/// ended, with `robot` standing where it says by then.
fn sent_after_the_drive(
    core: &mut FleetCore,
    step: HostStepKind,
    mut robot: RobotInput,
) -> Option<TaskSpec> {
    pinned_steps_order(core, "MES-1", "R-1", vec![(step, "P-RACK")]);
    let mut driven = robot.clone();
    driven.position = (10.0, 0.0);
    let mut sent = tick(core, std::slice::from_ref(&driven)).dispatches;
    sent.extend(tick(core, std::slice::from_ref(&driven)).dispatches);
    let drive = sent.pop().expect("the drive goes out");
    assert_eq!(drive.spec.task_type, "navigate");
    core.confirm_dispatch(drive.task_uuid, drive.robot_id);
    let (robot_id, task_id) = (drive.robot_id, drive.task_uuid);
    robot.task_events = vec![
        RobotTaskEvent::TaskStarted { robot_id, task_id },
        RobotTaskEvent::TaskCompleted { robot_id, task_id },
    ];
    let mut sent = tick(core, std::slice::from_ref(&robot)).dispatches;
    robot.task_events.clear();
    sent.extend(tick(core, std::slice::from_ref(&robot)).dispatches);
    sent.into_iter().next().map(|work| work.spec)
}

/// The pick or drop itself, its drive done, goes out by the entry node as the drive does, from
/// anywhere between the two nodes: from within a hair of either too, where the robot reads
/// itself in the dock though it counts as at the node for all else. On a node it starts there.
#[test]
fn the_work_itself_goes_out_by_the_entry_node_from_all_along_the_link() {
    let kinds = [
        (HostStepKind::Pick, "pick", Some(false)),
        (HostStepKind::Drop, "drop", Some(true)),
    ];
    for (step, kind, load) in kinds {
        for (x, route) in [
            (20.0, vec!["B", "D"]),
            (20.19, vec!["B", "D"]),
            (JUST_PAST_ENTRY, vec!["D", "B", "D"]),
            (PART_WAY, vec!["D", "B", "D"]),
            (JUST_OFF_CONTACT, vec!["D", "B", "D"]),
            (21.31, vec!["D"]),
        ] {
            let sent = sent_after_the_drive(&mut core(), step, robot(x, true, load));
            let sent = sent.expect("it goes out");
            assert_eq!(sent.task_type, kind, "{x}");
            assert_eq!(sent.route, route, "{kind} from {x}");
            assert_eq!(sent.starts_on_link, route.len() == 3, "{kind} from {x}");
        }
    }
}

/// Every way into the dock from just off either node of it, a charge as well, is by the entry
/// node. Any other robot there starts at the node: one short of the entry node or beside it,
/// one bound elsewhere, and one that does not join links, which docks its own way.
#[test]
fn just_off_a_node_of_the_dock_only_the_way_into_it_starts_on_the_link() {
    let core = core_at_dock();
    let world = core.world.as_ref().expect("a world");
    let out = Some(("B".to_owned(), Some("D".to_owned())));
    for x in [JUST_PAST_ENTRY, JUST_OFF_CONTACT] {
        let start = world.start_toward(&robot(x, true, None), "P-DOCK");
        assert_eq!(start, out, "{x}");
    }
    let entry = Some(("B".to_owned(), None));
    let mut beside = robot(20.0, true, None);
    beside.position.1 = 0.22;
    for at in [robot(19.78, true, None), beside] {
        assert_eq!(world.start_toward(&at, "P-DOCK"), entry);
    }
    let start = world.start_toward(&robot(JUST_PAST_ENTRY, true, None), "A");
    assert_eq!(start, entry);
    let start = world.start_toward(&robot(JUST_PAST_ENTRY, false, None), "P-DOCK");
    assert_eq!(start, entry);
}

/// With no link back out the pick or drop itself waits under the alarm of no way, as its drive
/// does: sent with no route, the robot would fail it.
#[test]
fn work_with_no_way_back_out_is_held_as_its_drive_is() {
    for (step, load) in [
        (HostStepKind::Pick, Some(false)),
        (HostStepKind::Drop, Some(true)),
    ] {
        for x in [JUST_PAST_ENTRY, PART_WAY, JUST_OFF_CONTACT] {
            let mut core = core();
            core.set_overrides(Overrides::from_wire([("link", "BD~r", false)]));
            let sent = sent_after_the_drive(&mut core, step, robot(x, true, load));
            assert!(sent.is_none(), "{step:?} from {x}: {sent:?}");
            let mut alarms = core.active_alarms();
            let alarm = alarms.find(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE);
            assert_eq!(alarm.expect("it stands").params["orders"], "MES-1");
        }
    }
}

/// Docked by the contact node's radius and beside the way out, or past the node, a robot does not
/// come out by itself to start a pick or a drop, and refuses it each time: none is sent, and the
/// alarm says that there is no way. Its charge begins there, and so does work it runs no
/// handshake for. A drive to anywhere else goes out from there as ever.
#[test]
fn a_robot_docked_beside_the_way_out_is_given_no_transfer_there() {
    let robot_at = |x: f64, y: f64| {
        let mut robot = robot(x, true, Some(false));
        robot.position.1 = y;
        robot
    };
    for (x, y, starts) in [
        (21.5, 0.04, true),
        (21.54, 0.0, true),
        (21.5, 0.06, false),
        (21.5, -0.19, false),
        (21.56, 0.0, false),
    ] {
        let robot = robot_at(x, y);
        for (step, load) in [
            (HostStepKind::Pick, Some(false)),
            (HostStepKind::Drop, Some(true)),
        ] {
            let mut core = core();
            let robot = RobotInput {
                reported_load: load,
                ..robot.clone()
            };
            let sent = first_sent(&mut core, step, &robot);
            let there = starts.then(|| vec!["D".to_owned()]);
            assert_eq!(sent, there, "{step:?} at {x}, {y}");
            let mut alarms = core.active_alarms();
            let alarm = alarms.any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE);
            assert_eq!(alarm, !starts, "{step:?} at {x}, {y}");
            let sent = sent_after_the_drive(&mut self::core(), step, robot);
            assert_eq!(sent.is_some(), starts, "the {step:?} itself at {x}, {y}");
        }
        let core = core();
        let world = core.world.as_ref().expect("a world");
        assert!(!world.in_its_dock(&robot, "D"), "docked, for a charge");
        let contact = Some(("D".to_owned(), None));
        assert_eq!(world.start_toward(&robot, "D"), contact);
        assert_eq!(world.start_toward(&robot, "A"), contact);
        let by_fleet = core_at_dock_with(equipment_port(ProtocolExecutor::Fleet), vec![], 0.0);
        let world = by_fleet.world.as_ref().expect("a world");
        assert_eq!(world.start_toward(&robot, "P-RACK"), contact);
    }
}

/// A robot docked beside the way out, and another that is free on the way to the dock.
fn beside_and_free() -> [RobotInput; 2] {
    let mut beside = robot(21.5, true, Some(false));
    beside.position.1 = 0.1;
    let mut other = with_serial(robot(10.0, true, Some(false)), "R-2");
    other.robot_id = Uuid::from_u128(8);
    if let Some(announce) = &mut other.handover.announce {
        announce.robot_id = other.robot_id;
    }
    [beside, other]
}

/// Work that names the robot beside the way out waits under the alarm that there is no way,
/// though another robot has one.
#[test]
fn work_that_names_a_robot_beside_the_way_out_waits_under_the_alarm() {
    let mut core = core();
    pinned_steps_order(
        &mut core,
        "MES-1",
        "R-1",
        vec![(HostStepKind::Pick, "P-RACK")],
    );
    let robots = beside_and_free();
    for _ in 0..3 {
        assert!(tick(&mut core, &robots).dispatches.is_empty());
    }
    let mut alarms = core.active_alarms();
    assert!(alarms.any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE));
}

/// Work that names no robot goes to one that can begin it, though the one in the dock is
/// nearest: at once, not after the one in the dock was tried.
#[test]
fn work_at_a_dock_does_not_wait_for_a_robot_beside_the_way_out_of_it() {
    let mut core = core();
    let host = QueuedHost::new("mes", HostSystem::Mes);
    core.set_host(Box::new(host.clone()));
    let order = HostOrder::new("MES-1", "P-RACK", "A", "pallet");
    let steps = vec![
        HostOrderStep::new(HostStepKind::Pick, "P-RACK"),
        HostOrderStep::new(HostStepKind::Drop, "A"),
    ];
    host.submit(order.with_steps(steps));
    let robots = beside_and_free();
    let sent = tick(&mut core, &robots).dispatches.pop();
    assert_eq!(sent.expect("it goes out").robot_id, robots[1].robot_id);
}

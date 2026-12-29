//! Work at a dock given to a robot that stands on the link into it, as one stopped on its way
//! out does. A robot runs its handshake from the dock's entry node, so it backs out to that
//! node first, by the link back out, and comes in again.

use super::super::tests::{
    announcing_drive, core_at_dock, core_at_dock_with, equipment_port, handed_over, input, loader,
    pinned, pinned_steps_order, standing, tick, ticks_in_limit, with_serial,
};
use super::super::{
    DRIVE_STALLED_CODE, FleetCore, Overrides, ProtocolExecutor, ROUTE_UNAVAILABLE_CODE, RobotInput,
    RobotTaskEvent, TaskSpec, Uuid,
};
use probe_fleet_interface::{CONTRACT_VERSION, capability};
use probe_host_interface::HostStepKind;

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
    let mut core = core();
    core.set_overrides(Overrides::from_wire([("link", "BD~r", false)]));
    let robot = robot(PART_WAY, true, Some(false));
    assert_eq!(first_sent(&mut core, HostStepKind::Pick, &robot), None);
    let mut alarms = core.active_alarms();
    let alarm = alarms.find(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE);
    assert_eq!(alarm.expect("it stands").params["orders"], "MES-1");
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
        let mut core = core();
        core.set_overrides(Overrides::from_wire([("link", "BD~r", false)]));
        let sent = sent_after_the_drive(&mut core, step, robot(PART_WAY, true, load));
        assert!(sent.is_none(), "{step:?}: {sent:?}");
        let mut alarms = core.active_alarms();
        let alarm = alarms.find(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE);
        assert_eq!(alarm.expect("it stands").params["orders"], "MES-1");
    }
}

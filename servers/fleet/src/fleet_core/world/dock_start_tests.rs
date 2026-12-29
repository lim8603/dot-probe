//! Work at a dock given to a robot that stands on the link into it, as one stopped on its way
//! out does. A robot runs its handshake from the dock's entry node, so it backs out to that
//! node first, by the link back out, and comes in again.

use super::super::tests::{
    announcing_drive, core_at_dock, core_at_dock_with, equipment_port, handed_over, input, loader,
    pinned, pinned_steps_order, standing, tick, ticks_in_limit, with_serial,
};
use super::super::{
    DRIVE_STALLED_CODE, FleetCore, Overrides, ProtocolExecutor, ROUTE_UNAVAILABLE_CODE, RobotInput,
    Uuid,
};
use probe_fleet_interface::{CONTRACT_VERSION, capability};
use probe_host_interface::HostStepKind;

/// Between the entry node `B` (20) and the contact node `D` (21.5).
const PART_WAY: f64 = 20.8;

fn core() -> FleetCore {
    let port = equipment_port(ProtocolExecutor::Robot);
    core_at_dock_with(port, vec![pinned("p-1")], 0.0)
}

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

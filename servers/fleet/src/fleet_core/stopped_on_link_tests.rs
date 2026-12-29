//! A robot that has stopped on a link with nothing to drive: which nodes it keeps from others,
//! and that once it can drive on it takes none another has come to.

use super::tests::{
    core_on_line, handed_over, hold_release, input, link, move_to, nav_mission_to, node,
    release_grew, tick, two_way,
};
use super::tests::{named_off, off_at};
use super::{
    CONTRACT_VERSION, DEFAULT_TICK_DT_MS, FleetCore, ReleaseHeld, RobotFaultState, RobotInput,
    RouteGraph, RouteSent, STOPPED_AFTER_MS, UnheardWay, Uuid,
};
use crate::node_pairs::Footprint;
use crate::place_check::PlaceMotion;
use probe_world::RouteLink;

const BODY: Footprint = Footprint {
    length_m: 1.2,
    width_m: 0.8,
    field_side_margin_m: 0.2,
    field_front_margin_m: 0.3,
};
/// How far from `W` the robot has stopped, m, of the 15 to `E`.
const PART_WAY: f64 = 2.5;

const ON_A_WAY: &str = "may be on a way it was let drive";

/// `W` and `E` with a link each way between them, and a way from `S` past `E` on to `N`. A
/// robot stands faulted `at` m along the link from `W`, with no work; another is on its way
/// from `S` to `N`, let on nowhere yet.
fn stopped_on_the_link(at: f64) -> (FleetCore, [RobotInput; 2]) {
    let links = two_way("WE", "W", "E").to_vec();
    stopped_on(links, at, &["S", "E", "N"], (15.0, -12.0))
}

/// [`stopped_on_the_link`] with `links` between `W` and `E`, the other robot at `from` on its
/// way along `way`.
fn stopped_on(
    links: Vec<RouteLink>,
    at: f64,
    way: &[&str],
    from: (f64, f64),
) -> (FleetCore, [RobotInput; 2]) {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("W", 0.0, 0.0),
            node("E", 15.0, 0.0),
            node("S", 15.0, -12.0),
            node("N", 15.0, 12.0),
        ],
        &[links, vec![link("SE", "S", "E"), link("EN", "E", "N")]].concat(),
    );
    let mut core = core_on_line(&graph, Vec::new());
    let robot = |x, y| RobotInput {
        footprint: Some(BODY),
        ..handed_over(input(Uuid::new_v4(), x, y, false), CONTRACT_VERSION, &[])
    };
    let mut stopped = robot(at, 0.0);
    stopped.reported_fault = RobotFaultState::Fault;
    let (mut goes, to) = (robot(from.0, from.1), move_to("N", true));
    let way = way.iter().map(|node| (*node).to_owned()).collect();
    hold_release(&mut core, goes.robot_id, to.task, way, 0);
    core.releases
        .get_mut(&goes.robot_id)
        .expect("let on")
        .attempt = 0;
    (goes.reported_task, goes.reported_executing) = (Some(to.task), Some(to.task));
    core.wait_moves.insert(goes.robot_id, to);
    goes.route_next = Some(1);
    goes.release = Some(ReleaseHeld::dispatched(0));
    (core, [stopped, goes])
}

/// Which of the two ends of its link the first robot keeps the second from.
fn kept_ends(core: &mut FleetCore, robots: &[RobotInput]) -> Vec<&'static str> {
    let (stopped, other) = (robots[0].robot_id, robots[1].robot_id);
    let holds = core.holds_of_others(other, robots);
    let keeps = |end: &&str| holds.holders_of(end, other).contains(&stopped);
    ["W", "E"].into_iter().filter(keeps).collect()
}

/// The ticks a robot stands before it counts as stopped, and a few more.
fn ticks() -> u64 {
    STOPPED_AFTER_MS / DEFAULT_TICK_DT_MS + 10
}

/// Whether the second robot is let on within [`ticks`].
fn is_let_on(core: &mut FleetCore, robots: &[RobotInput]) -> bool {
    (0..ticks()).any(|_| release_grew(&tick(core, robots), robots[1].robot_id))
}

/// It keeps the end of the link its body reaches, and not one it stands clear of: a robot that
/// has faulted holds up those who pass there for no longer than it takes to be sure.
#[test]
fn a_robot_stopped_on_a_link_keeps_only_the_end_it_stands_by() {
    for (at, let_on) in [(PART_WAY, true), (7.5, true), (14.0, false)] {
        let (mut core, robots) = stopped_on_the_link(at);
        assert!(
            !release_grew(&tick(&mut core, &robots), robots[1].robot_id),
            "it may yet drive on"
        );
        assert_eq!(is_let_on(&mut core, &robots), let_on, "{at} m along");
        let near = if let_on { vec![] } else { vec!["E"] };
        assert_eq!(kept_ends(&mut core, &robots), near, "{at} m along");
        // Those sent round keep off that end, and off the link either way.
        let shut = [&near[..], &["E-W", "W-E"]].concat();
        let off = core.held_ahead(&robots[0], &robots);
        assert_eq!(named_off(&off), shut, "{at} m along");
    }
}

/// None is let onto the link it stands on, one driven both ways or one way alone, though the
/// node past it is free.
#[test]
fn no_robot_is_let_onto_a_link_another_has_stopped_on() {
    for one_way in [false, true] {
        let links = if one_way {
            vec![link("WE", "W", "E")]
        } else {
            two_way("WE", "W", "E").to_vec()
        };
        let (mut core, robots) = stopped_on(links, 7.5, &["W", "E", "N"], (0.0, 0.0));
        assert!(!is_let_on(&mut core, &robots), "one way {one_way}");
        let wait = core.node_waits.get(&robots[1].robot_id);
        let holders = wait.map(|wait| wait.holders.clone());
        assert_eq!(holders, Some(vec![robots[0].robot_id]), "one way {one_way}");
    }
}

/// Of any other the fleet does not know where it is, or whether it drives on: it may come to
/// either end, and keeps both.
#[test]
fn a_robot_that_may_yet_drive_keeps_both_ends_of_its_link() {
    type Change = fn(&mut FleetCore, &mut RobotInput);
    let cases: [(&str, Change); 13] = [
        ("can drive on", |_, robot| {
            robot.reported_fault = RobotFaultState::None;
        }),
        ("a person has it", |_, robot| robot.automatic = false),
        ("does not say its mode", |_, robot| {
            (robot.automatic, robot.mode_unsaid) = (false, true);
        }),
        ("is silent", |_, robot| robot.silent = true),
        ("is not heard since a restart", |_, robot| {
            robot.heard = false;
        }),
        ("lost its place", |_, robot| {
            robot.last_place = Some(robot.position);
            robot.localized = false;
        }),
        ("is not believed", |_, robot| {
            robot.placing.unsure = Some((PART_WAY + 0.5, 0.0));
        }),
        ("moves", |_, robot| robot.drive.speed = 0.5),
        ("says it has work", |_, robot| {
            robot.reported_executing = Some(Uuid::new_v4());
        }),
        ("has work left of another's", |_, robot| {
            robot.work_left = true;
        }),
        ("is pushed, and says that it stands", |_, robot| {
            robot.placing.motion = PlaceMotion::MovesUnsaid;
        }),
        (ON_A_WAY, |core, robot| {
            let way = UnheardWay {
                task: Uuid::new_v4(),
                behind: None,
                route: vec!["E".to_owned()],
                until: 0,
                attempt: 0,
                sent: RouteSent::default(),
            };
            core.unheard_ways.insert(robot.robot_id, way);
        }),
        ("does not say its size", |_, robot| robot.footprint = None),
    ];
    for (what, change) in cases {
        let (mut core, mut robots) = stopped_on_the_link(PART_WAY);
        change(&mut core, &mut robots[0]);
        for _ in 0..ticks() {
            let passed = release_grew(&tick(&mut core, &robots), robots[1].robot_id);
            assert!(!passed || what == ON_A_WAY, "{what}");
        }
        // The fleet lets such a way go once the robot is heard to stand off it.
        change(&mut core, &mut robots[0]);
        assert_eq!(kept_ends(&mut core, &robots), ["W", "E"], "{what}");
        let off = core.held_ahead(&robots[0], &robots);
        assert!(off.is_superset(&off_at(&["W", "E"])), "{what}: {off:?}");
    }
}

/// How far it stands clear of an end is known only for robots whose size is entered: with one
/// on the floor whose size is not, it keeps both, be that the one that comes or another.
#[test]
fn a_stopped_robot_keeps_both_ends_while_the_size_of_any_robot_is_not_known() {
    let unknown = |robot: &mut RobotInput| {
        (robot.footprint, robot.longer_side_m) = (None, Some(2.0));
    };
    let (mut core, mut robots) = stopped_on_the_link(PART_WAY);
    unknown(&mut robots[1]);
    assert!(!is_let_on(&mut core, &robots), "of the one that comes");
    assert_eq!(kept_ends(&mut core, &robots), ["W", "E"]);

    let (mut core, robots) = stopped_on_the_link(PART_WAY);
    let [stopped, goes] = robots;
    let mut far = handed_over(
        input(Uuid::new_v4(), 15.0, 12.0, false),
        CONTRACT_VERSION,
        &[],
    );
    far.automatic = false;
    let mut robots = vec![stopped, goes, far];
    unknown(&mut robots[2]);
    tick(&mut core, &robots);
    for _ in 0..ticks() {
        tick(&mut core, &robots);
    }
    assert_eq!(kept_ends(&mut core, &robots), ["W", "E"]);
    robots[2].footprint = Some(BODY);
    assert!(kept_ends(&mut core, &robots).is_empty(), "every size known");
}

/// Once it can drive on, it keeps both ends again, and work for it past an end another has come
/// to meanwhile goes out only when that one has gone.
#[test]
fn a_robot_that_can_drive_on_again_sets_off_for_no_node_another_has_come_to() {
    let (mut core, mut robots) = stopped_on_the_link(PART_WAY);
    assert!(is_let_on(&mut core, &robots));
    // The other has come to `E` and stands there, its work done.
    let (freed, other) = (robots[0].robot_id, robots[1].robot_id);
    core.clear_route(other);
    core.wait_moves.remove(&other);
    robots[1].position = (15.0, 0.0);
    (robots[1].reported_task, robots[1].reported_executing) = (None, None);
    (robots[1].route_next, robots[1].release) = (None, None);
    robots[0].reported_fault = RobotFaultState::None;
    robots[0].available = true;
    core.submit_mission(nav_mission_to("N").0).unwrap();
    let sent = |core: &mut FleetCore, robots: &[RobotInput]| {
        let sent = tick(core, robots).dispatches;
        sent.iter().any(|d| d.robot_id == freed)
    };
    for _ in 0..ticks() {
        assert!(!sent(&mut core, &robots), "another stands at the node");
    }
    assert_eq!(kept_ends(&mut core, &robots), ["W", "E"]);
    robots[1].position = (15.0, -12.0);
    assert!((0..ticks()).any(|_| sent(&mut core, &robots)));
}

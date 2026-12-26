use probe_fleet_interface::ReleaseHeld;
use probe_fleet_interface::{CONTRACT_VERSION, SpeedCapHeld};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteGraph, RouteLink, RouteNode};

use std::sync::Arc;

use super::super::tests::{crossing, handed_over, input, link, node};
use super::super::{AlarmGrade, DEFAULT_TICK_DT_MS, ParkMove, RouteRelease, TickDecision};
use super::*;
use crate::drive_shadow::DriveNow;
use crate::place_check::PlaceMotion;
use crate::site_policy::SitePolicy;
use crate::tick_times::Phase;

/// The caps sent to `robot`, as (number, mm/s).
fn caps(d: &TickDecision, robot: Uuid) -> Vec<(u32, Option<u32>)> {
    d.interrupts
        .iter()
        .filter(|i| i.robot_id == robot)
        .filter_map(|i| match i.interrupt {
            Interrupt::SpeedCap {
                revision,
                speed_cap_mmps,
                ..
            } => Some((revision, speed_cap_mmps)),
            _ => None,
        })
        .collect()
}

/// Whether any cap went out.
fn any_cap(d: &TickDecision) -> bool {
    d.interrupts
        .iter()
        .any(|i| matches!(i.interrupt, Interrupt::SpeedCap { .. }))
}

/// The interrupts other than caps, in the order they went out.
fn not_caps(d: &TickDecision) -> Vec<(Uuid, Interrupt)> {
    d.interrupts
        .iter()
        .filter(|i| !matches!(i.interrupt, Interrupt::SpeedCap { .. }))
        .map(|i| (i.robot_id, i.interrupt.clone()))
        .collect()
}

/// The site's speed cap, `on` or off.
fn capping(core: &mut FleetCore, on: bool) {
    core.set_site_policy(SitePolicy {
        speed_cap: if on {
            SpeedCapMode::On
        } else {
            SpeedCapMode::Off
        },
        ..SitePolicy::default()
    });
}

/// The cap (mm/s) a robot `base` m short of the end of its release needs to
/// reach it as a holder `way` m from clearing at `speed` m/s clears it, a
/// release's latency later.
fn cap_for(base: f64, way: f64, speed: f64) -> u32 {
    #[allow(clippy::cast_precision_loss, reason = "a few hundred ms")]
    let late_s = RELEASE_LATENCY_MS as f64 / 1_000.0;
    mmps(base / (way / speed + late_s))
}

fn core_on(nodes: Vec<RouteNode>, links: &[RouteLink]) -> FleetCore {
    let graph = RouteGraph::from_nodes_and_links(nodes, links);
    FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new())
}

/// `robot` on move `task` of the fleet's own along `route`, let drive to
/// `route[until]`, at `at` driving at `speed` to `route[next]`, speaking
/// `contract`.
fn driving(
    core: &mut FleetCore,
    (robot, task): (Uuid, Uuid),
    route: &[&str],
    (until, next): (usize, usize),
    at: (f64, f64),
    speed: f64,
    contract: u32,
) -> RobotInput {
    let route: Vec<String> = route.iter().map(|n| (*n).to_owned()).collect();
    core.wait_moves.insert(
        robot,
        ParkMove {
            task,
            node: route.last().expect("a node").clone(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        },
    );
    core.take_route(robot, task, route, at);
    core.releases.insert(
        robot,
        RouteRelease {
            task,
            attempt: 0,
            until,
            revision: 1,
            floor: 0,
            doors: Vec::new(),
            short_since: None,
            route_hash: String::new(),
        },
    );
    RobotInput {
        reported_task: Some(task),
        reported_executing: Some(task),
        route_next: Some(next),
        release: Some(ReleaseHeld::dispatched(u32::try_from(until).unwrap())),
        drive: DriveNow {
            speed,
            ..DriveNow::default()
        },
        ..handed_over(input(robot, at.0, at.1, false), contract, &[])
    }
}

/// A tick on which every robot of `inputs` has reported since the last.
fn heard_tick(core: &mut FleetCore, inputs: &mut [RobotInput]) -> TickDecision {
    for input in inputs.iter_mut() {
        input.handover.heard_count += 1;
    }
    core.begin_tick(inputs)
}

const LINE: [&str; 10] = ["N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9"];

/// A one-way line of ten nodes 4 m apart from `N0` at x = 0, with `ahead` at
/// x = 14 on its way to `N4` at `ahead_speed`, let drive to `N7`, and `behind`
/// at x = 2 on its way to `N1` at 1 m/s, let drive to it, speaking
/// `contract`. The site's speed cap is on.
fn following(contract: u32, ahead_speed: f64) -> (FleetCore, [Uuid; 2], Vec<RobotInput>) {
    let ids = [
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    ];
    following_of(ids, contract, ahead_speed)
}

/// [`following`] of robots `ahead` and `behind` on moves `ahead_task` and
/// `behind_task`.
fn following_of(
    [ahead, behind, ahead_task, behind_task]: [Uuid; 4],
    contract: u32,
    ahead_speed: f64,
) -> (FleetCore, [Uuid; 2], Vec<RobotInput>) {
    let nodes = (0..10)
        .map(|i| node(&format!("N{i}"), 4.0 * f64::from(i), 0.0))
        .collect();
    let links: Vec<RouteLink> = (0..9)
        .map(|i| link(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i + 1)))
        .collect();
    let mut core = core_on(nodes, &links);
    capping(&mut core, true);
    let inputs = vec![
        driving(
            &mut core,
            (ahead, ahead_task),
            &LINE,
            (7, 4),
            (14.0, 0.0),
            ahead_speed,
            CONTRACT_VERSION,
        ),
        driving(
            &mut core,
            (behind, behind_task),
            &LINE,
            (1, 1),
            (2.0, 0.0),
            1.0,
            contract,
        ),
    ];
    (core, [ahead, behind], inputs)
}

/// The cap `behind` of [`following`] needs at the start: held short of `N3`,
/// which `ahead` holds until it reaches `N4`, 2 m on, it is let drive to
/// `N2`, 6 m on.
fn following_cap(ahead_speed: f64) -> u32 {
    cap_for(6.0, 2.0, ahead_speed)
}

/// A robot following another, held short of the node the other drives on
/// from, is capped so it reaches the end of its release as the other lets
/// that node go; the robot ahead, held by none, is not.
#[test]
fn a_robot_following_another_is_capped_to_reach_its_release_end_as_the_way_clears() {
    let (mut core, [ahead, behind], inputs) = following(CONTRACT_VERSION, 0.5);
    let d = core.begin_tick(&inputs);
    let wait = &core.node_waits[&behind];
    assert_eq!(
        (wait.node.as_str(), wait.holders.as_slice(), &wait.kind),
        ("N3", &[ahead][..], &WaitKind::Node)
    );
    assert_eq!(core.releases[&behind].until, 2);
    assert_eq!(following_cap(0.5), 1_304);
    assert_eq!(caps(&d, behind), [(1, Some(1_304))], "{:?}", d.interrupts);
    assert!(caps(&d, ahead).is_empty());
}

/// A robot held short of a node another robot crosses on another way is
/// capped as that one lets the node go, reaching the node past it.
#[test]
fn a_robot_held_short_of_a_node_another_crosses_is_capped() {
    let nodes = vec![
        node("W0", 0.0, 0.0),
        node("W1", 4.0, 0.0),
        node("X", 8.0, 0.0),
        node("E1", 12.0, 0.0),
        node("S0", 8.0, -8.0),
        node("S1", 8.0, -4.0),
        node("N1", 8.0, 4.0),
        node("N2", 8.0, 8.0),
    ];
    let links = [
        link("a", "W0", "W1"),
        link("b", "W1", "X"),
        link("c", "X", "E1"),
        link("d", "S0", "S1"),
        link("e", "S1", "X"),
        link("f", "X", "N1"),
        link("g", "N1", "N2"),
    ];
    let mut core = core_on(nodes, &links);
    capping(&mut core, true);
    let (crossing_robot, held) = (Uuid::new_v4(), Uuid::new_v4());
    let inputs = vec![
        driving(
            &mut core,
            (crossing_robot, Uuid::new_v4()),
            &["S0", "S1", "X", "N1", "N2"],
            (4, 2),
            (8.0, -2.0),
            1.0,
            CONTRACT_VERSION,
        ),
        driving(
            &mut core,
            (held, Uuid::new_v4()),
            &["W0", "W1", "X", "E1"],
            (1, 1),
            (2.0, 0.0),
            1.0,
            CONTRACT_VERSION,
        ),
    ];
    let d = core.begin_tick(&inputs);
    let wait = &core.node_waits[&held];
    assert_eq!(
        (wait.node.as_str(), wait.holders.as_slice()),
        ("X", &[crossing_robot][..])
    );
    assert_eq!(core.releases[&held].until, 1, "short of the crossing");
    assert_eq!(
        caps(&d, held),
        [(1, Some(cap_for(2.0, 6.0, 1.0)))],
        "{:?}",
        d.interrupts
    );
    assert!(caps(&d, crossing_robot).is_empty());
}

/// A cross of links 4 m long through `X`, with `held` at x = 0.5 on its way
/// east through `X`, let drive to `W1`, and `turning` on its way north to `X`
/// and on east to `E1`, let drive to `E1`, at `at` driving to
/// `route[next]` at `speed`, facing `theta`. The site's speed cap is on.
fn turning_at_crossing(
    at: (f64, f64),
    next: usize,
    speed: f64,
    theta: f64,
) -> (FleetCore, [Uuid; 2], Vec<RobotInput>) {
    let nodes = vec![
        node("W0", 0.0, 0.0),
        node("W1", 4.0, 0.0),
        node("X", 8.0, 0.0),
        node("E1", 12.0, 0.0),
        node("S0", 8.0, -8.0),
        node("S1", 8.0, -4.0),
    ];
    let links = [
        link("a", "W0", "W1"),
        link("b", "W1", "X"),
        link("c", "X", "E1"),
        link("d", "S0", "S1"),
        link("e", "S1", "X"),
    ];
    let mut core = core_on(nodes, &links);
    capping(&mut core, true);
    let (turning, held) = (Uuid::new_v4(), Uuid::new_v4());
    let inputs = vec![
        RobotInput {
            theta,
            ..driving(
                &mut core,
                (turning, Uuid::new_v4()),
                &["S0", "S1", "X", "E1"],
                (3, next),
                at,
                speed,
                CONTRACT_VERSION,
            )
        },
        driving(
            &mut core,
            (held, Uuid::new_v4()),
            &["W0", "W1", "X", "E1"],
            (1, 1),
            (0.5, 0.0),
            1.0,
            CONTRACT_VERSION,
        ),
    ];
    (core, [turning, held], inputs)
}

/// How `robot` of `core` spends time on its route, as the route costing
/// reads its drive grade.
fn travel_of(core: &FleetCore, input: &RobotInput) -> TravelTime {
    core.world
        .as_ref()
        .expect("a world")
        .travel(&Reach::of(input))
}

/// A robot held short of a node another turns on is capped as that one lets
/// the node go: its way there and on, and the corner it brakes, turns and
/// gets back to speed on.
#[test]
fn a_robot_held_short_of_a_node_another_turns_on_counts_the_turn() {
    let (mut core, [turning, held], inputs) =
        turning_at_crossing((8.0, -2.0), 2, 1.0, std::f64::consts::FRAC_PI_2);
    let d = core.begin_tick(&inputs);
    let wait = &core.node_waits[&held];
    assert_eq!(
        (wait.node.as_str(), wait.holders.as_slice()),
        ("X", &[turning][..])
    );
    let travel = travel_of(&core, &inputs[0]);
    let corner = core
        .world
        .as_ref()
        .expect("a world")
        .graph
        .corners_along(&["S1".into(), "X".into(), "E1".into()], &travel)
        .expect("joined");
    assert!(corner > 4.0, "a right angle on a pivot: {corner}");
    #[allow(clippy::cast_precision_loss, reason = "a few hundred ms")]
    let late_s = RELEASE_LATENCY_MS as f64 / 1_000.0;
    // 2 m to X and 4 m on to E1 at 1 m/s, and the corner on X.
    let expected = mmps(3.5 / (6.0 + corner + late_s));
    assert!(expected < cap_for(3.5, 6.0, 1.0));
    assert_eq!(caps(&d, held), [(1, Some(expected))], "{:?}", d.interrupts);
}

/// A robot held short of a node another stands on turning in place is capped
/// as that one turns, gets back to speed and drives on to the node past it.
/// One that stands there facing the way it goes stands for all the fleet
/// knows, and caps no one.
#[test]
fn a_robot_held_short_of_a_node_another_turns_in_place_on_is_capped() {
    let (mut core, [turning, held], inputs) =
        turning_at_crossing((8.0, 0.0), 3, 0.0, std::f64::consts::FRAC_PI_2);
    let d = core.begin_tick(&inputs);
    let wait = &core.node_waits[&held];
    assert_eq!(
        (wait.node.as_str(), wait.holders.as_slice()),
        ("X", &[turning][..])
    );
    let travel = travel_of(&core, &inputs[0]);
    // A quarter turn and getting back to speed, then 4 m at cruise.
    let set_off = std::f64::consts::FRAC_PI_2.mul_add(travel.turn_s_per_rad, 0.5 * travel.stop_s);
    #[allow(clippy::cast_precision_loss, reason = "a few hundred ms")]
    let late_s = RELEASE_LATENCY_MS as f64 / 1_000.0;
    let expected = mmps(3.5 / (set_off + 4.0 / travel.cruise_mps + late_s));
    assert_eq!(caps(&d, held), [(1, Some(expected))], "{:?}", d.interrupts);

    let (mut core, [turning, held], inputs) = turning_at_crossing((8.0, 0.0), 3, 0.0, 0.0);
    let d = core.begin_tick(&inputs);
    assert_eq!(core.node_waits[&held].holders, [turning]);
    assert!(!any_cap(&d), "{:?}", d.interrupts);
}

/// The crossing links of [`crossing`] with both robots speaking
/// [`CONTRACT_VERSION`] and the site's speed cap on.
fn crossing_capped(b_y: f64) -> (FleetCore, [Uuid; 2], Vec<RobotInput>) {
    let (mut core, robots, mut inputs) = crossing(b_y, false);
    capping(&mut core, true);
    for robot in &mut inputs {
        robot
            .handover
            .announce
            .as_mut()
            .expect("announced")
            .contract_version = CONTRACT_VERSION;
    }
    (core, robots, inputs)
}

/// A robot held short of a link another passes too close across is capped as
/// that one clears the stretch of its way that comes too close: here, let
/// drive no further than where it stands, it creeps at the floor. Once the
/// other stands, it is not capped.
#[test]
fn a_robot_held_short_of_a_link_another_passes_across_is_capped() {
    let (mut core, [a, b], inputs) = crossing_capped(-6.0);
    let d = core.begin_tick(&inputs);
    let wait = core.node_waits[&a].clone();
    assert_eq!(
        wait.kind,
        WaitKind::Shadow(("A0".to_owned(), "A1".to_owned()))
    );
    assert_eq!(wait.holders, [b]);
    assert_eq!(caps(&d, a), [(1, Some(mmps(CAP_FLOOR_MPS)))]);
    let world = core.world.as_ref().expect("a world");
    let outline = core.robot_places[&a].outline;
    let clears = core
        .clears_in(world, &wait, outline, &inputs[1], 0.0)
        .expect("it clears");
    // At 4 m along its link it is 6 m from the crossing, at 1 m/s, and its
    // body reaches 0.6 m behind it.
    assert!(clears > 6.6, "past the crossing: {clears}");

    let (mut core, [a, _], mut inputs) = crossing_capped(-6.0);
    inputs[1].drive.speed = 0.0;
    let d = core.begin_tick(&inputs);
    assert!(matches!(core.node_waits[&a].kind, WaitKind::Shadow(_)));
    assert!(caps(&d, a).is_empty(), "{:?}", d.interrupts);
}

/// A robot held by one that stands, or by one gone silent, is not capped: it
/// cannot tell when the way clears, and stands at the end of its release as
/// it does with no cap.
#[test]
fn a_robot_held_by_one_standing_or_silent_is_not_capped() {
    let (mut core, [ahead, behind], inputs) = following(CONTRACT_VERSION, 0.0);
    let d = core.begin_tick(&inputs);
    assert_eq!(core.node_waits[&behind].holders, [ahead]);
    assert!(!any_cap(&d), "{:?}", d.interrupts);

    let (mut core, [ahead, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    inputs[0].silent = true;
    let d = core.begin_tick(&inputs);
    assert_eq!(core.node_waits[&behind].holders, [ahead]);
    assert!(!any_cap(&d), "{:?}", d.interrupts);
}

/// A robot gone silent is sent no cap.
#[test]
fn a_silent_robot_is_sent_no_cap() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    inputs[1].silent = true;
    let d = core.begin_tick(&inputs);
    assert!(caps(&d, behind).is_empty(), "{:?}", d.interrupts);
}

/// A robot that does not speak the contract is never sent a cap.
#[test]
fn a_robot_of_another_contract_is_sent_no_cap() {
    let (mut core, [_, _], inputs) = following(CONTRACT_VERSION - 1, 0.5);
    let other = core.begin_tick(&inputs);
    assert!(!any_cap(&other), "{:?}", other.interrupts);
    assert!(!drives_by_release(&inputs[1]));
    assert!(drives_by_release(&inputs[0]));
}

/// A robot behind a channel that cannot carry a cap says so. It is sent none, and
/// stands under no alarm for not heeding one.
#[test]
fn a_robot_that_takes_no_caps_is_sent_none() {
    use probe_fleet_interface::handover::{AnnouncedDrive, Kinematics};
    for takes in [true, false] {
        let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
        for input in &mut inputs {
            let announce = input.handover.announce.as_mut().expect("announced");
            announce.drive = Some(AnnouncedDrive {
                kinematics: Kinematics::Differential,
                transfer_sides_mrad: Vec::new(),
                depart_mrad: 87,
                follows_curves: false,
                joins_links: false,
                stops_on_links: false,
                takes_speed_caps: takes,
            });
        }
        let d = heard_tick(&mut core, &mut inputs);
        assert_eq!(any_cap(&d), takes);
        assert!(unheeded(&core, behind).is_none());
    }
}

/// With the site's speed cap off, a tick sends what it sent before there was
/// one: the same releases and holds, in the same order, and no cap.
#[test]
fn with_the_speed_cap_off_a_tick_sends_what_it_did_without_one() {
    let ids = [
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    ];
    let (mut on, _, inputs) = following_of(ids, CONTRACT_VERSION, 0.5);
    let (mut off, _, _) = following_of(ids, CONTRACT_VERSION, 0.5);
    capping(&mut off, false);
    let with = on.begin_tick(&inputs);
    let without = off.begin_tick(&inputs);
    assert!(any_cap(&with));
    assert!(!any_cap(&without), "{:?}", without.interrupts);
    assert_eq!(not_caps(&with), not_caps(&without));
    assert!(!not_caps(&without).is_empty(), "the release grows");
    assert!(off.speed_caps.is_empty());
}

/// Two robots each paused for the other's body on its way are left as they
/// were: paused under a warning, with no cap.
#[test]
fn two_robots_facing_each_other_are_not_capped() {
    let (mut core, [a, b], mut inputs) = crossing_capped(-1.0);
    core.releases.get_mut(&a).unwrap().until = 1;
    inputs[0].release = Some(ReleaseHeld::dispatched(1));
    inputs[0].position = (9.0, 0.0);
    inputs[0].drive.speed = 1.0;
    let d = core.begin_tick(&inputs);
    assert!(
        super::super::tests::sent_to(&d, a, &Interrupt::Pause)
            && super::super::tests::sent_to(&d, b, &Interrupt::Pause),
        "{:?}",
        d.interrupts
    );
    assert!(!any_cap(&d), "{:?}", d.interrupts);
}

/// A cap no longer needed is lifted only once it has gone unneeded for two
/// seconds on end: needed again before then, it stands as it was, sent no
/// more.
#[test]
fn a_cap_is_lifted_once_unneeded_for_two_seconds() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    let d = core.begin_tick(&inputs);
    assert_eq!(caps(&d, behind), [(1, Some(following_cap(0.5)))]);
    inputs[1].speed_cap = Some(SpeedCapHeld {
        revision: 1,
        speed_mmps: Some(following_cap(0.5)),
    });

    inputs[0].drive.speed = 0.0;
    for _ in 0..5 {
        let d = core.begin_tick(&inputs);
        assert!(caps(&d, behind).is_empty(), "{:?}", d.interrupts);
    }
    inputs[0].drive.speed = 0.5;
    let d = core.begin_tick(&inputs);
    assert!(caps(&d, behind).is_empty(), "needed again, it stands");

    inputs[0].drive.speed = 0.0;
    let per_lift = CAP_LIFT_AFTER_MS / DEFAULT_TICK_DT_MS;
    for _ in 0..per_lift {
        let d = core.begin_tick(&inputs);
        assert!(caps(&d, behind).is_empty(), "{:?}", d.interrupts);
    }
    let d = core.begin_tick(&inputs);
    assert_eq!(caps(&d, behind), [(2, None)], "lifted");
    inputs[1].speed_cap = Some(SpeedCapHeld {
        revision: 2,
        speed_mmps: None,
    });
    let d = core.begin_tick(&inputs);
    assert!(caps(&d, behind).is_empty());
}

/// A lower cap goes out at once; a higher one a second after the last at the
/// soonest; a change too small to matter not at all.
#[test]
fn a_cap_goes_down_at_once_and_up_once_a_second() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    let d = core.begin_tick(&inputs);
    assert_eq!(caps(&d, behind), [(1, Some(following_cap(0.5)))]);
    let held = |inputs: &mut [RobotInput], revision, speed| {
        inputs[1].speed_cap = Some(SpeedCapHeld {
            revision,
            speed_mmps: Some(speed),
        });
    };
    held(&mut inputs, 1, following_cap(0.5));

    inputs[0].drive.speed = 0.6;
    let per_raise = CAP_RAISE_EVERY_MS / DEFAULT_TICK_DT_MS;
    for _ in 1..per_raise {
        let d = core.begin_tick(&inputs);
        assert!(caps(&d, behind).is_empty(), "{:?}", d.interrupts);
    }
    let d = core.begin_tick(&inputs);
    assert_eq!(caps(&d, behind), [(2, Some(following_cap(0.6)))]);
    held(&mut inputs, 2, following_cap(0.6));

    inputs[0].drive.speed = 0.4;
    let d = core.begin_tick(&inputs);
    assert_eq!(caps(&d, behind), [(3, Some(following_cap(0.4)))], "at once");
    held(&mut inputs, 3, following_cap(0.4));

    inputs[0].drive.speed = 0.41;
    for _ in 0..=per_raise {
        let d = core.begin_tick(&inputs);
        assert!(caps(&d, behind).is_empty(), "too small a change");
    }
}

/// A robot that says it holds an older cap than the latest, or none, is sent
/// the latest again a second after it first says so and once a second after;
/// once it holds it, no more.
#[test]
fn a_cap_the_robot_did_not_get_is_sent_again() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    let cap = following_cap(0.5);
    let d = core.begin_tick(&inputs);
    assert_eq!(caps(&d, behind), [(1, Some(cap))]);
    let per_resend = HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS;
    for _ in 0..per_resend {
        let d = core.begin_tick(&inputs);
        assert!(caps(&d, behind).is_empty(), "{:?}", d.interrupts);
    }
    let d = core.begin_tick(&inputs);
    assert_eq!(
        caps(&d, behind),
        [(1, Some(cap))],
        "the latest, its number kept"
    );
    for _ in 1..per_resend {
        let d = core.begin_tick(&inputs);
        assert!(caps(&d, behind).is_empty(), "{:?}", d.interrupts);
    }
    let d = core.begin_tick(&inputs);
    assert_eq!(caps(&d, behind), [(1, Some(cap))], "and at that pace");

    inputs[1].speed_cap = Some(SpeedCapHeld {
        revision: 1,
        speed_mmps: Some(cap),
    });
    for _ in 0..=2 * per_resend {
        let d = core.begin_tick(&inputs);
        assert!(caps(&d, behind).is_empty(), "{:?}", d.interrupts);
    }
}

/// After a fleet restart the fleet takes up the cap the robot says it holds
/// and numbers on past it: with the speed cap on it moves the cap from there,
/// and with it off it lifts it.
#[test]
fn a_restarted_fleet_numbers_on_from_the_cap_the_robot_holds() {
    let held = Some(SpeedCapHeld {
        revision: 4,
        speed_mmps: Some(900),
    });
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    inputs[1].speed_cap = held;
    let d = core.begin_tick(&inputs);
    assert_eq!(caps(&d, behind), [(5, Some(following_cap(0.5)))]);

    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    capping(&mut core, false);
    inputs[1].speed_cap = held;
    for _ in 0..CAP_LIFT_AFTER_MS / DEFAULT_TICK_DT_MS {
        let d = core.begin_tick(&inputs);
        assert!(caps(&d, behind).is_empty(), "{:?}", d.interrupts);
    }
    let d = core.begin_tick(&inputs);
    assert_eq!(caps(&d, behind), [(5, None)], "lifted");

    // What a robot says it holds for another task is not taken up: the tick
    // reads the waits with no cap, then the cap step reads a robot that names
    // another task.
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    capping(&mut core, false);
    core.begin_tick(&inputs);
    capping(&mut core, true);
    inputs[1].speed_cap = held;
    inputs[1].reported_executing = Some(Uuid::new_v4());
    let sent = core.cap_speeds(&inputs);
    assert!(
        matches!(
            sent.as_slice(),
            [InterruptIntent {
                interrupt: Interrupt::SpeedCap { revision: 1, .. },
                ..
            }]
        ),
        "{sent:?}"
    );
    assert_eq!(sent[0].robot_id, behind);
}

/// A cap goes with the try of the task it was for: a new release starts the
/// numbering again with no cap.
#[test]
fn a_cap_goes_with_its_try() {
    let (mut core, [_, behind], inputs) = following(CONTRACT_VERSION, 0.5);
    core.begin_tick(&inputs);
    assert_eq!(core.speed_caps[&behind].revision, 1);
    core.releases.get_mut(&behind).expect("a release").attempt = 1;
    core.begin_tick(&inputs);
    let cap = &core.speed_caps[&behind];
    assert_eq!(
        (cap.attempt, cap.revision),
        (1, 1),
        "numbered from the start"
    );
}

/// The grade and variant of the alarm that `robot` does not heed its caps.
fn unheeded(core: &FleetCore, robot: Uuid) -> Option<(AlarmGrade, Option<String>)> {
    core.active_alarms()
        .find(|a| a.code.as_str() == SPEED_CAP_UNHEEDED_CODE && a.source == robot.to_string())
        .map(|a| (a.grade, a.params.get("variant").cloned()))
}

/// What a robot says it holds: the cap numbered `revision`.
const fn holding(revision: u32, speed_mmps: Option<u32>) -> SpeedCapHeld {
    SpeedCapHeld {
        revision,
        speed_mmps,
    }
}

/// A robot that goes three seconds without saying it holds the cap sent is
/// alarmed, not paused, and treated as one with no cap: its cap is lifted at
/// once and no other is sent. Once it says it holds the lift the alarm clears
/// and it is capped again.
#[test]
fn a_robot_that_does_not_say_it_holds_its_cap_is_alarmed_and_left_uncapped() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    let cap = following_cap(0.5);
    let d = heard_tick(&mut core, &mut inputs);
    assert_eq!(caps(&d, behind), [(1, Some(cap))]);
    for _ in 0..UNECHOED_AFTER_MS / DEFAULT_TICK_DT_MS {
        heard_tick(&mut core, &mut inputs);
        assert_eq!(unheeded(&core, behind), None);
    }
    let d = heard_tick(&mut core, &mut inputs);
    assert_eq!(unheeded(&core, behind), Some((AlarmGrade::Warning, None)));
    assert_eq!(caps(&d, behind), [(2, None)], "lifted at once");
    assert!(
        !super::super::tests::sent_to(&d, behind, &Interrupt::Pause),
        "{:?}",
        d.interrupts
    );

    let mut lifts = 0;
    for _ in 0..3 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS {
        let d = heard_tick(&mut core, &mut inputs);
        let sent = caps(&d, behind);
        assert!(sent.iter().all(|cap| *cap == (2, None)), "{sent:?}");
        lifts += sent.len();
        assert!(unheeded(&core, behind).is_some());
    }
    assert!(
        lifts >= 2,
        "the lift is sent until the robot says it holds it"
    );

    inputs[1].speed_cap = Some(holding(2, None));
    let d = heard_tick(&mut core, &mut inputs);
    assert_eq!(unheeded(&core, behind), None);
    assert_eq!(caps(&d, behind), [(3, Some(cap))], "capped again");
}

/// A robot that says it holds its cap and still drives over it once it has had
/// the time to slow, and a second more, is alarmed and left uncapped until it
/// connects anew: that it holds what is sent says nothing of whether it heeds
/// it.
#[test]
fn a_robot_driving_over_the_cap_it_holds_is_alarmed_until_it_connects_anew() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.2);
    let cap = following_cap(0.2);
    assert!(cap < 700, "well under the robot's 1 m/s: {cap}");
    heard_tick(&mut core, &mut inputs);
    inputs[1].speed_cap = Some(holding(1, Some(cap)));
    // Slowing from 1 m/s takes it over a second at the deceleration assumed.
    for _ in 0..2_000 / DEFAULT_TICK_DT_MS {
        heard_tick(&mut core, &mut inputs);
        assert_eq!(unheeded(&core, behind), None, "still within its time");
    }
    let mut lifted = false;
    for _ in 0..2_000 / DEFAULT_TICK_DT_MS {
        let d = heard_tick(&mut core, &mut inputs);
        lifted |= caps(&d, behind).contains(&(2, None));
    }
    assert!(lifted);
    let alarmed = Some((AlarmGrade::Warning, Some("over_speed".to_owned())));
    assert_eq!(unheeded(&core, behind), alarmed);

    inputs[1].speed_cap = Some(holding(2, None));
    for _ in 0..3 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS {
        let d = heard_tick(&mut core, &mut inputs);
        assert!(caps(&d, behind).is_empty(), "{:?}", d.interrupts);
    }
    assert_eq!(unheeded(&core, behind), alarmed);

    inputs[1].handover.announcement += 1;
    let d = heard_tick(&mut core, &mut inputs);
    assert_eq!(unheeded(&core, behind), None);
    assert_eq!(caps(&d, behind), [(3, Some(cap))]);
}

/// A robot that moves and does not say how fast is taken to drive at the most it can, for
/// the way it needs to stop in. That is not its word, and no alarm says that it is over its
/// cap.
#[test]
fn a_robot_that_does_not_say_its_speed_is_not_alarmed_for_it() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.2);
    heard_tick(&mut core, &mut inputs);
    inputs[1].speed_cap = Some(holding(1, Some(following_cap(0.2))));
    inputs[1].placing.motion = PlaceMotion::MovesUnsaid;
    for _ in 0..5_000 / DEFAULT_TICK_DT_MS {
        heard_tick(&mut core, &mut inputs);
        assert_eq!(unheeded(&core, behind), None);
    }
}

/// A robot slowing onto the cap it holds at its deceleration is not alarmed,
/// nor one the fleet does not hear while it has not said it holds its cap.
#[test]
fn a_robot_slowing_onto_its_cap_or_unheard_is_not_alarmed() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.2);
    let cap = following_cap(0.2);
    heard_tick(&mut core, &mut inputs);
    inputs[1].speed_cap = Some(holding(1, Some(cap)));
    inputs[1].drive.decel = Some(0.2);
    let onto = f64::from(cap) / 1_000.0;
    #[allow(clippy::cast_precision_loss, reason = "a tick of a few hundred ms")]
    let step = 0.2 * DEFAULT_TICK_DT_MS as f64 / 1_000.0;
    for _ in 0..6_000 / DEFAULT_TICK_DT_MS {
        inputs[1].drive.speed = (inputs[1].drive.speed - step).max(onto);
        heard_tick(&mut core, &mut inputs);
        assert_eq!(unheeded(&core, behind), None);
    }

    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.5);
    heard_tick(&mut core, &mut inputs);
    let most = UNECHOED_AFTER_MS / DEFAULT_TICK_DT_MS;
    for silent in [false, true, false] {
        inputs[1].silent = silent;
        for _ in 1..most {
            heard_tick(&mut core, &mut inputs);
            assert_eq!(unheeded(&core, behind), None);
        }
    }
}

/// A robot is judged on what its reports say as they come: one report read
/// tick after tick tells nothing more, and after a gap in its reports the
/// time it has had starts again.
#[test]
fn a_report_read_again_does_not_count_against_the_robot() {
    let quiet = 2 * REPORT_GAP_MS / DEFAULT_TICK_DT_MS;
    for echoes in [true, false] {
        let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.2);
        heard_tick(&mut core, &mut inputs);
        if echoes {
            inputs[1].speed_cap = Some(holding(1, Some(following_cap(0.2))));
        }
        heard_tick(&mut core, &mut inputs);
        for _ in 0..quiet {
            core.begin_tick(&inputs);
            assert_eq!(unheeded(&core, behind), None, "the same report: {echoes}");
        }
        heard_tick(&mut core, &mut inputs);
        assert_eq!(unheeded(&core, behind), None, "after the gap: {echoes}");
        for _ in 0..quiet {
            heard_tick(&mut core, &mut inputs);
        }
        assert!(unheeded(&core, behind).is_some(), "reporting on: {echoes}");
    }
}

/// The gap between two reports is how far apart they arrived, not how far
/// apart the ticks that read them came: a report that arrives after the link
/// was quiet for the gap starts the counts again, however few ticks went by.
#[test]
fn a_gap_in_the_reports_is_measured_as_they_arrived() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.2);
    let mut arrived = 0;
    let mut report = |core: &mut FleetCore, inputs: &mut [RobotInput], after: u64| {
        arrived += after;
        inputs[1].handover.heard_count += 1;
        inputs[1].handover.heard_mono_ms = Some(arrived);
        core.begin_tick(inputs);
    };
    let ticks = REPORT_GAP_MS / DEFAULT_TICK_DT_MS;
    for _ in 0..ticks - 2 {
        report(&mut core, &mut inputs, DEFAULT_TICK_DT_MS);
    }
    assert_eq!(unheeded(&core, behind), None, "not yet");
    report(&mut core, &mut inputs, 2 * REPORT_GAP_MS);
    for _ in 0..3 {
        report(&mut core, &mut inputs, DEFAULT_TICK_DT_MS);
    }
    assert_eq!(unheeded(&core, behind), None, "counted again from the gap");
    for _ in 0..2 * ticks {
        report(&mut core, &mut inputs, DEFAULT_TICK_DT_MS);
    }
    assert!(unheeded(&core, behind).is_some(), "reporting on");
}

/// A robot slowing onto its cap as hard as its jerk and deceleration let it
/// is within its time: under a jerk limit the deceleration builds up and dies
/// away, and the change takes longer than the deceleration alone would.
#[test]
fn a_robot_slowing_under_its_jerk_limit_is_not_alarmed() {
    const JERK: f64 = 0.2;
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, 0.2);
    let onto = f64::from(following_cap(0.2)) / 1_000.0;
    inputs[1].drive.decel = Some(0.8);
    inputs[1].drive.jerk = Some(JERK);
    let from = inputs[1].drive.speed;
    heard_tick(&mut core, &mut inputs);
    inputs[1].speed_cap = Some(holding(1, Some(following_cap(0.2))));
    // The change is too small to reach the deceleration: the jerk builds it up
    // over the first half and lets it die over the second.
    let whole = 2.0 * ((from - onto) / JERK).sqrt();
    #[allow(clippy::cast_precision_loss, reason = "a tick of a few hundred ms")]
    let step = DEFAULT_TICK_DT_MS as f64 / 1_000.0;
    let mut at: f64 = 0.0;
    while at < whole + 2.0 {
        let left = (whole - at).max(0.0);
        inputs[1].drive.speed = if at < whole / 2.0 {
            from - 0.5 * JERK * at * at
        } else {
            onto + 0.5 * JERK * left * left
        };
        heard_tick(&mut core, &mut inputs);
        assert_eq!(unheeded(&core, behind), None, "at {at:.1} s");
        at += step;
    }
}

/// What the speed cap step costs at its most: 300 robots in 30 one-way lines
/// of ten, each but the first of a line following the one ahead three nodes
/// on, so 270 are held short of another's node and capped every tick. Prints
/// the step's spread over the ticks.
#[test]
#[ignore = "prints timings"]
fn speed_caps_of_300_robots_in_lines() {
    use crate::tick_times::TickTimes;
    const LINES: u32 = 30;
    const PER_LINE: usize = 10;
    const NODES: u32 = 40;
    let mut nodes = Vec::new();
    let mut links = Vec::new();
    for l in 0..LINES {
        let y = 20.0 * f64::from(l);
        for i in 0..NODES {
            nodes.push(node(&format!("L{l}N{i}"), 4.0 * f64::from(i), y));
            if i > 0 {
                links.push(link(
                    &format!("L{l}-{i}"),
                    &format!("L{l}N{}", i - 1),
                    &format!("L{l}N{i}"),
                ));
            }
        }
    }
    let mut core = core_on(nodes, &links);
    capping(&mut core, true);
    let mut inputs = Vec::new();
    for l in 0..LINES {
        let y = 20.0 * f64::from(l);
        for j in 0..PER_LINE {
            let from = 3 * j;
            let route: Vec<String> = (from..NODES as usize)
                .map(|i| format!("L{l}N{i}"))
                .collect();
            let route: Vec<&str> = route.iter().map(String::as_str).collect();
            #[allow(clippy::cast_precision_loss, reason = "a few dozen nodes")]
            let x = 4.0 * from as f64 + 2.0;
            inputs.push(driving(
                &mut core,
                (Uuid::new_v4(), Uuid::new_v4()),
                &route,
                (1, 1),
                (x, y),
                0.5,
                CONTRACT_VERSION,
            ));
        }
    }
    let times = Arc::new(TickTimes::new(std::time::Duration::from_millis(200)));
    core.begin_tick(&inputs);
    core.set_tick_times(Arc::clone(&times));
    for _ in 0..100 {
        core.begin_tick(&inputs);
    }
    let step = times.summary(Phase::SpeedCap).exec;
    let ms = |us: u64| std::time::Duration::from_micros(us).as_secs_f64() * 1e3;
    let capped = core
        .speed_caps
        .values()
        .filter(|cap| cap.holds_a_cap())
        .count();
    eprintln!(
        "speed cap step, {} robots, {} held short, {capped} capped: p50 {:.3} ms · p99 {:.3} ms · max {:.3} ms",
        inputs.len(),
        core.node_waits.len(),
        ms(step.p50_us),
        ms(step.p99_us),
        ms(step.max_us)
    );
    assert_eq!(capped, LINES as usize * (PER_LINE - 1), "every follower");
}

/// The way clears as fast behind a robot that drives in reverse.
#[test]
fn a_robot_behind_one_that_drives_in_reverse_is_capped() {
    let (mut core, [_, behind], mut inputs) = following(CONTRACT_VERSION, -0.5);
    let decision = heard_tick(&mut core, &mut inputs);
    let cap = caps(&decision, behind).first().map(|(_, cap)| *cap);
    assert_eq!(cap, Some(Some(following_cap(0.5))), "{decision:?}");
}

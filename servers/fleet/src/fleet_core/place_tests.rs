//! Where the fleet takes a robot to stand that is not localized: where it last said it
//! did for all that is kept from others, nowhere for a move of its own, and nowhere at
//! all while it never said.

use probe_fleet_interface::ReleaseHeld;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use serde_json::json;

use super::dispatch::Unsent;
use super::restart_state::LAST_PLACE;
use super::tests::{
    charge_input, core_with_world, handed_over, hold_release, input, line_world, node,
    off_graph_alarm, sent_to, standing_across, through_the_ledger, two_way, wait_core,
};
use super::{
    CONTRACT_VERSION, FIELD_STOP_PUSH_AFTER_MS, FleetCore, Interrupt, NodeWait, RobotFaultState,
    RobotInput, RouteRelease, TaskBinding, TaskSpec, Uuid, WaitKind,
};
use crate::clock;
use crate::place_check::{NEW_PLACE_AFTER, PlaceCheck, PlaceDoubt, Placing, Said};

/// A robot that is heard, says the origin and that it is not localized, and stood at
/// `was` by its last localized report.
fn lost(robot: Uuid, was: Option<(f64, f64)>) -> RobotInput {
    RobotInput {
        localized: false,
        last_place: was,
        ..input(robot, 0.0, 0.0, false)
    }
}

/// Localized, the robot is where it says; else where it was, and for a move of its own
/// nowhere.
#[test]
fn a_robot_is_where_it_last_said_it_was_localized() {
    let robot = Uuid::new_v4();
    let was = Some((7.0, 0.0));
    let here = RobotInput {
        last_place: was,
        ..input(robot, 5.0, 0.0, true)
    };
    let placed = |i: &RobotInput| (i.place(), i.place_now());
    assert_eq!(placed(&here), (Some((5.0, 0.0)), Some((5.0, 0.0))));
    assert_eq!(placed(&lost(robot, was)), (was, None));
    assert_eq!(placed(&lost(robot, None)), (None, None));
}

/// The way a robot was let drive cannot be told on the floor before the world is in, nor
/// where the world lacks part of it. The robot may be on it, at its work or done with it: it
/// is not taken at its word, nor is it in doubt. Drawn, the way speaks for it.
#[test]
fn a_robot_whose_way_cannot_be_drawn_is_heard_on_and_not_in_doubt() {
    let (graph, zones) = line_world();
    let no_link = RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
        ],
        &two_way("AM", "A", "M"),
    );
    let no_node = RouteGraph::from_nodes_and_links(vec![node("A", 0.0, 0.0)], &[]);
    for (world, at_work, stood) in [None, Some(no_link), Some(no_node)]
        .into_iter()
        .flat_map(|world| [(world.clone(), true), (world, false)])
        .flat_map(|(world, at_work)| {
            [Some((0.0, 0.0)), None].map(|at| (world.clone(), at_work, at))
        })
    {
        let case = format!("{world:?}, at work: {at_work}, stood at {stood:?}");
        let robot = Uuid::new_v4();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        );
        if let Some(world) = world {
            core.set_world(world, Vec::new());
        }
        let way = ["A", "M", "B"].map(str::to_owned).to_vec();
        core.take_route(robot, Uuid::new_v4(), way, (0.0, 0.0));
        core.places_kept.extend(stood.map(|at| (robot, at)));

        let mut check = PlaceCheck::default();
        check.check_first();
        let said = Said {
            at: Some((15.0, 0.0)),
            at_work,
            automatic: true,
            ..Said::default()
        };
        check.was_on(core.known_of(robot), NEW_PLACE_AFTER);
        let heard = check.take(&said, clock::now());
        assert_eq!(heard.unsure, said.at, "{case}");
        assert_eq!(heard.stands, stood, "{case}");
        assert_eq!(heard.doubt, None, "{case}");

        core.set_world(graph.clone(), zones.clone());
        check.was_on(core.known_of(robot), NEW_PLACE_AFTER);
        assert_eq!(check.take(&said, clock::now()).unsure, None, "{case}");
    }
}

/// The node and the zone the robot stands in stay its own; one that never said where it
/// stands holds none, not those of the origin it reports.
#[test]
fn a_lost_robot_keeps_its_node_and_its_zone() {
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    for (was, node, zone) in [
        (Some((10.0, 0.0)), Some("M"), Some("ZM")),
        (None, None, None),
    ] {
        let mut core = core_with_world();
        let inputs = [lost(robot, was), input(other, 20.0, 0.0, true)];
        core.read_spots(&inputs);
        let holds = core.holds_of_others(other, &inputs);
        for id in ["A", "M"] {
            let held = holds.holders_of(id, other) == [robot];
            assert_eq!(held, node == Some(id), "{id}, {was:?}");
        }
        let standing: Vec<String> = core.standing_nodes(other, &inputs).into_iter().collect();
        assert_eq!(standing, Vec::from_iter(node), "{was:?}");
        let ahead: Vec<String> = core
            .nodes_held_ahead(&inputs[0], &inputs)
            .into_iter()
            .collect();
        assert_eq!(ahead, Vec::from_iter(node), "{was:?}");

        let (progress, holds) = core.progress_and_holds(&inputs);
        let (occupancy, ..) = core
            .traffic_requests(&inputs, &progress, &holds)
            .expect("a world");
        let zones: Vec<&str> = occupancy
            .iter()
            .filter(|o| o.robot_id == robot)
            .map(|o| o.zone_id.as_str())
            .collect();
        assert_eq!(zones, Vec::from_iter(zone), "{was:?}");
    }
}

/// Left on a link with no route, the robot holds both its ends; one that never said where
/// it stands holds no link that passes the origin.
#[test]
fn a_lost_robot_on_a_link_keeps_its_ends() {
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    for (was, ends) in [(Some((14.0, 0.0)), ["M", "B"].as_slice()), (None, &[])] {
        let mut core = core_with_world();
        let inputs = [lost(robot, was)];
        core.read_spots(&inputs);
        let holds = core.holds_of_others(other, &inputs);
        for id in ["A", "M", "B"] {
            let held = holds.holders_of(id, other) == [robot];
            assert_eq!(held, ends.contains(&id), "{id}, {was:?}");
        }
    }
}

/// A robot let on past another that stands across its way is paused for it though that
/// one no longer knows where it is.
#[test]
fn a_robot_is_paused_for_a_lost_one_across_its_way() {
    let (mut core, [a, b], mut inputs) = standing_across(-1.5);
    let was = inputs[0].place();
    inputs[0].localized = false;
    inputs[0].position = (0.0, 0.0);
    inputs[0].last_place = was;
    let d = core.begin_tick(&inputs);
    assert!(sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);
    assert_eq!(core.shadow_paused[&b], [a]);
}

/// A charger and a wait node are not free with a lost robot on them, and are with one
/// that never said it stands there.
#[test]
fn a_charger_and_a_wait_node_under_a_lost_robot_are_not_free() {
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    for (was, free) in [(Some((20.0, 0.0)), false), (None, true)] {
        let core = wait_core();
        let low = charge_input(other, 10.0, 0.0, true, 0.1, vec![]);
        let inputs = [lost(robot, was), low.clone()];
        let picked = core.pick_free_charger(&low, &inputs);
        assert_eq!(picked.is_some(), free, "{was:?}");
    }
    for (was, node) in [(Some((10.0, 0.0)), "A"), (None, "M")] {
        let core = wait_core();
        let idle = charge_input(other, 20.0, 0.0, true, 0.95, vec![]);
        let inputs = [lost(robot, was), idle.clone()];
        let found = core.free_wait_node(&idle, &inputs);
        assert_eq!(found.as_deref(), Some(node), "{was:?}");
    }
}

/// Nor are they while a robot says that it is there and is not believed, or was let drive
/// to them and has not been heard since: it may stand there.
#[test]
fn a_charger_and_a_wait_node_a_robot_may_stand_at_are_not_free() {
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    for not_believed in [true, false] {
        for charges in [true, false] {
            let mut core = wait_core();
            let mut may = lost(robot, Some((0.0, 0.0)));
            let to = if charges { 20.0 } else { 10.0 };
            if not_believed {
                may.placing.unsure = Some((to, 0.0));
            } else {
                let mut way = ["A", "M", "B"].map(str::to_owned).to_vec();
                way.truncate(if charges { 3 } else { 2 });
                let end = way.len() - 1;
                hold_release(&mut core, robot, Uuid::new_v4(), way, end);
                may.silent = true;
                core.keep_unheard_ways(std::slice::from_ref(&may));
                core.clear_route(robot);
                assert!(core.unheard_ways.contains_key(&robot));
            }
            if charges {
                let low = charge_input(other, 10.0, 0.0, true, 0.1, vec![]);
                let picked = core.pick_free_charger(&low, &[may, low.clone()]);
                assert!(picked.is_none(), "{not_believed}");
            } else {
                // The site's other wait node is `A`, where the robot stood.
                let idle = charge_input(other, 20.0, 0.0, true, 0.95, vec![]);
                let found = core.free_wait_node(&idle, &[may, idle.clone()]);
                assert_eq!(found, None, "{not_believed}");
            }
        }
    }
}

/// A robot stopped on its protective field waits for the lost robot that stands in it.
#[test]
fn a_field_waits_for_a_lost_robot_in_it() {
    let (stopped, robot) = (Uuid::new_v4(), Uuid::new_v4());
    for (was, waits) in [(Some((10.5, 0.0)), true), (None, false)] {
        let mut core = core_with_world();
        core.field_stopped_since.insert(stopped, 0);
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
        core.node_waits.insert(
            robot,
            NodeWait {
                node: "A".to_owned(),
                holders: vec![stopped],
                kind: WaitKind::Node,
            },
        );
        core.find_wait_rings(&[input(stopped, 10.0, 0.0, false), lost(robot, was)]);
        assert_eq!(
            core.field_waits.get(&stopped) == Some(&robot),
            waits,
            "{was:?}"
        );
    }
}

/// No drive goes out to a robot that is not localized, nor is it given up: it goes out
/// once the robot is.
#[test]
fn a_drive_of_a_lost_robot_waits_until_it_is_localized() {
    let robot = Uuid::new_v4();
    let mut core = core_with_world();
    let spec = TaskSpec::new(Uuid::new_v4(), "navigate").with_target(TaskBinding::node("B"));
    let was = Some((10.0, 0.0));
    let (_, unsent) = core.try_plan_route(robot, spec.clone(), &[lost(robot, was)]);
    assert!(matches!(unsent, Some(Unsent::NotYet)), "{unsent:?}");
    let (sent, unsent) = core.try_plan_route(robot, spec, &[input(robot, 10.0, 0.0, true)]);
    assert!(unsent.is_none(), "{unsent:?}");
    assert_eq!(sent.route, ["M", "B"]);
}

/// A robot that stays not localized is named for it once the drive-stall limit has
/// passed, and the others go round it from then. One that names what stops it itself, or
/// is not heard, has that alarm; one that finds its pose has none.
#[test]
fn a_robot_long_not_localized_is_named_for_it() {
    let robot = Uuid::new_v4();
    let was = Some((10.0, 0.0));
    let after = |robot: &RobotInput, ms: u64| {
        let mut core = core_with_world();
        core.set_drive_stall_timeout_ms(5_000);
        core.begin_tick(std::slice::from_ref(robot));
        core.clock.advance(ms).unwrap();
        core.begin_tick(std::slice::from_ref(robot));
        core
    };
    let variant = |core: &FleetCore| {
        off_graph_alarm(core, robot).map(|alarm| alarm.params["variant"].clone())
    };
    let robot_lost = lost(robot, was);
    assert_eq!(
        variant(&after(&robot_lost, 4_000)),
        None,
        "it may find it yet"
    );
    let mut core = after(&robot_lost, 5_000);
    assert_eq!(variant(&core).as_deref(), Some("not_localized"));
    assert!(core.off_graph.contains(&robot));
    core.begin_tick(&[input(robot, 10.0, 0.0, true)]);
    assert_eq!(variant(&core), None, "it found it");

    let mut says_why = robot_lost.clone();
    says_why.reported_fault = RobotFaultState::Fault;
    assert_eq!(variant(&after(&says_why, 5_000)), None);
    let mut silent = robot_lost.clone();
    silent.silent = true;
    assert_eq!(variant(&after(&silent, 5_000)), None);
    let mut unheard = robot_lost;
    unheard.heard = false;
    assert_eq!(variant(&after(&unheard, 5_000)), None);
}

/// A robot on a route it was let drive to `M` of, `A` to `B`.
fn on_a_route(core: &mut FleetCore, robot: Uuid) -> RobotInput {
    let task = Uuid::new_v4();
    let route = ["A", "M", "B"].map(str::to_owned).to_vec();
    core.take_route(robot, task, route, None);
    let release = RouteRelease {
        task,
        attempt: 0,
        until: 1,
        revision: 0,
        floor: 0,
        doors: Vec::new(),
        short_since: None,
        route_hash: String::new(),
    };
    core.releases.insert(robot, release);
    RobotInput {
        reported_executing: Some(task),
        release: Some(ReleaseHeld::dispatched(1)),
        ..handed_over(lost(robot, None), CONTRACT_VERSION, &[])
    }
}

/// A restarted fleet takes the route of a robot back that has not said where it stands:
/// all it was let drive is kept for it, nodes and zones, and it is let no further until
/// it says.
#[test]
fn a_robot_on_a_route_that_never_said_where_it_stands_holds_what_it_was_let_drive() {
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let mut core = core_with_world();
    let mut driving = on_a_route(&mut core, robot);
    let ask = |core: &mut FleetCore, driving: &RobotInput| {
        let inputs = std::slice::from_ref(driving);
        core.read_spots(inputs);
        let (progress, holds) = core.progress_and_holds(inputs);
        let held = ["A", "M", "B"].map(|id| holds.holders_of(id, other) == [robot]);
        let asked = core.traffic_requests(inputs, &progress, &holds);
        let (occupancy, turns, _) = asked.expect("a world");
        let mut zones: Vec<String> = occupancy.into_iter().map(|o| o.zone_id).collect();
        zones.sort_unstable();
        zones.dedup();
        (held, zones, turns.len())
    };
    let (held, zones, turns) = ask(&mut core, &driving);
    assert_eq!(held, [true, true, false]);
    assert_eq!(zones, ["ZA", "ZM"]);
    assert_eq!(turns, 0);

    driving.localized = true;
    driving.position = (4.0, 0.0);
    let (held, _, turns) = ask(&mut core, &driving);
    assert_eq!(held, [true, true, false]);
    assert_eq!(turns, 1);
}

/// The place kept of `robot` for the next run, as its row holds it.
fn row_of(core: &FleetCore, robot: Uuid) -> Option<(f64, f64)> {
    let mut rows = core.fleet_state_rows().into_iter();
    let row = rows.find(|row| row.robot_id == robot && row.kind == LAST_PLACE)?;
    let at = |axis: &str| row.body[axis].as_f64().expect("a number");
    Some((at("x"), at("y")))
}

/// Where a robot stands is kept for the next run, as it was first read while its reports
/// only waver, and anew once it has moved. While it drives a route its way is kept
/// instead, and no place it has left; stood still or gone silent on it, its place too.
#[test]
fn a_robots_place_is_kept_for_the_next_run_and_does_not_waver() {
    let robot = Uuid::new_v4();
    let mut core = core_with_world();
    assert_eq!(row_of(&core, robot), None);
    core.keep_places(&[lost(robot, None)]);
    assert_eq!(row_of(&core, robot), None, "it never said");
    for x in [10.0, 10.02, 9.97, 10.03] {
        core.keep_places(&[input(robot, x, 0.0, true)]);
        assert_eq!(row_of(&core, robot), Some((10.0, 0.0)), "at {x}");
    }
    core.keep_places(&[input(robot, 10.2, 0.0, true)]);
    assert_eq!(row_of(&core, robot), Some((10.2, 0.0)));
    core.keep_places(&[lost(robot, Some((10.2, 0.0)))]);
    assert_eq!(
        row_of(&core, robot),
        Some((10.2, 0.0)),
        "no longer localized"
    );

    let route = ["M", "B"].map(str::to_owned).to_vec();
    core.take_route(robot, Uuid::new_v4(), route, (10.2, 0.0));
    let mut on_its_way = input(robot, 14.0, 0.0, false);
    on_its_way.drive.speed = 1.0;
    core.keep_places(std::slice::from_ref(&on_its_way));
    assert_eq!(row_of(&core, robot), None, "it drives");
    for x in [15.0, 15.02, 14.97] {
        core.keep_places(&[input(robot, x, 0.0, false)]);
        assert_eq!(row_of(&core, robot), Some((15.0, 0.0)), "it stands at {x}");
    }
    on_its_way.position = (16.0, 0.0);
    core.keep_places(std::slice::from_ref(&on_its_way));
    assert_eq!(row_of(&core, robot), None, "it drives on");
    on_its_way.silent = true;
    core.keep_places(std::slice::from_ref(&on_its_way));
    assert_eq!(row_of(&core, robot), Some((16.0, 0.0)), "it went silent");
}

/// A robot that moves off every link of the way held for it is kept its place too: a person
/// drives it, or its way is the one node it is brought back onto the network at. On a link of
/// that way, also the one it set off on, its way alone is kept, however far along it is.
#[test]
fn a_robot_that_moves_off_its_way_is_kept_its_place() {
    let robot = Uuid::new_v4();
    let rows = |route: &[&str], behind: Option<&str>, next: Option<usize>, at: (f64, f64)| {
        let mut core = core_with_world();
        let task = Uuid::new_v4();
        let route = route.iter().map(|&id| id.to_owned()).collect();
        core.take_route(robot, task, route, at);
        let head = core.route_heads.get_mut(&robot).expect("a route");
        head.behind = behind.map(str::to_owned);
        let mut moving = input(robot, at.0, at.1, false);
        moving.drive.speed = 1.0;
        moving.reported_executing = Some(task);
        moving.route_next = next;
        moving.release = Some(ReleaseHeld::dispatched(1));
        core.keep_places(std::slice::from_ref(&moving));
        row_of(&core, robot)
    };
    let whole = ["A", "M", "B"];
    for (next, x) in [(0, 0.0), (1, 5.0), (1, 9.8), (2, 9.8), (2, 15.0), (3, 19.8)] {
        for next in [None, Some(next)] {
            let kept = rows(&whole, None, next, (x, 0.3));
            assert_eq!(kept, None, "on its way at {x}, says {next:?}");
        }
    }
    for (next, x) in [(0, 5.0), (1, 15.0), (2, 19.8)] {
        for next in [None, Some(next)] {
            let kept = rows(&["M", "B"], Some("A"), next, (x, 0.0));
            assert_eq!(kept, None, "set off from a link, at {x}, says {next:?}");
        }
    }
    for (route, at) in [
        (&whole[..], (5.0, 2.0)),
        (&["M", "B"], (5.0, 0.0)),
        (&["M"], (9.2, 0.0)),
    ] {
        assert_eq!(rows(route, None, None, at), Some(at), "{route:?}");
    }
}

/// The next run knows the place, past the window it waits for its robots in, and hands it
/// on to the one after. What the robot says itself stands over it.
#[test]
fn a_place_read_back_is_kept_until_the_robot_says_where_it_is() {
    let robot = Uuid::new_v4();
    let mut core = core_with_world();
    core.keep_places(&[input(robot, 10.0, 0.0, true)]);
    for _ in 0..2 {
        let before = core;
        core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.restore(through_the_ledger(&before, &[]));
        core.clock.advance(5_000).unwrap();
        core.begin_tick(&[]);
        assert_eq!(core.place_kept(robot), Some((10.0, 0.0)));
        assert_eq!(row_of(&core, robot), Some((10.0, 0.0)));
    }
    let row = core.fleet_state_rows();
    core.begin_tick(&[input(robot, 20.0, 0.0, true)]);
    core.restore_fleet_state(row);
    assert_eq!(core.place_kept(robot), Some((20.0, 0.0)));
}

/// A robot heard at `at`, which nothing the fleet knew speaks for and which is not believed.
fn at_its_word(robot: Uuid, at: (f64, f64)) -> RobotInput {
    RobotInput {
        placing: Placing {
            unsure: Some(at),
            stands: Some(at),
            settling: true,
            ..Placing::default()
        },
        ..lost(robot, Some(at))
    }
}

/// The first place a robot says is kept from the others and speaks for nothing: neither the
/// fleet started anew, nor a tick that hears no place of the robot, makes it the place the
/// fleet knew. Believed, it is.
#[test]
fn a_place_at_the_robots_word_alone_is_kept_as_that() {
    let robot = Uuid::new_v4();
    let at = (10.0, 0.0);
    let known = |core: &FleetCore| (core.place_kept(robot), core.known_of(robot).place);
    let unheard = RobotInput {
        heard: false,
        ..lost(robot, Some(at))
    };
    let mut core = core_with_world();
    core.keep_places(&[at_its_word(robot, at)]);
    for run in 0..3 {
        assert_eq!(known(&core), (Some(at), None), "run {run}");
        let before = core;
        core = core_with_world();
        core.restore(through_the_ledger(&before, &[]));
        assert_eq!(known(&core), (Some(at), None), "run {run}, read back");
        core.begin_tick(std::slice::from_ref(&unheard));
    }
    core.keep_places(&[lost(robot, Some(at))]);
    assert_eq!(known(&core), (Some(at), None), "it booted off the map");
    core.keep_places(&[input(robot, at.0, at.1, true)]);
    assert_eq!(known(&core), (Some(at), Some(at)), "believed");
    let before = core;
    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, &[]));
    assert_eq!(known(&core), (Some(at), Some(at)), "believed, read back");
}

/// The robot, known at `was` or by its way alone, says it is at `at` and is not believed.
fn doubted(robot: Uuid, was: Option<(f64, f64)>, at: (f64, f64)) -> RobotInput {
    RobotInput {
        placing: Placing {
            unsure: Some(at),
            stands: was,
            settling: true,
            ..Placing::default()
        },
        ..lost(robot, was)
    }
}

/// The row that tells the next run where `robot` may stand.
fn whole_row_of(core: &FleetCore, robot: Uuid) -> serde_json::Value {
    let mut rows = core.fleet_state_rows().into_iter();
    let row = rows.find(|row| row.robot_id == robot && row.kind == LAST_PLACE);
    row.map_or(serde_json::Value::Null, |row| row.body)
}

/// A run started anew from what `before` leaves behind.
fn started_anew(before: &FleetCore) -> FleetCore {
    let mut core = core_with_world();
    core.restore(through_the_ledger(before, &[]));
    core
}

/// A robot that is not believed may be where it says as well as where it was known. The next
/// run is told of both, however long the robot is not heard, and of the latest place it said.
/// Its word wavers no more than its place does, and no person is to see to it for that.
#[test]
fn where_a_robot_says_it_is_goes_to_the_next_run_beside_where_it_was() {
    let robot = Uuid::new_v4();
    let was = (0.0, 0.0);
    let mut core = core_with_world();
    core.keep_places(&[input(robot, was.0, was.1, true)]);
    let place = |x: f64| json!({"x": 0.0, "y": 0.0, "said": [x, 0.0]});
    for (says, kept) in [(5.0, 5.0), (10.0, 10.0), (10.03, 10.0), (9.97, 10.0)] {
        core.keep_places(&[doubted(robot, Some(was), (says, 0.0))]);
        assert_eq!(whole_row_of(&core, robot), place(kept), "says {says}");
    }
    let unheard = RobotInput {
        heard: false,
        ..lost(robot, Some(was))
    };
    for run in 0..3 {
        core = started_anew(&core);
        core.begin_tick(std::slice::from_ref(&unheard));
        assert_eq!(whole_row_of(&core, robot), place(10.0), "run {run}");
        assert_eq!(core.known_of(robot).place, Some(was));
        assert_eq!(core.known_of(robot).doubt, None);
    }
}

/// Of a robot that drives, or drove, its way is kept, and no place it has left. Where it says
/// it is off that way is kept all the same, as its word alone.
#[test]
fn where_a_robot_says_it_is_goes_to_the_next_run_beside_its_way() {
    let at = (10.0, 5.0);
    for was in [None, Some((2.0, 0.0))] {
        let robot = Uuid::new_v4();
        let mut core = core_with_world();
        let way = ["A", "M"].map(str::to_owned).to_vec();
        core.take_route(robot, Uuid::new_v4(), way, (0.0, 0.0));
        let mut drives = doubted(robot, was, at);
        drives.drive.speed = 1.0;
        core.keep_places(&[drives]);
        let word = json!({"x": 10.0, "y": 5.0, "unsure": true, "said": [10.0, 5.0]});
        assert_eq!(whole_row_of(&core, robot), word, "known at {was:?}");
        let core = started_anew(&core);
        assert_eq!(whole_row_of(&core, robot), word, "read back");
        assert_eq!(core.place_kept(robot), None, "it is no place it stood at");
        assert_eq!(core.known_of(robot).place, None);
        assert!(!core.known_of(robot).way.is_empty());
    }
}

/// Where a robot said it was is kept no longer once it is heard to be believed, or to say
/// nothing the fleet doubts, once people took it off the roster, or once a person has seen
/// to where it is. A tick with nothing of the robot takes nothing away.
#[test]
fn where_a_robot_said_it_was_goes_once_that_is_settled() {
    let robot = Uuid::new_v4();
    let was = (0.0, 0.0);
    let mut before = core_with_world();
    before.keep_places(&[input(robot, was.0, was.1, true)]);
    before.keep_places(&[doubted(robot, Some(was), (10.0, 0.0))]);
    let said = |core: &FleetCore| !whole_row_of(core, robot)["said"].is_null();

    let mut core = started_anew(&before);
    core.keep_places(&[]);
    core.keep_places(&[doubted(robot, Some(was), (10.0, 0.0))]);
    assert!(said(&core));
    assert!(!core.trust_place(robot), "no person is waited for");
    assert!(said(&core), "nor has one seen to it");
    core.keep_places(&[input(robot, 10.0, 0.0, true)]);
    assert!(!said(&core), "believed there");

    let mut core = started_anew(&before);
    core.keep_places(&[lost(robot, Some(was))]);
    assert!(!said(&core), "heard, and nothing it says is doubted");

    let mut core = started_anew(&before);
    core.robot_taken_off(robot, 0);
    assert!(!said(&core), "taken off the roster");

    let mut waits = doubted(robot, Some(was), (10.0, 0.0));
    waits.placing.doubt = Some(PlaceDoubt {
        variant: "jumped",
        from: was,
        to: (10.0, 0.0),
        times: 3,
        lasting: true,
    });
    before.keep_places(&[waits]);
    let mut core = started_anew(&before);
    assert!(said(&core));
    assert!(core.trust_place(robot));
    assert!(said(&core), "not heard since a person saw to it");
    core.keep_places(&[input(robot, 10.0, 0.0, true)]);
    assert!(!said(&core), "heard, and believed there");
}

/// A place goes to the next run with the map the robot named there. A run on another map keeps
/// the others from it, measures no word of the robot by it, and hands it on as the robot's
/// word alone; with no map named, or the same one, it is where the robot was.
#[test]
fn a_place_believed_on_another_map_is_known_there_alone() {
    let robot = Uuid::new_v4();
    let was = (10.0, 0.0);
    for (named, known) in [(Some("upper"), false), (Some("floor"), true), (None, true)] {
        let mut before = core_with_world();
        let mut believed = input(robot, was.0, was.1, true);
        believed.placing.map = named.map(str::to_owned);
        before.keep_places(&[believed]);
        let mut core = started_anew(&before);
        assert_eq!(core.place_kept(robot), Some(was), "{named:?}");

        // Told of it before the run knows its map, or after.
        for map_first in [false, true] {
            let mut check = PlaceCheck::default();
            check.check_first();
            if map_first {
                check.set_map(Some("floor".to_owned()));
            }
            check.was_on(core.known_of(robot), NEW_PLACE_AFTER);
            check.set_map(Some("floor".to_owned()));
            let unsaid = check.take(&Said::default(), clock::now());
            let case = format!("{named:?}, map first: {map_first}");
            assert_eq!(unsaid.stands, Some(was), "{case}");
            assert_eq!(unsaid.at_its_word, !known, "{case}");
            let far = Said {
                at: Some((90.0, 0.0)),
                map: named.map(|_| "floor"),
                ..Said::default()
            };
            let heard = check.take(&far, clock::now());
            assert_eq!(heard.unsure, far.at, "{case}");
            assert_eq!(
                heard.stands,
                if known { Some(was) } else { far.at },
                "{case}"
            );
            assert_eq!(heard.doubt.is_some(), known, "{case}: moved from there");
        }
        if !known {
            core.keep_places(&[RobotInput {
                placing: Placing {
                    unsure: Some(was),
                    stands: Some(was),
                    at_its_word: true,
                    elsewhere: true,
                    ..Placing::default()
                },
                ..lost(robot, Some(was))
            }]);
            assert_eq!(core.known_of(robot).place, None);
            assert_eq!(whole_row_of(&core, robot)["unsure"], true);
        }
    }
}

/// A ledger reached late: a place an earlier run believed stands over the robot's word of
/// this one, and a word of an earlier run stands over nothing this run has.
#[test]
fn only_a_place_that_was_believed_is_read_back_over_the_robots_word() {
    let robot = Uuid::new_v4();
    let (kept, said) = ((10.0, 0.0), (20.0, 0.0));
    let word = at_its_word(robot, said);
    let believed = input(robot, said.0, said.1, true);
    let earlier_believed = input(robot, kept.0, kept.1, true);
    let earlier_word = at_its_word(robot, kept);
    for (earlier, now, place, known) in [
        (&earlier_believed, &word, kept, Some(kept)),
        (&earlier_word, &word, said, None),
        (&earlier_word, &believed, said, Some(said)),
    ] {
        let mut before = core_with_world();
        before.keep_places(std::slice::from_ref(earlier));
        let mut core = core_with_world();
        core.keep_places(std::slice::from_ref(now));
        core.restore(through_the_ledger(&before, &[]));
        assert_eq!(core.place_kept(robot), Some(place));
        assert_eq!(core.known_of(robot).place, known);
    }
}

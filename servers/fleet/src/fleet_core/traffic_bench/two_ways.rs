//! A robot at a fork whose ways are closed: which of them counts as closed for good, which it
//! goes back to, and that it is not sent from the one to the other without end.

use super::*;

/// `P` parts to `E` and to `O`, and both lead on to `G`. `N` is beside `E`, near enough that a
/// robot at the one keeps others off the other, and leads to `P` alone; past `P` a way leads
/// off to `Z`, and one to the wait node `D` and back.
fn fork_with_a_node_beside_one_way() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("E", 6.0, 0.0),
        node("N", 6.0, 1.0),
        node("O", 6.0, -6.0),
        node("G", 12.0, 0.0),
        node("Z", -6.0, 0.0),
        RouteNode {
            service_point: true,
            wait_models: Vec::new(),
            ..node("D", 0.0, 6.0)
        },
    ];
    let mut links = vec![
        link("PE", "P", "E"),
        link("EG", "E", "G"),
        link("PO", "P", "O"),
        link("OG", "O", "G"),
        link("NP", "N", "P"),
        link("PZ", "P", "Z"),
    ];
    links.extend(two_way("PD", "P", "D"));
    (nodes, links)
}

/// `R` meets `W`, which waits for it in turn, goes round by the other way, and finds a robot
/// there that has faulted for good. The first way is closed only for as long as `R` stands in
/// `W`'s: `R` goes back to it, one of the two gives way, and both get on.
#[test]
fn a_way_closed_by_a_robot_that_waits_for_this_one_is_gone_back_to() {
    let (nodes, links) = fork_with_a_node_beside_one_way();
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .sent("R", &["P", "E", "G"])
        .sent("W", &["N", "P", "Z"])
        .idle("H", "O")
        .faulted("H", 0, LIMIT);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.stuck.is_empty(), "{outcome:#?}");
        assert_eq!(outcome.aside, BTreeSet::from(["R"]), "{outcome:#?}");
    }
}

/// Both ways are closed by robots that wait for `R` in turn. It is not sent from the one to the
/// other and back: once it has met both, one of a ring gives way, and all get on.
#[test]
fn two_ways_closed_by_robots_that_wait_for_this_one_are_each_tried_once() {
    let (mut nodes, mut links) = fork_with_a_node_beside_one_way();
    nodes.extend([node("M", 6.0, -7.0), node("Y", -6.0, 6.0)]);
    links.extend([link("MP", "M", "P"), link("PY", "P", "Y")]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .sent("R", &["P", "E", "G"])
        .sent("W", &["N", "P", "Z"])
        .sent("V", &["M", "P", "Y"]);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.stuck.is_empty(), "{outcome:#?}");
        let sent = outcome.cancels.get("R").copied().unwrap_or_default();
        assert!(sent <= 2, "sent off {sent} times: {outcome:#?}");
    }
}

/// Two ways lead on from `P`, each along a link an idle robot with nowhere to go stands beside,
/// at a node of its own. The robot at `P` is not sent from the one to the other and back.
#[test]
fn a_robot_is_not_sent_to_and_fro_between_two_links_robots_stand_beside() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 16.0, 0.0),
        node("Y", 0.0, -16.0),
        node("G", 16.0, -16.0),
        node("V", 12.0, 1.1),
        node("V0", 12.0, 7.0),
        node("W", -1.1, -12.0),
        node("W0", -7.0, -12.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("PY", "P", "Y"),
        link("YG", "Y", "G"),
        link("V0V", "V0", "V"),
        link("W0W", "W0", "W"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .sent("R", &["P", "X", "G"])
        .idle("V", "V")
        .idle("W", "W");
    not_sent_to_and_fro(&scene);
}

/// As [`a_robot_is_not_sent_to_and_fro_between_two_links_robots_stand_beside`], the second way
/// parting a node further on: the robot would drive there and back.
#[test]
fn a_robot_is_not_driven_to_and_fro_between_two_forks() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("Q", 0.0, -8.0),
        node("X", 16.0, 0.0),
        node("Y", 16.0, -8.0),
        node("G", 24.0, 0.0),
        node("V", 12.0, 1.1),
        node("V0", 12.0, 7.0),
        node("W", 12.0, -9.1),
        node("W0", 12.0, -15.0),
    ];
    let mut links = vec![
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("QY", "Q", "Y"),
        link("YG", "Y", "G"),
        link("V0V", "V0", "V"),
        link("W0W", "W0", "W"),
    ];
    links.extend(two_way("PQ", "P", "Q"));
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .sent("R", &["P", "X", "G"])
        .idle("V", "V")
        .idle("W", "W");
    not_sent_to_and_fro(&scene);
}

fn not_sent_to_and_fro(scene: &Scene) {
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.stuck.contains_key("R"), "{outcome:#?}");
        let sent = outcome.cancels.get("R").copied().unwrap_or_default();
        assert!(sent <= 1, "sent round {sent} times: {outcome:#?}");
    }
}

/// `R`, at `P`, was sent round `X`. A robot that has stopped at `B` closes the node beside it,
/// and not `X` beside that one again.
#[test]
fn a_stopped_robot_closes_no_node_past_those_beside_it() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 6.0, 0.0),
        node("M", 6.0, 1.1),
        node("B", 6.0, 2.2),
        node("B0", 6.0, 8.0),
        node("O", 6.0, -6.0),
        node("G", 12.0, 0.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("PM", "P", "M"),
        link("B0B", "B0", "B"),
        link("PO", "P", "O"),
        link("XG", "X", "G"),
        link("OG", "O", "G"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .sent("R", &["P", "O", "G"])
        .idle("H", "B");
    assert_eq!(closed_of(&scene, "H", &["X", "M"], |_, _| ()), ["M"]);
}

/// `R` stands in a zone one robot at a time drives, and one that has stopped was brought into
/// it by hand: the zone keeps `R` off no node in it, as it is in there already.
#[test]
fn a_zone_the_robot_stands_in_closes_no_way_to_it() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 6.0, 0.0),
        node("O", 6.0, -6.0),
        node("B", 0.0, 6.0),
        node("G", 12.0, 0.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("PO", "P", "O"),
        link("XG", "X", "G"),
        link("OG", "O", "G"),
    ];
    let zone = Zone {
        polygon: Polygon::new(vec![[-2.0, -2.0], [8.0, -2.0], [8.0, 8.0], [-2.0, 8.0]]),
        ..square_zone("Z", 0.0, 0.0)
    };
    let scene = Scene::new(nodes, &links, vec![zone])
        .bodied()
        .sent("R", &["P", "O", "G"])
        .idle("H", "B");
    assert_eq!(
        closed_of(&scene, "H", &["X"], |_, _| ()),
        Vec::<String>::new()
    );
}

/// A large robot elsewhere makes nodes interfere that do not for two small ones: a small one
/// that has stopped at the one keeps a small one off no other.
#[test]
fn a_node_beside_a_stopped_robot_is_closed_by_the_size_of_the_two() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 6.0, 0.0),
        node("B", 6.0, 1.6),
        node("B0", 6.0, 8.0),
        node("O", 6.0, -6.0),
        node("G", 12.0, 0.0),
        node("L", 30.0, 30.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("B0B", "B0", "B"),
        link("PO", "P", "O"),
        link("XG", "X", "G"),
        link("OG", "O", "G"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .sent("R", &["P", "O", "G"])
        .idle("H", "B")
        .idle("L", "L");
    let large = crate::node_pairs::Footprint {
        length_m: 2.4,
        width_m: 1.6,
        ..BODY
    };
    for (which, closed) in [("L", vec![]), ("H", vec!["X"])] {
        let grown = |name: &str, robot: &mut RobotInput| {
            if name == which {
                robot.footprint = Some(large);
            }
        };
        assert_eq!(closed_of(&scene, "H", &["X"], grown), closed, "{which}");
    }
}

/// A robot that has stopped on a link, at no node, closes the way of the link beside it.
#[test]
fn a_robot_stopped_on_a_link_closes_the_link_beside_it() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 16.0, 0.0),
        node("O", 6.0, -6.0),
        node("G", 22.0, 0.0),
        node("V", 4.0, 0.95),
        node("V0", 14.0, 0.95),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("PO", "P", "O"),
        link("XG", "X", "G"),
        link("OG", "O", "G"),
        link("V0V", "V0", "V"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .sent("R", &["P", "O", "G"])
        .idle("H", "V");
    for (at, closed) in [((9.0, 0.95), vec!["X"]), ((9.0, 6.0), vec![])] {
        let put = |name: &str, robot: &mut RobotInput| {
            if name == "H" {
                robot.position = at;
            }
        };
        assert_eq!(closed_of(&scene, "H", &["X"], put), closed, "{at:?}");
    }
}

/// `R`, sent round a zone a faulted robot stood in and held at the next one for another, is
/// sent back once the first robot has driven out of its zone.
#[test]
fn a_zone_that_opens_again_is_gone_back_to() {
    let (mut nodes, mut links) = two_lines_side_by_side(&[1, 2, 5]);
    nodes.extend([
        at("X0", 3.0, -1.0),
        at("X1", 3.0, -3.0),
        at("Y0", 3.0, 2.0),
        at("Y1", 3.0, 4.0),
    ]);
    links.extend([link("X0X1", "X0", "X1"), link("Y0Y1", "Y0", "Y1")]);
    let zone = |id: &str, from: f64, to: f64| Zone {
        polygon: Polygon::new(vec![[10.0, from], [14.0, from], [14.0, to], [10.0, to]]),
        ..square_zone(id, 0.0, 0.0)
    };
    let zones = vec![zone("Z", -6.0, 1.5), zone("Y", 2.5, 10.0)];
    let scene = Scene::new(nodes, &links, zones)
        .staying()
        .sent("H", &["X0", "X1"])
        .sent("K", &["Y0", "Y1"])
        .sent("R", &["N0", "N1", "N2", "N3", "N4", "N5"])
        .faulted("H", 0, 100)
        .faulted("K", 0, LIMIT);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.finished.contains_key("R"), "{outcome:#?}");
        assert_eq!(outcome.cancels.get("R"), Some(&2), "{outcome:#?}");
    }
}

/// Of `sent`, the nodes that count as closed for `R` as `scene` begins, `stopped` having
/// stopped for good and each robot's report changed as `change` has it, by its name.
fn closed_of(
    scene: &Scene,
    stopped: &str,
    sent: &[&str],
    change: impl Fn(&str, &mut RobotInput),
) -> Vec<String> {
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
    let id = |name: &str| {
        bots.iter()
            .find(|bot| bot.name == name)
            .expect("a robot")
            .id
    };
    let mut inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    for (bot, robot) in bots.iter().zip(&mut inputs) {
        change(bot.name, robot);
    }
    core.read_spots(&inputs);
    // The second reads the robots by the link stretch table the first asks for.
    core.traffic(&inputs);
    core.traffic(&inputs);
    core.clock.advance(60_000).expect("a clock");
    core.stopped_since.insert(id(stopped), 0);
    let robot = inputs.iter().find(|i| i.robot_id == id("R")).expect("R");
    let sent = sent.iter().map(|node| (*node).to_owned()).collect();
    let closers = core.closers(&inputs);
    let closed = core.closed_yet(robot, &sent, &WaysTried::default(), &inputs, &closers);
    closed.into_keys().collect()
}

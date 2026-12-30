//! A robot at a fork whose ways are closed: which of them counts as closed for good, which it
//! goes back to, and that it is not sent from the one to the other without end.

use super::*;

/// The body of a robot too large to pass where two of [`BODY`] do.
const LARGE: crate::node_pairs::Footprint = crate::node_pairs::Footprint {
    length_m: 2.4,
    width_m: 1.6,
    ..BODY
};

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
    met_by_one_that_waits(|scene| scene);
}

/// So does it where a cancel that sends it off does not reach it: the way it was to go back to
/// was never tried, and the next cancel sends it there all the same.
#[test]
fn a_way_is_gone_back_to_though_the_robot_did_not_hear_of_it() {
    for which in 1..=3 {
        met_by_one_that_waits(|scene| scene.not_hearing("R", which));
    }
}

fn met_by_one_that_waits(change: impl Fn(Scene) -> Scene) {
    let (nodes, links) = fork_with_a_node_beside_one_way();
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .sent("R", &["P", "E", "G"])
        .sent("W", &["N", "P", "Z"])
        .idle("H", "O")
        .faulted("H", 0, LIMIT);
    let scene = change(scene);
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
/// at a node of its own. The robot at `P` is not sent from the one to the other and back,
/// whether it is on work or on a move of the fleet's own.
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
    not_sent_to_and_fro(&nodes, &links);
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
    not_sent_to_and_fro(&nodes, &links);
}

/// `R` drives from `P` by `X` to `G`, with idle robots at `V` and `W`: it is sent round once at
/// most, on work, to wait and to charge.
fn not_sent_to_and_fro(nodes: &[RouteNode], links: &[RouteLink]) {
    for send in [Scene::sent, Scene::sent_to_wait, Scene::sent_to_charge] {
        let scene = Scene::new(nodes.to_vec(), links, Vec::new())
            .bodied()
            .staying()
            .idle("V", "V")
            .idle("W", "W");
        let scene = send(scene, "R", &["P", "X", "G"]);
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(outcome.clash.is_none(), "{outcome:#?}");
            assert!(outcome.stuck.contains_key("R"), "{outcome:#?}");
            let sent = outcome.cancels.get("R").copied().unwrap_or_default();
            assert!(sent <= 1, "sent round {sent} times: {outcome:#?}");
        }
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
    for (which, closed) in [("L", vec![]), ("H", vec!["X"])] {
        let grown = |name: &str, robot: &mut RobotInput| {
            if name == which {
                robot.footprint = Some(LARGE);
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
    for (at, closed) in [((9.0, 0.95), vec!["P-X"]), ((9.0, 6.0), vec![])] {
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

/// `I` stands at the wait node `E` with nowhere to be moved to, and past `O` a robot has faulted for good:
/// `R` finds both ways closed and stands. Once `K` leaves the wait node `D`, `I` can be moved
/// there, and `R` goes back to `E` for it.
#[test]
fn a_way_closed_by_an_idle_robot_is_gone_back_to_once_that_one_can_be_moved() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        RouteNode {
            service_point: true,
            wait_models: Vec::new(),
            ..node("E", 6.0, 0.0)
        },
        node("O", 6.0, -6.0),
        node("G", 12.0, 0.0),
        RouteNode {
            service_point: true,
            wait_models: Vec::new(),
            ..node("D", 6.0, 6.0)
        },
        node("Y", 6.0, 12.0),
    ];
    let links = vec![
        link("PE", "P", "E"),
        link("EG", "E", "G"),
        link("PO", "P", "O"),
        link("OG", "O", "G"),
        link("ED", "E", "D"),
        link("DY", "D", "Y"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .aside_to_wait_nodes_only()
        .sent("R", &["P", "E", "G"])
        .idle("I", "E")
        .idle("K", "D")
        .idle("H", "O")
        .faulted("H", 0, LIMIT)
        .order("K to Y", 70, "Y");
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.finished.contains_key("K to Y"), "{outcome:#?}");
        assert!(outcome.finished.contains_key("R"), "{outcome:#?}");
        let sent = outcome.cancels.get("R").copied().unwrap_or_default();
        assert!(sent <= 2, "sent off {sent} times: {outcome:#?}");
    }
}

fn waits_at(id: &str, x: f64, y: f64) -> RouteNode {
    RouteNode {
        service_point: true,
        wait_models: Vec::new(),
        ..node(id, x, y)
    }
}

/// `P` parts to `E` and to `O`, and both lead on to `G` and `T`. `E` leads off to `D` and on
/// to `Y`. Robots wait at `E`, `G` and `D`: the nearest `E` leads to is `G`, on the way of a
/// robot bound for `T`.
fn fork_with_a_place_aside() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        node("P", 0.0, 0.0),
        waits_at("E", 6.0, 0.0),
        node("O", 6.0, -6.0),
        waits_at("G", 12.0, 0.0),
        node("T", 18.0, 0.0),
        waits_at("D", 6.0, 10.0),
        node("Y", 6.0, 16.0),
        node("L", 0.0, 16.0),
    ];
    let links = vec![
        link("PE", "P", "E"),
        link("EG", "E", "G"),
        link("PO", "P", "O"),
        link("OG", "O", "G"),
        link("GT", "G", "T"),
        link("ED", "E", "D"),
        link("DY", "D", "Y"),
        link("LD", "L", "D"),
    ];
    (nodes, links)
}

/// `R` finds `E` barred by `I`, idle, and `O` by a robot that has faulted for good. `I` could go
/// to `G` all along, which would leave it in `R`'s way. Once `K` leaves `D`, `I` can be moved out
/// of the way, and `R` goes back to `E` for it.
#[test]
fn a_way_is_gone_back_to_once_the_robot_there_can_be_moved_out_of_the_way() {
    let (nodes, links) = fork_with_a_place_aside();
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .aside_to_wait_nodes_only()
        .sent("R", &["P", "E", "G", "T"])
        .idle("I", "E")
        .idle("K", "D")
        .idle("H", "O")
        .faulted("H", 0, LIMIT)
        .order("K to Y", 70, "Y");
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.finished.contains_key("R"), "{outcome:#?}");
        assert_eq!(outcome.cancels.get("R"), Some(&2), "{outcome:#?}");
    }
}

/// As [`a_way_is_gone_back_to_once_the_robot_there_can_be_moved_out_of_the_way`], with `L` bound
/// for `D` as `K` leaves it: where that is taken again before `I` is moved there, `R` has gone
/// back for nothing, once, and stands.
#[test]
fn a_way_gone_back_to_for_nothing_is_not_gone_back_to_again() {
    let (mut nodes, mut links) = fork_with_a_place_aside();
    nodes.extend([node("Q", 0.0, -12.0), node("V", 6.0, -12.0)]);
    links.retain(|link| link.id != "PO");
    links.extend(two_way("PQ", "P", "Q"));
    links.extend([link("QO", "Q", "O"), link("QV", "Q", "V")]);
    let mut in_vain = 0;
    for tick in 72..80 {
        let scene = Scene::new(nodes.clone(), &links, Vec::new())
            .bodied()
            .staying()
            .aside_to_wait_nodes_only()
            .sent("R", &["P", "E", "G", "T"])
            .idle("I", "E")
            .idle("K", "D")
            .idle("L", "L")
            .idle("H", "O")
            .faulted("H", 0, LIMIT)
            .order("K to Y", 70, "Y")
            .order("L to D", tick, "D");
        let outcome = scene.run_whole(false);
        assert!(outcome.clash.is_none(), "{tick}: {outcome:#?}");
        let sent = outcome.cancels.get("R").copied().unwrap_or_default();
        assert!(sent <= 2, "{tick}: sent off {sent} times: {outcome:#?}");
        in_vain += u32::from(sent == 2 && outcome.stuck.contains_key("R"));
    }
    assert!(in_vain > 0, "in some of them it goes back for nothing");
}

/// `R` finds `E` barred by `I`, idle beside it with nowhere to go, and `O` by a robot that has
/// faulted for good. Once `I` is given work and waits for `R` in turn, `R` goes back to `E`, one
/// of the two gives way, and both get on. The cancel that sends `R` back as `I` sets off does not
/// reach it: it is judged again with `I` waiting.
#[test]
fn a_way_is_gone_back_to_once_the_robot_there_has_work_and_waits_for_this_one() {
    let (mut nodes, links) = fork_with_a_node_beside_one_way();
    for wait in nodes.iter_mut().filter(|n| n.id == "D") {
        wait.wait_models = vec!["M".to_owned()];
    }
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .aside_to_wait_nodes_only()
        .of_model("R", "M")
        .sent("R", &["P", "E", "G"])
        .not_hearing("R", 2)
        .idle("I", "N")
        .idle("H", "O")
        .faulted("H", 0, LIMIT)
        .order("I to Z", 70, "Z");
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.stuck.is_empty(), "{outcome:#?}");
        assert!(outcome.finished.contains_key("I to Z"), "{outcome:#?}");
        assert_eq!(outcome.aside, BTreeSet::from(["R"]), "{outcome:#?}");
    }
}

/// `R` finds `E` barred by `I`, idle, and `O` by a robot that has faulted for good. All `I` could
/// go to is `G`, on `R`'s way, and nearer than that `J`, past the node `R` stands at. `K` comes to
/// `J` and leaves it: that makes no way for `R`, which is not sent back for it.
#[test]
fn a_place_that_makes_no_way_is_nothing_to_go_back_for() {
    let (mut nodes, mut links) = fork_with_a_place_aside();
    nodes.retain(|n| !["D", "Y", "L"].contains(&n.id.as_str()));
    links.retain(|l| !["ED", "DY", "LD"].contains(&l.id.as_str()));
    for (id, x) in [("G", 24.0), ("T", 30.0)] {
        let at = nodes.iter_mut().find(|n| n.id == id).expect("a node");
        at.position.x = x;
    }
    nodes.extend([waits_at("J", -4.0, 0.0), node("A", -4.0, 6.0)]);
    links.extend(two_way("AJ", "A", "J"));
    links.extend([link("EP", "E", "P"), link("PJ", "P", "J")]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .aside_to_wait_nodes_only()
        .sent("R", &["P", "E", "G", "T"])
        .idle("I", "E")
        .idle("K", "A")
        .idle("H", "O")
        .faulted("H", 0, LIMIT)
        .order("1", 70, "J")
        .order("2", 80, "A")
        .order("3", 90, "J")
        .order("4", 100, "A");
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.finished.contains_key("4"), "{outcome:#?}");
        assert_eq!(outcome.cancels.get("R"), Some(&1), "{outcome:#?}");
    }
}

/// `P` parts to `E` and to `Q`, which leads to `E` as well and to `O`; both lead on to `G`, by
/// `O` the shorter way. All a robot idle at `E` could go to is `D`, by way of `P` alone.
fn fork_with_the_place_aside_behind_it() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("E", 12.0, 0.0),
        waits_at("D", 0.0, 12.0),
        node("G", 24.0, -4.0),
        node("Q", 12.0, -12.0),
        node("O", 24.0, -12.0),
    ];
    let links = vec![
        link("PE", "P", "E"),
        link("EP", "E", "P"),
        link("PD", "P", "D"),
        link("EG", "E", "G"),
        link("PQ", "P", "Q"),
        link("QE", "Q", "E"),
        link("QO", "Q", "O"),
        link("OG", "O", "G"),
    ];
    (nodes, links)
}

/// `R` waits at `P` for `I`, idle at `E`, which cannot be moved to `D` past it, and goes on to
/// `Q`, where `O` is barred for good. `P` is free now, so `I` can be moved out of the way of a
/// robot that comes from `Q`: `R` goes on by `E`, whatever it is sent for.
#[test]
fn a_way_is_gone_back_to_by_where_the_robot_would_wait_now() {
    let (nodes, links) = fork_with_the_place_aside_behind_it();
    goes_on_by_the_first_way(&nodes, &links);
}

/// So it does where that place is `P` itself, which `R` drove by the first time and would not
/// drive by from `Q`.
#[test]
fn a_way_is_gone_back_to_by_the_way_the_robot_would_drive_now() {
    let (mut nodes, mut links) = fork_with_the_place_aside_behind_it();
    nodes.retain(|n| !["D", "P"].contains(&n.id.as_str()));
    nodes.push(waits_at("P", 0.0, 0.0));
    links.retain(|l| l.id != "PD");
    goes_on_by_the_first_way(&nodes, &links);
}

fn goes_on_by_the_first_way(nodes: &[RouteNode], links: &[RouteLink]) {
    for send in [Scene::sent, Scene::sent_to_wait, Scene::sent_to_charge] {
        for faulted in [true, false] {
            let scene = Scene::new(nodes.to_vec(), links, Vec::new())
                .bodied()
                .staying()
                .aside_to_wait_nodes_only()
                .idle("I", "E")
                .idle("H", "O")
                .faulted("nobody", 0, 1);
            let scene = if faulted {
                scene.faulted("H", 0, LIMIT)
            } else {
                scene
            };
            let scene = send(scene, "R", &["P", "E", "G"]);
            for reversed in [false, true] {
                let outcome = scene.run_whole(reversed);
                assert!(outcome.clash.is_none(), "{outcome:#?}");
                assert!(!outcome.stuck.contains_key("R"), "{outcome:#?}");
                assert!(outcome.stood["R"].contains("G"), "{outcome:#?}");
                assert_eq!(outcome.cancels.get("R"), Some(&2), "{outcome:#?}");
            }
        }
    }
}

/// As [`a_way_is_gone_back_to_by_where_the_robot_would_wait_now`], with no way from `Q` to `E`
/// but back over `P`, where a lane to `E` begins: `R` would wait at `Q`, before the node the
/// lane begins at, which leaves `I` its way out.
#[test]
fn a_way_that_leads_back_to_a_lane_is_gone_back_to() {
    let (nodes, mut links) = fork_with_the_place_aside_behind_it();
    links.retain(|link| link.id != "QE");
    links.push(link("QP", "Q", "P"));
    goes_on_by_the_first_way(&nodes, &links);
}

/// Where `I` comes back to `P` by `X`, one way, no lane begins there: `R` would stand at `P`, in
/// the way of `I` as before, and stays.
#[test]
fn a_way_that_leads_back_to_where_the_robot_waited_is_not_gone_back_to() {
    let (mut nodes, mut links) = fork_with_the_place_aside_behind_it();
    links.retain(|link| !["QE", "EP"].contains(&link.id.as_str()));
    nodes.push(node("X", 6.0, 6.0));
    links.extend([
        link("QP", "Q", "P"),
        link("EX", "E", "X"),
        link("XP", "X", "P"),
    ]);
    for send in [Scene::sent, Scene::sent_to_wait, Scene::sent_to_charge] {
        let scene = Scene::new(nodes.clone(), &links, Vec::new())
            .bodied()
            .staying()
            .aside_to_wait_nodes_only()
            .idle("I", "E")
            .idle("H", "O")
            .faulted("H", 0, LIMIT);
        let scene = send(scene, "R", &["P", "E", "G"]);
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(outcome.clash.is_none(), "{outcome:#?}");
            assert!(outcome.stuck.contains_key("R"), "{outcome:#?}");
            assert_eq!(outcome.cancels.get("R"), Some(&1), "{outcome:#?}");
        }
    }
}

/// `R` stands at `Q`, beside which `H` has stopped: what is kept off for `H` takes in the node
/// `R` sets off from. That bars no way from there, nor does it keep the way back to `E` from
/// being planned: `I` can come out of it now, and `R` is sent there.
#[test]
fn a_robot_stopped_beside_where_the_robot_stands_bars_no_way_back() {
    let (nodes, links) = fork_with_the_place_aside_behind_it();
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .aside_to_wait_nodes_only()
        .sent("R", &["Q", "O", "G"])
        .idle("I", "E")
        .idle("H", "O");
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
    let id = |name: &str| bots.iter().find(|bot| bot.name == name).expect(name).id;
    let [r, i, h] = ["R", "I", "H"].map(id);
    let mut inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    let stopped = inputs.iter_mut().find(|input| input.robot_id == h);
    stopped.expect("H").reported_fault = RobotFaultState::Fault;
    core.read_spots(&inputs);
    // The second reads the robots by the link stretch table the first asks for.
    core.traffic(&inputs);
    core.traffic(&inputs);
    core.clock.advance(60_000).expect("a clock");
    core.stopped_since.insert(h, 0);
    let wait = NodeWait {
        node: "O".to_owned(),
        holders: vec![h],
        kind: WaitKind::Node,
    };
    core.node_waits.insert(r, wait);
    let task = core.route_heads[&r].task;
    let waited = InTheWay {
        holds: vec![HeldBy {
            waiting: r,
            route: ["P", "E", "G"].map(str::to_owned).to_vec(),
            zones: Vec::new(),
            field: None,
        }],
        off: off_at(&["P"]),
    };
    let then = BarredThen {
        aside: Aside::Nowhere,
        held: Some(Arc::new(waited)),
    };
    let e = Barred::Node("E".to_owned());
    let tried = WaysTried {
        task,
        in_vain: BTreeMap::from([(e.clone(), HeldFrom::from([(i, then)]))]),
        ..WaysTried::default()
    };
    core.ways_tried.insert(r, tried);
    core.reroutes.insert(task, off_at(&["E"]));
    let robot = inputs.iter().find(|input| input.robot_id == r).expect("R");
    let mut sent_back = |kept: &[&str]| {
        let mut shut = Shut {
            stood_on: HashSet::new(),
            stopped: KeptBy::from([(h, off_at(kept))]),
            off_stopped: Vec::new(),
            idle: None,
            closers: None,
        };
        let round = core.way_round(robot, (task, "G"), &off_at(&["O"]), &mut shut, &inputs);
        round.map(|(off, _)| off.contains(&e))
    };
    assert_eq!(sent_back(&["O"]), Some(false), "by E");
    assert_eq!(sent_back(&["O", "Q"]), Some(false), "by E all the same");
}

/// `P` parts to `O` and to a lane that ends at `E`; both lead on to `G`. The lane is `inner`
/// links longer than the one from `A` to `E`, and `W`, where robots wait, is off `A`.
fn fork_with_a_lane(inner: bool) -> (Vec<RouteNode>, Vec<RouteLink>) {
    let mut nodes = vec![
        node("P", 0.0, 0.0),
        node("A", 12.0, 0.0),
        node("E", 36.0, 0.0),
        node("G", 48.0, 0.0),
        node("O", 12.0, -12.0),
        waits_at("W", 12.0, 12.0),
        node("Y", 12.0, 24.0),
    ];
    let mut links = vec![
        link("PA", "P", "A"),
        link("EG", "E", "G"),
        link("PO", "P", "O"),
        link("OG", "O", "G"),
        link("AW", "A", "W"),
        link("WY", "W", "Y"),
    ];
    if inner {
        nodes.push(node("B", 24.0, 0.0));
        links.extend(two_way("AB", "A", "B"));
        links.extend(two_way("BE", "B", "E"));
    } else {
        links.extend(two_way("AE", "A", "E"));
    }
    (nodes, links)
}

/// `R` waits at `P`, before the lane `I` stands idle at the end of, and `O` is barred for good.
/// Once `K` leaves `W`, `I` can be moved there, out by the lane: `R` waits before it, and not in
/// it, so it is sent back that way.
#[test]
fn a_way_by_a_lane_is_gone_back_to_once_the_robot_at_its_end_can_come_out() {
    for inner in [false, true] {
        let (nodes, links) = fork_with_a_lane(inner);
        let way: &[&str] = if inner {
            &["P", "A", "B", "E", "G"]
        } else {
            &["P", "A", "E", "G"]
        };
        let scene = Scene::new(nodes, &links, Vec::new())
            .bodied()
            .staying()
            .aside_to_wait_nodes_only()
            .sent("R", way)
            .idle("I", "E")
            .idle("K", "W")
            .idle("H", "O")
            .faulted("H", 0, LIMIT)
            .order("K to Y", 70, "Y");
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(outcome.clash.is_none(), "{outcome:#?}");
            assert!(outcome.finished.contains_key("R"), "{inner}: {outcome:#?}");
            assert_eq!(outcome.cancels.get("R"), Some(&2), "{inner}: {outcome:#?}");
        }
    }
}

/// As [`a_way_by_a_lane_is_gone_back_to_once_the_robot_at_its_end_can_come_out`], with `W` past
/// `P`, where `R` waits, and a way there from `E` that is not the lane: there is none out of the
/// way of `R`, which is not sent back for it.
#[test]
fn a_way_by_a_lane_is_not_gone_back_to_for_a_place_past_where_the_robot_waits() {
    for inner in [false, true] {
        let (mut nodes, mut links) = fork_with_a_lane(inner);
        for (id, x, y) in [("W", -12.0, 0.0), ("Y", -24.0, 0.0)] {
            let at = nodes.iter_mut().find(|n| n.id == id).expect("a node");
            (at.position.x, at.position.y) = (x, y);
        }
        nodes.push(node("Z", 24.0, 12.0));
        links.retain(|l| l.id != "AW");
        links.extend([
            link("EZ", "E", "Z"),
            link("ZP", "Z", "P"),
            link("PW", "P", "W"),
        ]);
        let way: &[&str] = if inner {
            &["P", "A", "B", "E", "G"]
        } else {
            &["P", "A", "E", "G"]
        };
        let scene = Scene::new(nodes, &links, Vec::new())
            .bodied()
            .staying()
            .aside_to_wait_nodes_only()
            .sent("R", way)
            .idle("I", "E")
            .idle("K", "W")
            .idle("H", "O")
            .faulted("H", 0, LIMIT)
            .order("K to Y", 70, "Y");
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(outcome.clash.is_none(), "{outcome:#?}");
            assert!(outcome.finished.contains_key("K to Y"), "{outcome:#?}");
            assert_eq!(outcome.cancels.get("R"), Some(&1), "{inner}: {outcome:#?}");
        }
    }
}

/// How `E` is closed to `R`, at `P` and sent round `sent` so far, by `I`, idle there, which could
/// not be moved out of its way when `R` last waited for it at `P`, in the scene `more` makes of
/// that. `I` has just changed its course and is moved for no robot yet, and `O` bars `R` now. No
/// robot waits at `G`.
fn closed_by_one_waited_for(
    (mut nodes, links): (Vec<RouteNode>, Vec<RouteLink>),
    sent: &[&str],
    more: impl Fn(Scene) -> Scene,
) -> Closes {
    for wait in nodes.iter_mut().filter(|n| n.id == "G") {
        wait.service_point = false;
    }
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .aside_to_wait_nodes_only()
        .sent("R", &["P", "O", "G", "T"])
        .idle("I", "E");
    let scene = more(scene);
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
    let id = |name: &str| bots.iter().find(|bot| bot.name == name).expect(name).id;
    let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    core.read_spots(&inputs);
    core.traffic(&inputs);
    core.traffic(&inputs);
    let blocker = inputs.iter().find(|i| i.robot_id == id("I")).expect("I");
    core.note_course_change(blocker, None);
    let changed = core.changed_at.get_mut(&id("I")).expect("a change");
    changed.theta += std::f64::consts::FRAC_PI_2;
    core.push_idle_blockers(&inputs, &HashSet::new());
    assert!(core.unpushed.is_empty() && core.wait_moves.is_empty());
    let waited = InTheWay {
        holds: vec![HeldBy {
            waiting: id("R"),
            route: ["P", "E", "G", "T"].map(str::to_owned).to_vec(),
            zones: Vec::new(),
            field: None,
        }],
        off: off_at(&["P"]),
    };
    let then = BarredThen {
        aside: Aside::Nowhere,
        held: Some(Arc::new(waited)),
    };
    let e = Barred::Node("E".to_owned());
    let tried = WaysTried {
        in_vain: BTreeMap::from([(e.clone(), HeldFrom::from([(id("I"), then)]))]),
        ..WaysTried::default()
    };
    let drive = DriveRound {
        task: tried.task,
        target: "T",
        off: &off_at(&["O"]),
    };
    let robot = inputs.iter().find(|i| i.robot_id == id("R")).expect("R");
    let idle = core.idle_with_nowhere(&inputs);
    let closers = core.closers(&inputs, &idle);
    core.closed_yet(robot, drive, &off_at(sent), &tried, &inputs, &closers)[&e].0
}

/// `I` could be moved to `D` by now, but that lies on the way of `S`, which waits for it as well:
/// it is no place to move `I` to, and nothing for `R` to go back for.
#[test]
fn a_place_on_the_way_of_another_is_nothing_to_go_back_for() {
    let (mut nodes, mut links) = fork_with_a_place_aside();
    nodes.push(node("S", 14.0, 6.0));
    links.push(link("SE", "S", "E"));
    let closed = |way: Option<&[&'static str]>| {
        closed_by_one_waited_for((nodes.clone(), links.clone()), &["E"], |scene| match way {
            Some(way) => scene.sent("S", way),
            None => scene,
        })
    };
    assert_eq!(closed(None), Closes::ForNow);
    assert_eq!(
        closed(Some(&["S", "E", "G"])),
        Closes::ForNow,
        "clear of it"
    );
    assert_eq!(closed(Some(&["S", "E", "D", "Y"])), Closes::ForGood);
}

/// Nor is `D` where `I` comes to it only past the node `S` waits at.
#[test]
fn a_place_behind_another_is_nothing_to_go_back_for() {
    let (mut nodes, mut links) = fork_with_a_place_aside();
    nodes.push(node("S", 14.0, 6.0));
    links.retain(|l| l.id != "ED");
    links.extend(two_way("SE", "S", "E"));
    links.push(link("SD", "S", "D"));
    let closed = |more: fn(Scene) -> Scene| {
        closed_by_one_waited_for((nodes.clone(), links.clone()), &["E"], more)
    };
    assert_eq!(closed(|scene| scene), Closes::ForNow);
    assert_eq!(
        closed(|scene| scene.sent("S", &["S", "E", "G"])),
        Closes::ForGood
    );
}

/// `P` leads to `E` by `X`, and the longer way by `W`, which alone leads `I` on to `D`, come
/// there by `V`. With `X` barred by another, `R` would go back by `W` and stand in the way of `I`
/// there.
#[test]
fn the_way_back_keeps_off_what_others_bar() {
    let (mut nodes, mut links) = fork_with_a_place_aside();
    nodes.extend([
        node("X", 3.0, 2.0),
        node("W", 3.0, 8.0),
        node("V", 8.0, 5.0),
    ]);
    links.retain(|l| !["PE", "ED"].contains(&l.id.as_str()));
    links.extend([
        link("WE", "W", "E"),
        link("EV", "E", "V"),
        link("VW", "V", "W"),
    ]);
    links.extend([link("PX", "P", "X"), link("XE", "X", "E")]);
    links.extend([link("PW", "P", "W"), link("WD", "W", "D")]);
    let closed = |more: fn(Scene) -> Scene| {
        closed_by_one_waited_for((nodes.clone(), links.clone()), &["E", "X"], more)
    };
    assert_eq!(closed(|scene| scene), Closes::ForNow);
    assert_eq!(closed(|scene| scene.idle("J", "X")), Closes::ForGood);
}

/// The way round leads by a node beside a robot that has stopped, where a large robot would
/// interfere with it and a small one does not: a small robot is sent that way, though a large
/// one is on the floor.
#[test]
fn a_small_robot_is_sent_round_by_a_node_only_a_large_one_could_not_pass() {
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
        .staying()
        .sent("R", &["P", "O", "G"])
        .idle("H", "B")
        .idle("K", "O")
        .idle("L", "L");
    for (which, goes) in [("L", true), ("H", false)] {
        let mut core = scene.core();
        let places = scene.places();
        let mut bots = scene.bots(false);
        scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
        let mut inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
        for (bot, robot) in bots.iter().zip(&mut inputs) {
            robot.available = false;
            if bot.name == which {
                robot.footprint = Some(LARGE);
            }
            if bot.name == "H" {
                robot.reported_fault = RobotFaultState::Fault;
            }
        }
        let rerouted = |core: &mut FleetCore| {
            let interrupts = core.begin_tick(&inputs).interrupts;
            core.finish_tick();
            let cancelled =
                |i: &InterruptIntent| matches!(i.interrupt, Interrupt::CancelTask { .. });
            interrupts.iter().any(cancelled)
        };
        core.site.reroute_after_ms = STOPPED_AFTER_MS + 2_000;
        let ticks = 2 * STOPPED_AFTER_MS / DEFAULT_TICK_DT_MS;
        assert_eq!(
            (0..ticks).any(|_| rerouted(&mut core)),
            goes,
            "{which} is large"
        );
    }
}

/// A small robot and a large one each wait behind an idle one, at two forks drawn alike, and the
/// shorter way round leads by a node beside one that has stopped: the large one alone keeps off
/// that node, whichever of the two is judged first.
#[test]
fn what_stopped_robots_shut_is_read_for_the_size_of_the_robot_sent_round() {
    let (mut nodes, mut links) = (Vec::new(), Vec::new());
    let name = |id: &str, fork: &str| format!("{id}{fork}");
    for (fork, y) in [("1", 0.0), ("2", 60.0)] {
        for (id, x, dy) in [
            ("P", 0.0, 0.0),
            ("X", 6.0, 0.0),
            ("B", 6.0, 1.6),
            ("B0", 6.0, 8.0),
            ("O", 6.0, -6.0),
            ("Q", 6.0, -20.0),
            ("G", 12.0, 0.0),
        ] {
            nodes.push(node(&name(id, fork), x, y + dy));
        }
        for (from, to) in ["PX", "PO", "PQ", "XG", "OG", "QG"].map(|l| l.split_at(1)) {
            let id = name(&format!("{from}{to}"), fork);
            links.push(link(&id, &name(from, fork), &name(to, fork)));
        }
        links.push(link(
            &name("B0B", fork),
            &name("B0", fork),
            &name("B", fork),
        ));
    }
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .sent("small", &["P1", "O1", "G1"])
        .sent("large", &["P2", "O2", "G2"])
        .idle("K1", "O1")
        .idle("K2", "O2")
        .idle("H1", "B1")
        .idle("H2", "B2");
    // The two are judged by their ids, which are drawn anew each time.
    for _ in 0..8 {
        let mut core = scene.core();
        let places = scene.places();
        let mut bots = scene.bots(false);
        scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
        let mut inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
        for (bot, robot) in bots.iter().zip(&mut inputs) {
            robot.available = false;
            if bot.name == "large" {
                robot.footprint = Some(LARGE);
            }
            if bot.name.starts_with('H') {
                robot.reported_fault = RobotFaultState::Fault;
            }
        }
        core.site.reroute_after_ms = STOPPED_AFTER_MS + 2_000;
        for _ in 0..2 * STOPPED_AFTER_MS / DEFAULT_TICK_DT_MS {
            core.begin_tick(&inputs);
            core.finish_tick();
        }
        for (robot, beside, kept_off) in [("small", "X1", false), ("large", "X2", true)] {
            let bot = bots.iter().find(|bot| bot.name == robot).expect("a robot");
            let task = bot.drive.as_ref().expect("its work").task;
            let off = core.reroute_cancels.get(&task).expect("it is sent round");
            let beside = Barred::Node(beside.to_owned());
            assert_eq!(off.contains(&beside), kept_off, "{robot}: {off:?}");
        }
    }
}

/// `W` stands with no way round behind `H`, which has stopped: a robot behind `W` keeps off
/// what the two hold and the nodes and links beside that, and not off those beside these again.
#[test]
fn a_robot_stuck_behind_a_stopped_one_closes_no_node_past_those_beside_what_they_hold() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 6.0, 0.0),
        node("M", 6.0, 1.1),
        node("B", 6.0, 2.2),
        node("B0", 6.0, 8.0),
        node("N", 14.0, 2.2),
        node("G", 12.0, 0.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("PM", "P", "M"),
        link("B0B", "B0", "B"),
        link("XG", "X", "G"),
        link("NB", "N", "B"),
        link("PN", "P", "N"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .sent("R", &["P", "N", "B"])
        .idle("W", "N")
        .idle("H", "B");
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
    let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    core.read_spots(&inputs);
    core.traffic(&inputs);
    core.clock.advance(60_000).expect("a clock");
    let [r, w, h] = ["R", "W", "H"].map(|name| {
        let bot = bots.iter().find(|bot| bot.name == name);
        bot.expect("a robot").id
    });
    let waits = |node: &str, holder: Uuid| NodeWait {
        node: node.to_owned(),
        holders: vec![holder],
        kind: WaitKind::Node,
    };
    core.stopped_since.insert(h, 0);
    core.node_waits = HashMap::from([(w, waits("B", h)), (r, waits("N", w))]);
    core.no_way_round.insert(w);
    core.find_stuck_behind_stopped(&inputs);
    let off = core.standing_in_the_way(r, &inputs).expect("they stand");
    assert_eq!(named_off(&off), ["B", "M", "N", "P-M", "P-N"]);
}

/// `P` to `X` to `G`, the first link shut by `V`, which stands beside it at a node of its own
/// and can be moved nowhere, and a way from `P` to `X` by `Z`.
fn link_shut_with_another_to_its_end() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 16.0, 0.0),
        node("G", 32.0, 0.0),
        node("Z", 8.0, -12.0),
        node("V", 8.0, 1.1),
        node("V0", 8.0, 9.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("PZ", "P", "Z"),
        link("ZX", "Z", "X"),
        link("V0V", "V0", "V"),
    ];
    (nodes, links)
}

/// `R` was sent round `X`, held short of it on the link from `P`, and has gone on from there. The
/// robot that held `X` shuts that link alone now: the way there is closed all the same.
#[test]
fn the_link_a_robot_was_held_on_stays_closed_once_it_has_gone_on() {
    let (nodes, links) = link_shut_with_another_to_its_end();
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .idle("R", "G")
        .idle("V", "V");
    let held_on = ("P".to_owned(), "X".to_owned());
    for (held_on, closed) in [(Some(held_on), vec!["P-X"]), (None, vec![])] {
        let tried = WaysTried {
            held_on: held_on.into_iter().collect(),
            ..WaysTried::default()
        };
        let found = closed_having_tried(&scene, "V", &off_at(&["X"]), &tried, |_, _| ());
        assert_eq!(found, closed);
    }
}

/// A robot beside a link shuts the link, not the node at its end: that is reached by another
/// way, to drive on from or as where the work is.
#[test]
fn the_end_of_a_shut_link_is_reached_by_another_way() {
    let (nodes, links) = link_shut_with_another_to_its_end();
    for way in [&["P", "X", "G"][..], &["P", "X"][..]] {
        let scene = Scene::new(nodes.clone(), &links, Vec::new())
            .bodied()
            .staying()
            .idle("V", "V")
            .sent("R", way);
        all_go_round_once(&scene, &["R"]);
    }
}

/// Where the robot beside the link shuts the other way to its end as well, the one sent round
/// takes a third at once, rather than drive up to the second.
#[test]
fn every_way_to_a_node_one_robot_shuts_is_kept_off_at_once() {
    let (mut nodes, mut links) = link_shut_with_another_to_its_end();
    for node in &mut nodes {
        if node.id == "Z" {
            (node.position.x, node.position.y) = (0.0, 4.4);
        }
    }
    nodes.extend([node("O", 0.0, -20.0), node("O1", 32.0, -20.0)]);
    links.extend([
        link("PO", "P", "O"),
        link("OO1", "O", "O1"),
        link("O1G", "O1", "G"),
    ]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .idle("V", "V")
        .sent("R", &["P", "X", "G"]);
    all_go_round_once(&scene, &["R"]);
}

/// A robot stands close by the fork, at a node of its own, and shuts two of the three ways out
/// of it. The one at the fork takes the third at once: sent to the second, it would only be sent
/// off again.
#[test]
fn every_way_out_of_a_fork_one_robot_shuts_is_kept_off_at_once() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 12.0, 0.0),
        node("Y", 12.0, 5.0),
        node("O", 0.0, -12.0),
        node("G", 24.0, 0.0),
        node("V", 5.0, 1.0),
        node("V0", 5.0, 12.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("PY", "P", "Y"),
        link("YG", "Y", "G"),
        link("PO", "P", "O"),
        link("OG", "O", "G"),
        link("V0V", "V0", "V"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .idle("V", "V")
        .sent("R", &["P", "X", "G"]);
    all_go_round_once(&scene, &["R"]);
}

/// `R` finds the way by `X` shut and drives on to the next fork, `Q`, where the way by `Y` is
/// shut too. From there `X` is reached by a link nobody shuts.
#[test]
fn a_way_shut_at_one_fork_is_open_from_the_next() {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("Q", 0.0, -16.0),
        node("X", 16.0, 0.0),
        node("Y", 16.0, -16.0),
        node("Z", 8.0, -8.0),
        node("G", 32.0, 0.0),
        node("V", 8.0, 1.1),
        node("V0", 8.0, 9.0),
        node("W", 8.0, -17.1),
        node("W0", 8.0, -25.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("PQ", "P", "Q"),
        link("QY", "Q", "Y"),
        link("YG", "Y", "G"),
        link("QZ", "Q", "Z"),
        link("ZX", "Z", "X"),
        link("V0V", "V0", "V"),
        link("W0W", "W0", "W"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .idle("V", "V")
        .idle("W", "W")
        .sent("R", &["P", "X", "G"]);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.finished.contains_key("R"), "{outcome:#?}");
        let sent = outcome.cancels.get("R").copied().unwrap_or_default();
        assert!(sent <= 2, "sent off {sent} times: {outcome:#?}");
    }
}

/// `W` and `E`, 16 m apart with a link each way, and two ways from `W` to `N`: by `E`, or by
/// `V`. `S` leads to `W`.
fn link_with_a_way_round() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        node("W", 0.0, 0.0),
        node("E", 16.0, 0.0),
        node("V", 0.0, 12.0),
        node("N", 16.0, 12.0),
        node("S", 0.0, -12.0),
    ];
    let links = vec![
        link("WE", "W", "E"),
        link("EW", "E", "W"),
        link("EN", "E", "N"),
        link("WV", "W", "V"),
        link("VN", "V", "N"),
        link("SW", "S", "W"),
    ];
    (nodes, links)
}

/// Runs `scene` with its robots in either order: no two meet, and each of `robots` gets where
/// it was sent, sent round once.
pub(super) fn all_go_round_once(scene: &Scene, robots: &[&str]) {
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        for robot in robots {
            let done = outcome.finished.contains_key(robot);
            assert!(done, "{robot}: {outcome:#?}");
            let sent = outcome.cancels.get(robot).copied();
            assert_eq!(sent, Some(1), "{robot}: {outcome:#?}");
        }
    }
}

/// A robot broken down on a link driven both ways shuts it, by an end or midway between the
/// two: one that waits at its start goes round.
#[test]
fn a_link_a_robot_has_broken_down_on_is_gone_round() {
    let (nodes, links) = link_with_a_way_round();
    for x in [2.5, 8.0, 14.5] {
        let scene = Scene::new(nodes.clone(), &links, Vec::new())
            .bodied()
            .staying()
            .broken_down_at("H", (x, 0.0))
            .sent("R", &["W", "E", "N"]);
        all_go_round_once(&scene, &["R"]);
    }
}

/// A robot on its way to the start of such a link, short of a fork there, goes by the way that
/// leads round it.
#[test]
fn a_robot_short_of_the_fork_before_a_shut_link_goes_round_it() {
    let (nodes, links) = link_with_a_way_round();
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .broken_down_at("H", (8.0, 0.0))
        .sent("R", &["S", "W", "E", "N"]);
    all_go_round_once(&scene, &["R"]);
}

/// The two links are drawn apart, and a robot has broken down on the one, clear of the other:
/// it shuts both, as none is let into a lane another stands in, and one that comes the other
/// way goes round as well.
#[test]
fn a_robot_broken_down_on_one_of_two_links_drawn_apart_shuts_both() {
    let (mut nodes, mut links) = link_with_a_way_round();
    nodes.push(node("D", 16.0, -12.0));
    links.extend([
        link("ED", "E", "D"),
        link("DS", "D", "S"),
        link("WS", "W", "S"),
    ]);
    let bow = probe_world::nurbs::Nurbs {
        degree: 2,
        knot_vector: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        control_points: [[16.0, 0.0], [8.0, 8.0], [0.0, 0.0]]
            .iter()
            .map(|&[x, y]| probe_world::nurbs::ControlPoint::new(x, y))
            .collect(),
    };
    for link in links.iter_mut().filter(|link| link.id == "EW") {
        link.trajectory = Some(bow.clone());
    }
    for (name, way) in [("R", &["W", "E", "N"][..]), ("K", &["E", "W", "S"][..])] {
        let scene = Scene::new(nodes.clone(), &links, Vec::new())
            .bodied()
            .staying()
            .broken_down_at("H", (8.0, 0.0))
            .sent(name, way);
        all_go_round_once(&scene, &[name]);
    }
}

/// A lane of three links is shut by a robot broken down on any one of them: whoever would drive
/// the lane from either end drives that link too, and goes round.
#[test]
fn a_lane_of_several_links_is_gone_round_whichever_a_robot_has_broken_down_on() {
    let (mut nodes, mut links) = link_with_a_way_round();
    nodes.extend([
        node("A", 5.0, 0.0),
        node("B", 11.0, 0.0),
        node("D", 16.0, -12.0),
    ]);
    links.retain(|link| !["WE", "EW"].contains(&link.id.as_str()));
    links.extend(
        [
            two_way("WA", "W", "A"),
            two_way("AB", "A", "B"),
            two_way("BE", "B", "E"),
        ]
        .concat(),
    );
    links.extend([
        link("ED", "E", "D"),
        link("DS", "D", "S"),
        link("WS", "W", "S"),
    ]);
    for x in [2.5, 8.0, 13.5] {
        for (name, way) in [
            ("R", &["W", "A", "B", "E", "N"][..]),
            ("K", &["E", "B", "A", "W", "S"][..]),
        ] {
            let scene = Scene::new(nodes.clone(), &links, Vec::new())
                .bodied()
                .staying()
                .broken_down_at("H", (x, 0.0))
                .sent(name, way);
            all_go_round_once(&scene, &[name]);
        }
    }
}

/// Robots at either end of such a link, each on its way over it, both go round.
#[test]
fn robots_at_both_ends_of_a_link_one_has_broken_down_on_go_round() {
    let (mut nodes, mut links) = link_with_a_way_round();
    nodes.extend([node("D", 16.0, -12.0), node("S0", -12.0, -12.0)]);
    links.extend([
        link("ED", "E", "D"),
        link("DS", "D", "S"),
        link("WS", "W", "S"),
        link("SS0", "S", "S0"),
    ]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .broken_down_at("H", (8.0, 0.0))
        .sent("R", &["W", "E", "N"])
        .sent("K", &["E", "W", "S", "S0"]);
    all_go_round_once(&scene, &["R", "K"]);
}

/// `R` can get where it is sent by nothing but the link a robot has broken down on, and waits
/// at its start. `K`, whose way leads past `R`, goes round them both.
#[test]
fn a_robot_behind_one_that_waits_for_a_broken_down_one_goes_round() {
    let nodes = vec![
        node("P", 0.0, -12.0),
        node("W", 0.0, 0.0),
        node("E", 16.0, 0.0),
        node("V", 0.0, 12.0),
        node("Q", -12.0, -12.0),
        node("O", -12.0, 12.0),
    ];
    let links = vec![
        link("PW", "P", "W"),
        link("WE", "W", "E"),
        link("EW", "E", "W"),
        link("WV", "W", "V"),
        link("PQ", "P", "Q"),
        link("QO", "Q", "O"),
        link("OV", "O", "V"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .broken_down_at("H", (8.0, 0.0))
        .sent("R", &["W", "E"])
        .sent("K", &["P", "W", "V"]);
    all_go_round_once(&scene, &["K"]);
}

/// A robot sent round another is not sent by the link one has broken down on, the shorter way.
#[test]
fn no_way_round_leads_over_a_link_a_robot_has_broken_down_on() {
    let nodes = vec![
        node("P", 0.0, -12.0),
        node("X", 16.0, -12.0),
        node("W", 0.0, 0.0),
        node("E", 16.0, 0.0),
        node("G", 28.0, -12.0),
        node("V", 0.0, -40.0),
        node("U", 28.0, -40.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("PW", "P", "W"),
        link("WE", "W", "E"),
        link("EW", "E", "W"),
        link("EG", "E", "G"),
        link("PV", "P", "V"),
        link("VU", "V", "U"),
        link("UG", "U", "G"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .broken_down_at("H", (8.0, 0.0))
        .idle("I", "X")
        .faulted("I", 0, LIMIT)
        .rerouting_after(STOPPED_AFTER_MS / DEFAULT_TICK_DT_MS + 10)
        .sent("R", &["P", "X", "G"]);
    all_go_round_once(&scene, &["R"]);
}

/// What counts as closed for `R`, sent round the nodes `sent`, as `scene` begins, `stopped`
/// having stopped for good and each robot's report changed as `change` has it, by its name.
fn closed_of(
    scene: &Scene,
    stopped: &str,
    sent: &[&str],
    change: impl Fn(&str, &mut RobotInput),
) -> Vec<String> {
    closed_having_tried(scene, stopped, &off_at(sent), &WaysTried::default(), change)
}

/// [`closed_of`] for `R` once it has tried the ways of `tried`.
pub(super) fn closed_having_tried(
    scene: &Scene,
    stopped: &str,
    sent: &KeepOff,
    tried: &WaysTried,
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
    let idle = core.idle_with_nowhere(&inputs);
    let closers = core.closers(&inputs, &idle);
    let drive = DriveRound {
        task: tried.task,
        target: "G",
        off: &KeepOff::new(),
    };
    let closed = core.closed_yet(robot, drive, sent, tried, &inputs, &closers);
    named_off(closed.keys())
}

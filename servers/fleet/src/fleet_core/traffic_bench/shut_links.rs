//! What a robot that stands on or beside links bars to one sent round it: every link its body
//! shuts, whatever the other waits at and whatever it is sent round for.

use super::two_ways::all_go_round_once;
use super::*;

/// `scene` with `name` standing idle and sound at the point `at` (m), off every node.
fn idle_at(scene: Scene, name: &'static str, at: (f64, f64)) -> Scene {
    let mut scene = scene.idle(name, name);
    scene.off_nodes.push((name, at));
    scene
}

/// `R` waits at `P` for a robot that stands on another link out of the fork, near enough to shut
/// the link `R` is to take as well. It takes the third way at once, not the one that robot is on.
#[test]
fn a_robot_is_not_sent_up_to_the_one_in_its_way_on_another_link_from_the_fork() {
    for (d, zy) in [(2.0, -6.0), (3.0, -6.0), (2.5, -4.0), (4.0, -4.0)] {
        let nodes = vec![
            node("P", 0.0, 0.0),
            node("X", 16.0, 0.0),
            node("Z", 16.0, zy),
            node("G", 32.0, 0.0),
            node("O", 0.0, 20.0),
            node("O1", 32.0, 20.0),
        ];
        let links = vec![
            link("PX", "P", "X"),
            link("XG", "X", "G"),
            link("PZ", "P", "Z"),
            link("ZX", "Z", "X"),
            link("PO", "P", "O"),
            link("OO1", "O", "O1"),
            link("O1G", "O1", "G"),
        ];
        let len = 16.0_f64.hypot(zy);
        let scene = Scene::new(nodes, &links, Vec::new())
            .bodied()
            .staying()
            .aside_to_wait_nodes_only()
            .sent("R", &["P", "X", "G"]);
        all_go_round_once(&idle_at(scene, "V", (d * 16.0 / len, d * zy / len)), &["R"]);
    }
}

/// `V` stands by the end of the link from `A` to `X`, `gap` m off its line and `back` m short of
/// `X`, and shuts the link from `P` there too. `R` is sent along `way`.
fn robot_by_the_end_of_two_links(
    down: bool,
    (gap, back): (f64, f64),
    way: &[&'static str],
) -> Scene {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 16.0, 0.0),
        node("A", 16.0, -16.0),
        node("G", 32.0, 0.0),
        node("O", 0.0, 40.0),
        node("O1", 32.0, 40.0),
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("PA", "P", "A"),
        link("AX", "A", "X"),
        link("PO", "P", "O"),
        link("OO1", "O", "O1"),
        link("O1G", "O1", "G"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .aside_to_wait_nodes_only()
        .sent("R", way);
    let at = (16.0 + gap, -back);
    if down {
        scene.broken_down_at("V", at)
    } else {
        idle_at(scene, "V", at)
    }
}

/// A robot a little off the line of a link is on it all the same: one sent round it does not go
/// by that link, though it holds neither end. Where every way to its place is shut it waits.
#[test]
fn a_robot_is_not_sent_onto_the_link_the_one_in_its_way_stands_on() {
    for down in [true, false] {
        for at in [(0.32, 1.0), (0.32, 1.4), (0.45, 1.0), (0.45, 1.4)] {
            let on = robot_by_the_end_of_two_links(down, at, &["P", "X", "G"]);
            all_go_round_once(&on, &["R"]);
            let rolling = on.rolling().run_whole(false);
            assert!(rolling.finished.contains_key("R"), "{at:?} {rolling:#?}");

            let to_its_end = robot_by_the_end_of_two_links(down, at, &["P", "X"]).run_whole(false);
            assert_eq!(to_its_end.cancels.get("R"), None, "{at:?} {to_its_end:#?}");
            let stuck = &to_its_end.stuck["R"];
            assert!(stuck.starts_with("at P let go to P"), "{at:?} {stuck}");
        }
    }
}

/// `W` to `E` with `H` broken down on it at `hx`, a side way by `m`, and a long way round to `N`.
fn side_way_by_a_shut_link(hx: f64, m: (f64, f64), both_ways: bool) -> Scene {
    let nodes = vec![
        node("W", 0.0, 0.0),
        node("E", 16.0, 0.0),
        node("M", m.0, m.1),
        node("V", 0.0, 60.0),
        node("N", 16.0, 24.0),
    ];
    let mut links = vec![
        link("WE", "W", "E"),
        link("EN", "E", "N"),
        link("WM", "W", "M"),
        link("ME", "M", "E"),
        link("WV", "W", "V"),
        link("VN", "V", "N"),
    ];
    if both_ways {
        links.push(link("EW", "E", "W"));
    }
    Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .broken_down_at("H", (hx, 0.0))
        .sent("R", &["W", "E", "N"])
}

/// The side way merges into the shut link by the robot on it, or parts from it there: whether the
/// link is driven one way or both, the robot takes the long way at once.
#[test]
fn a_side_way_the_robot_on_a_link_shuts_too_is_kept_off_at_once() {
    let merges = [
        (11.0, (4.0, -1.6)),
        (12.0, (4.0, -3.0)),
        (12.5, (4.0, -4.0)),
        (13.0, (4.0, -6.0)),
    ];
    let parts = [
        (4.5, (12.0, -1.6)),
        (4.0, (12.0, -2.0)),
        (5.0, (12.0, -3.0)),
        (4.0, (12.0, -4.0)),
    ];
    for (hx, m) in merges.into_iter().chain(parts) {
        for both_ways in [true, false] {
            all_go_round_once(&side_way_by_a_shut_link(hx, m, both_ways), &["R"]);
        }
    }
}

/// As [`a_side_way_the_robot_on_a_link_shuts_too_is_kept_off_at_once`], with a lane of three links
/// and the robot on the last: the side way merges at the far end of the lane.
#[test]
fn a_side_way_to_the_far_end_of_a_shut_lane_is_kept_off_at_once() {
    for (hx, m) in [(27.0, (16.0, -3.0)), (28.0, (18.0, -4.0))] {
        let nodes = vec![
            node("W", 0.0, 0.0),
            node("A", 8.0, 0.0),
            node("B", 16.0, 0.0),
            node("E", 32.0, 0.0),
            node("M", m.0, m.1),
            node("V", 0.0, 60.0),
            node("N", 32.0, 24.0),
        ];
        let mut links = vec![
            link("EN", "E", "N"),
            link("WM", "W", "M"),
            link("ME", "M", "E"),
            link("WV", "W", "V"),
            link("VN", "V", "N"),
        ];
        links.extend(two_way("WA", "W", "A"));
        links.extend(two_way("AB", "A", "B"));
        links.extend(two_way("BE", "B", "E"));
        let scene = Scene::new(nodes, &links, Vec::new())
            .bodied()
            .staying()
            .broken_down_at("H", (hx, 0.0))
            .sent("R", &["W", "A", "B", "E", "N"]);
        all_go_round_once(&scene, &["R"]);
    }
}

/// `R` is sent round an idle robot at `X`, and the shorter way round merges into a link far off
/// where `H` has stopped and shuts the end of it: `R` takes the longer one.
#[test]
fn a_way_round_one_robot_keeps_off_what_a_stopped_one_shuts() {
    for both_ways in [true, false] {
        for (hx, my) in [(12.0, -3.0), (12.5, -4.0)] {
            let nodes = vec![
                node("W", 0.0, 0.0),
                node("E", 16.0, 0.0),
                node("M", 4.0, my),
                node("N", 32.0, 0.0),
                node("P", 0.0, -20.0),
                node("X", 16.0, -20.0),
                node("O", 0.0, -60.0),
                node("O1", 32.0, -60.0),
            ];
            let mut links = vec![
                link("WE", "W", "E"),
                link("EN", "E", "N"),
                link("ME", "M", "E"),
                link("PM", "P", "M"),
                link("PX", "P", "X"),
                link("XN", "X", "N"),
                link("PO", "P", "O"),
                link("OO1", "O", "O1"),
                link("O1N", "O1", "N"),
            ];
            if both_ways {
                links.push(link("EW", "E", "W"));
            }
            let scene = Scene::new(nodes, &links, Vec::new())
                .bodied()
                .staying()
                .aside_to_wait_nodes_only()
                .broken_down_at("H", (hx, 0.0))
                .rerouting_after(60)
                .idle("V", "X")
                .sent("R", &["P", "X", "N"]);
            all_go_round_once(&scene, &["R"]);
        }
    }
}

/// `V` beside the link from `P` to `X`, at a node of its own that leads to the wait node `D`, and
/// a way from `P` to `X` by `Z`. `R` is sent along `way`.
fn robot_beside_a_link_that_can_go(way: &[&'static str]) -> Scene {
    let nodes = vec![
        node("P", 0.0, 0.0),
        node("X", 16.0, 0.0),
        node("G", 32.0, 0.0),
        node("Z", 8.0, -12.0),
        node("V", 8.0, 1.1),
        RouteNode {
            service_point: true,
            wait_models: Vec::new(),
            ..node("D", 8.0, 9.0)
        },
    ];
    let links = vec![
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("PZ", "P", "Z"),
        link("ZX", "Z", "X"),
        link("VD", "V", "D"),
    ];
    Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .idle("V", "V")
        .sent("R", way)
}

/// A robot whose place is the end of the link it waits for goes another way there only round one
/// that does not go: one that is soon well again and moves aside is waited for.
#[test]
fn a_robot_whose_place_the_shut_link_leads_to_waits_for_one_that_can_go() {
    for reversed in [false, true] {
        let scene = robot_beside_a_link_that_can_go(&["P", "X"]).faulted("V", 0, 20);
        let waited = scene.run_whole(reversed);
        assert!(waited.clash.is_none(), "{waited:#?}");
        assert!(waited.finished.contains_key("R"), "{waited:#?}");
        assert_eq!(waited.cancels.get("R"), None, "{waited:#?}");
    }
    let stands = robot_beside_a_link_that_can_go(&["P", "X"]).faulted("V", 0, LIMIT);
    all_go_round_once(&stands, &["R"]);
}

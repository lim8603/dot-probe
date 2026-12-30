//! What a robot that stands on or beside links bars to one sent round it: every link its body
//! shuts, whatever the other waits at and whatever it is sent round for.

use super::super::tests::off_link;
use super::two_ways::{all_go_round_once, closed_having_tried};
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
/// a way from `P` to `X` by `Z`. `R` is sent along `way`. The link leads back too where
/// `both_ways`.
fn robot_beside_a_link_that_can_go(way: &[&'static str], both_ways: bool) -> Scene {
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
    let mut links = vec![
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("PZ", "P", "Z"),
        link("ZX", "Z", "X"),
        link("VD", "V", "D"),
    ];
    if both_ways {
        links.push(link("XP", "X", "P"));
    }
    Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .idle("V", "V")
        .sent("R", way)
}

/// A robot whose place is the end of the link it waits for goes another way there only round one
/// that does not go: one that is soon well again and moves aside is waited for. So does one
/// sent to a port there.
#[test]
fn a_robot_whose_place_the_shut_link_leads_to_waits_for_one_that_can_go() {
    for (both_ways, port) in [(false, false), (true, false), (false, true), (true, true)] {
        let beside = || {
            let scene = robot_beside_a_link_that_can_go(&["P", "X"], both_ways);
            if port { scene.with_port_at("X") } else { scene }
        };
        for reversed in [false, true] {
            let waited = beside().faulted("V", 0, 20).run_whole(reversed);
            assert!(waited.clash.is_none(), "{waited:#?}");
            assert!(waited.finished.contains_key("R"), "{waited:#?}");
            assert_eq!(waited.cancels.get("R"), None, "{waited:#?}");
        }
        all_go_round_once(&beside().faulted("V", 0, LIMIT), &["R"]);
    }
}

/// `V`, beside the link that leads to `R`'s place, waits for the node `R` stands at. It goes only
/// once `R` has: `R` takes the open way there, also where neither may give way.
#[test]
fn a_robot_whose_place_the_shut_link_leads_to_does_not_wait_for_one_that_waits_for_it() {
    for to_a_free_node in [false, true] {
        let nodes = vec![
            node("P", 0.0, 0.0),
            node("X", 16.0, 0.0),
            node("Z", 8.0, -12.0),
            node("V", 8.0, 1.1),
        ];
        let links = vec![
            link("PX", "P", "X"),
            link("PZ", "P", "Z"),
            link("ZX", "Z", "X"),
            link("VP", "V", "P"),
        ];
        let mut scene = Scene::new(nodes, &links, Vec::new())
            .bodied()
            .staying()
            .sent("R", &["P", "X"])
            .sent("V", &["V", "P"]);
        scene = if to_a_free_node {
            scene.laden("R").laden("V").laden_holding()
        } else {
            scene.aside_to_wait_nodes_only()
        };
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(outcome.clash.is_none(), "{outcome:#?}");
            assert!(outcome.stuck.is_empty(), "{outcome:#?}");
            assert_eq!(outcome.cancels.get("R"), Some(&1), "{outcome:#?}");
        }
    }
}

/// One that has stopped does not go: `R`, come to the link it shuts only now, does not wait first
/// for as long as a robot stands before it counts as stopped.
#[test]
fn a_robot_whose_place_the_shut_link_leads_to_goes_at_once_round_one_that_has_stopped() {
    let scene = robot_beside_a_link_that_can_go(&["P", "X"], false);
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
    let mut inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    core.clock.advance(60_000).expect("a clock");
    for (bot, robot) in bots.iter().zip(&mut inputs) {
        robot.available = false;
        if bot.name == "V" {
            robot.reported_fault = RobotFaultState::Fault;
            core.stopped_since.insert(bot.id, 0);
        }
    }
    let sent_round = (0..STOPPED_AFTER_MS / DEFAULT_TICK_DT_MS).find(|_| {
        let interrupts = core.begin_tick(&inputs).interrupts;
        core.finish_tick();
        let mut asked = interrupts.iter().map(|i| &i.interrupt);
        asked.any(|asked| matches!(asked, Interrupt::CancelTask { .. }))
    });
    assert!(sent_round.is_some_and(|ticks| ticks < 5), "{sent_round:?}");
}

/// The two links between `W` and `E` are drawn apart, and `V`, sound, stands on the one from `E`:
/// the one from `W` is closed to `R`, as none is let into a lane another stands in.
#[test]
fn a_link_is_closed_by_a_robot_on_the_way_back_drawn_apart_from_it() {
    let nodes = vec![
        node("W", 0.0, 0.0),
        node("E", 16.0, 0.0),
        node("S", 0.0, -12.0),
        node("H", 40.0, 0.0),
    ];
    let mut back = link("EW", "E", "W");
    back.trajectory = Some(probe_world::nurbs::Nurbs {
        degree: 2,
        knot_vector: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        control_points: [[16.0, 0.0], [8.0, 8.0], [0.0, 0.0]]
            .iter()
            .map(|&[x, y]| probe_world::nurbs::ControlPoint::new(x, y))
            .collect(),
    });
    let links = [link("WE", "W", "E"), back, link("SW", "S", "W")];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .idle("R", "S")
        .idle("H", "H");
    let scene = idle_at(scene, "V", (8.0, 4.0));
    let sent = std::iter::once(off_link("W", "E")).collect();
    let found = closed_having_tried(&scene, "H", &sent, &WaysTried::default(), |_, _| ());
    assert_eq!(found, ["W-E"]);
}

/// `R` waits at `P` for the node `X`, which `V` keeps it from without standing on the link there,
/// and `V` shuts another link out of `P`. Both are kept off: `X` is not open for that.
#[test]
fn a_node_a_robot_waits_for_stays_closed_where_the_link_to_it_is_not_shut() {
    let (nodes, links) = (
        vec![
            node("P", 0.0, 0.0),
            node("X", 16.0, 0.0),
            node("Z", 8.0, -12.0),
            node("V", 4.915, -5.39),
            node("V0", 12.0, -4.0),
        ],
        vec![
            link("PX", "P", "X"),
            link("PZ", "P", "Z"),
            link("ZX", "Z", "X"),
            link("V0V", "V0", "V"),
        ],
    );
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .sent("R", &["P", "X"])
        .idle("V", "V");
    let (off, _) = held_short_of_x(&scene, WaitKind::Node);
    assert_eq!(named_off(&off), ["X", "P-Z"]);
}

/// Held for a lane to the node it is bound for, `R` keeps off the lane `V` shuts from beside it,
/// and waits for `V`, which can go.
#[test]
fn a_robot_held_for_a_lane_to_its_place_waits_for_one_beside_it_that_can_go() {
    let scene = robot_beside_a_link_that_can_go(&["P", "X"], true);
    let (off, waits) = held_short_of_x(&scene, WaitKind::Lane);
    assert_eq!(named_off(&off), ["P-X"]);
    assert!(waits, "for V to go");
}

/// What `R` of `scene` keeps off, held short of `X` for `V` as `kind` says, and whether it waits
/// there, bound for `X`.
fn held_short_of_x(scene: &Scene, kind: WaitKind) -> (KeepOff, bool) {
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
    let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    core.read_spots(&inputs);
    // The second reads the robots by the link stretch table the first asks for.
    core.traffic(&inputs);
    core.traffic(&inputs);
    let [r, v] = ["R", "V"].map(|name| {
        let bot = bots.iter().find(|bot| bot.name == name);
        bot.expect("a robot").id
    });
    let wait = NodeWait {
        node: "X".to_owned(),
        holders: vec![v],
        kind,
    };
    core.node_waits.insert(r, wait);
    core.releases.remove(&r);
    let mut shut = Shut {
        stood_on: HashSet::new(),
        stopped: KeptBy::new(),
        off_stopped: Vec::new(),
        idle: None,
        closers: None,
    };
    let off = core.links_for_ends(r, off_at(&["X"]), &mut shut, &inputs);
    let waits = core.waits_for_its_end(r, ("X", 0), &shut, &inputs);
    (off, waits)
}

/// `R` would wait for `V`, on a link across the second of its way, at the node before that one,
/// and for `U`, on a link across the first, where it stands: each as if the other were not there.
#[test]
fn a_robot_would_wait_before_the_link_the_one_in_its_way_stands_across() {
    let mut nodes = Vec::from(
        [("P", 0.0), ("X", 16.0), ("G", 32.0), ("T", 48.0)].map(|(id, x)| node(id, x, 0.0)),
    );
    nodes.extend([node("U0", 8.0, 9.0), node("U1", 8.0, -9.0)]);
    nodes.extend([node("V0", 24.0, 9.0), node("V1", 24.0, -9.0)]);
    let links = [
        link("UU", "U0", "U1"),
        link("VV", "V0", "V1"),
        link("PX", "P", "X"),
        link("XG", "X", "G"),
        link("GT", "G", "T"),
    ];
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .staying()
        .sent("R", &["P", "X", "G", "T"]);
    let scene = idle_at(scene, "U", (8.0, 0.8));
    let scene = idle_at(scene, "V", (24.0, 0.8));
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
    let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    core.read_spots(&inputs);
    // The second reads the robots by the link stretch table the first asks for.
    core.traffic(&inputs);
    core.traffic(&inputs);
    let input = |name: &str| {
        let id = bots.iter().find(|bot| bot.name == name).expect(name).id;
        inputs.iter().find(|i| i.robot_id == id).expect(name)
    };
    let way = ["P", "X", "G", "T"].map(str::to_owned);
    let waits = |holder| core.held_short_for(input("R").robot_id, &way, input(holder));
    assert_eq!((waits("U"), waits("V")), (Some(0), Some(1)));
}

/// `R` was sent round the link `V` stands on, a little off its line, and is judged again further
/// on: the link is closed for as long as `V` stands there.
#[test]
fn the_link_a_robot_stands_on_stays_closed_to_one_sent_round_it() {
    let scene = robot_by_the_end_of_two_links(true, (0.45, 1.4), &["P", "O", "O1", "G"]);
    let sent = std::iter::once(off_link("A", "X")).collect();
    for (at, closed) in [((16.45, -1.4), vec!["A-X"]), ((24.0, -8.0), vec![])] {
        let put = |name: &str, robot: &mut RobotInput| {
            if name == "V" {
                robot.position = at;
            }
        };
        let found = closed_having_tried(&scene, "V", &sent, &WaysTried::default(), put);
        assert_eq!(found, closed, "{at:?}");
    }
}

/// A robot that takes no work and shows no fault, as one just heard again or in a person's hands,
/// may be out of the way in a moment. `R`, whose place is past the link it shuts, waits for as
/// long as a robot stands before it counts as stopped, and goes another way then.
#[test]
fn a_robot_whose_place_the_shut_link_leads_to_does_not_wait_for_ever() {
    let scene = robot_beside_a_link_that_can_go(&["P", "X"], false);
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
    let mut inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    for robot in &mut inputs {
        robot.available = false;
    }
    let sent_round = (0..2 * STOPPED_AFTER_MS / DEFAULT_TICK_DT_MS).find(|_| {
        let interrupts = core.begin_tick(&inputs).interrupts;
        core.finish_tick();
        let mut asked = interrupts.iter().map(|i| &i.interrupt);
        asked.any(|asked| matches!(asked, Interrupt::CancelTask { .. }))
    });
    let waited = sent_round.expect("sent round in the end") * DEFAULT_TICK_DT_MS;
    assert!(
        (STOPPED_AFTER_MS..STOPPED_AFTER_MS + 2_000).contains(&waited),
        "after {waited} ms"
    );
}

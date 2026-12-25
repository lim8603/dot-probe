//! A robot let on a link beside a node another robot is let drive to: the way the
//! first drives reaches the node, though the link does not end there, as a curve
//! bulges out past its ends.

use super::*;

/// `A → M` runs 16 m straight, with `W` beside it 4 m short of `M`: near enough
/// that a robot on the link and one at `W` interfere, far enough that their
/// bodies do not touch. The only way on from `W` is to `M`, and past `O` the ways
/// part to `P` and `Q`.
fn merge_beside_a_link() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        node("A", 0.0, 0.0),
        node("M", 0.0, 16.0),
        node("V", 5.25, 12.0),
        node("W", 1.25, 12.0),
        node("O", 0.0, 20.0),
        node("P", 0.0, 24.0),
        node("Q", 8.0, 20.0),
    ];
    let links = vec![
        link("AM", "A", "M"),
        link("VW", "V", "W"),
        link("WM", "W", "M"),
        link("MO", "M", "O"),
        link("OP", "O", "P"),
        link("OQ", "O", "Q"),
    ];
    (nodes, links)
}

/// Two robots are let on in one tick, one onto the link `A → M`, the other to `W`
/// beside it. The one judged first has its way: the other is let no nearer until
/// it has driven by. Let on both, the first would stop on the link for the body
/// at `W`, and the second wait at `W` for `M`, which the first holds.
#[test]
fn two_let_on_in_one_tick_do_not_meet_beside_a_link() {
    let (nodes, links) = merge_beside_a_link();
    let scene = Scene::new(nodes, &links, Vec::new())
        .rolling()
        .sent("On the link", &["A", "M", "O", "P"])
        .sent("Beside it", &["V", "W", "M", "O", "Q"]);
    assert_whole_clear(&scene);
}

/// [`merge_beside_a_link`] with ways off `W` and `V` to the wait node `D`.
fn merge_beside_a_link_with_a_way_aside() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let (mut nodes, mut links) = merge_beside_a_link();
    nodes.push(RouteNode {
        service_point: true,
        wait_models: Vec::new(),
        ..node("D", 5.25, 8.0)
    });
    links.push(link("WD", "W", "D"));
    links.extend(two_way("DV", "D", "V"));
    (nodes, links)
}

/// A robot comes in at `W` once another drives the link beside it, and is sent
/// past `M`: the one on the link is stopped for its body, and it waits for `M`,
/// which the one on the link holds. The one on the link can be sent nowhere else,
/// so the one at the node gives way, to the wait node `D`.
#[test]
fn a_robot_beside_the_link_of_one_stopped_on_it_gives_way() {
    let (nodes, links) = merge_beside_a_link_with_a_way_aside();
    let scene = Scene::new(nodes, &links, Vec::new())
        .rolling()
        .sent("On the link", &["A", "M", "O", "P"])
        .idle_from("Beside it", "W", 5)
        .order("Past M", 5, "Q");
    assert_whole_clear(&scene);
    let outcome = scene.run_whole(false);
    assert_eq!(outcome.changed_cases, ["TC-33"], "{outcome:#?}");
}

/// The ring of [`a_robot_beside_the_link_of_one_stopped_on_it_gives_way`]
/// with no way off `W`: it stands, and is named.
#[test]
fn a_robot_beside_the_link_of_one_stopped_on_it_with_no_way_aside_is_named() {
    let (nodes, links) = merge_beside_a_link();
    let outcome = Scene::new(nodes, &links, Vec::new())
        .rolling()
        .aside_to_wait_nodes_only()
        .sent("On the link", &["A", "M", "O", "P"])
        .idle_from("Beside it", "W", 5)
        .order("Past M", 5, "Q")
        .run_whole(false);
    assert_eq!(
        outcome.cases,
        BTreeMap::from([("Beside it", "TC-33"), ("On the link", "TC-33")]),
        "{outcome:#?}"
    );
}

/// The robot another was stopped on a link for is asked to give way only once it
/// stands where its course may change, at the end of its release: not while it may still
/// drive on to `W`, nor before it has waited as long as the site says, nor while the
/// shadow holds it stopped for the other in turn.
#[test]
fn a_robot_one_was_stopped_for_is_asked_only_where_its_course_may_change() {
    let (nodes, links) = merge_beside_a_link_with_a_way_aside();
    let scene = Scene::new(nodes, &links, Vec::new())
        .sent("On the link", &["A", "M", "O", "P"])
        .sent("Beside it", &["V", "W", "M", "O", "Q"])
        .rerouting_after(5);
    let asked = |at: usize, waited: u64, in_turn: bool| {
        let mut core = scene.core();
        let places = scene.places();
        let mut bots = scene.bots(false);
        scene.set_up_whole(&mut core, &mut bots, &places, &mut HashMap::new());
        for (bot, (at, moving, until)) in bots.iter_mut().zip([(0, true, 3), (at, false, 1)]) {
            let drive = bot.drive.as_mut().expect("on its way");
            (drive.at, drive.moving, drive.released) = (at, moving, until);
            bot.at.clone_from(&drive.route[at]);
            core.releases.get_mut(&bot.id).expect("let on").until = until;
        }
        let (on, beside) = (bots[0].id, bots[1].id);
        let waits = |holder: Uuid, kind: WaitKind| NodeWait {
            node: "M".to_owned(),
            holders: vec![holder],
            kind,
        };
        let stopped = WaitKind::Shadow(("A".to_owned(), "M".to_owned()));
        core.node_waits.insert(on, waits(beside, stopped));
        core.node_waits.insert(beside, waits(on, WaitKind::Node));
        core.shadow_paused.insert(on, vec![beside]);
        if in_turn {
            core.shadow_paused.insert(beside, vec![on]);
        }
        let mut ring = vec![on, beside];
        ring.sort_unstable();
        core.traffic_rings = [(on, ring.clone()), (beside, ring)].into();
        let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
        let mut sent = core.clear_the_way(&inputs);
        core.clock
            .advance(waited * DEFAULT_TICK_DT_MS)
            .expect("a clock");
        sent.extend(core.clear_the_way(&inputs));
        sent.iter()
            .map(|told| told.robot_id == beside)
            .collect::<Vec<bool>>()
    };
    let nobody: Vec<bool> = Vec::new();
    assert_eq!(asked(0, 5, false), nobody, "let on to W, not there yet");
    assert_eq!(asked(1, 4, false), nobody, "too soon");
    assert_eq!(asked(1, 5, true), nobody, "stopped for each other");
    assert_eq!(asked(1, 5, false), [true], "stands at W");
}

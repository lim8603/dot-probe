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
#[ignore = "fails: a release that grows does not hold the link it grows onto against the robots judged after it in the tick"]
fn two_let_on_in_one_tick_do_not_meet_beside_a_link() {
    let (nodes, links) = merge_beside_a_link();
    let scene = Scene::new(nodes, &links, Vec::new())
        .rolling()
        .sent("On the link", &["A", "M", "O", "P"])
        .sent("Beside it", &["V", "W", "M", "O", "Q"]);
    assert_whole_clear(&scene);
}

/// A robot comes in at `W` once another drives the link beside it, and is sent
/// past `M`: the one on the link is stopped for its body, and it waits for `M`,
/// which the one on the link holds. The one on the link can be sent nowhere else,
/// so the one at the node gives way, to the wait node `D`.
#[test]
#[ignore = "fails: in a ring with a robot the drive shadow stopped on a link, none is asked to give way"]
fn a_robot_beside_the_link_of_one_stopped_on_it_gives_way() {
    let (mut nodes, mut links) = merge_beside_a_link();
    nodes.push(RouteNode {
        service_point: true,
        wait_models: Vec::new(),
        ..node("D", 5.25, 8.0)
    });
    links.push(link("WD", "W", "D"));
    links.push(link("DV", "D", "V"));
    let scene = Scene::new(nodes, &links, Vec::new())
        .rolling()
        .sent("On the link", &["A", "M", "O", "P"])
        .idle_from("Beside it", "W", 5)
        .order("Past M", 5, "Q");
    assert_whole_clear(&scene);
}

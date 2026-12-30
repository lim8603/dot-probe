use super::super::tests::{core_on_line, link, node, off_at, off_link};
use super::{KeepOff, sets_off_clear};
use probe_world::RouteGraph;

/// A robot on a shut link has no way on by the far end of it, and one that comes to the same node
/// by another link, or stands at it, has.
#[test]
fn a_robot_on_a_shut_link_does_not_set_off_along_it() {
    let shut = KeepOff::from([off_link("A", "M")]);
    for (from, clear) in [(Some("A"), false), (Some("B"), true), (None, true)] {
        assert_eq!(sets_off_clear("M", from, &shut), clear, "from {from:?}");
    }
    assert!(!sets_off_clear("M", None, &off_at(&["M"])));
}

/// A robot in the way of one of two links drawn between the same nodes bars both: they are told
/// apart by their ends alone, and the other would be planned instead.
#[test]
fn every_link_between_the_ends_of_a_shut_one_is_closed() {
    let nodes = vec![node("A", 0.0, 0.0), node("M", 10.0, 0.0)];
    let links = [
        link("AM", "A", "M"),
        link("AM2", "A", "M"),
        link("MA", "M", "A"),
    ];
    let core = core_on_line(&RouteGraph::from_nodes_and_links(nodes, &links), Vec::new());
    let world = core.world.as_ref().expect("a world");
    let (nodes, mut links) = world.closed_by(&KeepOff::from([off_link("A", "M")]));
    links.sort();
    assert_eq!((nodes, links), (vec![], vec!["AM".into(), "AM2".into()]));
}

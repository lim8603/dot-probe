use super::super::tests::{core_with_world, input};
use super::*;

/// A robot the shadow pauses is recorded waiting on the link it drives next
/// only by its word for its route's own task: a robot still reporting another
/// task gives an index into that task's route, and would name a link it is
/// not on.
#[test]
fn a_shadow_wait_reads_the_next_link_only_for_the_routes_own_task() {
    let mut core = core_with_world();
    let (robot, other, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let route = ["A", "B", "C"].map(str::to_owned).to_vec();
    core.take_route(robot, task, route, (0.0, 0.0));
    let mut paused = input(robot, 0.0, 0.0, false);
    paused.reported_executing = Some(Uuid::new_v4());
    paused.route_next = Some(2);
    let hit = BTreeMap::from([(robot, vec![other])]);
    core.hold_shadowed(hit.clone(), std::slice::from_ref(&paused));
    assert!(
        !core.node_waits.contains_key(&robot),
        "{:?}",
        core.node_waits.get(&robot)
    );

    paused.reported_executing = Some(task);
    core.hold_shadowed(hit, std::slice::from_ref(&paused));
    assert!(
        matches!(&core.node_waits[&robot].kind, WaitKind::Shadow((a, b)) if a == "B" && b == "C"),
        "{:?}",
        core.node_waits.get(&robot)
    );
}

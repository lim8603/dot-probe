use super::super::CONTRACT_VERSION;
use super::super::tests::{
    core_on_line, handed_over, line_graph, line_route, released, square_zone,
};
use super::super::tests::{crossing, input, sent_to};
use super::super::{Interrupt, RobotInput, Uuid};

/// A robot come with no route onto the link another was let on, ahead of
/// it, pauses the one let on once its shadow reaches that body: the link
/// stretch table pairs a link only with others. Ahead past its shadow, or
/// behind it, it does not.
#[test]
fn a_robot_come_onto_the_link_ahead_pauses_the_one_let_on() {
    for (y, paused) in [(-5.0, true), (-2.0, false), (-9.0, false)] {
        let (mut core, [_, b], mut inputs) = crossing(-7.0, false);
        let c = Uuid::new_v4();
        inputs.push(RobotInput {
            footprint: inputs[1].footprint,
            ..input(c, 10.2, y, true)
        });
        let d = core.begin_tick(&inputs);
        assert_eq!(
            sent_to(&d, b, &Interrupt::Pause),
            paused,
            "c at {y}: {:?}",
            d.interrupts
        );
        if paused {
            assert_eq!(core.node_waits[&b].holders, [c]);
        }
    }
}

/// A robot that does not speak the contract is paused as before and sent no
/// release.
#[test]
fn a_robot_of_another_contract_is_paused_as_before() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, vec![square_zone("Z", 6.5, 7.5)]);
    let (robot, holder, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    core.take_route(robot, task, line_route(10), (0.0, 0.0));
    let mut older = handed_over(input(robot, 5.5, 0.0, false), CONTRACT_VERSION - 1, &[]);
    older.route_next = Some(6);
    older.reported_executing = Some(task);

    let verdicts = core.gate_traffic(&[older, input(holder, 7.0, 0.0, false)]);
    assert!(
        verdicts
            .iter()
            .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause)),
        "{verdicts:?}"
    );
    assert!(released(&verdicts, robot).is_empty());
}

//! Whether a robot that only waits at the start of a lane keeps the node the lane ends at.

use super::super::tests::{
    core_on_line, hold_release, input, lane_graph, lanes_that_meet, released, releasing,
};
use super::super::{FleetCore, RobotInput, Uuid, WaitedFor};
use probe_fleet_interface::ReleaseHeld;

/// Two robots bound for `N12`, one by the one-way link from `S` and one by the lane from `N0`,
/// at either end of what they may drive.
struct Merge {
    core: FleetCore,
    ends: Uuid,
    through: Uuid,
    tasks: [Uuid; 2],
}

impl Merge {
    /// The one at `S` came to wait for `N12` first, or the one at `N0` for the lane, while a
    /// robot stood at `N12`.
    fn waiting(first: Ends) -> Self {
        let mut core = core_on_line(&lane_graph(), Vec::new());
        let (ends, through) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let tasks = [Uuid::new_v4(), Uuid::new_v4()];
        let to_n12 = ["S", "N12"].map(str::to_owned).to_vec();
        hold_release(&mut core, ends, tasks[0], to_n12, 0);
        let lane = (0..13).map(|i| format!("N{i}")).collect();
        hold_release(&mut core, through, tasks[1], lane, 0);
        let mut merge = Self {
            core,
            ends,
            through,
            tasks,
        };
        let there = input(Uuid::from_u128(3), 12.0, 0.0, true);
        let [at_s, at_n0] = merge.robots();
        let one = match first {
            Ends::First => at_s.clone(),
            Ends::Last => at_n0.clone(),
        };
        merge.core.gate_traffic(&[one, there.clone()]);
        // A robot has its place from the tick after the one it was first held in.
        for _ in 0..2 {
            let both = [at_s.clone(), at_n0.clone(), there.clone()];
            let verdicts = merge.core.gate_traffic(&both);
            assert!(verdicts.is_empty(), "{verdicts:?}");
        }
        merge
    }

    /// The one at `S` and the one at `N0`, each saying that it holds no more than its node.
    fn robots(&self) -> [RobotInput; 2] {
        let mut at_s = releasing(self.ends, 12.0, 1, self.tasks[0]);
        at_s.position = (12.0, -1.0);
        at_s.release = Some(ReleaseHeld::dispatched(0));
        let mut at_n0 = releasing(self.through, 0.0, 1, self.tasks[1]);
        at_n0.release = Some(ReleaseHeld::dispatched(0));
        [at_s, at_n0]
    }

    /// Which of the two, the one at `S` and the one at `N0`, is let on in a tick that is told
    /// `robots`.
    fn let_on(&mut self, robots: &[RobotInput]) -> [bool; 2] {
        let verdicts = self.core.gate_traffic(robots);
        [self.ends, self.through].map(|robot| !released(&verdicts, robot).is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ends {
    First,
    Last,
}

/// A robot that only stands at the node a lane starts at does not keep the node the lane ends at
/// from one that has waited for it longer and ends its way there: it would take it first, and
/// again each time it comes back to the lane. In one tick the lane is let to one of them alone,
/// whichever is told of first.
#[test]
fn a_robot_not_let_into_a_lane_keeps_its_end_from_none_that_waited_longer() {
    for (first, let_on) in [(Ends::First, [true, false]), (Ends::Last, [false, true])] {
        for turned_round in [false, true] {
            let mut merge = Merge::waiting(first);
            let mut robots = merge.robots();
            if turned_round {
                robots.reverse();
            }
            assert_eq!(merge.let_on(&robots), let_on, "{first:?} {turned_round}");
            // Nor the next tick, the first not having moved yet.
            assert_eq!(merge.let_on(&robots), [false, false], "{first:?}");
        }
    }
}

/// Where two lanes end at one node, robots at the start of either and one that comes there by
/// neither are let there in the order they came to wait, whichever is told of first.
#[test]
fn robots_at_the_starts_of_two_lanes_with_one_end_go_there_in_turn() {
    let places = [(12.0, -1.0), (0.0, 0.0), (12.0, 9.0)];
    let ways = [
        ["S", "N12"].map(str::to_owned).to_vec(),
        (0..13).map(|i| format!("N{i}")).collect(),
        ["K0", "K1", "K2", "N12"].map(str::to_owned).to_vec(),
    ];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        for told in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
            let mut core = core_on_line(&lanes_that_meet(), Vec::new());
            let robots: Vec<RobotInput> = (1..)
                .zip(places.iter().zip(&ways))
                .map(|(id, (place, way))| {
                    let (robot, task) = (Uuid::from_u128(id), Uuid::new_v4());
                    hold_release(&mut core, robot, task, way.clone(), 0);
                    let mut robot = releasing(robot, place.0, 1, task);
                    robot.position = *place;
                    robot.release = Some(ReleaseHeld::dispatched(0));
                    robot
                })
                .collect();
            let mut said = vec![input(Uuid::from_u128(9), 12.0, 0.0, true)];
            // A robot has its place from the tick after the one it was first held in.
            for n in order.map(Some).into_iter().chain([None]) {
                said.extend(n.map(|n| robots[n].clone()));
                let verdicts = core.gate_traffic(&said);
                assert!(verdicts.is_empty(), "{order:?} {told:?}: {verdicts:?}");
            }
            let verdicts = core.gate_traffic(&told.map(|n| robots[n].clone()));
            let let_on = |n: &usize| !released(&verdicts, robots[*n].robot_id).is_empty();
            let first: Vec<usize> = (0..3).filter(let_on).collect();
            assert!(first.contains(&order[0]), "{order:?} {told:?}: {first:?}");
            // Into a lane of its own another may drive meanwhile, short of its end.
            let alone = order[0] == 0;
            assert_eq!(first.contains(&0), alone, "{order:?} {told:?}: {first:?}");
            assert!(!alone || first.len() == 1, "{order:?} {told:?}: {first:?}");
        }
    }
}

/// One that came to wait later is kept from the end of the lane as before, also while the robot
/// at its start is not let in.
#[test]
fn a_robot_that_came_later_is_kept_from_the_end_of_a_lane() {
    for (first, let_on) in [(Ends::First, [true, false]), (Ends::Last, [false, false])] {
        let mut merge = Merge::waiting(first);
        let in_it = input(Uuid::from_u128(3), 5.0, 0.0, true);
        let [at_s, at_n0] = merge.robots();
        assert_eq!(merge.let_on(&[at_s, at_n0, in_it]), let_on, "{first:?}");
    }
}

/// One that waited longer goes after a robot that came into the lane ahead of it in the same
/// tick, though it stood at the lane's start as the tick began.
#[test]
fn a_robot_let_into_a_lane_this_tick_keeps_its_end_from_the_rest() {
    let mut merge = Merge::waiting(Ends::First);
    // What it waited for is no longer what it waits for: it waits anew, after the other one.
    let (waited, _) = merge.core.turn_wait_since[&merge.ends].clone();
    let other = WaitedFor::Node("N3".to_owned());
    assert_ne!(waited, other);
    merge.core.turn_wait_since.get_mut(&merge.ends).unwrap().0 = other;
    let robots = merge.robots();
    assert_eq!(merge.let_on(&robots), [false, true]);
}

/// A robot that comes to a lane from a wait elsewhere waits anew, after those that wait there: the
/// tick it comes in as well, when the place it had in the other queue is no place in this one.
#[test]
fn a_place_in_another_queue_is_none_at_the_end_of_a_lane() {
    let mut merge = Merge::waiting(Ends::Last);
    let before = merge.core.turn_wait_since.get_mut(&merge.through);
    before.expect("it waits").0 = WaitedFor::Node("N3".to_owned());
    let robots = merge.robots();
    assert_eq!(merge.let_on(&robots), [true, false]);
}

/// A robot is taken to stand at the start of a lane only where it is heard to, surely, and holds
/// no way into the lane: let into it, by the fleet's word or by its own, it may be in it by now.
#[test]
fn a_robot_that_may_be_in_a_lane_keeps_its_end_from_one_that_waited_longer() {
    type Change = fn(&mut Merge, &mut RobotInput);
    let cases: [(&str, Change); 11] = [
        ("stands in it", |merge, robot| {
            let release = merge.core.releases.get_mut(&merge.through);
            release.expect("a release").until = 3;
            robot.release = Some(ReleaseHeld::dispatched(3));
            robot.route_next = Some(4);
            robot.position = (3.0, 0.0);
        }),
        ("stands short of its start", |_, robot| {
            robot.route_next = Some(0);
            robot.position = (-2.0, 0.0);
        }),
        ("was let in and has not said so", |merge, _| {
            let release = merge.core.releases.get_mut(&merge.through);
            release.expect("a release").until = 2;
        }),
        ("says it was let in", |_, robot| {
            robot.release = Some(ReleaseHeld::dispatched(2));
        }),
        ("says it was let part of the first link", |_, robot| {
            robot.release = Some(ReleaseHeld {
                beyond_mm: 500,
                ..ReleaseHeld::dispatched(0)
            });
        }),
        ("does not say what it holds", |_, robot| {
            robot.release = None;
        }),
        ("drives on", |_, robot| robot.route_next = Some(2)),
        ("moves", |_, robot| robot.drive.speed = 0.3),
        ("is silent", |_, robot| robot.silent = true),
        ("lost its place", |_, robot| {
            robot.last_place = Some(robot.position);
            robot.localized = false;
        }),
        ("is not believed", |_, robot| {
            robot.placing.unsure = Some((0.0, 0.0));
        }),
    ];
    for (what, change) in cases {
        let mut merge = Merge::waiting(Ends::First);
        let mut robots = merge.robots();
        change(&mut merge, &mut robots[1]);
        assert!(!merge.let_on(&robots)[0], "{what}");
    }
    // Not heard since a restart, its place read back.
    let mut merge = Merge::waiting(Ends::First);
    let mut robots = merge.robots();
    robots[1].heard = false;
    assert!(!merge.let_on(&robots)[0], "not heard yet");
}

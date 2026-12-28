//! Greedy [`SchedulerPort`] reference implementation: soonest finish, else
//! first fit.
//!
//! Tasks are taken in the order they wait, one robot each per allocation
//! round. A task whose place the caller estimated goes to the free, capable
//! robot that would finish work there soonest, ties to the lower robot id; a
//! robot the estimates leave out has no way there and is not given it. Taking
//! the tasks in order, each its soonest robot, keeps the queue's order: an
//! urgent task is not passed over for a robot it would have, though another
//! task might use that robot better (see ADR-109). A task with no estimates
//! goes to the first free, capable robot in input order. Tasks that find no
//! robot are left for a later tick.
//!
//! A task that asks for just what an earlier task of the round found no robot
//! for, the same capabilities and, where estimated, the same place, is left
//! without reading the robots again: robots are only taken as the round goes
//! on, so it would find none either. A backlog of work no free robot can take
//! then costs a pass over the robots for each kind of work, not for each task.
//!
//! The policy is deterministic: it depends only on the order of tasks and
//! robots and on the estimates in the [`AllocationContext`].

use std::collections::{HashMap, HashSet};

use probe_orchestration::{Allocation, AllocationContext, RobotView, SchedulerPort};
use uuid::Uuid;

/// Greedy task allocator: soonest finish where estimated, else first fit.
/// Stateless.
#[derive(Debug, Clone, Copy, Default)]
pub struct GreedyScheduler;

impl GreedyScheduler {
    /// Creates a new greedy scheduler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl SchedulerPort for GreedyScheduler {
    fn allocate(&mut self, ctx: &AllocationContext) -> Vec<Allocation> {
        let views: HashMap<Uuid, &RobotView> = ctx.robots.iter().map(|r| (r.robot_id, r)).collect();
        let by_place: HashMap<&str, &[(Uuid, u64)]> = ctx
            .estimates
            .iter()
            .map(|e| (e.place.as_str(), e.robots.as_slice()))
            .collect();
        let mut taken: HashSet<Uuid> = HashSet::new();
        let mut allocations = Vec::new();
        let mut unmet = HashSet::new();
        for task in &ctx.tasks {
            let estimated = task
                .place
                .as_deref()
                .and_then(|place| by_place.get(place).copied());
            let asked = (
                estimated.and(task.place.as_deref()),
                task.required_capabilities.as_slice(),
            );
            if unmet.contains(&asked) {
                continue;
            }
            let free = |robot: &Uuid| {
                !taken.contains(robot) && views.get(robot).is_some_and(|v| v.can_perform(task))
            };
            let robot = match estimated {
                Some(estimated) => estimated
                    .iter()
                    .filter(|(robot, _)| free(robot))
                    .min_by_key(|(robot, ms)| (*ms, *robot))
                    .map(|(robot, _)| *robot),
                None => ctx
                    .robots
                    .iter()
                    .map(|r| r.robot_id)
                    .find(|robot| free(robot)),
            };
            let Some(robot) = robot else {
                unmet.insert(asked);
                continue;
            };
            taken.insert(robot);
            allocations.push(Allocation {
                task_id: task.task_id,
                robot_id: robot,
            });
        }
        allocations
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::{Capabilities, CapabilityId, capability};
    use probe_orchestration::{PlaceEstimates, TaskView};

    fn task(caps: &[&str]) -> TaskView {
        TaskView {
            task_id: Uuid::new_v4(),
            required_capabilities: caps.iter().map(|c| CapabilityId::new(*c)).collect(),
            place: None,
        }
    }

    fn robot(available: bool, caps: &[&str]) -> RobotView {
        let mut capabilities = Capabilities::new();
        for c in caps {
            capabilities.add(*c);
        }
        RobotView {
            robot_id: Uuid::new_v4(),
            capabilities,
            available,
        }
    }

    #[test]
    fn allocates_capable_robot() {
        let t = task(&[capability::NAVIGATION]);
        let r = robot(true, &[capability::NAVIGATION]);
        let ctx = AllocationContext {
            tasks: vec![t.clone()],
            robots: vec![r.clone()],
            ..AllocationContext::default()
        };
        let result = GreedyScheduler::new().allocate(&ctx);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].task_id, t.task_id);
        assert_eq!(result[0].robot_id, r.robot_id);
    }

    #[test]
    fn skips_task_with_no_capable_robot() {
        let ctx = AllocationContext {
            tasks: vec![task(&[capability::MANIPULATION])],
            robots: vec![robot(true, &[capability::NAVIGATION])],
            ..AllocationContext::default()
        };
        assert!(GreedyScheduler::new().allocate(&ctx).is_empty());
    }

    #[test]
    fn one_task_per_robot_per_tick() {
        let r = robot(true, &[capability::NAVIGATION]);
        let ctx = AllocationContext {
            tasks: vec![
                task(&[capability::NAVIGATION]),
                task(&[capability::NAVIGATION]),
            ],
            robots: vec![r],
            ..AllocationContext::default()
        };
        // Only one robot → only the first task is placed this tick.
        let result = GreedyScheduler::new().allocate(&ctx);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn first_fit_is_order_deterministic() {
        let t = task(&[capability::NAVIGATION]);
        let r1 = robot(true, &[capability::NAVIGATION]);
        let r2 = robot(true, &[capability::NAVIGATION]);
        let ctx = AllocationContext {
            tasks: vec![t],
            robots: vec![r1.clone(), r2],
            ..AllocationContext::default()
        };
        // The first capable robot in order wins, repeatably.
        let a = GreedyScheduler::new().allocate(&ctx);
        let b = GreedyScheduler::new().allocate(&ctx);
        assert_eq!(a[0].robot_id, r1.robot_id);
        assert_eq!(a, b);
    }

    /// First fit with no shortcut: each task reads the robots.
    fn first_fit(ctx: &AllocationContext) -> Vec<Allocation> {
        let mut taken = Vec::new();
        let mut allocations = Vec::new();
        for task in &ctx.tasks {
            if let Some(robot) = ctx
                .robots
                .iter()
                .find(|robot| !taken.contains(&robot.robot_id) && robot.can_perform(task))
            {
                taken.push(robot.robot_id);
                allocations.push(Allocation {
                    task_id: task.task_id,
                    robot_id: robot.robot_id,
                });
            }
        }
        allocations
    }

    /// Leaving a task that asks what an earlier one found no robot for changes
    /// nothing: over a backlog of several kinds of work, more of each than there
    /// are robots for it, with kinds no robot can take and busy robots among
    /// them, the allocations are those of first fit, task for task.
    #[test]
    fn a_backlog_is_allocated_as_first_fit_allocates_it() {
        let kinds: [&[&str]; 5] = [
            &[capability::NAVIGATION],
            &[capability::NAVIGATION, capability::DOCKING],
            &[capability::DOCKING, capability::NAVIGATION],
            &[capability::MANIPULATION],
            &[],
        ];
        for robots in [
            vec![],
            vec![robot(true, &[capability::NAVIGATION])],
            vec![
                robot(false, &[capability::NAVIGATION, capability::DOCKING]),
                robot(true, &[capability::NAVIGATION]),
                robot(true, &[capability::NAVIGATION, capability::DOCKING]),
                robot(true, &[capability::NAVIGATION]),
                robot(true, &[capability::DOCKING]),
                robot(true, &[capability::NAVIGATION, capability::DOCKING]),
            ],
        ] {
            for step in [1, 2, 3, 7] {
                let tasks = (0..40)
                    .map(|i| task(kinds[(i * step) % kinds.len()]))
                    .collect();
                let ctx = AllocationContext {
                    tasks,
                    robots: robots.clone(),
                    ..AllocationContext::default()
                };
                let allocated = GreedyScheduler::new().allocate(&ctx);
                assert_eq!(allocated, first_fit(&ctx), "step {step}");
                assert!(robots.len() < 2 || !allocated.is_empty());
            }
        }
    }

    #[test]
    fn unavailable_robots_are_skipped() {
        let busy = robot(false, &[capability::NAVIGATION]);
        let free = robot(true, &[capability::NAVIGATION]);
        let ctx = AllocationContext {
            tasks: vec![task(&[capability::NAVIGATION])],
            robots: vec![busy, free.clone()],
            ..AllocationContext::default()
        };
        let result = GreedyScheduler::new().allocate(&ctx);
        assert_eq!(result[0].robot_id, free.robot_id);
    }

    /// A task for navigation sent first to `place`.
    fn to(place: &str) -> TaskView {
        TaskView {
            place: Some(place.to_owned()),
            ..task(&[capability::NAVIGATION])
        }
    }

    fn estimates(place: &str, robots: &[(&RobotView, u64)]) -> PlaceEstimates {
        PlaceEstimates {
            place: place.to_owned(),
            robots: robots.iter().map(|(r, ms)| (r.robot_id, *ms)).collect(),
        }
    }

    /// An estimated task goes to the robot that would finish it soonest, not
    /// the first in order; one the estimates leave out has no way there and is
    /// not given it, though it is free, capable and first.
    #[test]
    fn an_estimated_task_goes_to_the_robot_that_finishes_it_soonest() {
        let t = to("P");
        let unreachable = robot(true, &[capability::NAVIGATION]);
        let far = robot(true, &[capability::NAVIGATION]);
        let near = robot(true, &[capability::NAVIGATION]);
        let ctx = AllocationContext {
            tasks: vec![t],
            robots: vec![unreachable.clone(), far.clone(), near.clone()],
            estimates: vec![estimates("P", &[(&far, 90_000), (&near, 20_000)])],
        };
        let result = GreedyScheduler::new().allocate(&ctx);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].robot_id, near.robot_id);

        let only_unreachable = AllocationContext {
            robots: vec![unreachable],
            ..ctx
        };
        assert!(
            GreedyScheduler::new()
                .allocate(&only_unreachable)
                .is_empty()
        );
    }

    /// Tasks keep the order they wait in: the first takes its soonest robot
    /// though the second would have finished sooner with it, and a robot that
    /// cannot do a task or is not available is passed over whatever its
    /// estimate. Two robots as soon go by robot id.
    #[test]
    fn estimated_tasks_take_their_soonest_robot_in_queue_order() {
        let (first, second) = (to("P"), to("Q"));
        let a = robot(true, &[capability::NAVIGATION]);
        let b = robot(true, &[capability::NAVIGATION]);
        let busy = robot(false, &[capability::NAVIGATION]);
        let ctx = AllocationContext {
            tasks: vec![first.clone(), second.clone()],
            robots: vec![busy.clone(), a.clone(), b.clone()],
            estimates: vec![
                estimates("P", &[(&busy, 1), (&a, 30_000), (&b, 40_000)]),
                estimates("Q", &[(&a, 5_000), (&b, 60_000)]),
            ],
        };
        let result = GreedyScheduler::new().allocate(&ctx);
        let given = |task: &TaskView, robot: &RobotView| Allocation {
            task_id: task.task_id,
            robot_id: robot.robot_id,
        };
        assert_eq!(result, [given(&first, &a), given(&second, &b)]);

        let t = to("P");
        let (low, high) = if a.robot_id < b.robot_id {
            (&a, &b)
        } else {
            (&b, &a)
        };
        let tied = AllocationContext {
            tasks: vec![t],
            robots: vec![high.clone(), low.clone()],
            estimates: vec![estimates("P", &[(high, 7_000), (low, 7_000)])],
        };
        assert_eq!(
            GreedyScheduler::new().allocate(&tied)[0].robot_id,
            low.robot_id
        );
    }

    /// Tasks sent to one place share its estimates, each taking the soonest
    /// robot left; a place with no robot that can reach it leaves its tasks
    /// waiting and keeps no robot from a task elsewhere.
    #[test]
    fn tasks_to_one_place_take_its_robots_soonest_first() {
        let (p1, p2, p3, q) = (to("P"), to("P"), to("P"), to("Q"));
        let near = robot(true, &[capability::NAVIGATION]);
        let far = robot(true, &[capability::NAVIGATION]);
        let ctx = AllocationContext {
            tasks: vec![p1.clone(), p2.clone(), p3, q],
            robots: vec![far.clone(), near.clone()],
            estimates: vec![
                estimates("P", &[(&far, 50_000), (&near, 10_000)]),
                estimates("Q", &[]),
            ],
        };
        let result = GreedyScheduler::new().allocate(&ctx);
        let given = |task: &TaskView, robot: &RobotView| Allocation {
            task_id: task.task_id,
            robot_id: robot.robot_id,
        };
        assert_eq!(result, [given(&p1, &near), given(&p2, &far)]);
    }

    /// A task whose place the caller did not estimate is allocated first fit
    /// beside the estimated ones, and one estimated with no robot does not keep
    /// a later task asking the same of another place from finding one.
    #[test]
    fn a_task_with_no_estimates_is_allocated_first_fit() {
        let (blocked, plain) = (to("P"), to("unestimated"));
        let first = robot(true, &[capability::NAVIGATION]);
        let second = robot(true, &[capability::NAVIGATION]);
        let ctx = AllocationContext {
            tasks: vec![blocked, plain.clone()],
            robots: vec![first.clone(), second],
            estimates: vec![estimates("P", &[])],
        };
        let result = GreedyScheduler::new().allocate(&ctx);
        assert_eq!(
            result,
            [Allocation {
                task_id: plain.task_id,
                robot_id: first.robot_id
            }]
        );
    }
}

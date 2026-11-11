//! Greedy first-fit [`SchedulerPort`] reference implementation.
//!
//! For each task, in input order, the scheduler assigns the first available,
//! capable, still-free robot and marks that robot taken for the tick (one task
//! per robot per allocation round). Tasks that find no robot are left for a
//! later tick.
//!
//! A task that asks for just what an earlier task of the round found no robot
//! for is left without reading the robots again: robots are only taken as the
//! round goes on, so it would find none either. A backlog of work no free robot
//! can take then costs a pass over the robots for each kind of work, not for each
//! task.
//!
//! The policy is deterministic: it depends only on the order of tasks and
//! robots in the [`AllocationContext`]. Distance/cost-aware greedy (nearest
//! capable robot) needs robot positions, which the context does not carry yet;
//! that is the extension point for a richer context.

use std::collections::HashSet;

use probe_orchestration::{Allocation, AllocationContext, SchedulerPort};

/// Greedy first-fit task allocator. Stateless.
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
        let mut taken = Vec::new();
        let mut allocations = Vec::new();
        let mut unmet = HashSet::new();
        for task in &ctx.tasks {
            let asked = task.required_capabilities.as_slice();
            if unmet.contains(asked) {
                continue;
            }
            let Some(robot) = ctx
                .robots
                .iter()
                .find(|robot| !taken.contains(&robot.robot_id) && robot.can_perform(task))
            else {
                unmet.insert(asked);
                continue;
            };
            taken.push(robot.robot_id);
            allocations.push(Allocation {
                task_id: task.task_id,
                robot_id: robot.robot_id,
            });
        }
        allocations
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::{Capabilities, CapabilityId, capability};
    use probe_orchestration::{RobotView, TaskView};
    use uuid::Uuid;

    fn task(caps: &[&str]) -> TaskView {
        TaskView {
            task_id: Uuid::new_v4(),
            required_capabilities: caps.iter().map(|c| CapabilityId::new(*c)).collect(),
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
        };
        let result = GreedyScheduler::new().allocate(&ctx);
        assert_eq!(result[0].robot_id, free.robot_id);
    }
}

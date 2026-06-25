//! Greedy first-fit [`SchedulerPort`] reference implementation (TASK-046).
//!
//! For each eligible task, in input order, the scheduler assigns the first
//! capable, still-free robot and marks that robot taken for the tick (one task
//! per robot per allocation round). Tasks that find no robot are left for a
//! later tick.
//!
//! The policy is deterministic (BR-004) — it depends only on the order of
//! tasks and robots in the [`AllocationContext`]. Distance/cost-aware greedy
//! (nearest capable robot) needs robot positions, which the seam-first context
//! does not yet carry; that is a deliberate extension point for when a richer
//! context proves necessary.

use probe_orchestration::{Allocation, AllocationContext, SchedulerPort};

/// Greedy first-fit task allocator. Stateless.
#[derive(Debug, Clone, Copy, Default)]
pub struct GreedyScheduler;

impl GreedyScheduler {
    /// Create a new greedy scheduler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl SchedulerPort for GreedyScheduler {
    fn allocate(&mut self, ctx: &AllocationContext) -> Vec<Allocation> {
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

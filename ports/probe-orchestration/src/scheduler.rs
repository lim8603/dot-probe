//! `SchedulerPort` — Task → Robot allocation (Capability-based, BR-FLT-02).

use probe_fleet_interface::{Capabilities, CapabilityId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A task awaiting allocation, reduced to what a scheduler needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskView {
    /// Probe-issued task id (`servers/fleet` `TaskId` at the boundary).
    pub task_id: Uuid,
    /// Capabilities the task requires; a robot must declare all of them.
    pub required_capabilities: Vec<CapabilityId>,
    /// Where the task sends its robot first, a node or a port, for the
    /// caller's estimates ([`AllocationContext::estimates`]); `None` where it
    /// is not known.
    #[serde(default)]
    pub place: Option<String>,
}

/// A robot a scheduler may allocate work to.
// No `PartialEq`/`Eq`: `Capabilities` carries `serde_json::Value` parameters,
// which are not `Eq`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobotView {
    /// Robot id (matches `probe-fleet-interface` robot ids).
    pub robot_id: Uuid,
    /// Capabilities the robot declares.
    pub capabilities: Capabilities,
    /// Whether the robot can accept new work this tick.
    pub available: bool,
}

impl RobotView {
    /// Whether this robot satisfies every capability the task requires.
    #[must_use]
    pub fn can_perform(&self, task: &TaskView) -> bool {
        self.available
            && task
                .required_capabilities
                .iter()
                .all(|cap| self.capabilities.has(cap.0.as_str()))
    }
}

/// How soon each robot that can reach a place would finish work there, as the
/// caller estimates it: the strategy picks among these for every task sent
/// there, and a robot left out has no way there. Estimated by place, not by
/// task, as many tasks wait to go to one place. See ADR-109.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceEstimates {
    /// The place, as tasks name it ([`TaskView::place`]).
    pub place: String,
    /// Each robot that can reach the place, with how long it would take to
    /// finish work there from now, ms.
    pub robots: Vec<(Uuid, u64)>,
}

/// Inputs to a single scheduling decision (one tick).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AllocationContext {
    /// Tasks eligible to run (dependencies satisfied), in the order they wait
    /// to be allocated.
    pub tasks: Vec<TaskView>,
    /// Robots considered for allocation.
    pub robots: Vec<RobotView>,
    /// The estimates of the places the caller could estimate, one each. A task
    /// whose place has none is allocated without: to whichever robot the
    /// strategy would pick knowing nothing of where the robots stand.
    #[serde(default)]
    pub estimates: Vec<PlaceEstimates>,
}

/// One task assigned to one robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allocation {
    /// The allocated task.
    pub task_id: Uuid,
    /// The robot it was allocated to.
    pub robot_id: Uuid,
}

/// Strategy that allocates ready tasks to available robots.
///
/// Allocation is best-effort: tasks that cannot be placed this tick are simply
/// absent from the result and reconsidered next tick. Implementations run
/// synchronously inside the Fleet tick (ADR-015 §6) and must be deterministic
/// (BR-004 — no wall-clock or uncontrolled RNG).
pub trait SchedulerPort: Send {
    /// Produce the allocations chosen for this tick.
    fn allocate(&mut self, ctx: &AllocationContext) -> Vec<Allocation>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::capability;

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

    fn task(caps: &[&str]) -> TaskView {
        TaskView {
            task_id: Uuid::new_v4(),
            required_capabilities: caps.iter().map(|c| CapabilityId::new(*c)).collect(),
            place: None,
        }
    }

    #[test]
    fn can_perform_requires_all_capabilities_and_availability() {
        let r = robot(true, &[capability::NAVIGATION, capability::DOCKING]);
        assert!(r.can_perform(&task(&[capability::NAVIGATION])));
        assert!(r.can_perform(&task(&[capability::NAVIGATION, capability::DOCKING])));
        assert!(!r.can_perform(&task(&[capability::MANIPULATION])));
    }

    #[test]
    fn unavailable_robot_can_perform_nothing() {
        let r = robot(false, &[capability::NAVIGATION]);
        assert!(!r.can_perform(&task(&[capability::NAVIGATION])));
    }

    /// A minimal in-test strategy proves the trait is object-safe and
    /// implementable.
    #[test]
    fn port_is_object_safe_and_implementable() {
        struct FirstFit;
        impl SchedulerPort for FirstFit {
            fn allocate(&mut self, ctx: &AllocationContext) -> Vec<Allocation> {
                let mut out = Vec::new();
                let mut taken = Vec::new();
                for t in &ctx.tasks {
                    if let Some(r) = ctx
                        .robots
                        .iter()
                        .find(|r| !taken.contains(&r.robot_id) && r.can_perform(t))
                    {
                        taken.push(r.robot_id);
                        out.push(Allocation {
                            task_id: t.task_id,
                            robot_id: r.robot_id,
                        });
                    }
                }
                out
            }
        }

        let ctx = AllocationContext {
            tasks: vec![task(&[capability::NAVIGATION])],
            robots: vec![robot(true, &[capability::NAVIGATION])],
            ..AllocationContext::default()
        };
        let mut scheduler: Box<dyn SchedulerPort> = Box::new(FirstFit);
        let allocations = scheduler.allocate(&ctx);
        assert_eq!(allocations.len(), 1);
        assert_eq!(allocations[0].task_id, ctx.tasks[0].task_id);
        assert_eq!(allocations[0].robot_id, ctx.robots[0].robot_id);
    }
}

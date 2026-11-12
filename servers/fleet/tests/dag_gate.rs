//! The VDA5050 capability ceiling keeps non-linear missions away from VDA5050
//! robots (ADR-052 §6.2).
//!
//! A non-linear mission stamps `dag_execution` on its tasks (the structure
//! declares the requirement), and the existing matcher (`RobotView::can_perform`)
//! then refuses a VDA5050-tier robot for it while a conduit-tier robot takes it.
//! A new feature does not break VDA5050 robots: it is simply not offered to them,
//! because the capability gates it.

use probe_fleet_interface::types::{Capabilities, CapabilityId, capability};
use probe_fleet_server::{Task, TaskDag};
use probe_orchestration::{RobotView, TaskView};
use uuid::Uuid;

fn robot(caps: &[&str]) -> RobotView {
    let mut capabilities = Capabilities::new();
    for c in caps {
        capabilities.add(*c);
    }
    RobotView {
        robot_id: Uuid::new_v4(),
        capabilities,
        available: true,
    }
}

#[test]
fn a_vda5050_robot_is_refused_a_nonlinear_mission_a_conduit_robot_takes_it() {
    // fan-in DAG: a join task depends on two branches.
    let left = Task::new("navigate");
    let right = Task::new("navigate");
    let (l, r) = (left.id(), right.id());
    let join = Task::new("navigate").with_dependency(l).with_dependency(r);
    let dag = TaskDag::new(vec![left, right, join]).unwrap();
    assert!(dag.is_nonlinear());

    let dag_exec = CapabilityId::new(capability::DAG_EXECUTION);
    // A VDA5050-tier robot: navigation only — the ceiling excludes dag_execution.
    let vda5050 = robot(&[capability::NAVIGATION]);
    // A conduit-tier robot: navigation + dag_execution.
    let conduit = robot(&[capability::NAVIGATION, capability::DAG_EXECUTION]);

    for task in dag.tasks() {
        let view = TaskView {
            task_id: task.id().as_uuid(),
            required_capabilities: task.required_capabilities().to_vec(),
            place: task.target().map(str::to_owned),
        };
        assert!(
            view.required_capabilities.contains(&dag_exec),
            "the non-linear structure declared dag_execution"
        );
        assert!(
            !vda5050.can_perform(&view),
            "a VDA5050 robot must be refused a non-linear task (the ceiling)"
        );
        assert!(
            conduit.can_perform(&view),
            "a dag-capable conduit robot takes it"
        );
    }
}

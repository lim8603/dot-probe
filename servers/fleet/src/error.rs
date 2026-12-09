//! Domain errors for the Fleet orchestration aggregates.

use crate::ids::TaskId;
use crate::mission::MissionState;
use crate::order::OrderState;
use crate::task::TaskState;

/// Errors raised when a Fleet domain invariant would be violated.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FleetDomainError {
    /// A task state transition that the [`TaskState`] machine forbids.
    #[error("invalid task state transition: {from:?} -> {to:?}")]
    InvalidTaskTransition {
        /// The task's current state.
        from: TaskState,
        /// The rejected target state.
        to: TaskState,
    },

    /// A mission state transition that the [`MissionState`] machine forbids.
    #[error("invalid mission state transition: {from:?} -> {to:?}")]
    InvalidMissionTransition {
        /// The mission's current state.
        from: MissionState,
        /// The rejected target state.
        to: MissionState,
    },

    /// An order state transition that the [`OrderState`] machine forbids.
    #[error("invalid order state transition: {from:?} -> {to:?}")]
    InvalidOrderTransition {
        /// The order's current state.
        from: OrderState,
        /// The rejected target state.
        to: OrderState,
    },

    /// A [`TaskDag`](crate::task::TaskDag) was built with no tasks.
    #[error("task DAG must contain at least one task")]
    EmptyTaskDag,

    /// Two tasks in a [`TaskDag`](crate::task::TaskDag) share the same id.
    #[error("duplicate task id in DAG: {0}")]
    DuplicateTask(TaskId),

    /// A dependency references a task id absent from the DAG.
    #[error("task DAG references unknown task id: {0}")]
    UnknownDependency(TaskId),

    /// The dependency edges form a cycle, so no topological order exists.
    #[error("task DAG contains a cycle")]
    TaskDagCycle,

    /// [`Mission::complete`](crate::mission::Mission::complete) was called
    /// while some tasks are neither completed nor cancelled.
    #[error("cannot complete mission: not all tasks are completed or cancelled")]
    MissionNotCompletable,

    /// A mission referenced by id (e.g. to cancel it) is not active.
    #[error("mission not found: {0}")]
    MissionNotFound(crate::ids::MissionId),

    /// The mission is held because its robot may carry the payload: it ends
    /// only when a person resumes it, sends it on or settles it. See ADR-035.
    #[error(
        "mission {0} is held: its robot may carry the payload; resume, send it on or settle it"
    )]
    MissionHeld(crate::ids::MissionId),

    /// An order referenced by id is not held by the order manager.
    #[error("order not found: {0}")]
    OrderNotFound(crate::ids::OrderId),
}

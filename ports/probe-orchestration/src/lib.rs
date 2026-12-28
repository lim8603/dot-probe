//! Fleet orchestration Port traits: the *published language* between the
//! Fleet Server hexagon and its swappable strategy plugins (ADR-016).
//!
//! Three required plugin contracts (`domain_model` §Plugin Traits) live here as
//! Port traits; reference implementations live under
//! `plugins/strategies/orchestration/` and are wired by the Fleet Server
//! (`servers/fleet`) at assembly time:
//!
//! - [`SchedulerPort`]: allocate ready tasks to robots (capability-based).
//! - [`PlannerPort`]: turn a task into an execution plan (route).
//! - [`TrafficPort`]: grant, deny or defer zone entry.
//!
//! The trait methods are synchronous and the server decides where to run them
//! (ADR-015 §6): the Scheduler and Traffic plugins run inside the 5 Hz tick.
//!
//! Identity crosses this boundary as a raw [`Uuid`](uuid::Uuid), matching the
//! `probe-fleet-interface` published types (`TaskSpec::task_id`, robot ids).
//! The Fleet domain's strong newtypes (`TaskId`, …) stay inside `servers/fleet`
//! and are converted at the boundary.
//!
//! These are *contracts only* (seam-first): the context and result types carry
//! the minimum the reference implementations need, and grow only when an
//! implementation proves a concrete need.

pub mod planner;
pub mod scheduler;
pub mod traffic;

pub use planner::{Busy, DriveTimes, ExecutionPlan, PlanError, PlanRequest, PlannerPort};
pub use scheduler::{
    Allocation, AllocationContext, PlaceEstimates, RobotView, SchedulerPort, TaskView,
};
pub use traffic::{TrafficContext, TrafficDecision, TrafficPort, ZoneOccupancy, ZoneRequest};

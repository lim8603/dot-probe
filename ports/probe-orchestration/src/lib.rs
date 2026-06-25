//! Fleet orchestration Port traits — the *published language* between the
//! Fleet Server hexagon and its swappable strategy plugins (ADR-016 R2/R3).
//!
//! Three Required plugin contracts (`domain_model` §Plugin Traits) live here as
//! Port traits; reference implementations live under
//! `plugins/strategies/orchestration/` and are wired by the Fleet Server
//! (`servers/fleet`) at assembly time (`TASK-049`):
//!
//! - [`SchedulerPort`] — allocate ready tasks to robots (Capability-based).
//! - [`PlannerPort`] — turn a task into an execution plan (route).
//! - [`TrafficPort`] — grant/deny/defer zone entry.
//!
//! Per ADR-015 §6 the Scheduler and Traffic plugins run synchronously inside
//! the 5 Hz tick, while the Planner is dispatched to `spawn_blocking`; the
//! trait methods themselves are synchronous and the server decides where to
//! run them.
//!
//! Identity crosses this boundary as a raw [`Uuid`](uuid::Uuid), matching the
//! `probe-fleet-interface` published types (`TaskSpec::task_id`, robot ids).
//! The Fleet domain's strong newtypes (`TaskId`, …) stay inside `servers/fleet`
//! and are converted at the boundary.
//!
//! These are *contracts only* (seam-first): the context/result types carry the
//! minimum the reference implementations need. Richer world/graph models are
//! introduced by the reference implementations (`TASK-046`–`048`) when they
//! prove a concrete need. Optional plugins (`EnergyOptimization`, `LoadBalancer`)
//! are defined with their consumers (`TASK-104` and later).

pub mod planner;
pub mod scheduler;
pub mod traffic;

pub use planner::{ExecutionPlan, PlanError, PlanRequest, PlannerPort};
pub use scheduler::{Allocation, AllocationContext, RobotView, SchedulerPort, TaskView};
pub use traffic::{TrafficContext, TrafficDecision, TrafficPort, ZoneOccupancy, ZoneRequest};

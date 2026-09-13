//! Fleet Server orchestration domain (ADR-015 §8, ADR-016 R1).
//!
//! Pure domain logic for the Fleet hexagon — no I/O, no runtime, no actors.
//! The Dual-Loop tick, Robot Session Actors, channels, and plugin pipeline
//! (ADR-015 §1–§6) are assembled later in `TASK-049`; this crate (`TASK-044`)
//! defines only the orchestration aggregates:
//!
//! - **Mission** ([`Mission`], [`MissionState`], [`MissionSpec`]) — the
//!   structured operator intent. A Mission owns a [`TaskDag`].
//! - **Task** ([`Task`], [`TaskState`], [`TaskDag`]) — the minimal unit of
//!   execution and its acyclic dependency graph.
//! - **Order** ([`Order`], [`OrderState`], [`OrderSource`], [`OrderSpec`]) —
//!   an external command from an upstream system (MES/WMS) or the Order
//!   Simulation server. [`order_manager`] converts it into missions and
//!   resolves it when they finish.
//!
//! Per BR-008 a Mission carries no robot id, route, or algorithm — "who" and
//! "how" are decided by plugins. Domain *events* (`MissionStarted`,
//! `TaskCompleted`, `OrderReceived`, …) are not redefined here: they live in
//! the shared kernel as [`probe_event::ProbeEvent`] and are emitted by the
//! runtime in `TASK-049`.
//!
//! [`probe_event::ProbeEvent`]: https://docs.rs/probe-event

pub mod error;
pub mod fleet_core;
pub mod health;
pub mod host_queue;
pub mod ids;
pub mod mission;
pub mod openapi;
pub mod order;
pub mod order_manager;
pub mod overrides;
pub mod payload_deadlines;
pub mod persist;
#[cfg(feature = "serve")]
pub mod recorder;
#[cfg(feature = "serve")]
pub mod replay;
#[cfg(feature = "serve")]
pub mod retention_config;
pub mod runtime;
#[cfg(feature = "serve")]
pub mod serve;
pub mod server;
pub mod session;
pub mod snapshot;
pub mod supervisor;
pub mod task;
pub mod template;
#[cfg(feature = "serve")]
pub mod timeline_index;
pub mod wire;
#[cfg(feature = "serve")]
pub mod ws_auth;

pub use error::FleetDomainError;
pub use fleet_core::{
    DEFAULT_MAX_LIVE_ORDERS, DEFAULT_TICK_DT_MS, DispatchIntent, FleetCore, RobotInput,
    TickDecision, TickReport,
};
pub use health::{HealthGrade, RobotHealthSnapshot};
pub use host_queue::QueuedHost;
pub use ids::{MissionId, OrderId, TaskId};
pub use mission::{Mission, MissionSpec, MissionState};
pub use order::{Order, OrderSource, OrderSpec, OrderState};
pub use order_manager::{OrderManager, OrderOutcome, OrderRecord, PortMap, plan_missions};
pub use runtime::{FleetRuntime, RobotActorHandle, SafetyEvent, SafetyKind};
pub use server::FleetServer;
pub use session::RobotSession;
pub use snapshot::RobotSnapshot;
pub use supervisor::{DEFAULT_CIRCUIT_BREAKER_THRESHOLD, RobotSupervisor};
pub use task::{Task, TaskDag, TaskState};
pub use template::{JobTemplate, TemplateError, TemplateRegistry};

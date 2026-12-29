//! Fleet Server: the orchestration domain, its tick driver, and the serve edges.
//! See ADR-015 and ADR-016.
//!
//! The decision core ([`FleetCore`]) is pure domain logic. Around it sits the tick
//! driver, [`FleetRuntime`] (one Robot Session Actor per robot), and behind the
//! `serve` feature the gRPC and WebSocket edges, the Live Rewind recorder, and the
//! ops-history index.
//!
//! The orchestration aggregates:
//!
//! - **Mission** ([`Mission`], [`MissionState`], [`MissionSpec`]): the
//!   structured operator intent. A Mission owns a [`TaskDag`].
//! - **Task** ([`Task`], [`TaskState`], [`TaskDag`]): the minimal unit of
//!   execution and its acyclic dependency graph.
//! - **Order** ([`Order`], [`OrderState`], [`OrderSource`], [`OrderSpec`]): an
//!   external command from an upstream system (MES/WMS) or the Order Simulation
//!   server. [`order_manager`] converts it into missions and resolves it when they
//!   finish.
//!
//! A Mission carries no robot id, route, or algorithm: which robot and how are
//! decided by plugins. Domain events (`MissionStarted`, `TaskCompleted`,
//! `OrderReceived`, …) are not redefined here; they are the shared kernel's
//! [`probe_event::ProbeEvent`], recorded by [`FleetCore`] as the tick runs.

#[cfg(feature = "serve")]
pub mod bundle_files;
pub mod bundle_shelf;
mod clock;
pub mod clock_tolerance_config;
pub mod comms_config;
#[cfg(feature = "serve")]
pub mod conduit_broker;
pub mod deck;
pub mod dock_fit;
pub mod drive_settings;
pub mod drive_shadow;
pub mod drive_stall_config;
pub mod error;
pub mod estop_latch;
pub mod estop_live;
pub mod fleet_core;
#[cfg(feature = "serve")]
pub mod fleet_settings;
#[cfg(feature = "serve")]
pub mod handover;
pub mod health;
pub mod host_queue;
pub mod ids;
pub mod intake_config;
pub mod layout_rollout;
pub mod layout_rollout_config;
#[cfg(feature = "serve")]
pub mod lease;
#[cfg(feature = "serve")]
pub mod ledger;
#[cfg(feature = "serve")]
pub mod ledger_outbox;
#[cfg(feature = "serve")]
pub mod ledger_payload_moves;
#[cfg(feature = "serve")]
pub mod ledger_restore;
#[cfg(feature = "serve")]
pub mod ledger_retention;
#[cfg(feature = "serve")]
pub mod ledger_slots;
#[cfg(feature = "serve")]
pub mod ledger_stream;
pub mod link_drops;
pub mod link_grid;
#[cfg(test)]
mod linked_bench;
#[cfg(feature = "serve")]
pub mod managed;
pub mod message_codes;
pub mod mission;
pub mod mission_book;
pub mod network_config;
pub mod node_grid;
pub mod node_pairs;
pub mod openapi;
pub mod order;
pub mod order_manager;
pub mod order_retention_config;
#[cfg(feature = "serve")]
pub mod other_run;
pub mod overrides;
#[cfg(feature = "serve")]
pub mod pair;
pub mod payload_fit;
pub mod payload_hold;
pub mod payload_moves;
pub mod persist;
pub mod place_check;
pub mod readiness;
#[cfg(feature = "serve")]
pub mod recorder;
#[cfg(feature = "serve")]
pub mod rejoin;
#[cfg(feature = "serve")]
pub mod replay;
#[cfg(feature = "serve")]
pub mod replication;
#[cfg(feature = "serve")]
pub mod retention_config;
#[cfg(feature = "serve")]
pub mod robot_counters;
pub mod robot_handover;
pub mod robot_settings;
pub mod runtime;
#[cfg(feature = "serve")]
pub mod serve;
pub mod service_session;
pub mod session;
pub mod signal_map;
pub mod site_policy;
pub mod snapshot;
pub mod stamped;
pub mod sw_update_config;
pub mod task;
pub mod template;
pub mod tick_times;
#[cfg(feature = "serve")]
pub mod timeline_index;
pub mod wire;
#[cfg(feature = "serve")]
pub mod witness;
#[cfg(any(test, feature = "serve"))]
pub mod world_install;
#[cfg(feature = "serve")]
pub mod ws_auth;
pub mod zone_grid;

pub use error::FleetDomainError;
pub use fleet_core::{
    DEFAULT_MAX_LIVE_ORDERS, DEFAULT_TICK_DT_MS, DispatchIntent, FleetCore, RobotInput,
    RouteAnswer, TickDecision, TickReport, default_max_live_orders,
};
pub use health::{HealthGrade, RobotHealthSnapshot};
pub use host_queue::QueuedHost;
pub use ids::{MissionId, OrderId, TaskId};
pub use mission::{Mission, MissionSpec, MissionState};
pub use order::{Order, OrderSource, OrderSpec, OrderState};
pub use order_manager::{OrderManager, OrderOutcome, OrderRecord, PortMap, plan_missions};
pub use runtime::{
    DEFAULT_CIRCUIT_BREAKER_THRESHOLD, FleetRuntime, RobotActorHandle, SafetyEvent, SafetyKind,
};
pub use session::RobotSession;
pub use snapshot::RobotSnapshot;
pub use task::{Task, TaskDag, TaskState};
pub use template::{JobTemplate, TemplateError, TemplateRegistry};

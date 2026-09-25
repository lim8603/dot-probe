//! Protobuf/gRPC service definitions for Probe.
//!
//! Each module includes the code `build.rs` generates from one `.proto` package;
//! change the `.proto` files, not the generated code.

/// Common types: `MessageEnvelope`, `Pagination`, `Pose`, `ErrorDetail`, etc.
pub mod common {
    tonic::include_proto!("probe.common");
}

/// `FleetService` — fleet start/stop, master-data sync, run bundle, update loopback.
pub mod fleet {
    tonic::include_proto!("probe.fleet");

    /// Largest message `FleetService` accepts. An `InitFleet` carries the world,
    /// the roster, job templates and the live layer, and the world and the live
    /// layer grow with the site's area, past gRPC's 4 MiB default. Solution
    /// measures a request against this before sending it (ADR-039 Amendment 4).
    pub const MAX_MESSAGE_BYTES: usize = 64 * 1024 * 1024;
}

/// Agent upper axis: the discovery payloads, `AgentControlService` (status, host
/// info, stage, install, control, rollback), `AgentReportingService` (health
/// stream) and `ReleaseDeliveryService` (release download).
pub mod agent {
    tonic::include_proto!("probe.agent");
}

/// `ManagedSoftwareService` — the agent's lower axis (ADR-048 §5).
///
/// The public contract a managed-software vendor implements. It is a separate
/// package because it is a separate audience: `probe.agent` is our internal
/// remote-command surface, this one travels out of the building.
pub mod managedsw {
    tonic::include_proto!("probe.managedsw");
}

/// `OrderService` — order submission and status tracking.
pub mod order {
    tonic::include_proto!("probe.order");
}

/// `OrderSimSyncService` — Solution → order-sim scenario push (ADR-043).
pub mod ordersim {
    tonic::include_proto!("probe.ordersim");
}

/// `FleetSignalService` — Fleet → Solution update-ready signal.
///
/// The Fleet-to-Solution direction (ADR-048 §B-2): the fleet parks a robot for a software
/// update and hands Solution the signal; Solution owns the install. Its own
/// package because it is Solution's Fleet-facing surface, distinct from the
/// agent surface (`probe.agent`).
pub mod fleetsignal {
    tonic::include_proto!("probe.fleetsignal");
}

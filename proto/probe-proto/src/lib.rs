//! Protobuf/gRPC service definitions for Probe.
//!
//! Each module includes the code `build.rs` generates from one `.proto` package;
//! change the `.proto` files, not the generated code.

/// Common types: `MessageEnvelope`, `Pagination`, `Pose`, `ErrorDetail`, etc.
pub mod common {
    tonic::include_proto!("probe.common");
}

/// `SolutionService` — solution lifecycle, `WorldPack` distribution, OTA.
pub mod solution {
    tonic::include_proto!("probe.solution");
}

/// `FleetService` — fleet start/stop, mission, status, run bundle.
pub mod fleet {
    tonic::include_proto!("probe.fleet");
}

/// `SimulationService` — simulation session management.
pub mod simulation {
    tonic::include_proto!("probe.simulation");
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

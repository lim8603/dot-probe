//! Protobuf/gRPC service definitions for Probe.
//!
//! Generated code from `.proto` files — do not edit manually.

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

/// `AgentService` — agent registration, health, OTA execution.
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

/// `FleetSignalService` — Fleet → Solution update-ready signal (TASK-064 ④-c-①).
///
/// A new direction (ADR-048 §B-2): the fleet parks a robot for a software
/// update and hands Solution the signal; Solution owns the install. Its own
/// package because it is Solution's Fleet-facing surface, distinct from the
/// agent surface (`probe.agent`).
pub mod fleetsignal {
    tonic::include_proto!("probe.fleetsignal");
}

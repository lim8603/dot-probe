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

/// `OrderService` — order submission and status tracking.
pub mod order {
    tonic::include_proto!("probe.order");
}

/// `OrderSimSyncService` — Solution → order-sim scenario push (ADR-043).
pub mod ordersim {
    tonic::include_proto!("probe.ordersim");
}

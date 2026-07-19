//! Wire-contract types for the realtime WebSocket channel (ADR-025).
//!
//! These are the payloads `serve::ws_router` broadcasts to web clients. They
//! live outside the `serve` feature gate so the `OpenAPI` export and its drift
//! guard ([`crate::openapi`]) compile in the default CI build — the schema is
//! the client-facing contract SSOT (`servers/fleet/openapi.json` →
//! `npm run gen:api:fleet`), regardless of which features built the binary.

use utoipa::ToSchema;
use uuid::Uuid;

/// One robot's position in a fanout update.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RobotPosition {
    /// Robot id.
    pub robot_id: Uuid,
    /// X (metres).
    pub x: f64,
    /// Y (metres).
    pub y: f64,
    /// Orientation (radians).
    pub theta: f64,
}

/// A per-tick fanout update broadcast to WebSocket clients.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct FleetUpdate {
    /// Simulated time after the tick (ms).
    pub sim_time_ms: u64,
    /// Latest robot positions (`fleet.robots.positions`).
    pub robots: Vec<RobotPosition>,
    /// Event type names emitted this tick (`fleet.events`).
    pub events: Vec<String>,
}

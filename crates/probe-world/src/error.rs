use thiserror::Error;

/// Errors produced by the world model.
#[derive(Debug, Error)]
pub enum WorldError {
    #[error("zone not found: {0}")]
    ZoneNotFound(String),

    #[error("equipment not found: {0}")]
    EquipmentNotFound(String),

    #[error("anchor not found: {0}")]
    AnchorNotFound(String),

    #[error("route node not found: {0}")]
    RouteNodeNotFound(String),

    #[error("duplicate zone id: {0}")]
    DuplicateZoneId(String),

    #[error("duplicate equipment id: {0}")]
    DuplicateEquipmentId(String),

    #[error("self-intersecting polygon")]
    SelfIntersectingPolygon,

    #[error("no path found from {from} to {to}")]
    NoPath { from: String, to: String },

    #[error("invalid world pack: {0}")]
    InvalidWorldPack(String),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

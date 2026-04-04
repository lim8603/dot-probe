use serde::{Deserialize, Serialize};

use crate::entity::{Anchor, Equipment, RouteLink, RouteNode, Zone};
use crate::types::Polygon;

// ── Geometry Layer ──────────────────────────────────────────────────

/// Physical geometry: boundaries, obstacles, and walkable areas.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GeometryLayer {
    /// Walls, columns, boundaries.
    #[serde(default)]
    pub structures: Vec<Structure>,
    /// Fixed obstacles.
    #[serde(default)]
    pub obstacles: Vec<Obstacle>,
    /// Walkable area polygons.
    #[serde(default)]
    pub walkable_areas: Vec<WalkableArea>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Structure {
    pub id: String,
    pub polygon: Polygon,
    /// Structure type (e.g. "wall", "column", "boundary").
    #[serde(default)]
    pub structure_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Obstacle {
    pub id: String,
    pub polygon: Polygon,
    #[serde(default)]
    pub obstacle_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalkableArea {
    pub id: String,
    pub polygon: Polygon,
}

// ── Semantic Layer ──────────────────────────────────────────────────

/// Semantic meaning: zones, equipment, and anchors.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SemanticLayer {
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub equipments: Vec<Equipment>,
    #[serde(default)]
    pub anchors: Vec<Anchor>,
}

// ── Operational Layer ───────────────────────────────────────────────

/// Dynamic state — event-sourced at runtime.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OperationalLayer {
    /// Runtime key-value state variables.
    #[serde(default)]
    pub state_variables: serde_json::Map<String, serde_json::Value>,
    /// Scenario initial state (loaded from IR).
    #[serde(default)]
    pub initial_state: serde_json::Map<String, serde_json::Value>,
    /// Mutual-exclusion resource reservations.
    #[serde(default)]
    pub reservations: Vec<Reservation>,
}

/// A resource reservation (elevator, charger, dock, narrow passage).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reservation {
    pub resource_id: String,
    pub holder_id: String,
    pub acquired_at_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
}

// ── Navigation Layer ────────────────────────────────────────────────

/// Route graph (operational truth) + future nav mesh (geometric truth).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NavigationLayer {
    #[serde(default)]
    pub route_nodes: Vec<RouteNode>,
    #[serde(default)]
    pub route_links: Vec<RouteLink>,
    // NavMesh will be added in a future task.
}

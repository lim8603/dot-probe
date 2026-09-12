use serde::{Deserialize, Serialize};

use crate::entity::{Equipment, Port, RouteLink, RouteNode, Zone};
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Structure {
    pub id: String,
    pub polygon: Polygon,
    /// Structure type (e.g. "wall", "column", "boundary").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Obstacle {
    pub id: String,
    pub polygon: Polygon,
    /// Obstacle type (e.g. "column", "equipment-footprint").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obstacle_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WalkableArea {
    pub id: String,
    pub polygon: Polygon,
}

// ── Semantic Layer ──────────────────────────────────────────────────

/// Semantic meaning: zones, equipment, and ports.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SemanticLayer {
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub equipments: Vec<Equipment>,
    /// `alias` so a world written before #132 is still *read* rather than
    /// silently dropped — it then fails loudly on the missing `node_id`, which
    /// is the right outcome: an old anchor has no node to point at and only
    /// the site can say which one it is.
    #[serde(default, alias = "anchors")]
    pub ports: Vec<Port>,
}

// ── Operational Layer ───────────────────────────────────────────────

/// Dynamic state — event-sourced at runtime.
///
/// `initial_state` keys should be a subset of `state_variables` keys.
/// On scenario reset, `state_variables` is overwritten with `initial_state`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OperationalLayer {
    /// Runtime key-value state variables.
    #[serde(default)]
    pub state_variables: serde_json::Map<String, serde_json::Value>,
    /// Scenario initial state (loaded from IR). Keys must exist in `state_variables`.
    #[serde(default)]
    pub initial_state: serde_json::Map<String, serde_json::Value>,
    /// Mutual-exclusion resource reservations.
    #[serde(default)]
    pub reservations: Vec<Reservation>,
}

/// A resource reservation (elevator, charger, dock, narrow passage).
///
/// When `expires_at_ms` is `Some`, it must be > `acquired_at_ms`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::Direction;
    use crate::types::Pose;

    #[test]
    fn geometry_layer_serde_roundtrip() {
        let layer = GeometryLayer {
            structures: vec![Structure {
                id: "wall-1".into(),
                polygon: Polygon::new(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 0.5], [0.0, 0.5]]),
                structure_type: Some("wall".into()),
            }],
            obstacles: vec![Obstacle {
                id: "pillar-1".into(),
                polygon: Polygon::new(vec![[5.0, 5.0], [5.5, 5.0], [5.5, 5.5], [5.0, 5.5]]),
                obstacle_type: Some("column".into()),
            }],
            walkable_areas: vec![WalkableArea {
                id: "wa-1".into(),
                polygon: Polygon::new(vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]]),
            }],
        };
        let json = serde_json::to_string(&layer).unwrap();
        let parsed: GeometryLayer = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.structures.len(), 1);
        assert_eq!(parsed.obstacles.len(), 1);
        assert_eq!(parsed.walkable_areas.len(), 1);
    }

    #[test]
    fn geometry_layer_default_empty() {
        let layer = GeometryLayer::default();
        assert!(layer.structures.is_empty());
        assert!(layer.obstacles.is_empty());
        assert!(layer.walkable_areas.is_empty());
    }

    #[test]
    fn semantic_layer_serde_roundtrip() {
        let layer = SemanticLayer {
            zones: vec![Zone {
                enabled: true,
                id: "z1".into(),
                label: None,
                polygon: Polygon::new(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
                tags: vec![],
                rules_ref: None,
                work_instruction_ref: None,
            }],
            equipments: vec![],
            ports: vec![],
        };
        let json = serde_json::to_string(&layer).unwrap();
        let parsed: SemanticLayer = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.zones.len(), 1);
    }

    #[test]
    fn operational_layer_with_state_and_reservations() {
        let mut state = serde_json::Map::new();
        state.insert("door_open".into(), serde_json::Value::Bool(true));
        let layer = OperationalLayer {
            state_variables: state.clone(),
            initial_state: state,
            reservations: vec![Reservation {
                resource_id: "charger-1".into(),
                holder_id: "robot-01".into(),
                acquired_at_ms: 1000,
                expires_at_ms: Some(5000),
            }],
        };
        let json = serde_json::to_string(&layer).unwrap();
        let parsed: OperationalLayer = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.reservations.len(), 1);
        assert_eq!(parsed.reservations[0].expires_at_ms, Some(5000));
        assert_eq!(parsed.state_variables["door_open"], true);
    }

    #[test]
    fn reservation_without_expiry() {
        let json = r#"{"resource_id":"r","holder_id":"h","acquired_at_ms":0}"#;
        let r: Reservation = serde_json::from_str(json).unwrap();
        assert!(r.expires_at_ms.is_none());
    }

    #[test]
    fn navigation_layer_serde_roundtrip() {
        let layer = NavigationLayer {
            route_nodes: vec![RouteNode {
                enabled: true,
                id: "N1".into(),
                label: None,
                position: Pose::new(0.0, 0.0, 0.0),
                constraints: vec![],
                service_point: false,
            }],
            route_links: vec![RouteLink {
                enabled: true,
                id: "L1".into(),
                from: "N1".into(),
                to: "N2".into(),
                direction: Direction::Bidirectional,
                speed_limit: None,
                cost: None,
            }],
        };
        let json = serde_json::to_string(&layer).unwrap();
        let parsed: NavigationLayer = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.route_nodes.len(), 1);
        assert_eq!(parsed.route_links.len(), 1);
    }
}

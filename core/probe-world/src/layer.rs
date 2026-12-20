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
#[serde(try_from = "SemanticLayerWire")]
pub struct SemanticLayer {
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub equipments: Vec<Equipment>,
    #[serde(default)]
    pub ports: Vec<Port>,
}

/// The wire shape of [`SemanticLayer`], which also catches the retired name
/// `anchors`: a world written with it would otherwise load as a map with no ports.
#[derive(Deserialize)]
struct SemanticLayerWire {
    #[serde(default)]
    zones: Vec<Zone>,
    #[serde(default)]
    equipments: Vec<Equipment>,
    #[serde(default)]
    ports: Vec<Port>,
    #[serde(default, deserialize_with = "present")]
    anchors: Option<serde_json::Value>,
}

/// A field that is there is `Some`, `null` included: `Option`'s own reading takes
/// `null` for absent.
fn present<'de, D>(deserializer: D) -> Result<Option<serde_json::Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    serde_json::Value::deserialize(deserializer).map(Some)
}

impl TryFrom<SemanticLayerWire> for SemanticLayer {
    type Error = String;

    fn try_from(wire: SemanticLayerWire) -> Result<Self, Self::Error> {
        if wire.anchors.is_some() {
            return Err(
                "semantic layer uses the retired name `anchors`; rename it `ports` \
                 and give every port the `node_id` it sits on"
                    .to_owned(),
            );
        }
        Ok(Self {
            zones: wire.zones,
            equipments: wire.equipments,
            ports: wire.ports,
        })
    }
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

/// The node arrival radius a network without its own uses, metres: a robot
/// within 20 cm of a node has reached it. See ADR-094.
pub const DEFAULT_NODE_ARRIVAL_RADIUS_M: f64 = 0.20;

/// Route graph (operational truth) + future nav mesh (geometric truth).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NavigationLayer {
    #[serde(default)]
    pub route_nodes: Vec<RouteNode>,
    /// Always one-way (ADR-072); a retired `direction` entry is refused.
    #[serde(default, deserialize_with = "crate::entity::read_route_links")]
    pub route_links: Vec<RouteLink>,
    /// Metres from a node within which a robot counts as having reached it,
    /// for every node that does not set its own
    /// [`arrival_radius`](RouteNode::arrival_radius). `None` =
    /// [`DEFAULT_NODE_ARRIVAL_RADIUS_M`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_arrival_radius: Option<f64>,
    // TODO: add the nav mesh (geometric truth).
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::REVERSE_LINK_SUFFIX;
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
                wait_models: Vec::new(),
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
                wait_models: Vec::new(),
                arrival_radius: None,
            }],
            route_links: vec![RouteLink {
                trajectory: None,
                enabled: true,
                id: "L1".into(),
                from: "N1".into(),
                to: "N2".into(),
                speed_limit: None,
                cost: None,
                drive: None,
            }],
            node_arrival_radius: None,
        };
        let json = serde_json::to_string(&layer).unwrap();
        let parsed: NavigationLayer = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.route_nodes.len(), 1);
        assert_eq!(parsed.route_links.len(), 1);
    }

    /// ADR-072: a link has one direction. A retired `direction` entry is
    /// refused by name; ignoring it would read a two-way link as one-way.
    #[test]
    fn a_retired_direction_field_is_refused_by_name() {
        for direction in ["Bidirectional", "Backward", "Forward"] {
            let json = format!(
                r#"{{"route_links":[{{"id":"L1","from":"N1","to":"N2","direction":"{direction}"}}]}}"#
            );
            let err = serde_json::from_str::<NavigationLayer>(&json).unwrap_err();
            let message = err.to_string();
            assert!(message.contains("`direction` is retired"), "{message}");
        }
    }

    /// A pair of one-way links is how two-way travel is written (ADR-072); the
    /// reverse half is `{id}~r`, the name the solution migration gives it.
    /// Writing a layer back never brings `direction` back.
    #[test]
    fn a_two_way_connection_is_a_pair_of_links() {
        let json = format!(
            r#"{{"route_links":[
                {{"id":"L1","from":"N1","to":"N2","speed_limit":1.5,"enabled":false}},
                {{"id":"L1{REVERSE_LINK_SUFFIX}","from":"N2","to":"N1","cost":4.0}}
            ]}}"#
        );
        let layer: NavigationLayer = serde_json::from_str(&json).unwrap();
        assert_eq!(layer.route_links.len(), 2);
        assert_eq!(layer.route_links[0].speed_limit, Some(1.5));
        assert!(!layer.route_links[0].enabled);
        assert_eq!(layer.route_links[1].cost, Some(4.0));
        assert!(layer.route_links[1].enabled);

        let written = serde_json::to_string(&layer).unwrap();
        assert!(!written.contains("direction"), "{written}");
        let again: NavigationLayer = serde_json::from_str(&written).unwrap();
        assert_eq!(again.route_links, layer.route_links);
    }
}

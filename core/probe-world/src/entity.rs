use serde::{Deserialize, Serialize};

use crate::types::{Polygon, Pose, ZoneTaxonomy};

/// A classified region in the world model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub id: String,
    /// Human-readable display name (for UI/maps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub polygon: Polygon,
    pub tags: Vec<ZoneTaxonomy>,
    /// Reference to rules (e.g. speed limit, access control).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules_ref: Option<String>,
    /// Reference to work instruction pack.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_instruction_ref: Option<String>,
}

/// A physical device placed in the world (charger, door, elevator, workstation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Equipment {
    pub id: String,
    /// Human-readable display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Equipment type. Use well-known constants from [`equipment_type`] module.
    pub equipment_type: String,
    pub pose: Pose,
    /// Free-form properties as JSON value.
    #[serde(default)]
    pub properties: serde_json::Value,
}

/// A fixed reference point for robots or equipment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub id: String,
    /// Human-readable display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub pose: Pose,
    /// Workspace polygon around the anchor (optional).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<Polygon>,
}

/// A node in the route graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteNode {
    pub id: String,
    /// Human-readable display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub position: Pose,
    /// Node constraints as free-form strings (e.g. "charging-only").
    /// Consider using [`node_constraint`] constants for well-known values.
    #[serde(default)]
    pub constraints: Vec<String>,
}

/// Direction of travel on a route link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Forward,
    Backward,
    Bidirectional,
}

/// A directed or bidirectional link between two route nodes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteLink {
    pub id: String,
    pub from: String,
    pub to: String,
    pub direction: Direction,
    /// Maximum speed on this link (m/s). Must be ≥ 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_limit: Option<f64>,
    /// Traversal cost (distance by default, overridable). Must be ≥ 0.
    /// Negative costs may produce incorrect A* results.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
}

/// Well-known node constraint constants.
pub mod node_constraint {
    pub const CHARGING_ONLY: &str = "charging-only";
    pub const BIDIRECTIONAL: &str = "bidirectional";
    pub const NO_STOP: &str = "no-stop";
}

/// Well-known equipment type constants.
pub mod equipment_type {
    pub const CHARGER: &str = "charger";
    pub const DOOR: &str = "door";
    pub const ELEVATOR: &str = "elevator";
    pub const WORKSTATION: &str = "workstation";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Polygon, Pose};

    #[test]
    fn zone_serde_roundtrip() {
        let zone = Zone {
            id: "zone-1".into(),
            label: None,
            polygon: Polygon::new(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
            tags: vec![ZoneTaxonomy::Semantic, ZoneTaxonomy::Safety],
            rules_ref: Some("speed-limit-5".into()),
            work_instruction_ref: None,
        };
        let json = serde_json::to_string(&zone).unwrap();
        let parsed: Zone = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "zone-1");
        assert_eq!(parsed.tags.len(), 2);
        assert_eq!(parsed.rules_ref.as_deref(), Some("speed-limit-5"));
        assert!(parsed.work_instruction_ref.is_none());
    }

    #[test]
    fn zone_optional_fields_omitted() {
        let json = r#"{"id":"z","polygon":{"vertices":[[0,0],[1,0],[1,1]]},"tags":[]}"#;
        let zone: Zone = serde_json::from_str(json).unwrap();
        assert!(zone.rules_ref.is_none());
        assert!(zone.work_instruction_ref.is_none());
    }

    #[test]
    fn equipment_serde_roundtrip() {
        let eq = Equipment {
            id: "charger-1".into(),
            label: None,
            equipment_type: "charger".into(),
            pose: Pose::new(10.0, 20.0, 1.57),
            properties: serde_json::json!({"power_kw": 7.5}),
        };
        let json = serde_json::to_string(&eq).unwrap();
        let parsed: Equipment = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "charger-1");
        assert_eq!(parsed.properties["power_kw"], 7.5);
    }

    #[test]
    fn equipment_default_properties() {
        let json = r#"{"id":"e","equipment_type":"door","pose":{"x":0,"y":0,"theta":0}}"#;
        let eq: Equipment = serde_json::from_str(json).unwrap();
        assert!(eq.properties.is_null());
    }

    #[test]
    fn anchor_serde_roundtrip() {
        let anchor = Anchor {
            id: "a-1".into(),
            label: None,
            pose: Pose::new(5.0, 5.0, 0.0),
            workspace: Some(Polygon::new(vec![
                [4.0, 4.0],
                [6.0, 4.0],
                [6.0, 6.0],
                [4.0, 6.0],
            ])),
        };
        let json = serde_json::to_string(&anchor).unwrap();
        let parsed: Anchor = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "a-1");
        assert!(parsed.workspace.is_some());
    }

    #[test]
    fn route_node_serde_roundtrip() {
        let node = RouteNode {
            id: "N1".into(),
            label: None,
            position: Pose::new(1.0, 2.0, 0.0),
            constraints: vec!["charging-only".into()],
        };
        let json = serde_json::to_string(&node).unwrap();
        let parsed: RouteNode = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.constraints, vec!["charging-only"]);
    }

    #[test]
    fn route_link_serde_with_optionals() {
        let link = RouteLink {
            id: "L1".into(),
            from: "N1".into(),
            to: "N2".into(),
            direction: Direction::Forward,
            speed_limit: Some(2.5),
            cost: Some(10.0),
        };
        let json = serde_json::to_string(&link).unwrap();
        assert!(json.contains("speed_limit"));
        assert!(json.contains("cost"));
        let parsed: RouteLink = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.speed_limit, Some(2.5));
        assert_eq!(parsed.cost, Some(10.0));
    }

    #[test]
    fn direction_all_variants() {
        for (dir, expected) in [
            (Direction::Forward, "\"Forward\""),
            (Direction::Backward, "\"Backward\""),
            (Direction::Bidirectional, "\"Bidirectional\""),
        ] {
            let json = serde_json::to_string(&dir).unwrap();
            assert_eq!(json, expected);
            let parsed: Direction = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, dir);
        }
    }
}

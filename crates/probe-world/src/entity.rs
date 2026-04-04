use serde::{Deserialize, Serialize};

use crate::types::{Polygon, Pose, ZoneTaxonomy};

/// A classified region in the world model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Zone {
    pub id: String,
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
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Equipment {
    pub id: String,
    /// Equipment type (e.g. "charger", "door", "elevator", "workstation").
    pub equipment_type: String,
    pub pose: Pose,
    /// Free-form properties as JSON value.
    #[serde(default)]
    pub properties: serde_json::Value,
}

/// A fixed reference point for robots or equipment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Anchor {
    pub id: String,
    pub pose: Pose,
    /// Workspace polygon around the anchor (optional).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<Polygon>,
}

/// A node in the route graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteNode {
    pub id: String,
    pub position: Pose,
    /// Node constraints (e.g. "charging only", "bidirectional").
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
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteLink {
    pub id: String,
    pub from: String,
    pub to: String,
    pub direction: Direction,
    /// Maximum speed on this link (m/s).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_limit: Option<f64>,
    /// Traversal cost (distance by default, overridable).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
}

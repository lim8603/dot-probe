use serde::{Deserialize, Serialize};

use crate::entity::{Anchor, Equipment, Zone};
use crate::error::WorldError;
use crate::layer::{GeometryLayer, NavigationLayer, OperationalLayer, SemanticLayer};
use crate::route_graph::{PathResult, RouteGraph};
use crate::types::ZoneTaxonomy;

/// Root aggregate — the single source of truth for the world.
///
/// Combines the four IR layers and provides query APIs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorldModel {
    #[serde(default)]
    pub geometry: GeometryLayer,
    #[serde(default)]
    pub semantic: SemanticLayer,
    #[serde(default)]
    pub operational: OperationalLayer,
    #[serde(default)]
    pub navigation: NavigationLayer,

    /// Built at load time, not serialized.
    /// Use `from_json()` to load — direct `serde_json::from_str` will leave
    /// this as `None`, causing `shortest_path()` to return an error.
    #[serde(skip)]
    route_graph: Option<RouteGraph>,
}

impl WorldModel {
    /// Deserialize from `world.ir.json` and build internal indices.
    ///
    /// # Errors
    ///
    /// Returns `WorldError::Json` on parse failure, or a validation error.
    pub fn from_json(json: &str) -> Result<Self, WorldError> {
        let mut model: Self = serde_json::from_str(json)?;
        model.build_route_graph();
        model.validate()?;
        Ok(model)
    }

    /// Validate domain invariants.
    ///
    /// # Errors
    ///
    /// Returns errors for duplicate IDs or self-intersecting zone polygons.
    pub fn validate(&self) -> Result<(), WorldError> {
        self.check_unique_zone_ids()?;
        self.check_unique_equipment_ids()?;
        self.check_unique_anchor_ids()?;
        self.check_unique_route_node_ids()?;
        self.check_route_link_references()?;
        self.check_zone_polygons()?;
        self.check_geometry_polygons()?;
        Ok(())
    }

    /// Build (or rebuild) the route graph from the navigation layer.
    pub fn build_route_graph(&mut self) {
        self.route_graph = Some(RouteGraph::from_nodes_and_links(
            self.navigation.route_nodes.clone(),
            &self.navigation.route_links,
        ));
    }

    // ── Zone Queries ────────────────────────────────────────────────

    /// Find zone by ID.
    #[must_use]
    pub fn zone_by_id(&self, id: &str) -> Option<&Zone> {
        self.semantic.zones.iter().find(|z| z.id == id)
    }

    /// Find all zones matching a taxonomy tag.
    #[must_use]
    pub fn zones_by_taxonomy(&self, taxonomy: &ZoneTaxonomy) -> Vec<&Zone> {
        self.semantic
            .zones
            .iter()
            .filter(|z| z.tags.contains(taxonomy))
            .collect()
    }

    /// Find the first zone containing a 2D point.
    #[must_use]
    pub fn zone_at_point(&self, x: f64, y: f64) -> Option<&Zone> {
        self.semantic
            .zones
            .iter()
            .find(|z| z.polygon.contains_point(x, y))
    }

    /// Find all zones containing a 2D point (zones may overlap).
    #[must_use]
    pub fn zones_at_point(&self, x: f64, y: f64) -> Vec<&Zone> {
        self.semantic
            .zones
            .iter()
            .filter(|z| z.polygon.contains_point(x, y))
            .collect()
    }

    // ── Equipment Queries ───────────────────────────────────────────

    /// Find equipment by ID.
    #[must_use]
    pub fn equipment_by_id(&self, id: &str) -> Option<&Equipment> {
        self.semantic.equipments.iter().find(|e| e.id == id)
    }

    /// Find all equipment of a given type.
    #[must_use]
    pub fn equipments_by_type(&self, equipment_type: &str) -> Vec<&Equipment> {
        self.semantic
            .equipments
            .iter()
            .filter(|e| e.equipment_type == equipment_type)
            .collect()
    }

    // ── Anchor Queries ──────────────────────────────────────────────

    /// Find anchor by ID.
    #[must_use]
    pub fn anchor_by_id(&self, id: &str) -> Option<&Anchor> {
        self.semantic.anchors.iter().find(|a| a.id == id)
    }

    // ── Route Queries ───────────────────────────────────────────────

    /// A* shortest path between two route nodes.
    ///
    /// # Errors
    ///
    /// Returns `RouteNodeNotFound` or `NoPath`.
    pub fn shortest_path(&self, start: &str, goal: &str) -> Result<PathResult, WorldError> {
        self.route_graph
            .as_ref()
            .ok_or_else(|| WorldError::InvalidWorldPack("route graph not built".into()))?
            .shortest_path(start, goal)
    }

    /// Access the route graph directly.
    #[must_use]
    pub fn route_graph(&self) -> Option<&RouteGraph> {
        self.route_graph.as_ref()
    }

    // ── Geometry Queries ────────────────────────────────────────────

    /// Check if a 2D point is within any walkable area.
    #[must_use]
    pub fn is_walkable(&self, x: f64, y: f64) -> bool {
        self.geometry
            .walkable_areas
            .iter()
            .any(|wa| wa.polygon.contains_point(x, y))
    }

    /// Check if a 2D point collides with any obstacle.
    #[must_use]
    pub fn is_obstacle(&self, x: f64, y: f64) -> bool {
        self.geometry
            .obstacles
            .iter()
            .any(|obs| obs.polygon.contains_point(x, y))
    }

    // ── Invariant Checks ────────────────────────────────────────────

    fn check_unique_zone_ids(&self) -> Result<(), WorldError> {
        let mut seen = std::collections::HashSet::new();
        for zone in &self.semantic.zones {
            if !seen.insert(&zone.id) {
                return Err(WorldError::DuplicateZoneId(zone.id.clone()));
            }
        }
        Ok(())
    }

    fn check_unique_equipment_ids(&self) -> Result<(), WorldError> {
        let mut seen = std::collections::HashSet::new();
        for eq in &self.semantic.equipments {
            if !seen.insert(&eq.id) {
                return Err(WorldError::DuplicateEquipmentId(eq.id.clone()));
            }
        }
        Ok(())
    }

    fn check_zone_polygons(&self) -> Result<(), WorldError> {
        for zone in &self.semantic.zones {
            if zone.polygon.is_self_intersecting() {
                return Err(WorldError::SelfIntersectingPolygon(zone.id.clone()));
            }
        }
        Ok(())
    }

    fn check_unique_anchor_ids(&self) -> Result<(), WorldError> {
        let mut seen = std::collections::HashSet::new();
        for anchor in &self.semantic.anchors {
            if !seen.insert(&anchor.id) {
                return Err(WorldError::DuplicateAnchorId(anchor.id.clone()));
            }
        }
        Ok(())
    }

    fn check_unique_route_node_ids(&self) -> Result<(), WorldError> {
        let mut seen = std::collections::HashSet::new();
        for node in &self.navigation.route_nodes {
            if !seen.insert(&node.id) {
                return Err(WorldError::DuplicateRouteNodeId(node.id.clone()));
            }
        }
        Ok(())
    }

    fn check_route_link_references(&self) -> Result<(), WorldError> {
        let node_ids: std::collections::HashSet<&str> = self
            .navigation
            .route_nodes
            .iter()
            .map(|n| n.id.as_str())
            .collect();
        for link in &self.navigation.route_links {
            if !node_ids.contains(link.from.as_str()) {
                return Err(WorldError::RouteNodeNotFound(link.from.clone()));
            }
            if !node_ids.contains(link.to.as_str()) {
                return Err(WorldError::RouteNodeNotFound(link.to.clone()));
            }
        }
        Ok(())
    }

    fn check_geometry_polygons(&self) -> Result<(), WorldError> {
        for s in &self.geometry.structures {
            if s.polygon.is_self_intersecting() {
                return Err(WorldError::SelfIntersectingPolygon(s.id.clone()));
            }
        }
        for obs in &self.geometry.obstacles {
            if obs.polygon.is_self_intersecting() {
                return Err(WorldError::SelfIntersectingPolygon(obs.id.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ir_json() -> &'static str {
        r#"{
            "geometry": {
                "structures": [],
                "obstacles": [],
                "walkable_areas": [{
                    "id": "wa-1",
                    "polygon": { "vertices": [[0,0],[100,0],[100,100],[0,100]] }
                }]
            },
            "semantic": {
                "zones": [{
                    "id": "zone-loading",
                    "polygon": { "vertices": [[0,0],[50,0],[50,50],[0,50]] },
                    "tags": ["Semantic"],
                    "rules_ref": null,
                    "work_instruction_ref": null
                }],
                "equipments": [{
                    "id": "charger-1",
                    "equipment_type": "charger",
                    "pose": { "x": 10.0, "y": 10.0, "theta": 0.0 },
                    "properties": {}
                }],
                "anchors": []
            },
            "operational": {
                "state_variables": {},
                "initial_state": {},
                "reservations": []
            },
            "navigation": {
                "route_nodes": [
                    { "id": "N1", "position": { "x": 10.0, "y": 10.0, "theta": 0.0 }, "constraints": [] },
                    { "id": "N2", "position": { "x": 50.0, "y": 10.0, "theta": 0.0 }, "constraints": [] },
                    { "id": "N3", "position": { "x": 50.0, "y": 50.0, "theta": 0.0 }, "constraints": [] }
                ],
                "route_links": [
                    { "id": "L1", "from": "N1", "to": "N2", "direction": "Bidirectional" },
                    { "id": "L2", "from": "N2", "to": "N3", "direction": "Bidirectional" }
                ]
            }
        }"#
    }

    #[test]
    fn load_from_json() {
        let model = WorldModel::from_json(sample_ir_json()).unwrap();
        assert_eq!(model.semantic.zones.len(), 1);
        assert_eq!(model.semantic.equipments.len(), 1);
        assert!(model.route_graph().is_some());
        assert_eq!(model.route_graph().unwrap().node_count(), 3);
    }

    #[test]
    fn zone_query() {
        let model = WorldModel::from_json(sample_ir_json()).unwrap();
        assert!(model.zone_by_id("zone-loading").is_some());
        assert!(model.zone_by_id("nonexistent").is_none());
        assert!(model.zone_at_point(25.0, 25.0).is_some());
        assert!(model.zone_at_point(75.0, 75.0).is_none());
    }

    #[test]
    fn equipment_query() {
        let model = WorldModel::from_json(sample_ir_json()).unwrap();
        assert!(model.equipment_by_id("charger-1").is_some());
        assert_eq!(model.equipments_by_type("charger").len(), 1);
    }

    #[test]
    fn walkable_and_obstacle() {
        let model = WorldModel::from_json(sample_ir_json()).unwrap();
        assert!(model.is_walkable(50.0, 50.0));
        assert!(!model.is_walkable(150.0, 150.0));
        assert!(!model.is_obstacle(50.0, 50.0)); // No obstacles defined.
    }

    #[test]
    fn shortest_path() {
        let model = WorldModel::from_json(sample_ir_json()).unwrap();
        let path = model.shortest_path("N1", "N3").unwrap();
        assert_eq!(path.node_ids, vec!["N1", "N2", "N3"]);
    }

    #[test]
    fn duplicate_equipment_id_rejected() {
        let json = r#"{
            "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
            "semantic": {
                "zones": [],
                "equipments": [
                    { "id": "eq1", "equipment_type": "charger", "pose": {"x":0,"y":0,"theta":0} },
                    { "id": "eq1", "equipment_type": "door", "pose": {"x":1,"y":1,"theta":0} }
                ],
                "anchors": []
            },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        let result = WorldModel::from_json(json);
        assert!(result.is_err());
    }

    #[test]
    fn equipments_by_type_empty_result() {
        let model = WorldModel::from_json(sample_ir_json()).unwrap();
        assert!(model.equipments_by_type("nonexistent").is_empty());
    }

    #[test]
    fn shortest_path_without_route_graph() {
        // Build a model but clear the route graph via a fresh deserialize
        // that skips the graph field.
        let json = r#"{
            "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
            "semantic": { "zones": [], "equipments": [], "anchors": [] },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        // from_json builds a graph, but it's empty — pathfinding still returns an error.
        let model = WorldModel::from_json(json).unwrap();
        assert!(model.shortest_path("N1", "N2").is_err());
    }

    #[test]
    fn anchor_query() {
        let model = WorldModel::from_json(sample_ir_json()).unwrap();
        assert!(model.anchor_by_id("nonexistent").is_none());
    }

    #[test]
    fn self_intersecting_zone_rejected() {
        let json = r#"{
            "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
            "semantic": {
                "zones": [{
                    "id": "z1",
                    "polygon": { "vertices": [[0,0],[1,1],[1,0],[0,1]] },
                    "tags": []
                }],
                "equipments": [],
                "anchors": []
            },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        let result = WorldModel::from_json(json);
        assert!(result.is_err());
    }

    #[test]
    fn duplicate_zone_id_rejected() {
        let json = r#"{
            "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
            "semantic": {
                "zones": [
                    { "id": "z1", "polygon": { "vertices": [[0,0],[1,0],[1,1]] }, "tags": [] },
                    { "id": "z1", "polygon": { "vertices": [[2,2],[3,2],[3,3]] }, "tags": [] }
                ],
                "equipments": [],
                "anchors": []
            },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        let result = WorldModel::from_json(json);
        assert!(result.is_err());
    }
}

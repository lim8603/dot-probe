use serde::{Deserialize, Serialize};

use crate::entity::{Equipment, Port, Zone};
use crate::error::WorldError;
use crate::layer::{GeometryLayer, NavigationLayer, OperationalLayer, SemanticLayer};
use crate::protocol::PinnedProtocol;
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
    /// The protocol versions the ports run, pinned at promotion. Absent from a
    /// pack without protocols, so such a pack keeps its hash; a Fleet that
    /// predates the field ignores it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protocols: Vec<PinnedProtocol>,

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
        self.check_unique_port_ids()?;
        self.check_unique_route_node_ids()?;
        self.check_route_link_references()?;
        self.check_route_motion()?;
        self.check_port_node_references()?;
        self.check_zone_polygons()?;
        self.check_geometry_polygons()?;
        Ok(())
    }

    /// Build (or rebuild) the route graph from the navigation layer.
    pub fn build_route_graph(&mut self) {
        self.route_graph = Some(
            RouteGraph::from_nodes_and_links(
                self.navigation.route_nodes.clone(),
                &self.navigation.route_links,
            )
            .with_node_arrival_radius(self.navigation.node_arrival_radius),
        );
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

    // ── Port Queries ────────────────────────────────────────────────

    /// Find port by ID.
    #[must_use]
    pub fn port_by_id(&self, id: &str) -> Option<&Port> {
        self.semantic.ports.iter().find(|p| p.id == id)
    }

    /// The pinned protocol a port's `direct_comm` names, by protocol id.
    #[must_use]
    pub fn protocol(&self, id: &str) -> Option<&PinnedProtocol> {
        self.protocols.iter().find(|p| p.id == id)
    }

    /// The route node a robot stands on to work `id`, if `id` names a port.
    ///
    /// This is what lets an order name a port as its destination: routing is
    /// still node to node, and the port only says which node that is.
    #[must_use]
    pub fn port_node(&self, id: &str) -> Option<&str> {
        self.port_by_id(id).map(|p| p.node_id.as_str())
    }

    /// Every port on `node_id`, low level first, `None` levels last.
    ///
    /// Ports stacked on one node are the reason the map draws a count on the
    /// node rather than each port at its own coordinate — a rack's levels
    /// share `(x, y)`, so drawing them apart would put them where they are not.
    #[must_use]
    pub fn ports_on_node(&self, node_id: &str) -> Vec<&Port> {
        let mut found: Vec<&Port> = self
            .semantic
            .ports
            .iter()
            .filter(|p| p.node_id == node_id)
            .collect();
        found.sort_by_key(|p| (p.level.is_none(), p.level.unwrap_or_default()));
        found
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

    fn check_unique_port_ids(&self) -> Result<(), WorldError> {
        let mut seen = std::collections::HashSet::new();
        for port in &self.semantic.ports {
            if !seen.insert(&port.id) {
                return Err(WorldError::DuplicatePortId(port.id.clone()));
            }
        }
        Ok(())
    }

    /// Every port's contact node must exist.
    ///
    /// A port pointing at a node this world does not have is a destination
    /// nothing can reach, and the failure would otherwise surface as a routing
    /// rejection at order time, far from the layout that caused it.
    fn check_port_node_references(&self) -> Result<(), WorldError> {
        let node_ids: std::collections::HashSet<&str> = self
            .navigation
            .route_nodes
            .iter()
            .map(|n| n.id.as_str())
            .collect();
        for port in &self.semantic.ports {
            if !node_ids.contains(port.node_id.as_str()) {
                return Err(WorldError::PortNodeNotFound {
                    port: port.id.clone(),
                    node: port.node_id.clone(),
                });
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

    /// Every arrival radius is a positive number of metres and every drive
    /// orientation a finite number of radians: a robot reads both straight from
    /// the layout bundle, with nothing in between to catch a bad one.
    fn check_route_motion(&self) -> Result<(), WorldError> {
        let positive = |r: f64| r.is_finite() && r > 0.0;
        if let Some(r) = self.navigation.node_arrival_radius
            && !positive(r)
        {
            return Err(WorldError::InvalidRouteMotion(format!(
                "node arrival radius {r}"
            )));
        }
        for node in &self.navigation.route_nodes {
            if let Some(r) = node.arrival_radius
                && !positive(r)
            {
                return Err(WorldError::InvalidRouteMotion(format!(
                    "node {} arrival radius {r}",
                    node.id
                )));
            }
        }
        for link in &self.navigation.route_links {
            if let Some(drive) = link.drive
                && !drive.orientation.is_finite()
            {
                return Err(WorldError::InvalidRouteMotion(format!(
                    "link {} orientation {}",
                    link.id, drive.orientation
                )));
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
                    "tags": ["work"],
                    "rules_ref": null,
                    "work_instruction_ref": null
                }],
                "equipments": [{
                    "id": "charger-1",
                    "equipment_type": "charger",
                    "pose": { "x": 10.0, "y": 10.0, "theta": 0.0 },
                    "properties": {}
                }],
                "ports": []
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
                    { "id": "L1", "from": "N1", "to": "N2" },
                    { "id": "L2", "from": "N2", "to": "N3" }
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
                "ports": []
            },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        let result = WorldModel::from_json(json);
        assert!(result.is_err());
    }

    /// The network's arrival radius reaches the route graph, and a radius or
    /// an orientation a robot could not drive by is refused on load.
    #[test]
    fn route_motion_loads_into_the_graph_and_bad_values_are_refused() {
        let with = |edit: &dyn Fn(&mut serde_json::Value)| {
            let mut v: serde_json::Value = serde_json::from_str(sample_ir_json()).unwrap();
            edit(&mut v);
            WorldModel::from_json(&v.to_string())
        };

        let model = with(&|v| {
            v["navigation"]["node_arrival_radius"] = serde_json::json!(0.3);
            v["navigation"]["route_nodes"][1]["arrival_radius"] = serde_json::json!(0.05);
            v["navigation"]["route_links"][0]["drive"] =
                serde_json::json!({ "orientation": std::f64::consts::PI, "precise": true });
        })
        .unwrap();
        let graph = model.route_graph().unwrap();
        assert!((graph.node_arrival_radius() - 0.3).abs() < f64::EPSILON);
        let drive = model.navigation.route_links[0].drive.unwrap();
        assert!(drive.precise && drive.rotation_allowed);

        let refused: [&dyn Fn(&mut serde_json::Value); 2] = [
            &|v| v["navigation"]["node_arrival_radius"] = serde_json::json!(0.0),
            &|v| v["navigation"]["route_nodes"][0]["arrival_radius"] = serde_json::json!(-1.0),
        ];
        for edit in refused {
            assert!(matches!(with(edit), Err(WorldError::InvalidRouteMotion(_))));
        }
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
            "semantic": { "zones": [], "equipments": [], "ports": [] },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        // from_json builds a graph, but it's empty — pathfinding still returns an error.
        let model = WorldModel::from_json(json).unwrap();
        assert!(model.shortest_path("N1", "N2").is_err());
    }

    #[test]
    fn port_query() {
        let model = WorldModel::from_json(sample_ir_json()).unwrap();
        assert!(model.port_by_id("nonexistent").is_none());
    }

    /// The stacked rack: two ports, one node, level orders them.
    fn stacked_rack_json() -> &'static str {
        r#"{
            "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
            "semantic": {
                "zones": [], "equipments": [],
                "ports": [
                    { "id": "P-100-2F", "node_id": "N-100", "level": 2 },
                    { "id": "P-100-1F", "node_id": "N-100", "level": 1 }
                ]
            },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": {
                "route_nodes": [
                    { "id": "N-100", "position": {"x":1,"y":1,"theta":0} }
                ],
                "route_links": []
            }
        }"#
    }

    #[test]
    fn ports_share_a_node_and_sort_by_level() {
        let model = WorldModel::from_json(stacked_rack_json()).unwrap();
        let stack = model.ports_on_node("N-100");
        assert_eq!(
            stack.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["P-100-1F", "P-100-2F"],
            "levels order the stack low to high, whatever order the file lists"
        );
    }

    #[test]
    fn port_resolves_to_its_node() {
        let model = WorldModel::from_json(stacked_rack_json()).unwrap();
        assert_eq!(model.port_node("P-100-2F"), Some("N-100"));
        assert_eq!(
            model.port_node("N-100"),
            None,
            "a node is not a port — the caller falls back to routing by node id"
        );
    }

    #[test]
    fn port_naming_a_missing_node_is_rejected() {
        let json = r#"{
            "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
            "semantic": {
                "zones": [], "equipments": [],
                "ports": [ { "id": "P-1", "node_id": "N-GONE" } ]
            },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        let err = WorldModel::from_json(json).unwrap_err();
        assert!(
            matches!(err, WorldError::PortNodeNotFound { ref port, ref node }
                if port == "P-1" && node == "N-GONE"),
            "got {err}"
        );
    }

    /// Negative control for the check above: the same world with the node
    /// present must load, or the test would pass for the wrong reason.
    #[test]
    fn port_naming_a_present_node_is_accepted() {
        assert!(WorldModel::from_json(stacked_rack_json()).is_ok());
    }

    /// A world written with the retired name `anchors` is refused by that name,
    /// not loaded as a map without ports.
    #[test]
    fn retired_anchors_name_is_refused_rather_than_vanishing() {
        let json = r#"{
            "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
            "semantic": {
                "zones": [], "equipments": [],
                "anchors": [ { "id": "a-1", "pose": {"x":0,"y":0,"theta":0} } ]
            },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        let err = WorldModel::from_json(json).unwrap_err();
        assert!(
            matches!(err, WorldError::Json(_)) && err.to_string().contains("anchors"),
            "the retired name must be named in the error; got {err}"
        );
    }

    /// The retired name is refused whatever it holds: a world that writes
    /// `"anchors": null` has not dropped it either.
    #[test]
    fn retired_anchors_name_is_refused_even_when_null() {
        let json = r#"{
            "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
            "semantic": { "zones": [], "equipments": [], "anchors": null },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        let err = WorldModel::from_json(json).unwrap_err();
        assert!(err.to_string().contains("anchors"), "{err}");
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
                "ports": []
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
                "ports": []
            },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        }"#;
        let result = WorldModel::from_json(json);
        assert!(result.is_err());
    }
}

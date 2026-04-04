//! WASM bindings for `probe-world`.
//!
//! Activated by the `wasm` feature flag. Exposes `WorldModel` query APIs
//! to JavaScript via `wasm-bindgen` + `serde-wasm-bindgen`.

// JS-facing FFI layer — pedantic Rust-doc and #[must_use] rules don't apply.
#![allow(
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::redundant_closure_for_method_calls
)]

use wasm_bindgen::prelude::*;

use crate::world_model::WorldModel;
use crate::world_pack::WorldPack;

/// JS-facing wrapper around [`WorldModel`].
#[wasm_bindgen]
pub struct WasmWorldModel {
    inner: WorldModel,
}

#[wasm_bindgen]
impl WasmWorldModel {
    /// Parse a `world.ir.json` string and build internal indices.
    #[wasm_bindgen(constructor)]
    pub fn new(json: &str) -> Result<WasmWorldModel, JsError> {
        let model = WorldModel::from_json(json).map_err(|e| JsError::new(&e.to_string()))?;
        Ok(Self { inner: model })
    }

    /// Serialize the full model back to JSON.
    #[wasm_bindgen(js_name = "toJson")]
    pub fn to_json(&self) -> Result<String, JsError> {
        serde_json::to_string(&self.inner).map_err(|e| JsError::new(&e.to_string()))
    }

    // ── Zone Queries ────────────────────────────────────────────────

    /// Find a zone by ID. Returns the zone as a JS object, or `undefined`.
    #[wasm_bindgen(js_name = "zoneById")]
    pub fn zone_by_id(&self, id: &str) -> Result<JsValue, JsError> {
        match self.inner.zone_by_id(id) {
            Some(z) => serde_wasm_bindgen::to_value(z).map_err(|e| JsError::new(&e.to_string())),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// Find the zone containing a 2D point.
    #[wasm_bindgen(js_name = "zoneAtPoint")]
    pub fn zone_at_point(&self, x: f64, y: f64) -> Result<JsValue, JsError> {
        match self.inner.zone_at_point(x, y) {
            Some(z) => serde_wasm_bindgen::to_value(z).map_err(|e| JsError::new(&e.to_string())),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    // ── Equipment Queries ───────────────────────────────────────────

    /// Find equipment by ID.
    #[wasm_bindgen(js_name = "equipmentById")]
    pub fn equipment_by_id(&self, id: &str) -> Result<JsValue, JsError> {
        match self.inner.equipment_by_id(id) {
            Some(e) => serde_wasm_bindgen::to_value(e).map_err(|e| JsError::new(&e.to_string())),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// Find all equipment of a given type.
    #[wasm_bindgen(js_name = "equipmentsByType")]
    pub fn equipments_by_type(&self, equipment_type: &str) -> Result<JsValue, JsError> {
        let items = self.inner.equipments_by_type(equipment_type);
        serde_wasm_bindgen::to_value(&items).map_err(|e| JsError::new(&e.to_string()))
    }

    // ── Route Queries ───────────────────────────────────────────────

    /// A* shortest path. Returns `{ nodeIds, linkIds, totalCost }`.
    #[wasm_bindgen(js_name = "shortestPath")]
    pub fn shortest_path(&self, start: &str, goal: &str) -> Result<JsValue, JsError> {
        let result = self
            .inner
            .shortest_path(start, goal)
            .map_err(|e| JsError::new(&e.to_string()))?;
        let js_obj = js_sys::Object::new();
        js_sys::Reflect::set(
            &js_obj,
            &"nodeIds".into(),
            &serde_wasm_bindgen::to_value(&result.node_ids)
                .map_err(|e| JsError::new(&e.to_string()))?,
        )
        .map_err(|e| JsError::new(&format!("{e:?}")))?;
        js_sys::Reflect::set(
            &js_obj,
            &"linkIds".into(),
            &serde_wasm_bindgen::to_value(&result.link_ids)
                .map_err(|e| JsError::new(&e.to_string()))?,
        )
        .map_err(|e| JsError::new(&format!("{e:?}")))?;
        js_sys::Reflect::set(&js_obj, &"totalCost".into(), &JsValue::from_f64(result.total_cost))
            .map_err(|e| JsError::new(&format!("{e:?}")))?;
        Ok(js_obj.into())
    }

    /// Number of route nodes in the graph.
    #[wasm_bindgen(js_name = "routeNodeCount")]
    pub fn route_node_count(&self) -> usize {
        self.inner
            .route_graph()
            .map_or(0, RouteGraph::node_count)
    }

    // ── Geometry Queries ────────────────────────────────────────────

    /// Check if a point is within any walkable area.
    #[wasm_bindgen(js_name = "isWalkable")]
    pub fn is_walkable(&self, x: f64, y: f64) -> bool {
        self.inner.is_walkable(x, y)
    }

    /// Check if a point collides with any obstacle.
    #[wasm_bindgen(js_name = "isObstacle")]
    pub fn is_obstacle(&self, x: f64, y: f64) -> bool {
        self.inner.is_obstacle(x, y)
    }
}

use crate::route_graph::RouteGraph;

/// JS-facing wrapper around [`WorldPack`].
#[wasm_bindgen]
pub struct WasmWorldPack {
    inner: WorldPack,
}

#[wasm_bindgen]
impl WasmWorldPack {
    /// Parse a world pack JSON string.
    #[wasm_bindgen(constructor)]
    pub fn new(json: &str) -> Result<WasmWorldPack, JsError> {
        let pack: WorldPack =
            serde_json::from_str(json).map_err(|e| JsError::new(&e.to_string()))?;
        Ok(Self { inner: pack })
    }

    /// Compute the SHA-256 hash.
    #[wasm_bindgen(js_name = "computeHash")]
    pub fn compute_hash(&self) -> String {
        self.inner.compute_hash().0
    }

    /// Load the embedded world model.
    #[wasm_bindgen(js_name = "loadWorldModel")]
    pub fn load_world_model(&self) -> Result<WasmWorldModel, JsError> {
        let model = self
            .inner
            .load_world_model()
            .map_err(|e| JsError::new(&e.to_string()))?;
        Ok(WasmWorldModel { inner: model })
    }

    /// Get the manifest as a JS object.
    #[wasm_bindgen(getter)]
    pub fn manifest(&self) -> Result<JsValue, JsError> {
        serde_wasm_bindgen::to_value(&self.inner.manifest)
            .map_err(|e| JsError::new(&e.to_string()))
    }
}

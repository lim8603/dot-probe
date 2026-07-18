//! Baseline-data entities (`data_model.md` §2) — one module per table, each
//! exposing a `routes()` Router with list/get/create/update/delete handlers.

pub mod audit;
pub mod equipment_types;
pub mod equipments;
pub mod job_templates;
pub mod maps;
pub mod organizations;
pub mod overlays;
pub mod payload_instances;
pub mod payloads;
pub mod promotion_gates;
pub mod robot_instances;
pub mod robot_models;
pub mod solutions;
pub mod sw_packages;
pub mod users;
pub mod work_instruction_packs;
pub mod world_packs;

/// Default JSON value `[]` for optional JSONB array columns.
pub(crate) fn empty_array() -> serde_json::Value {
    serde_json::json!([])
}

/// Default JSON value `{}` for optional JSONB object columns.
pub(crate) fn empty_object() -> serde_json::Value {
    serde_json::json!({})
}

/// Default solution environment profile (`data_model.md` §2.12).
pub(crate) fn default_profile() -> String {
    "SIMULATION".to_owned()
}

/// Allowed `environment_profile` values (`data_model.md` §2.12).
pub(crate) fn valid_profile(profile: &str) -> bool {
    matches!(profile, "SIMULATION" | "SHADOW" | "CANARY" | "LIVE")
}

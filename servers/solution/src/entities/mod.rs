//! Baseline-data entities (`data_model.md` §2) — one module per table, each
//! exposing a `routes()` Router with list/get/create/update/delete handlers.

pub mod agent_discovery;
pub mod audit;
pub mod batch;
pub mod capabilities;
pub mod equipment_kinds;
pub mod equipment_types;
pub mod equipments;
pub mod gate_catalog;
pub mod gate_checks;
pub mod gate_geometry;
pub mod job_templates;
pub mod map_versions;
pub mod maps;
pub mod organizations;
pub mod overlays;
pub mod payload_instances;
pub mod payloads;
pub mod promotion_gates;
pub mod protocols;
pub mod reference_sheet;
pub mod robot_instances;
pub mod robot_models;
pub mod settings;
pub mod simulation_jobs;
pub mod solution_overrides;
pub mod solutions;
pub mod sw_instances;
pub mod sw_operations;
pub mod sw_packages;
pub mod sw_releases;
pub mod users;
pub mod work_instruction_packs;
pub mod world_ir;
pub mod world_packs;

/// probe-world `Pose` shape check — `{ x, y, theta }` with numeric members.
/// Shared by the overlay structure validation (node position, port/equipment
/// pose) and `robot_instances.seed_pose` so the accepted shape cannot drift
/// between the two write paths (#101 Sage 이월 ④). `path` prefixes the error
/// (e.g. `zones[3].pose.x must be a number`).
pub(crate) fn validate_pose_value(
    value: &serde_json::Value,
    path: &str,
) -> Result<(), crate::error::ApiError> {
    let pose = value
        .as_object()
        .ok_or_else(|| crate::error::ApiError::Validation(format!("{path} must be an object")))?;
    for field in ["x", "y", "theta"] {
        if !pose.get(field).is_some_and(serde_json::Value::is_number) {
            return Err(crate::error::ApiError::Validation(format!(
                "{path}.{field} must be a number"
            )));
        }
    }
    Ok(())
}

/// The record a unit keeps of its last type swap (ADR-069 — `type_swapped_from`
/// on `robot_instances` · `payload_instances` · `equipments`): the type it
/// pointed at before, when, and who. One record, overwritten by the next
/// swap — there is no undo, one swaps again.
pub(crate) fn type_swap_record(
    from_id: uuid::Uuid,
    from_name: &str,
    by: uuid::Uuid,
) -> serde_json::Value {
    serde_json::json!({
        "id": from_id,
        "name": from_name,
        "at": chrono::Utc::now(),
        "by": by,
    })
}

/// The refusal every swap shares: a unit on a real type does not go back to a
/// generic one (ADR-069 §4 — the way back to a simulation run is a clone).
pub(crate) fn refuse_real_to_generic(
    from_is_system: bool,
    to_is_system: bool,
    noun: &str,
) -> Result<(), crate::error::ApiError> {
    if to_is_system && !from_is_system {
        return Err(crate::error::ApiError::Conflict(format!(
            "a unit on a real {noun} is not swapped back to a generic one — clone it for a \
             simulation run instead (ADR-069)"
        )));
    }
    Ok(())
}

/// Parse and validate a `CellArray` (ADR-066) arriving as JSON — a robot
/// model's payload slots or an equipment type's port layout.
pub(crate) fn validate_cell_array(
    value: &serde_json::Value,
    field: &str,
) -> Result<probe_world::CellArray, crate::error::ApiError> {
    let array: probe_world::CellArray = serde_json::from_value(value.clone())
        .map_err(|err| crate::error::ApiError::Validation(format!("{field}: {err}")))?;
    array
        .validate()
        .map_err(|err| crate::error::ApiError::Validation(format!("{field}: {err}")))?;
    Ok(array)
}

/// The JSON of an empty `CellArray` — default for the two slot columns.
pub(crate) fn empty_cell_array() -> serde_json::Value {
    serde_json::to_value(probe_world::CellArray::none()).unwrap_or_default()
}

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

//! Master-data entities, one module per table or shared concern.
//!
//! A table module exposes a `routes()` router with its list, get, create, update and
//! delete handlers; the app mounts them under `/api/v1`. The helpers below are the
//! checks and defaults several tables must agree on.

pub mod agent_discovery;
pub mod audit;
pub mod batch;
pub mod capabilities;
pub mod drive_limits;
pub mod equipment_kinds;
pub mod equipment_types;
pub mod equipments;
pub mod fleet_pairs;
pub mod gate_catalog;
pub mod gate_checks;
pub mod gate_doors;
pub mod gate_geometry;
pub mod gate_node_pairs;
pub mod host_clocks;
pub mod job_templates;
pub mod map_versions;
pub mod maps;
pub mod organizations;
pub mod overlays;
pub mod payload_instances;
pub mod payload_tags;
pub mod payloads;
pub mod promotion_gates;
pub mod protocols;
pub mod reference_sheet;
pub mod robot_alarm_catalog;
pub mod robot_instances;
pub mod robot_models;
pub mod robot_settings;
pub mod settings;
pub mod signups;
pub mod simulation_jobs;
pub mod solution_overrides;
pub mod solutions;
pub mod sw_autostart;
pub mod sw_instances;
pub mod sw_operations;
pub mod sw_packages;
pub mod sw_releases;
pub mod sw_update_signals;
pub mod users;
pub mod work_instruction_packs;
pub mod world_ir;
pub mod world_packs;

/// Checks the probe-world `Pose` shape: an object with numeric `x`, `y` and `theta`.
///
/// Every write path that stores a pose goes through this one check, so the accepted
/// shape cannot drift between them. `path` prefixes the error message, e.g.
/// `zones[3].pose.x must be a number`.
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

/// The record a unit keeps of its last type swap (`type_swapped_from`): the type it
/// pointed at before, when, and by whom. See ADR-069.
///
/// One record, overwritten by the next swap. There is no undo; going back is
/// another swap.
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
/// generic one. The way back to a simulation run is a clone. See ADR-069.
pub(crate) fn refuse_real_to_generic(
    from_is_system: bool,
    to_is_system: bool,
    code: &str,
    noun: &str,
) -> Result<(), crate::error::ApiError> {
    if to_is_system && !from_is_system {
        return Err(crate::error::ApiError::coded(
            axum::http::StatusCode::CONFLICT,
            code,
            [],
            format!(
                "a unit on a real {noun} is not swapped back to a generic one — clone it for a \
                 simulation run instead"
            ),
        ));
    }
    Ok(())
}

/// Parses and validates a `CellArray` arriving as JSON: a robot model's payload
/// slots or an equipment type's port layout. See ADR-066.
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

/// The JSON of an empty `CellArray`, the default for an omitted cell-array field.
pub(crate) fn empty_cell_array() -> serde_json::Value {
    serde_json::to_value(probe_world::CellArray::none()).unwrap_or_default()
}

/// Default JSON value `[]` for optional JSONB array columns.
pub(crate) fn empty_array() -> serde_json::Value {
    serde_json::json!([])
}

/// Default JSON value `{}` for optional JSONB object columns.
pub(crate) fn empty_object() -> serde_json::Value {
    serde_json::json!({})
}

/// Default solution environment profile.
pub(crate) fn default_profile() -> String {
    "SIMULATION".to_owned()
}

/// Allowed `environment_profile` values.
pub(crate) fn valid_profile(profile: &str) -> bool {
    matches!(profile, "SIMULATION" | "SHADOW" | "CANARY" | "LIVE")
}

//! Capability declaration validation, shared by robots and equipment
//! (ADR-038).
//!
//! Catalogue lives in `probe-fleet-interface` beside the `Capabilities` type
//! adapters report, so master data and allocation read one list — an
//! unvalidated typo becomes a robot that matches nothing and orders refused
//! with `NoCapableRobot` for a reason nobody can see.

use axum::routing::get;
use axum::{Json, Router};
use probe_fleet_interface::Capabilities;
use probe_fleet_interface::capability::{self, Subject};
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};

/// One catalogued capability, as the forms offer it (ADR-038).
#[derive(Debug, Serialize, ToSchema)]
pub struct CapabilityEntry {
    /// The contract string stored in master data.
    pub id: String,
    /// Whether a robot may declare it.
    pub robot: bool,
    /// Whether equipment may declare it.
    pub equipment: bool,
}

/// `GET /capabilities` — the catalogue the forms suggest from.
///
/// Served rather than hardcoded in the client: a second copy of the vocabulary
/// is the drift this catalogue exists to end.
pub fn routes() -> Router<AppState> {
    Router::new().route("/capabilities", get(list))
}

#[utoipa::path(
    get, path = "/capabilities", tag = "capabilities",
    responses((status = 200, body = [CapabilityEntry])),
)]
async fn list() -> Json<Vec<CapabilityEntry>> {
    Json(
        capability::CATALOGUE
            .iter()
            .map(|d| CapabilityEntry {
                id: d.id.to_owned(),
                robot: d.robot,
                equipment: d.equipment,
            })
            .collect(),
    )
}

/// Check a `capabilities` array against the catalogue for `subject`.
///
/// # Errors
/// [`ApiError::Validation`] if the value is not an array, if an entry is not a
/// string (the message names its position), or if a string entry is neither
/// catalogued for this subject nor marked as a vendor's own (`x-` prefix).
pub fn validate(value: &Value, subject: Subject) -> ApiResult<()> {
    let entries = value
        .as_array()
        .ok_or_else(|| ApiError::Validation("capabilities must be an array".to_owned()))?;

    for (index, entry) in entries.iter().enumerate() {
        let Some(id) = entry.as_str() else {
            return Err(ApiError::Validation(format!(
                "capabilities must be an array of strings (entry {index} is not a string)"
            )));
        };
        if capability::is_declarable(id, subject) {
            continue;
        }
        return Err(ApiError::Validation(known_or_vendor_message(id, subject)));
    }
    Ok(())
}

/// The same check for an optional override column; `None` passes.
///
/// # Errors
/// As [`validate`].
pub fn validate_optional(value: Option<&Value>, subject: Subject) -> ApiResult<()> {
    match value {
        Some(v) => validate(v, subject),
        None => Ok(()),
    }
}

/// Check a `capability_params` object: every key a capability `subject` may
/// declare, every value the object of terms the contract reads.
///
/// `declared`, when given, is the `capabilities` array saved with it, and every
/// key must be in it: a parameter of a capability nobody declares is a typo.
///
/// # Errors
/// [`ApiError::Validation`] naming the entry that is wrong and why.
pub fn validate_params(value: &Value, declared: Option<&Value>, subject: Subject) -> ApiResult<()> {
    let params = value
        .as_object()
        .ok_or_else(|| ApiError::Validation("capability_params must be an object".to_owned()))?;
    for (id, param) in params {
        if !capability::is_declarable(id, subject) {
            return Err(ApiError::Validation(known_or_vendor_message(id, subject)));
        }
        let listed = declared.is_none_or(|all| {
            all.as_array()
                .is_some_and(|all| all.iter().any(|c| c.as_str() == Some(id.as_str())))
        });
        if !listed {
            return Err(ApiError::Validation(format!(
                "capability_params names `{id}`, which capabilities does not declare"
            )));
        }
        Capabilities::check_param(param)
            .map_err(|why| ApiError::Validation(format!("capability_params `{id}` {why}")))?;
    }
    Ok(())
}

fn known_or_vendor_message(id: &str, subject: Subject) -> String {
    let subject_name = match subject {
        Subject::Robot => "robot",
        Subject::Equipment => "equipment",
    };
    if capability::definition(id).is_some() {
        return format!(
            "capability `{id}` is not declarable on {subject_name} \
             (it belongs to the other side)"
        );
    }
    let known: Vec<&str> = capability::for_subject(subject).map(|d| d.id).collect();
    format!(
        "unknown capability `{id}` for {subject_name} — use one of [{}], \
         or prefix a vendor's own with `{}`",
        known.join(", "),
        capability::VENDOR_PREFIX,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalogued_capability_passes() {
        let v = serde_json::json!([capability::NAVIGATION, capability::LOAD_HANDLING]);
        assert!(validate(&v, Subject::Robot).is_ok());
    }

    #[test]
    fn a_typo_is_refused_and_the_message_lists_the_alternatives() {
        let v = serde_json::json!(["navigatoin"]);
        let err = validate(&v, Subject::Robot).expect_err("typo");
        let text = format!("{err:?}");
        assert!(text.contains("navigatoin"), "{text}");
        assert!(text.contains(capability::NAVIGATION), "{text}");
    }

    #[test]
    fn a_parameter_is_an_object_of_terms_for_a_declared_capability() {
        let declared = serde_json::json!([capability::MANIPULATION]);
        let check = |params: Value| validate_params(&params, Some(&declared), Subject::Robot);

        assert!(
            check(serde_json::json!({
                "manipulation": {"max_reach_mm": 900, "tool": ["gripper", "suction"]}
            }))
            .is_ok()
        );
        for (wrong, says) in [
            (serde_json::json!({"manipulaton": {}}), "manipulaton"),
            (serde_json::json!({"docking": {}}), "does not declare"),
            (serde_json::json!({"manipulation": 900}), "object"),
            (
                serde_json::json!({"manipulation": {"max_reach_mm": "900"}}),
                "must be a number",
            ),
            (
                serde_json::json!({"manipulation": {"tool": {"a": 1}}}),
                "`tool`",
            ),
        ] {
            let text = format!("{:?}", check(wrong.clone()).expect_err("refused"));
            assert!(text.contains(says), "{wrong}: {text}");
        }
    }

    #[test]
    fn a_vendor_extension_passes() {
        let v = serde_json::json!(["x-acme-tilt-tray"]);
        assert!(validate(&v, Subject::Robot).is_ok());
    }

    #[test]
    fn a_robot_only_capability_is_refused_on_equipment() {
        let v = serde_json::json!([capability::NAVIGATION]);
        let err = validate(&v, Subject::Equipment).expect_err("wrong subject");
        assert!(format!("{err:?}").contains("other side"));
    }

    #[test]
    fn payload_detection_is_declarable_on_both_sides() {
        let v = serde_json::json!([capability::PAYLOAD_PRESENCE_DETECTION]);
        assert!(validate(&v, Subject::Robot).is_ok());
        assert!(validate(&v, Subject::Equipment).is_ok());
    }

    #[test]
    fn structured_entries_are_refused() {
        let v = serde_json::json!([capability::NAVIGATION, {"id": "legacy", "param": 3}]);
        let err = validate(&v, Subject::Robot).expect_err("an object entry");
        assert!(format!("{err:?}").contains("strings"), "{err:?}");
    }

    #[test]
    fn a_non_array_is_refused() {
        assert!(validate(&serde_json::json!({}), Subject::Robot).is_err());
        assert!(validate_optional(None, Subject::Robot).is_ok());
    }
}

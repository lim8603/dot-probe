//! `equipment-types` — per-type JSON Schemas for `equipments.properties`
//! (TASK-058C, Master decision #089: the server is the single source for the
//! dynamic-form schema; the client fetches these and renders the "타입 제원"
//! section from them).
//!
//! The list is static — it mirrors the `EquipmentType` value object
//! (`domain_model.md` §3.7) and needs no database. A `null` schema means the
//! type has no structured spec yet; the client falls back to its raw-JSON
//! editor for those (`design_briefs_retired.md#brief-058c` `no-schema` state). Schemas use plain
//! JSON Schema keywords plus three extensions the form renderer understands:
//! `x-unit` (input adornment), `title` (display fallback when the client has
//! no i18n key for the property), and a top-level `x-field-order` (render
//! order — `serde_json` maps sort keys alphabetically, so key order cannot
//! carry it).

use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::app::AppState;

/// One equipment type plus the JSON Schema of its `properties` payload.
#[derive(Debug, Serialize, ToSchema)]
pub struct EquipmentTypeDef {
    pub equipment_type: String,
    /// JSON Schema (object) for `Equipment::properties`, or `null` when the
    /// type has no structured spec yet.
    pub schema: Option<Value>,
}

/// `/equipment-types` read-only route.
pub fn routes() -> Router<AppState> {
    Router::new().route("/equipment-types", get(list))
}

async fn list() -> Json<Vec<EquipmentTypeDef>> {
    Json(definitions())
}

/// All equipment types in `domain_model.md` §3.7 order. Schema content is
/// reviewed with the 058C mockups — types still under discussion carry `None`.
fn definitions() -> Vec<EquipmentTypeDef> {
    vec![
        EquipmentTypeDef {
            equipment_type: "Charger".to_owned(),
            schema: Some(json!({
                "type": "object",
                "x-field-order": [
                    "rated_power_kw",
                    "supported_voltage_v",
                    "connector_type",
                    "auto_docking"
                ],
                "properties": {
                    "rated_power_kw": {
                        "type": "number",
                        "title": "정격 출력",
                        "x-unit": "kW",
                        "minimum": 0
                    },
                    "connector_type": {
                        "type": "string",
                        "title": "커넥터 타입",
                        "enum": ["CCS", "PinContact", "Wireless"]
                    },
                    "supported_voltage_v": {
                        "type": "number",
                        "title": "지원 로봇 전압",
                        "x-unit": "V",
                        "minimum": 0
                    },
                    "auto_docking": {
                        "type": "boolean",
                        "title": "자동 도킹"
                    }
                },
                "required": ["rated_power_kw", "supported_voltage_v", "connector_type"]
            })),
        },
        EquipmentTypeDef {
            equipment_type: "SwapStation".to_owned(),
            schema: None,
        },
        EquipmentTypeDef {
            equipment_type: "Shutter".to_owned(),
            schema: None,
        },
        EquipmentTypeDef {
            equipment_type: "Door".to_owned(),
            schema: None,
        },
        EquipmentTypeDef {
            equipment_type: "Conveyor".to_owned(),
            schema: Some(json!({
                "type": "object",
                "x-field-order": ["belt_width_mm", "drive_speed_mps", "transfer_direction"],
                "properties": {
                    "belt_width_mm": {
                        "type": "number",
                        "title": "벨트 폭",
                        "x-unit": "mm",
                        "minimum": 0
                    },
                    "transfer_direction": {
                        "type": "string",
                        "title": "반송 방향",
                        "enum": ["Forward", "Reverse", "Bidirectional"]
                    },
                    "drive_speed_mps": {
                        "type": "number",
                        "title": "구동 속도",
                        "x-unit": "m/s",
                        "minimum": 0
                    }
                },
                "required": ["belt_width_mm", "drive_speed_mps", "transfer_direction"]
            })),
        },
        EquipmentTypeDef {
            equipment_type: "Elevator".to_owned(),
            schema: None,
        },
        EquipmentTypeDef {
            equipment_type: "Workstation".to_owned(),
            schema: None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list must mirror the `EquipmentType` value object exactly —
    /// a drifted list would desync the client's type select from the domain.
    #[test]
    fn covers_all_domain_equipment_types() {
        let types: Vec<String> = definitions()
            .into_iter()
            .map(|d| d.equipment_type)
            .collect();
        assert_eq!(
            types,
            [
                "Charger",
                "SwapStation",
                "Shutter",
                "Door",
                "Conveyor",
                "Elevator",
                "Workstation"
            ]
        );
    }

    /// Every present schema must be an object schema whose `required` and
    /// `x-field-order` names exist under `properties`, with `x-field-order`
    /// covering every property — the client form renderer relies on all three.
    #[test]
    fn schemas_are_wellformed_object_schemas() {
        for def in definitions() {
            let Some(schema) = def.schema else { continue };
            assert_eq!(
                schema["type"], "object",
                "{}: schema must be an object schema",
                def.equipment_type
            );
            let props = schema["properties"]
                .as_object()
                .unwrap_or_else(|| panic!("{}: properties must be an object", def.equipment_type));
            if let Some(required) = schema.get("required") {
                for name in required.as_array().expect("required must be an array") {
                    let name = name.as_str().expect("required entries are strings");
                    assert!(
                        props.contains_key(name),
                        "{}: required field '{name}' missing from properties",
                        def.equipment_type
                    );
                }
            }
            let order: Vec<&str> = schema["x-field-order"]
                .as_array()
                .unwrap_or_else(|| panic!("{}: x-field-order missing", def.equipment_type))
                .iter()
                .map(|v| v.as_str().expect("x-field-order entries are strings"))
                .collect();
            let mut sorted = order.clone();
            sorted.sort_unstable();
            let mut prop_names: Vec<&str> = props.keys().map(String::as_str).collect();
            prop_names.sort_unstable();
            assert_eq!(
                sorted, prop_names,
                "{}: x-field-order must cover exactly the schema properties",
                def.equipment_type
            );
        }
    }
}

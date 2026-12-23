//! `equipment-kinds` — the catalogue of equipment **kinds** and the JSON Schema
//! each kind gives to `equipment_types.spec`. See ADR-062.
//!
//! A kind is what the platform knows how to treat (charger, conveyor, door…);
//! a **type** (`equipment_types` table) is one vendor model of a kind, and an
//! **instance** (`equipments`) is one installed unit of a type. The kinds are
//! static — they mirror the `EquipmentType` value object (`domain_model.md`
//! §3.7) and are seeded as the generic system rows of `equipment_types` so an
//! unknown site can register "a charger" before the vendor is decided.
//!
//! A `null` schema means the kind has no structured spec yet; the client falls
//! back to its raw-JSON editor for those. Schemas use plain JSON Schema
//! keywords plus three extensions the form renderer understands: `x-unit`
//! (input adornment), `title` (display fallback when the client has no i18n
//! key for the property), and a top-level `x-field-order` (render order —
//! `serde_json` maps sort keys alphabetically, so key order cannot carry it).
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::app::AppState;

/// One equipment kind plus the JSON Schema of the type spec it shapes.
#[derive(Debug, Serialize, ToSchema)]
pub struct EquipmentKindDef {
    /// Kind name, as `equipment_types.kind` stores it (`Charger`, `Conveyor`, …).
    pub kind: String,
    /// JSON Schema (object) for `EquipmentType::spec`, or `null` when the
    /// type has no structured spec yet.
    pub schema: Option<Value>,
}

/// `/equipment-kinds` read-only route.
pub fn routes() -> Router<AppState> {
    Router::new().route("/equipment-kinds", get(list))
}

async fn list() -> Json<Vec<EquipmentKindDef>> {
    Json(definitions())
}

/// All equipment kinds in `domain_model.md` §3.7 order.
///
/// Kinds whose spec fields are not settled yet carry `None`.
#[must_use]
pub fn definitions() -> Vec<EquipmentKindDef> {
    vec![
        EquipmentKindDef {
            kind: "Charger".to_owned(),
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
                        "title": "Rated power",
                        "x-unit": "kW",
                        "minimum": 0
                    },
                    "connector_type": {
                        "type": "string",
                        "title": "Connector type",
                        "enum": ["CCS", "PinContact", "Wireless"]
                    },
                    "supported_voltage_v": {
                        "type": "number",
                        "title": "Supported robot voltage",
                        "x-unit": "V",
                        "minimum": 0
                    },
                    "auto_docking": {
                        "type": "boolean",
                        "title": "Auto docking"
                    }
                },
                "required": ["rated_power_kw", "supported_voltage_v", "connector_type"]
            })),
        },
        EquipmentKindDef {
            kind: "SwapStation".to_owned(),
            schema: Some(swap_station_schema()),
        },
        EquipmentKindDef {
            kind: "Shutter".to_owned(),
            schema: None,
        },
        EquipmentKindDef {
            kind: "Door".to_owned(),
            schema: None,
        },
        EquipmentKindDef {
            kind: "Conveyor".to_owned(),
            schema: Some(json!({
                "type": "object",
                "x-field-order": ["belt_width_mm", "drive_speed_mps", "transfer_direction"],
                "properties": {
                    "belt_width_mm": {
                        "type": "number",
                        "title": "Belt width",
                        "x-unit": "mm",
                        "minimum": 0
                    },
                    "transfer_direction": {
                        "type": "string",
                        "title": "Transfer direction",
                        "enum": ["Forward", "Reverse", "Bidirectional"]
                    },
                    "drive_speed_mps": {
                        "type": "number",
                        "title": "Drive speed",
                        "x-unit": "m/s",
                        "minimum": 0
                    }
                },
                "required": ["belt_width_mm", "drive_speed_mps", "transfer_direction"]
            })),
        },
        EquipmentKindDef {
            kind: "Elevator".to_owned(),
            schema: None,
        },
        EquipmentKindDef {
            kind: "Workstation".to_owned(),
            schema: None,
        },
    ]
}

/// Schema of the swap station spec.
///
/// `spare_batteries` feeds the `battery_swap_enough` promotion gate check;
/// `swap_time_min` is informational only.
fn swap_station_schema() -> Value {
    json!({
        "type": "object",
        "x-field-order": ["spare_batteries", "swap_time_min"],
        "properties": {
            "spare_batteries": {
                "type": "integer",
                "title": "Spare batteries",
                "minimum": 0
            },
            "swap_time_min": {
                "type": "number",
                "title": "Swap time",
                "x-unit": "min",
                "minimum": 0
            }
        },
        "required": ["spare_batteries"]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list must mirror the `EquipmentType` value object exactly —
    /// a drifted list would desync the client's type select from the domain.
    #[test]
    fn covers_all_domain_equipment_types() {
        let types: Vec<String> = definitions().into_iter().map(|d| d.kind).collect();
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
                def.kind
            );
            let props = schema["properties"]
                .as_object()
                .unwrap_or_else(|| panic!("{}: properties must be an object", def.kind));
            if let Some(required) = schema.get("required") {
                for name in required.as_array().expect("required must be an array") {
                    let name = name.as_str().expect("required entries are strings");
                    assert!(
                        props.contains_key(name),
                        "{}: required field '{name}' missing from properties",
                        def.kind
                    );
                }
            }
            let order: Vec<&str> = schema["x-field-order"]
                .as_array()
                .unwrap_or_else(|| panic!("{}: x-field-order missing", def.kind))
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
                def.kind
            );
        }
    }
}

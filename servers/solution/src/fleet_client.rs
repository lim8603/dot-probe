//! Solution → Fleet gRPC — commissioning robots when a solution starts
//! (ADR-038).
//!
//! `InitFleet` carries what the operator declared in master data. Without this
//! call the Fleet allocates on whatever its runner hardcoded, and the
//! capability column is a field nobody reads.
//!
//! Robots belong to the **site**, not to a solution: `robot_instances` has no
//! solution key, and `solutions.robot_assignments` is free-form JSON with no
//! settled shape. So every instance is pushed. Narrowing needs that shape
//! decided first.

use probe_proto::fleet::fleet_service_client::FleetServiceClient;
use probe_proto::fleet::{InitFleetRequest, RobotConfig};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

/// Where the fleet's gRPC lives; unset means no fleet to commission.
const FLEET_GRPC_URL: &str = "FLEET_GRPC_URL";

/// One robot as master data declares it.
#[derive(Debug, sqlx::FromRow)]
struct RobotRow {
    id: Uuid,
    serial_number: String,
    manufacturer: Option<String>,
    model_capabilities: Value,
    capabilities_override: Option<Value>,
}

impl RobotRow {
    /// Override replaces rather than merges — that is what the column name
    /// promises, and a merge would make "this unit cannot do X" unsayable.
    fn declared_capabilities(&self) -> Vec<String> {
        let source = self
            .capabilities_override
            .as_ref()
            .unwrap_or(&self.model_capabilities);
        source
            .as_array()
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|e| e.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Commission the site's robots with the fleet.
///
/// `Ok(None)` when no fleet is configured — the solution still starts, and the
/// log says the declarations went nowhere.
///
/// # Errors
/// The fleet's message if it is unreachable or refuses a declaration. A start
/// that reported success while the fleet never learned its robots would be a
/// lie, so the caller propagates this.
pub async fn commission_robots(pool: &PgPool, solution_id: Uuid) -> Result<Option<usize>, String> {
    let Ok(endpoint) = std::env::var(FLEET_GRPC_URL) else {
        tracing::warn!("{FLEET_GRPC_URL} unset — solution started without commissioning robots");
        return Ok(None);
    };

    let rows = sqlx::query_as::<_, RobotRow>(
        "SELECT i.id, i.serial_number, m.manufacturer,
                m.capabilities AS model_capabilities, i.capabilities_override
         FROM robot_instances i
         JOIN robot_models m ON m.id = i.model_id
         ORDER BY i.serial_number",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read robot master data: {e}"))?;

    let robot_configs: Vec<RobotConfig> = rows
        .iter()
        .map(|row| RobotConfig {
            robot_id: row.id.to_string(),
            serial_number: row.serial_number.clone(),
            manufacturer: row.manufacturer.clone().unwrap_or_default(),
            capabilities: row.declared_capabilities(),
            capability_params: std::collections::HashMap::new(),
        })
        .collect();

    let mut client = FleetServiceClient::connect(endpoint.clone())
        .await
        .map_err(|e| format!("fleet at {endpoint} is unreachable: {e}"))?;

    client
        .init_fleet(InitFleetRequest {
            envelope: None,
            solution_id: solution_id.to_string(),
            world_pack: Vec::new(),
            world_pack_hash: String::new(),
            policy_json: String::new(),
            profile: 0,
            robot_configs,
        })
        .await
        .map_err(|e| format!("fleet refused InitFleet: {}", e.message()))?;

    Ok(Some(rows.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(model: Value, over: Option<Value>) -> RobotRow {
        RobotRow {
            id: Uuid::new_v4(),
            serial_number: "SIM-01".into(),
            manufacturer: None,
            model_capabilities: model,
            capabilities_override: over,
        }
    }

    #[test]
    fn the_instance_override_replaces_the_model_list() {
        let r = row(
            serde_json::json!(["navigation", "load_handling"]),
            Some(serde_json::json!(["navigation"])),
        );
        assert_eq!(r.declared_capabilities(), ["navigation"]);
    }

    #[test]
    fn without_an_override_the_model_list_is_used() {
        let r = row(serde_json::json!(["navigation", "docking"]), None);
        assert_eq!(r.declared_capabilities(), ["navigation", "docking"]);
    }

    /// Structured entries predate the catalogue and are not capability ids.
    #[test]
    fn non_string_entries_are_skipped() {
        let r = row(serde_json::json!(["navigation", {"id": "legacy"}]), None);
        assert_eq!(r.declared_capabilities(), ["navigation"]);
    }
}

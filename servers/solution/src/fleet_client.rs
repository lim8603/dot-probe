//! Solution → Fleet gRPC — commissioning robots when a solution starts
//! (ADR-038).
//!
//! `InitFleet` carries what the operator declared in master data. Without this
//! call the Fleet allocates on whatever its runner hardcoded, and the
//! capability column is a field nobody reads.
//!
//! What is declared is **ownership**, not the roster that will work
//! (ADR-039 Amendment): `solutions.robot_assignments` says which units are
//! this solution's, and which of them can be commanded right now is the
//! fleet's to know, moment by moment. The two are not the same set — a unit
//! lent from another floor works here without ever appearing here.
//!
//! So only the solution's own units go. Pushing the whole site let one
//! stranger's bad capability refuse a start it had no part in (#127).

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

/// Serial numbers a solution assigns to itself.
///
/// Rows carry either `instances` (named units — what a live solution uses) or
/// `count` (how many of a model — the draft/simulation form). Only the first
/// names anything: `InitFleet` joins on the serial, and a count names no unit.
/// `model_id` groups the row for the operator; the join never uses it, because
/// a unit's model is its own record's business.
fn assigned_serials(assignments: &Value) -> Vec<String> {
    let Some(rows) = assignments.as_array() else {
        return Vec::new();
    };
    let mut serials: Vec<String> = Vec::new();
    for row in rows {
        let Some(instances) = row.get("instances").and_then(Value::as_array) else {
            continue;
        };
        for serial in instances.iter().filter_map(Value::as_str) {
            if !serials.iter().any(|s| s == serial) {
                serials.push(serial.to_owned());
            }
        }
    }
    serials
}

/// Commission this solution's own robots with the fleet.
///
/// `Ok(None)` when no fleet is configured — the solution still starts, and the
/// log says the declarations went nowhere. `Ok(Some(0))` when the solution
/// assigns no units: that is said out loud rather than quietly standing in for
/// it with the whole site, which is what declaring robots we do not own was.
///
/// An empty roster does not refuse the start. The fleet then runs on whatever
/// its adapters report, which is exactly where it stood before ADR-038 — a
/// gap to fill, not a reason to keep a running solution down.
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

    let assignments: Value =
        sqlx::query_scalar("SELECT robot_assignments FROM solutions WHERE id = $1")
            .bind(solution_id)
            .fetch_one(pool)
            .await
            .map_err(|e| format!("could not read the solution's robot assignments: {e}"))?;
    let serials = assigned_serials(&assignments);
    if serials.is_empty() {
        tracing::warn!(
            solution = %solution_id,
            "solution assigns no robot instances — nothing to commission"
        );
        return Ok(Some(0));
    }

    let rows = sqlx::query_as::<_, RobotRow>(
        "SELECT i.id, i.serial_number, m.manufacturer,
                m.capabilities AS model_capabilities, i.capabilities_override
         FROM robot_instances i
         JOIN robot_models m ON m.id = i.model_id
         WHERE i.serial_number = ANY($1)
         ORDER BY i.serial_number",
    )
    .bind(&serials)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read robot master data: {e}"))?;

    // An assignment naming a unit that master data does not have is the
    // operator's to fix, but it is not a reason to keep the fleet uninformed
    // about the units that do exist.
    for serial in &serials {
        if !rows.iter().any(|row| &row.serial_number == serial) {
            tracing::warn!(
                solution = %solution_id,
                serial = %serial,
                "assigned robot is not in master data — not commissioned"
            );
        }
    }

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

    /// A live solution names its units, and those are the ones declared —
    /// the rest of the site is somebody else's (#127).
    #[test]
    fn only_the_named_instances_are_assigned() {
        let a = serde_json::json!([
            { "model_id": "m-1", "instances": ["SIM-01", "SIM-02"] },
            { "model_id": "m-2", "instances": ["TUG-9"] },
        ]);
        assert_eq!(assigned_serials(&a), ["SIM-01", "SIM-02", "TUG-9"]);
    }

    /// The draft form says how many, never which — there is no serial to join
    /// on, so it contributes nothing to commissioning.
    #[test]
    fn a_count_row_names_no_unit() {
        let a = serde_json::json!([{ "model_id": "m-1", "count": 3 }]);
        assert!(assigned_serials(&a).is_empty());
    }

    /// The same unit assigned twice is one declaration, not two.
    #[test]
    fn a_serial_named_twice_is_listed_once() {
        let a = serde_json::json!([
            { "model_id": "m-1", "instances": ["SIM-01"] },
            { "model_id": "m-2", "instances": ["SIM-01"] },
        ]);
        assert_eq!(assigned_serials(&a), ["SIM-01"]);
    }

    /// Assignments have been `[]` in the field. That is "this solution owns
    /// nothing yet", which must not quietly become "so send the whole site".
    #[test]
    fn an_empty_or_malformed_assignment_names_nothing() {
        assert!(assigned_serials(&serde_json::json!([])).is_empty());
        assert!(assigned_serials(&serde_json::Value::Null).is_empty());
        assert!(assigned_serials(&serde_json::json!([{ "model_id": "m-1" }])).is_empty());
    }
}

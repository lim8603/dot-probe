//! `OpenAPI` component-schema export — the schema-first half of the list
//! contract (gap G1, TASK-058A).
//!
//! Entity DTOs derive `utoipa::ToSchema` and are registered here; the
//! `openapi` bin prints the document, and the client turns it into TypeScript
//! types (`npm run gen:api` → `client/src/api/generated.ts`). That makes the
//! Rust structs the single source of truth for entity shapes — the drift that
//! produced G1 cannot silently recur.
//!
//! Deliberately schemas-only for now: the generic `Paged<T>` envelope stays a
//! hand-written client generic (guarded by `page::tests::envelope_field_names`)
//! and path annotations can be added per-endpoint when they start paying rent.

use utoipa::OpenApi;

use crate::entities::{
    equipments, layouts, payload_instances, payloads, promotion_gates, robot_instances,
    robot_models, solutions, sw_packages, users, world_packs,
};

/// Aggregated component schemas for every master-data entity.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Probe Solution Server API",
        description = "Master baseline-data CRUD + solution lifecycle. Lists take `?page&page_size&sort=field:asc&filter[field]=v` and return `{ items, page, page_size, total }`.",
        version = "0.1.0"
    ),
    components(schemas(
        users::User,
        users::CreateUser,
        users::UpdateUser,
        robot_models::RobotModel,
        robot_models::UpsertRobotModel,
        robot_instances::RobotInstance,
        robot_instances::UpsertRobotInstance,
        equipments::Equipment,
        equipments::UpsertEquipment,
        payloads::Payload,
        payloads::UpsertPayload,
        payload_instances::PayloadInstance,
        payload_instances::UpsertPayloadInstance,
        layouts::Layout,
        layouts::UpsertLayout,
        solutions::Solution,
        solutions::CreateSolution,
        solutions::UpdateSolution,
        solutions::SetProfile,
        promotion_gates::PromotionGate,
        promotion_gates::CreateGate,
        sw_packages::SwPackage,
        sw_packages::DeployRequest,
        world_packs::WorldPackRow,
        world_packs::GenerateWorldPack,
    ))
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every entity schema must be present in the exported document — a
    /// missing `ToSchema` registration would silently drop the type from the
    /// client codegen.
    #[test]
    fn all_entity_schemas_are_registered() {
        let doc = ApiDoc::openapi();
        let schemas = doc.components.expect("components").schemas;
        for name in [
            "User",
            "RobotModel",
            "RobotInstance",
            "Equipment",
            "Payload",
            "PayloadInstance",
            "Layout",
            "Solution",
            "PromotionGate",
            "SwPackage",
            "WorldPackRow",
        ] {
            assert!(schemas.contains_key(name), "schema {name} missing");
        }
    }

    /// `password_hash` must never appear in the exported `User` schema.
    #[test]
    fn user_schema_hides_password_hash() {
        let json = serde_json::to_string(&ApiDoc::openapi()).expect("serialize openapi");
        assert!(
            !json.contains("password_hash"),
            "password_hash leaked into the schema"
        );
    }
}

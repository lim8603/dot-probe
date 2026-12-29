//! `job_templates` — job template (mission skeleton) master data
//! (`domain_model.md` §`JobTemplate`). See ADR-021.
//!
//! A saved, reusable mission skeleton. There is no instance tier: an order
//! fills the template's placeholders to create a mission, and nothing is
//! instantiated here. `version` is both the optimistic-lock counter and the
//! **head number** (ADR-065): every `PUT` is `version + 1` and every save
//! writes a snapshot to `job_template_versions`. A restore is a save that
//! writes an old snapshot's body to the head and records `restored_from`. A
//! solution pins `{template_id, version}` in `job_template_pins` at promotion.
//!
//! `mission_skeleton` is a sequence of steps (a JSONB array). Each step's
//! `kind` is `Primitive` (a VDA5050 standard action) or `PackRef` (a work
//! instruction pack reference). Only the structure (array + valid kinds) is
//! checked here: whether a `PackRef` points at an approved pack is not, and
//! the skeleton has no branch, join or compensation steps.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::empty_array;
use super::protocols::ReferencedBy;
use crate::app::AppState;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};

/// Reads go through `job_template_rows` — the table plus who pins it.
const SPEC: ListSpec = ListSpec {
    table: "job_template_rows",
    sortable: &["name", "version", "created_at", "updated_at"],
    filter_exact: &[("organization_id", ExactKind::Uuid)],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct JobTemplate {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// Sequential steps (a JSON array), each `{ kind, ... }`.
    pub mission_skeleton: Value,
    /// Payload type an order from the template carries (`payloads.id`): the fleet judges
    /// the order by it as it does a transport. `null` = none said, and it judges none.
    pub payload_id: Option<Uuid>,
    /// Organization label (ADR-030) — a filter aid, not an access boundary.
    pub organization_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Head version — also the If-Match lock number.
    pub version: i32,
    /// Solutions that pin this template at any version.
    pub referenced_by_count: i64,
    #[sqlx(flatten)]
    pub referenced_by: ReferencedBy,
    /// The distinct `{name}` slots an order fills, derived from the skeleton's
    /// step targets in first-appearance order — the exact bindings the console's
    /// job-order form must prompt for. Not a column: computed on read
    /// (`#[sqlx(default)]` = empty until a handler fills it), so it stays a
    /// single source with the target that holds the `{…}` tokens.
    #[sqlx(default)]
    #[serde(default)]
    pub placeholders: Vec<String>,
    /// Whether the template's first pick or drop is a drop: its payload is
    /// then already aboard some robot, which only the one ordering knows, so
    /// an order from it must name its robot (ADR-035). Computed on read from
    /// the steps the fleet is given, so the console asks for the robot by the
    /// rule the fleet refuses by.
    #[sqlx(default)]
    #[serde(default)]
    pub starts_with_drop: bool,
}

/// One frozen version of a template, with who saved it and whether it came
/// from a restore (ADR-065).
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct JobTemplateVersion {
    pub template_id: Uuid,
    pub version: i32,
    pub name: String,
    pub description: Option<String>,
    pub mission_skeleton: Value,
    /// Payload type this version named; it may have been deleted since.
    pub payload_id: Option<Uuid>,
    /// The version this one re-published, when it came from a restore.
    pub restored_from: Option<i32>,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    /// Non-draft solutions pinning exactly this version.
    pub referenced_by: i64,
    pub created_at: DateTime<Utc>,
}

/// One solution that pins the template — `GET /job-templates/{id}/pins`.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct JobTemplateReference {
    pub solution_id: Uuid,
    pub solution_name: String,
    /// `draft` | `live` | `retired`.
    pub lifecycle: String,
    pub organization_id: Option<Uuid>,
    pub version: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertJobTemplate {
    pub name: String,
    pub description: Option<String>,
    #[serde(default = "empty_array")]
    pub mission_skeleton: Value,
    /// Payload type an order from the template carries; it must exist. `null` or omitted
    /// = none said, also where the template said one before.
    #[serde(default)]
    pub payload_id: Option<Uuid>,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
}

/// The actions a `Primitive` step may take: the fleet's step kinds, `move` and
/// `navigate` both meaning a drive (ADR-037).
pub(crate) const PRIMITIVE_ACTIONS: [&str; 5] =
    ["move", "navigate", "pick", "drop", "work_instruction"];

/// Structural check of `mission_skeleton`: an array whose steps each carry a
/// valid `kind`. `Primitive` needs an action from [`PRIMITIVE_ACTIONS`] and a
/// target, `PackRef` a UUID `pack_id`. The fleet runs only those actions, so an
/// unknown one is refused here rather than run as something else. A placeholder
/// in a step's `target` must have a name — an empty `{}` could never be filled,
/// so every order using it would be refused.
///
/// Action and target are compared trimmed; delivery trims them the same way
/// (`fleet_client::skeleton_steps`), so a padded value is accepted as the step
/// the fleet receives.
///
/// # Errors
/// [`ApiError::Validation`] (422) on the first violation.
fn validate_skeleton(skeleton: &Value) -> ApiResult<()> {
    let steps = skeleton
        .as_array()
        .ok_or_else(|| ApiError::Validation("mission_skeleton must be an array".to_owned()))?;
    for (i, step) in steps.iter().enumerate() {
        let obj = step
            .as_object()
            .ok_or_else(|| ApiError::Validation(format!("step {i} must be an object")))?;
        match obj.get("kind").and_then(Value::as_str) {
            Some("Primitive") => {
                let action = obj.get("action").and_then(Value::as_str).unwrap_or("");
                if !PRIMITIVE_ACTIONS.contains(&action.trim()) {
                    return Err(ApiError::Validation(format!(
                        "step {i} (Primitive) action must be one of {}",
                        PRIMITIVE_ACTIONS.join(" | ")
                    )));
                }
                let target = obj.get("target").and_then(Value::as_str).unwrap_or("");
                if target.trim().is_empty() {
                    return Err(ApiError::Validation(format!(
                        "step {i} (Primitive) requires a target"
                    )));
                }
            }
            Some("PackRef") => {
                let pack_id = obj.get("pack_id").and_then(Value::as_str).unwrap_or("");
                if Uuid::parse_str(pack_id).is_err() {
                    return Err(ApiError::Validation(format!(
                        "step {i} (PackRef) requires a valid pack_id"
                    )));
                }
            }
            _ => {
                return Err(ApiError::Validation(format!(
                    "step {i} has an unknown kind (expected Primitive | PackRef)"
                )));
            }
        }
        if let Some(target) = obj.get("target").and_then(Value::as_str)
            && placeholder_tokens(target)
                .iter()
                .any(|name| name.is_empty())
        {
            return Err(ApiError::Validation(format!(
                "step {i} target has an empty {{}} placeholder"
            )));
        }
    }
    Ok(())
}

/// One job template as a solution runs it.
#[derive(Debug, FromRow)]
pub(crate) struct RuntimeTemplate {
    pub id: Uuid,
    pub name: String,
    pub mission_skeleton: Value,
    /// The payload type its orders carry; `None` = none said.
    pub payload_id: Option<Uuid>,
    /// That type's name, the key orders and the fleet know it by; `None` beside a
    /// `payload_id` = the type is gone.
    pub payload_name: Option<String>,
}

/// The job templates a solution runs, ordered by id.
///
/// A draft runs the templates it declares, at their head: what it simulates is
/// what promotion pins. A live or retired solution runs the versions it pinned
/// at promotion, so a template saved since does not reach it. See ADR-065.
///
/// # Errors
/// The database's.
pub(crate) async fn runtime_templates(
    pool: &sqlx::PgPool,
    lifecycle: &str,
    declared: &Value,
    pins: &Value,
) -> Result<Vec<RuntimeTemplate>, sqlx::Error> {
    if lifecycle == "draft" {
        let ids: Vec<Uuid> = declared
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter_map(|s| Uuid::parse_str(s).ok())
                    .collect()
            })
            .unwrap_or_default();
        return sqlx::query_as(
            "SELECT j.id, j.name, j.mission_skeleton, j.payload_id, p.name AS payload_name
               FROM job_templates j LEFT JOIN payloads p ON p.id = j.payload_id
              WHERE j.id = ANY($1) ORDER BY j.id",
        )
        .bind(&ids)
        .fetch_all(pool)
        .await;
    }
    pinned_templates(pool, pins).await
}

/// The snapshots `pins` name, ordered by id.
///
/// A snapshot never changes once written, so two reads of the same pins agree
/// however the templates are edited in between; only its payload type may be renamed
/// or gone. A pin that does not parse or names no snapshot is left out.
///
/// # Errors
/// The database's.
pub(crate) async fn pinned_templates(
    pool: &sqlx::PgPool,
    pins: &Value,
) -> Result<Vec<RuntimeTemplate>, sqlx::Error> {
    let (ids, versions): (Vec<Uuid>, Vec<i32>) = pins
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|pin| {
                    let id = Uuid::parse_str(pin.get("template_id")?.as_str()?).ok()?;
                    let version = i32::try_from(pin.get("version")?.as_i64()?).ok()?;
                    Some((id, version))
                })
                .unzip()
        })
        .unwrap_or_default();
    sqlx::query_as(
        "SELECT v.template_id AS id, v.name, v.mission_skeleton, v.payload_id,
                p.name AS payload_name
           FROM job_template_versions v
           JOIN unnest($1::uuid[], $2::int[]) AS pin(id, version)
             ON v.template_id = pin.id AND v.version = pin.version
           LEFT JOIN payloads p ON p.id = v.payload_id
          ORDER BY v.template_id",
    )
    .bind(&ids)
    .bind(&versions)
    .fetch_all(pool)
    .await
}

/// Every `{…}` name in `raw` between matched braces, in order (empty names
/// included, for validation to reject). Mirrors the fleet's `substitute` brace
/// scan (`servers/fleet/src/template.rs`): an unmatched `{` ends the scan and
/// its tail is a literal, so what we enumerate here is exactly what expansion
/// will fill — the two must not drift.
pub(crate) fn placeholder_tokens(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        out.push(&after[..close]);
        rest = &after[close + 1..];
    }
    out
}

/// The distinct, non-empty `{name}` placeholders across a skeleton's step
/// targets, in first-appearance order — the bindings an order must supply. A
/// skeleton that is not an array, or a step without a string `target`, simply
/// contributes none.
fn skeleton_placeholders(skeleton: &Value) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let Some(steps) = skeleton.as_array() else {
        return out;
    };
    for step in steps {
        let Some(target) = step
            .as_object()
            .and_then(|o| o.get("target"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        for name in placeholder_tokens(target) {
            if !name.is_empty() && seen.insert(name) {
                out.push(name.to_owned());
            }
        }
    }
    out
}

/// Whether a skeleton's first pick or drop, as the fleet is given its steps,
/// is a drop.
fn skeleton_starts_with_drop(skeleton: &Value) -> bool {
    use probe_proto::order::StepKind;
    crate::fleet_client::skeleton_steps(skeleton)
        .iter()
        .map(|step| step.kind)
        .find(|kind| *kind == StepKind::StepPick as i32 || *kind == StepKind::StepDrop as i32)
        == Some(StepKind::StepDrop as i32)
}

/// Fill the fields a template row derives from its skeleton.
fn derive_from_skeleton(row: &mut JobTemplate) {
    row.placeholders = skeleton_placeholders(&row.mission_skeleton);
    row.starts_with_drop = skeleton_starts_with_drop(&row.mission_skeleton);
}

/// `/job-templates` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/job-templates", get(list).post(create))
        .route(
            "/job-templates/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/job-templates/{id}/pins", get(list_references))
        .route("/job-templates/{id}/versions", get(list_versions))
        .route("/job-templates/{id}/versions/{version}", get(get_version))
        .route(
            "/job-templates/{id}/versions/{version}/restore",
            post(restore_version),
        )
}

async fn fetch(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<JobTemplate> {
    let mut row = sqlx::query_as::<_, JobTemplate>("SELECT * FROM job_template_rows WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    derive_from_skeleton(&mut row);
    Ok(row)
}

async fn fetch_version(
    pool: &sqlx::PgPool,
    id: Uuid,
    version: i32,
) -> ApiResult<JobTemplateVersion> {
    sqlx::query_as::<_, JobTemplateVersion>(
        "SELECT * FROM job_template_version_rows WHERE template_id = $1 AND version = $2",
    )
    .bind(id)
    .bind(version)
    .fetch_optional(pool)
    .await?
    .ok_or(ApiError::NotFound)
}

/// Write (or refresh) the snapshot row of `version` from the head inside `tx`.
async fn snapshot(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    version: i32,
    user: Uuid,
    restored_from: Option<i32>,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO job_template_versions
            (template_id, version, name, description, mission_skeleton, payload_id, created_by,
             restored_from)
         SELECT id, $2, name, description, mission_skeleton, payload_id, $3, $4
           FROM job_templates WHERE id = $1
         ON CONFLICT (template_id, version) DO UPDATE SET
            name = EXCLUDED.name, description = EXCLUDED.description,
            mission_skeleton = EXCLUDED.mission_skeleton, payload_id = EXCLUDED.payload_id,
            created_by = EXCLUDED.created_by, restored_from = EXCLUDED.restored_from, created_at = now()",
    )
    .bind(id)
    .bind(version)
    .bind(user)
    .bind(restored_from)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<JobTemplate>>> {
    let params = PageParams::from_query(&raw)?;
    let mut page: Paged<JobTemplate> = fetch_page(&state.pool, &SPEC, &params, None).await?;
    for row in &mut page.items {
        derive_from_skeleton(row);
    }
    Ok(Json(page))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch(&state.pool, id).await?;
    Ok(json_with_version_etag(row.version, row))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpsertJobTemplate>,
) -> ApiResult<(StatusCode, Json<JobTemplate>)> {
    validate_skeleton(&body.mission_skeleton)?;
    let mut tx = state.pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO job_templates
            (name, description, mission_skeleton, organization_id, payload_id)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id",
    )
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.mission_skeleton)
    .bind(body.organization_id)
    .bind(body.payload_id)
    .fetch_one(&mut *tx)
    .await?;
    snapshot(&mut tx, id, 1, user.user_id, None).await?;
    tx.commit().await?;
    crate::fleet_client::resync_running_solutions(
        &state.pool,
        crate::fleet_client::Scope::JobTemplates,
    )
    .await;
    Ok((StatusCode::CREATED, Json(fetch(&state.pool, id).await?)))
}

/// Every save is a new version (the lock number is the head number, ADR-065),
/// and every version keeps its snapshot.
async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<UpsertJobTemplate>,
) -> ApiResult<Response> {
    validate_skeleton(&body.mission_skeleton)?;
    let expected = expected_version(&headers)?;
    let mut tx = state.pool.begin().await?;
    let version: Option<i32> = sqlx::query_scalar(
        "UPDATE job_templates SET
            name = $2, description = $3, mission_skeleton = $4,
            organization_id = $6, payload_id = $7,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($5::integer IS NULL OR version = $5)
         RETURNING version",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.mission_skeleton)
    .bind(expected)
    .bind(body.organization_id)
    .bind(body.payload_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(version) = version else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    snapshot(&mut tx, id, version, user.user_id, None).await?;
    tx.commit().await?;
    crate::fleet_client::resync_running_solutions(
        &state.pool,
        crate::fleet_client::Scope::JobTemplates,
    )
    .await;
    let row = fetch(&state.pool, id).await?;
    Ok(json_with_version_etag(row.version, row))
}

/// Delete — refused while any solution pins the template.
async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_version(&headers)?;
    let current = fetch(&state.pool, id).await?;
    if current.referenced_by_count > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::JOB_TEMPLATE_PINNED,
            [("count", current.referenced_by_count.to_string())],
            format!(
                "job template is pinned by {} solution(s)",
                current.referenced_by_count
            ),
        ));
    }
    let result = sqlx::query(
        "DELETE FROM job_templates
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    crate::fleet_client::resync_running_solutions(
        &state.pool,
        crate::fleet_client::Scope::JobTemplates,
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /job-templates/{id}/pins` — every solution that pins the template.
async fn list_references(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<JobTemplateReference>>> {
    fetch(&state.pool, id).await?;
    let rows = sqlx::query_as::<_, JobTemplateReference>(
        "SELECT s.id AS solution_id,
                s.name AS solution_name,
                s.lifecycle,
                s.organization_id,
                (SELECT (pin->>'version')::int FROM jsonb_array_elements(s.job_template_pins) pin
                  WHERE pin->>'template_id' = $1::text LIMIT 1) AS version
           FROM solutions s
          WHERE s.job_template_pins @> jsonb_build_array(jsonb_build_object('template_id', $1::text))
          ORDER BY (s.lifecycle = 'live') DESC, (s.lifecycle = 'retired') DESC, s.name",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn list_versions(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<JobTemplateVersion>>> {
    fetch(&state.pool, id).await?;
    let rows = sqlx::query_as::<_, JobTemplateVersion>(
        "SELECT * FROM job_template_version_rows WHERE template_id = $1 ORDER BY version",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn get_version(
    State(state): State<AppState>,
    Path((id, version)): Path<(Uuid, i32)>,
) -> ApiResult<Json<JobTemplateVersion>> {
    Ok(Json(fetch_version(&state.pool, id, version).await?))
}

/// `POST /job-templates/{id}/versions/{version}/restore` — the old snapshot's
/// skeleton and payload type become the head again as a new version (every save is
/// one here); the resulting snapshot says `restored_from`. Refused (422) where the
/// payload type it named is gone. No body.
async fn restore_version(
    State(state): State<AppState>,
    Path((id, version)): Path<(Uuid, i32)>,
    user: AuthUser,
) -> ApiResult<Response> {
    let current = fetch(&state.pool, id).await?;
    if version == current.version {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::JOB_TEMPLATE_ALREADY_HEAD,
            [],
            "this is already the head version — nothing to restore",
        ));
    }
    let from = fetch_version(&state.pool, id, version).await?;
    let mut tx = state.pool.begin().await?;
    let new_version: i32 = sqlx::query_scalar(
        "UPDATE job_templates SET
            name = $2, description = $3, mission_skeleton = $4, payload_id = $5,
            version = version + 1, updated_at = now()
         WHERE id = $1
         RETURNING version",
    )
    .bind(id)
    .bind(&from.name)
    .bind(&from.description)
    .bind(&from.mission_skeleton)
    .bind(from.payload_id)
    .fetch_one(&mut *tx)
    .await?;
    snapshot(&mut tx, id, new_version, user.user_id, Some(version)).await?;
    tx.commit().await?;
    crate::fleet_client::resync_running_solutions(
        &state.pool,
        crate::fleet_client::Scope::JobTemplates,
    )
    .await;
    let row = fetch(&state.pool, id).await?;
    Ok(json_with_version_etag(row.version, row))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Placeholders are the distinct `{name}` tokens across step targets, in
    /// first-appearance order — the exact bindings the console must prompt for.
    #[test]
    fn a_template_whose_first_handover_is_a_drop_starts_with_a_drop() {
        let step = |action: &str, target: &str| json!({"kind": "Primitive", "action": action, "target": target});
        let drop_first = json!([
            step("move", "{dock}"),
            step("drop", "{dock}"),
            step("pick", "B")
        ]);
        assert!(skeleton_starts_with_drop(&drop_first));
        let pick_first = json!([step("pick", "A"), step("drop", "B")]);
        assert!(!skeleton_starts_with_drop(&pick_first));
        // A work instruction at a port runs no handover, so it does not count.
        let pack_then_drop = json!([{"kind": "PackRef", "target": "A"}, step("drop", "B")]);
        assert!(skeleton_starts_with_drop(&pack_then_drop));
        assert!(!skeleton_starts_with_drop(&json!([step("move", "A")])));
    }

    #[test]
    fn placeholders_are_distinct_targets_in_order() {
        let skeleton = json!([
            { "kind": "Primitive", "action": "navigate", "target": "{station}" },
            { "kind": "Primitive", "action": "pick", "target": "{station}" },
            { "kind": "Primitive", "action": "drop", "target": "{dock}-in" },
        ]);
        assert_eq!(skeleton_placeholders(&skeleton), vec!["station", "dock"]);
    }

    /// A literal target (no braces) and a step without a target contribute no
    /// placeholders — a fully concrete template needs no bindings.
    #[test]
    fn literal_targets_yield_no_placeholders() {
        let skeleton = json!([
            { "kind": "Primitive", "action": "navigate", "target": "N-DOCK" },
            { "kind": "PackRef", "pack_id": "00000000-0000-0000-0000-000000000000" },
        ]);
        assert!(skeleton_placeholders(&skeleton).is_empty());
    }

    /// Two placeholders in one target both surface; the scan mirrors the fleet's
    /// `substitute`, so an unmatched `{` ends the scan (its tail is a literal).
    #[test]
    fn scan_matches_substitute_semantics() {
        assert_eq!(placeholder_tokens("{a}-{b}"), vec!["a", "b"]);
        assert_eq!(
            placeholder_tokens("{a}-{b"),
            vec!["a"],
            "unmatched brace ends scan"
        );
        assert!(placeholder_tokens("N-DOCK").is_empty());
    }

    /// An empty-name placeholder is refused — the operator could never fill a
    /// `{}` slot, so the order would only ever be rejected downstream.
    #[test]
    fn an_empty_placeholder_is_rejected() {
        let skeleton = json!([
            { "kind": "Primitive", "action": "navigate", "target": "{}" },
        ]);
        assert!(validate_skeleton(&skeleton).is_err());
    }

    /// A well-formed `{name}` target passes structure validation — the fleet
    /// fills it at expansion.
    #[test]
    fn a_named_placeholder_target_is_valid() {
        let skeleton = json!([
            { "kind": "Primitive", "action": "pick", "target": "{station}" },
        ]);
        assert!(validate_skeleton(&skeleton).is_ok());
    }

    /// The fleet runs only its own step kinds: an action outside them, or a
    /// step with nowhere to go, would otherwise run as something else.
    #[test]
    fn a_primitive_needs_a_known_action_and_a_target() {
        for action in PRIMITIVE_ACTIONS {
            let skeleton = json!([{ "kind": "Primitive", "action": action, "target": "N-1" }]);
            assert!(validate_skeleton(&skeleton).is_ok(), "{action}");
        }
        let unknown = json!([{ "kind": "Primitive", "action": "place", "target": "N-1" }]);
        assert!(validate_skeleton(&unknown).is_err());
        let nowhere = json!([{ "kind": "Primitive", "action": "pick" }]);
        assert!(validate_skeleton(&nowhere).is_err());
        let blank = json!([{ "kind": "Primitive", "action": "pick", "target": " " }]);
        assert!(validate_skeleton(&blank).is_err());
    }

    /// What the save accepts is what the fleet receives: padding around an
    /// action or a target does not turn a valid step into one the fleet drops.
    #[test]
    fn a_padded_step_is_delivered_as_the_step_that_was_accepted() {
        use probe_proto::order::StepKind;
        let padded = json!([{ "kind": "Primitive", "action": " pick ", "target": " A " }]);
        assert!(validate_skeleton(&padded).is_ok());
        let steps = crate::fleet_client::skeleton_steps(&padded);
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].kind, StepKind::StepPick as i32);
        assert_eq!(steps[0].target, "A");
    }
}

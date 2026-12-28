//! `robot_instances`: per-unit robot instances.
//!
//! Reads go through the `robot_instance_rows` view, which adds what the instance
//! table shows next to a unit: the solutions whose assignment rows name it
//! (`placements`) and the software instances bound to it (`software`). Writes hit the
//! base table and re-read the view.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_fleet_interface::capability::Subject;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp};
use crate::error::{ApiError, ApiResult, still_held};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "robot_instance_rows",
    sortable: &["serial_number", "created_at", "updated_at"],
    filter_exact: &[
        ("model_id", ExactKind::Uuid),
        ("organization_id", ExactKind::Uuid),
    ],
    filter_like: &["serial_number"],
};

/// A robot instance, one physical unit, as the list and detail reads return it.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RobotInstance {
    pub id: Uuid,
    pub model_id: Uuid,
    pub serial_number: String,
    pub capabilities_override: Option<Value>,
    pub capability_params_override: Option<Value>,
    /// Initial pose `{x, y, theta}` in map metres and radians; `None` = not set (an
    /// operator places the robot in the fleet view).
    pub seed_pose: Option<Value>,
    /// Owning organization. Instances carry it and models do not: a model is a vendor
    /// catalogue entry, an instance is a machine on a site. See ADR-030.
    pub organization_id: Option<Uuid>,
    /// `[{solution_id, solution_name, lifecycle}]`: solutions of any lifecycle whose
    /// assignment rows name this unit. Empty = not placed in any solution.
    #[schema(value_type = Vec<Object>)]
    pub placements: Value,
    /// `[{package_name, version, state}]`: software instances bound to this unit.
    /// Read-only here; install, start and stop live in the software view.
    #[schema(value_type = Vec<Object>)]
    pub software: Value,
    /// `{ id, name, at, by }` of the model this unit pointed at before its last model
    /// swap (`PUT /robot-instances/{id}/model`); `None` = never swapped. See ADR-069.
    #[schema(value_type = Option<Object>)]
    pub type_swapped_from: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Body of `PUT /robot-instances/{id}/model`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SwapRobotModel {
    /// The model the unit points at from now on — same kind as the current
    /// one, and not a generic model when the current one is real.
    pub model_id: Uuid,
}

/// Body of `POST /robot-instances` and of `PUT /robot-instances/{id}`, which
/// replaces the whole row.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertRobotInstance {
    pub model_id: Uuid,
    pub serial_number: String,
    pub capabilities_override: Option<Value>,
    pub capability_params_override: Option<Value>,
    /// PUT replaces the whole row: absent = `null`, which clears a stored pose. There is
    /// no PATCH-style tri-state (absent = keep, `null` = clear): a single form is the only
    /// writer, and it re-sends the fields it fetched and did not show.
    #[serde(default)]
    pub seed_pose: Option<Value>,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
}

/// `seed_pose` must be `{x, y, theta}` with numeric members when present: the same
/// shape check as the overlay's poses ([`super::validate_pose_value`]).
fn validate_seed_pose(pose: Option<&Value>) -> ApiResult<()> {
    match pose {
        None => Ok(()),
        Some(value) => super::validate_pose_value(value, "seed_pose"),
    }
}

/// Checks the unit's own capability parameters against the capabilities it
/// declares: its own list, or its model's when it has none.
async fn validate_params_override(
    pool: &sqlx::PgPool,
    body: &UpsertRobotInstance,
) -> ApiResult<()> {
    let Some(params) = &body.capability_params_override else {
        return Ok(());
    };
    let inherited: Option<Value> = if body.capabilities_override.is_some() {
        None
    } else {
        sqlx::query_scalar("SELECT capabilities FROM robot_models WHERE id = $1")
            .bind(body.model_id)
            .fetch_optional(pool)
            .await?
    };
    super::capabilities::validate_params(
        params,
        body.capabilities_override.as_ref().or(inherited.as_ref()),
        Subject::Robot,
    )
}

/// A robot goes by its serial. The fleet refuses a roster with a nameless robot
/// whole, so one saved blank would keep every other robot of it out too.
fn validate_serial(serial_number: &str) -> ApiResult<()> {
    if serial_number.trim().is_empty() {
        return Err(ApiError::Validation(
            "serial_number must not be empty".to_owned(),
        ));
    }
    Ok(())
}

/// `/robot-instances` routes: CRUD, batch creation, the model swap and the
/// robot's lifetime counters.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/robot-instances", get(list).post(create))
        .route("/robot-instances/batch", post(create_batch))
        .route(
            "/robot-instances/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/robot-instances/{id}/model", put(swap_model))
        .route("/robot-instances/{id}/counters", get(counters))
}

/// The writes on a robot's counters chain. Outside the master-data write gate:
/// they record maintenance on a robot rather than edit master data, and each
/// handler checks its own role.
pub fn counters_write_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/robot-instances/{id}/counters/part-replacements",
            post(replace_part),
        )
        .route(
            "/robot-instances/{id}/counters/baseline",
            post(set_baseline),
        )
        .route("/robot-instances/{id}/counters/restore", post(restore))
}

/// A part replacement a person records on a robot.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PartReplacement {
    /// The part's name in the robot's model, as its counters carry it.
    pub part: String,
    /// The new part's serial, when known.
    #[serde(default)]
    pub serial: Option<String>,
    /// The console's id for this replacement, the same on every retry of it,
    /// so the robot records it once however often it is sent. Minted here when
    /// absent, which makes each call a new replacement.
    #[serde(default)]
    pub request_id: Option<Uuid>,
}

/// A factory baseline a person sets on a robot.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct BaselineRequest {
    /// As [`PartReplacement::request_id`].
    #[serde(default)]
    pub request_id: Option<Uuid>,
}

/// Records that a part of the robot was replaced: the robot keeps what the old
/// part counted and counts the new one from zero, and the rows it made are
/// taken in at once. Manager or above, as other maintenance records are. See
/// ADR-091.
async fn replace_part(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    Json(body): Json<PartReplacement>,
) -> ApiResult<Json<crate::robot_counters::RobotCountersView>> {
    crate::auth::require_min_role(
        &user,
        crate::auth::MIN_MANAGER,
        codes::PERMISSION_PART_REPLACEMENT,
        "recording a part replacement requires the Manager role or above",
    )?;
    let part = body.part.trim().to_owned();
    if part.is_empty() {
        return Err(ApiError::Validation("part is required".to_owned()));
    }
    let serial = body
        .serial
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let write = crate::fleet_client::CountersWrite::ReplacePart {
        part: part.clone(),
        serial: serial.clone(),
        target: crate::fleet_client::CountersTarget::default(),
    };
    let detail = serde_json::json!({ "part": part, "serial": serial });
    counters_write(
        &state,
        &user,
        ip,
        id,
        body.request_id,
        write,
        "robot_counters.replace_part",
        detail,
    )
    .await
}

/// Makes the robot's values now its factory baseline, the "since delivery" its
/// counters are read against. Developer only: it is set once, at the factory.
/// See ADR-091.
async fn set_baseline(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    body: Option<Json<BaselineRequest>>,
) -> ApiResult<Json<crate::robot_counters::RobotCountersView>> {
    crate::auth::require_min_role(
        &user,
        crate::auth::MIN_DEVELOPER,
        codes::PERMISSION_FACTORY_BASELINE,
        "setting a robot's factory baseline requires the Developer role",
    )?;
    let body = body.map(|Json(b)| b).unwrap_or_default();
    let write = crate::fleet_client::CountersWrite::Baseline {
        target: crate::fleet_client::CountersTarget::default(),
    };
    counters_write(
        &state,
        &user,
        ip,
        id,
        body.request_id,
        write,
        "robot_counters.set_baseline",
        serde_json::json!({}),
    )
    .await
}

/// Gives a robot whose controller was replaced the counters it kept before:
/// the newest row held of its chain, which the robot adds to what its new
/// controller counted. Manager or above, as a part replacement is: both record
/// maintenance on the robot.
///
/// A new restore is meant for the controller connected now, which must be one
/// waiting for a restore and carry restores aimed at it; any other controller
/// refuses it. Its inputs are fixed when it is first recorded, and a retry
/// under the same request id sends them again whoever is connected. A request
/// recorded before restores named their target is not sent again: the console
/// asks a new one. See ADR-091.
// Each reason a restore cannot be asked is its own short arm with the code the
// console words; read in one place, they mirror the refusals of `ask`.
#[allow(
    clippy::too_many_lines,
    reason = "one arm per refusal, each a code the console words"
)]
async fn restore(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    body: Option<Json<BaselineRequest>>,
) -> ApiResult<Json<crate::robot_counters::RobotCountersView>> {
    use crate::robot_counters::restores::{self, AskRefusal};
    crate::auth::require_min_role(
        &user,
        crate::auth::MIN_MANAGER,
        codes::PERMISSION_COUNTERS_RESTORE,
        "restoring a robot's counters requires the Manager role or above",
    )?;
    let body = body.map(|Json(b)| b).unwrap_or_default();
    let request_id = body.request_id.unwrap_or_else(Uuid::new_v4);
    let refused = |code: &str, message: &str, retry_after_secs: u32| {
        ApiError::Refused(Box::new(crate::error::Refusal {
            status: axum::http::StatusCode::CONFLICT,
            message: message.to_owned(),
            code: code.to_owned(),
            params: std::collections::BTreeMap::new(),
            retry_after_secs,
        }))
    };
    if restores::recorded(&state.pool, id, request_id)
        .await?
        .is_none()
        && restore_recorded_before(&state, id, request_id).await?
    {
        return Err(refused(
            codes::ROBOT_COUNTERS_REQUEST_OUTDATED,
            "the restore was asked before restores named the controller they are meant for: ask a new one",
            0,
        ));
    }
    // Refused before the restore is recorded, under the request id's lock: a
    // record left behind would read as a restore whose outcome is unknown for
    // good.
    let asked = match restores::ask(&state.pool, id, request_id).await? {
        Ok(asked) => asked,
        Err(AskRefusal::RequestUsed) => {
            return Err(ApiError::Validation(
                "request_id was already used for another counters write".to_owned(),
            ));
        }
        Err(AskRefusal::NoCopy) => {
            return Err(refused(
                codes::ROBOT_COUNTERS_NO_COPY,
                "no counters of the robot are held to restore from",
                0,
            ));
        }
        Err(AskRefusal::NotConnected) => {
            return Err(refused(
                codes::ROBOT_COUNTERS_NOT_CONNECTED,
                "the robot is not heard, so the controller to restore is not known",
                5,
            ));
        }
        Err(AskRefusal::NeedsUpdate) => {
            return Err(refused(
                codes::ROBOT_COUNTERS_RESTORE_TARGET_UNSUPPORTED,
                "the robot's software does not carry restores aimed at a controller: update it first",
                0,
            ));
        }
        Err(AskRefusal::NotRestorable) => {
            return Err(refused(
                codes::ROBOT_COUNTERS_NOT_RESTORABLE,
                "the controller connected is not one waiting for a restore",
                0,
            ));
        }
    };
    let Some(head) = restores::copy_row(&state.pool, id, &asked).await? else {
        return Err(refused(
            codes::ROBOT_COUNTERS_NO_COPY,
            "the row the restore copies is no longer held",
            0,
        ));
    };
    let target = crate::fleet_client::CountersTarget {
        chain_id: asked.target_chain_id.clone(),
        host_id: asked.target_host_id.clone(),
    };
    let detail = serde_json::json!({
        "head_seq": asked.copy_seq,
        "head_hash": hex::encode(&asked.copy_hash),
        "continue_chain_id": asked.continue_chain_id,
        "target_chain_id": target.chain_id,
        "target_host_id": target.host_id,
    });
    let write = crate::fleet_client::CountersWrite::Restore {
        head,
        first_hash: asked.first_hash.clone(),
        copy_chain_id: Some(asked.copy_chain_id.clone()),
        continue_chain_id: asked.continue_chain_id.clone(),
        target,
    };
    counters_write(
        &state,
        &user,
        ip,
        id,
        Some(request_id),
        write,
        "robot_counters.restore",
        detail,
    )
    .await
}

/// Records who asked for `write` on robot `id`, then carries it out,
/// answering with the robot's counters as they now stand.
///
/// The record comes first and once per request id: the robot may carry the
/// write out and its answer be lost, and the rows it made, which name the
/// request, then still lead back to the person who asked. A retry under the
/// same id adds no record; an id first used for another write is refused, so
/// the robot's rows for that one are not taken as this one's.
///
/// A part replacement or baseline is meant for the controller connected when it
/// is first recorded, and its record keeps that target: a retry sends it to
/// that controller whoever is connected, so another controller refuses rather
/// than carrying it out a second time. None is recorded while no controller is
/// connected, and a record kept before writes named their target is not sent
/// again. A restore's target is fixed with its restore record.
///
/// The robot's refusal of the input is a validation error; a robot that cannot
/// be asked, does not carry the write, failed at it or answered for another is
/// a refusal with a code the console words.
// The handlers' parts are passed through once, and each way the robot's answer
// can fail is its own short arm with the code the console words.
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the handlers' extracted parts, passed through once; one arm per answer"
)]
async fn counters_write(
    state: &AppState,
    user: &AuthUser,
    ip: ClientIp,
    id: Uuid,
    request_id: Option<Uuid>,
    mut write: crate::fleet_client::CountersWrite,
    action: &str,
    mut detail: Value,
) -> ApiResult<Json<crate::robot_counters::RobotCountersView>> {
    use crate::fleet_client::CountersWrite;
    use crate::robot_counters::WriteError;
    use crate::robot_counters::restores::{Unnamed, unnamed};
    let known: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM robot_instances WHERE id = $1)")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    if !known {
        return Err(ApiError::NotFound);
    }
    let refused = |code: &str, message: String, retry_after_secs: u32| {
        ApiError::Refused(Box::new(crate::error::Refusal {
            status: axum::http::StatusCode::CONFLICT,
            message,
            code: code.to_owned(),
            params: std::collections::BTreeMap::new(),
            retry_after_secs,
        }))
    };
    let request_id = request_id.unwrap_or_else(Uuid::new_v4);
    let restore = matches!(write, CountersWrite::Restore { .. });
    let mut why_unnamed = None;
    if let Value::Object(map) = &mut detail {
        map.insert("request_id".to_owned(), Value::from(request_id.to_string()));
        if !restore {
            let link = crate::robot_counters::restores::link(&state.pool, id).await?;
            why_unnamed = unnamed(link.as_ref());
            if let (None, Some(link)) = (why_unnamed, link) {
                map.insert("target_chain_id".to_owned(), Value::from(link.chain_id));
                map.insert("target_host_id".to_owned(), Value::from(link.host_id));
            }
        }
    }
    // A first record names the controller the write is meant for, so one is
    // not made while no controller is known. A robot not heard is asked the
    // same id again once it is; one too old to name its controller is not
    // retried, as no retry helps until it is updated.
    if !restore && target_of(&detail).is_none() && !write_recorded(state, request_id).await? {
        return Err(match why_unnamed {
            Some(Unnamed::NeedsUpdate) => refused(
                codes::ROBOT_COUNTERS_UNSUPPORTED,
                "the robot's software is older than writes aimed at a controller: update it first"
                    .to_owned(),
                0,
            ),
            _ => refused(
                codes::ROBOT_COUNTERS_NOT_CONNECTED,
                "the robot is not heard, so the controller the write is meant for is not known"
                    .to_owned(),
                5,
            ),
        });
    }
    let held = record_request(state, user, &ip, id, request_id, action, &detail).await?;
    if !restore {
        let Some(target) = target_of(&held) else {
            return Err(refused(
                codes::ROBOT_COUNTERS_REQUEST_OUTDATED,
                "the write was recorded before writes named the controller they are meant for: ask a new one"
                    .to_owned(),
                0,
            ));
        };
        match &mut write {
            CountersWrite::ReplacePart { target: t, .. }
            | CountersWrite::Baseline { target: t } => {
                *t = target;
            }
            CountersWrite::Restore { .. } => {}
        }
    }
    let made = match crate::robot_counters::write(&state.pool, id, request_id, &write).await {
        Ok(made) => made,
        Err(WriteError::Refused(why)) => {
            if restore {
                crate::robot_counters::restores::refused(&state.pool, request_id).await?;
            }
            return Err(ApiError::coded(
                StatusCode::UNPROCESSABLE_ENTITY,
                codes::ROBOT_INSTANCE_COUNTERS_REFUSED,
                [("reason", why.clone())],
                why,
            ));
        }
        Err(WriteError::WrongController(why)) => {
            if restore {
                crate::robot_counters::restores::wrong_controller(&state.pool, request_id).await?;
            }
            return Err(refused(codes::ROBOT_COUNTERS_WRONG_CONTROLLER, why, 0));
        }
        Err(WriteError::RowRefused { message, reason }) => {
            return Err(ApiError::Refused(Box::new(crate::error::Refusal {
                status: axum::http::StatusCode::CONFLICT,
                message,
                code: codes::ROBOT_COUNTERS_ROW_REFUSED.to_owned(),
                params: std::collections::BTreeMap::from([("reason".to_owned(), reason)]),
                retry_after_secs: 0,
            })));
        }
        Err(WriteError::NoFleet) => {
            return Err(refused(
                codes::ROBOT_COUNTERS_NO_FLEET,
                "no running solution holds the robot".to_owned(),
                0,
            ));
        }
        Err(WriteError::NotConnected(why)) => {
            return Err(refused(codes::ROBOT_COUNTERS_NOT_CONNECTED, why, 5));
        }
        Err(WriteError::Unsupported(why)) => {
            return Err(refused(codes::ROBOT_COUNTERS_UNSUPPORTED, why, 0));
        }
        Err(WriteError::Failed(why) | WriteError::Fleet(why)) => {
            return Err(refused(codes::ROBOT_COUNTERS_FAILED, why, 5));
        }
        Err(WriteError::AnswerMismatch(why)) => {
            return Err(refused(codes::ROBOT_COUNTERS_ANSWER_MISMATCH, why, 0));
        }
        Err(WriteError::CopyStale(why)) => {
            return Err(refused(codes::ROBOT_COUNTERS_COPY_STALE, why, 0));
        }
        Err(WriteError::Database(why)) => return Err(ApiError::Internal(why)),
    };
    tracing::info!(robot = %id, request = %request_id, rows = ?made, action, "a robot carried out a counters write");
    crate::robot_counters::view(&state.pool, id)
        .await?
        .map(Json)
        .ok_or(ApiError::NotFound)
}

/// Records `user` asking for `action` under `request_id` on robot `id`, once:
/// a retry of the same write adds nothing, and an id already used for another
/// write, or on another robot, is refused. Returns the write's record as first
/// kept, whose fixed inputs every attempt sends.
async fn record_request(
    state: &AppState,
    user: &AuthUser,
    ip: &ClientIp,
    id: Uuid,
    request_id: Uuid,
    action: &str,
    detail: &Value,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 1))")
        .bind(request_id)
        .execute(&mut *tx)
        .await?;
    let held: Option<(String, Uuid, Value)> = sqlx::query_as(
        "SELECT action, target_id, detail FROM audit_log
          WHERE action IN ('robot_counters.replace_part', 'robot_counters.set_baseline',
                           'robot_counters.restore')
            AND detail ->> 'request_id' = $1
          ORDER BY id LIMIT 1",
    )
    .bind(request_id.to_string())
    .fetch_optional(&mut *tx)
    .await?;
    // A restore recorded under the id is the id's first use, whichever robot
    // it is on, until its own write is audited.
    let restored: Option<Uuid> = sqlx::query_scalar(
        "SELECT robot_instance_id FROM robot_counter_restores WHERE request_id = $1",
    )
    .bind(request_id)
    .fetch_optional(&mut *tx)
    .await?;
    if held.is_none()
        && restored.is_some_and(|robot| robot != id || action != "robot_counters.restore")
    {
        return Err(ApiError::Validation(
            "request_id was already used for another counters write".to_owned(),
        ));
    }
    match held {
        Some((held_action, held_robot, held_detail))
            if held_action == action && held_robot == id && same_write(&held_detail, detail) =>
        {
            Ok(held_detail)
        }
        Some(_) => Err(ApiError::Validation(
            "request_id was already used for another counters write".to_owned(),
        )),
        None => {
            crate::entities::audit::record(
                &mut *tx,
                user.user_id,
                action,
                "robot_instance",
                id,
                detail.clone(),
                ip.0.as_deref(),
            )
            .await?;
            tx.commit().await?;
            Ok(detail.clone())
        }
    }
}

/// Whether a counters write was recorded under `request_id`.
async fn write_recorded(state: &AppState, request_id: Uuid) -> ApiResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM audit_log
                         WHERE action IN ('robot_counters.replace_part',
                                          'robot_counters.set_baseline',
                                          'robot_counters.restore')
                           AND detail ->> 'request_id' = $1)",
    )
    .bind(request_id.to_string())
    .fetch_one(&state.pool)
    .await?)
}

/// The controller a write's record names as the one it is meant for; `None`
/// for a record kept before writes named one.
fn target_of(detail: &Value) -> Option<crate::fleet_client::CountersTarget> {
    let chain_id = detail.get("target_chain_id")?.as_str()?;
    let host_id = detail.get("target_host_id")?.as_str()?;
    (!chain_id.is_empty()).then(|| crate::fleet_client::CountersTarget {
        chain_id: chain_id.to_owned(),
        host_id: host_id.to_owned(),
    })
}

/// The fields of a counters write's record that name the write itself: the
/// part and serial replaced, the copy a restore sent.
const WRITE_FIELDS: [&str; 4] = ["part", "serial", "head_seq", "head_hash"];

/// Whether `held`, a write's record, names the same write as `asked`. Only
/// the write's own fields are compared, each where the record has it: a record
/// may also hold what the robot answered, or lack a field an earlier version
/// did not keep.
fn same_write(held: &Value, asked: &Value) -> bool {
    WRITE_FIELDS
        .iter()
        .all(|field| held.get(field).is_none_or(|h| asked.get(field) == Some(h)))
}

/// Whether a restore under `request_id` on robot `id` was recorded only in the
/// audit log, before restores named the controller they are meant for.
async fn restore_recorded_before(state: &AppState, id: Uuid, request_id: Uuid) -> ApiResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM audit_log
                         WHERE action = 'robot_counters.restore' AND target_id = $1
                           AND detail ->> 'request_id' = $2)",
    )
    .bind(id)
    .bind(request_id.to_string())
    .fetch_one(&state.pool)
    .await?)
}

/// The robot's lifetime counters as this server last took them in from its
/// fleet, and how far the chain behind them checks out. Open to every
/// authenticated role, like the other master-data reads. See ADR-091.
async fn counters(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<crate::robot_counters::RobotCountersView>> {
    crate::robot_counters::view(&state.pool, id)
        .await?
        .map(Json)
        .ok_or(ApiError::NotFound)
}

/// What a swap reads off a model.
#[derive(Debug, FromRow)]
struct ModelFacts {
    name: String,
    robot_kind: String,
    is_system: bool,
}

async fn model_facts(conn: &mut sqlx::PgConnection, id: Uuid) -> ApiResult<Option<ModelFacts>> {
    Ok(sqlx::query_as::<_, ModelFacts>(
        "SELECT name, robot_kind, is_system FROM robot_models WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Assignment rows name a model *and* its instances (`{ model_id, instances }`,
/// validated as a pair on write — `solutions::validate_assignments`). A swap
/// keeps the unit assigned, so the row moves with it: the id leaves the old
/// model's row (dropped when nothing is left in it) and joins the new model's
/// (created when there is none). Draft and live solutions only — a retired
/// solution is a frozen record. Returns how many solutions changed.
async fn move_assignment_rows(
    conn: &mut sqlx::PgConnection,
    unit: Uuid,
    from: Uuid,
    to: Uuid,
) -> ApiResult<u32> {
    let unit_id = unit.to_string();
    let from_id = from.to_string();
    let to_id = to.to_string();
    let named: Vec<(Uuid, Value)> = sqlx::query_as(
        "SELECT id, robot_assignments FROM solutions
         WHERE lifecycle <> 'retired' AND robot_assignments @> $1
         FOR UPDATE",
    )
    .bind(serde_json::json!([{ "instances": [unit_id] }]))
    .fetch_all(&mut *conn)
    .await?;
    let mut touched = 0;
    for (solution_id, mut assignments) in named {
        let Some(rows) = assignments.as_array_mut() else {
            continue;
        };
        let mut pulled = false;
        rows.retain_mut(|row| {
            if row.get("model_id").and_then(Value::as_str) != Some(from_id.as_str()) {
                return true;
            }
            let Some(ids) = row.get_mut("instances").and_then(Value::as_array_mut) else {
                return true;
            };
            let before = ids.len();
            ids.retain(|v| v.as_str() != Some(unit_id.as_str()));
            pulled |= ids.len() != before;
            // An emptied row names nobody any more, so it goes: rows only name units. See
            // ADR-073.
            !ids.is_empty()
        });
        if !pulled {
            continue;
        }
        let target = rows.iter_mut().find(|row| {
            row.get("model_id").and_then(Value::as_str) == Some(to_id.as_str())
                && row.get("instances").is_some_and(Value::is_array)
        });
        match target
            .and_then(|row| row.get_mut("instances"))
            .and_then(Value::as_array_mut)
        {
            Some(ids) => ids.push(Value::String(unit_id.clone())),
            None => rows.push(serde_json::json!({ "model_id": to_id, "instances": [unit_id] })),
        }
        sqlx::query(
            "UPDATE solutions SET robot_assignments = $2, version = version + 1, updated_at = now()
             WHERE id = $1",
        )
        .bind(solution_id)
        .bind(&assignments)
        .execute(&mut *conn)
        .await?;
        touched += 1;
    }
    Ok(touched)
}

/// `PUT /robot-instances/{id}/model`: the model swap. The unit keeps its id,
/// serial, pose, software and assignments and points at another model. See ADR-069.
///
/// Refused (409) when the kind differs (instance fields and drive options follow the
/// kind), when a real unit would go back to a generic model, or when the body names
/// the model it already has. The record of the swap lands in `type_swapped_from`.
///
/// The ADR's slot check (the new model must offer at least the slots the unit is
/// holding) is not enforced: nothing records yet which slot holds which payload.
async fn swap_model(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<SwapRobotModel>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let mut tx = state.pool.begin().await?;
    let current: Option<(Uuid, DateTime<Utc>)> =
        sqlx::query_as("SELECT model_id, updated_at FROM robot_instances WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((old_model, updated_at)) = current else {
        return Err(ApiError::NotFound);
    };
    // The row is locked above, so a token that does not match is stale, not missing.
    if expected.is_some_and(|at| at != updated_at) {
        return Err(ApiError::PreconditionFailed);
    }
    if body.model_id == old_model {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::ROBOT_INSTANCE_ALREADY_THIS_MODEL,
            [],
            "the unit already points at this model",
        ));
    }
    let from = model_facts(&mut tx, old_model)
        .await?
        .ok_or(ApiError::NotFound)?;
    let to = model_facts(&mut tx, body.model_id)
        .await?
        .ok_or_else(|| ApiError::Validation("unknown model_id".to_owned()))?;
    if to.robot_kind != from.robot_kind {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::ROBOT_INSTANCE_KIND_MISMATCH,
            [("name", to.name.clone())],
            format!(
                "a swap keeps the kind — the unit is a {} model, `{}` is {}",
                from.robot_kind, to.name, to.robot_kind
            ),
        ));
    }
    super::refuse_real_to_generic(
        from.is_system,
        to.is_system,
        codes::ROBOT_INSTANCE_REAL_TO_GENERIC,
        "model",
    )?;
    let moved = move_assignment_rows(&mut tx, id, old_model, body.model_id).await?;
    sqlx::query(
        "UPDATE robot_instances
         SET model_id = $2, type_swapped_from = $3, updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(body.model_id)
    .bind(super::type_swap_record(old_model, &from.name, user.user_id))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    // The unit's model, and with it its declared capabilities, changed under any
    // fleet that runs it, the same as an instance edit (ADR-039). `moved` is only for
    // the log: a unit on no roster resyncs to a no-op by hash.
    tracing::debug!(unit = %id, from = %old_model, to = %body.model_id, solutions = moved, "robot model swapped");
    crate::fleet_client::resync_running_solutions(&state.pool, crate::fleet_client::Scope::Robots)
        .await;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn fetch(state: &AppState, id: Uuid) -> ApiResult<Option<RobotInstance>> {
    Ok(
        sqlx::query_as::<_, RobotInstance>("SELECT * FROM robot_instance_rows WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?,
    )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<RobotInstance>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

/// Body of `POST /robot-instances/batch`: `count` units of one model in one go.
///
/// All rows or none: a taken serial answers 409 with the list and leaves nothing
/// behind. Without a `serial_prefix` the model's own prefix applies, and without that
/// the solution-wide default setting.
#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchRobotInstances {
    pub model_id: Uuid,
    /// Organization label for every unit; `null` = none.
    pub organization_id: Option<Uuid>,
    /// Initial pose for every unit; `null` = not set.
    #[serde(default)]
    pub seed_pose: Option<Value>,
    #[serde(flatten)]
    pub serials: super::batch::SerialSpec,
}

async fn create_batch(
    State(state): State<AppState>,
    Json(body): Json<BatchRobotInstances>,
) -> ApiResult<(StatusCode, Json<Vec<RobotInstance>>)> {
    validate_seed_pose(body.seed_pose.as_ref())?;
    let model_prefix: Option<Option<String>> =
        sqlx::query_scalar("SELECT serial_prefix FROM robot_models WHERE id = $1")
            .bind(body.model_id)
            .fetch_optional(&state.pool)
            .await?;
    let Some(model_prefix) = model_prefix else {
        return Err(ApiError::Validation("unknown model_id".to_owned()));
    };
    let default_prefix = match model_prefix.filter(|p| !p.trim().is_empty()) {
        Some(prefix) => prefix,
        None => {
            super::settings::batch_prefix(&state.pool, super::settings::BATCH_PREFIX_ROBOT).await?
        }
    };
    let serials = body.serials.serials(&default_prefix)?;
    let mut tx = state.pool.begin().await?;
    let taken: Vec<String> = sqlx::query_scalar(
        "SELECT serial_number FROM robot_instances WHERE serial_number = ANY($1) ORDER BY 1",
    )
    .bind(&serials)
    .fetch_all(&mut *tx)
    .await?;
    if !taken.is_empty() {
        return Err(super::batch::taken(&taken));
    }
    let mut ids = Vec::with_capacity(serials.len());
    for serial in &serials {
        ids.push(
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO robot_instances (model_id, serial_number, seed_pose, organization_id)
                 VALUES ($1, $2, $3, $4)
                 RETURNING id",
            )
            .bind(body.model_id)
            .bind(serial)
            .bind(&body.seed_pose)
            .bind(body.organization_id)
            .fetch_one(&mut *tx)
            .await?,
        );
    }
    tx.commit().await?;
    let mut rows = Vec::with_capacity(ids.len());
    for id in ids {
        rows.push(fetch(&state, id).await?.ok_or(ApiError::NotFound)?);
    }
    Ok((StatusCode::CREATED, Json(rows)))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertRobotInstance>,
) -> ApiResult<(StatusCode, Json<RobotInstance>)> {
    validate_serial(&body.serial_number)?;
    validate_seed_pose(body.seed_pose.as_ref())?;
    super::capabilities::validate_optional(body.capabilities_override.as_ref(), Subject::Robot)?;
    validate_params_override(&state.pool, &body).await?;
    let id = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO robot_instances
            (model_id, serial_number, capabilities_override, capability_params_override,
             seed_pose, organization_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id",
    )
    .bind(body.model_id)
    .bind(&body.serial_number)
    .bind(&body.capabilities_override)
    .bind(&body.capability_params_override)
    .bind(&body.seed_pose)
    .bind(body.organization_id)
    .fetch_one(&state.pool)
    .await?;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertRobotInstance>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    validate_serial(&body.serial_number)?;
    validate_seed_pose(body.seed_pose.as_ref())?;
    super::capabilities::validate_optional(body.capabilities_override.as_ref(), Subject::Robot)?;
    validate_params_override(&state.pool, &body).await?;
    let updated = sqlx::query_scalar::<_, Uuid>(
        "UPDATE robot_instances SET
            model_id = $2, serial_number = $3, capabilities_override = $4,
            capability_params_override = $5, seed_pose = $6,
            organization_id = $8, updated_at = now()
         WHERE id = $1 AND ($7::timestamptz IS NULL OR updated_at = $7)
         RETURNING id",
    )
    .bind(id)
    .bind(body.model_id)
    .bind(&body.serial_number)
    .bind(&body.capabilities_override)
    .bind(&body.capability_params_override)
    .bind(&body.seed_pose)
    .bind(expected)
    .bind(body.organization_id)
    .fetch_optional(&state.pool)
    .await?;
    match updated {
        Some(id) => {
            // A unit's declared capabilities just changed; a running fleet learns it now,
            // not at the next restart. See ADR-039.
            crate::fleet_client::resync_running_solutions(
                &state.pool,
                crate::fleet_client::Scope::Robots,
            )
            .await;
            let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
            Ok(json_with_etag(row.updated_at, row))
        }
        None => Err(stale_or_missing(&state.pool, "robot_instances", id).await),
    }
}

/// `DELETE /robot-instances/{id}`: 409 while a software update of the robot is
/// unfinished. The update's record goes with the robot, and with it the way to
/// end the hold the fleet keeps for that update.
///
/// 409 too while the assignments of a live or running solution name the robot: its fleet
/// would drop it from the roster and, once it is not heard, take the place it stands at
/// for free and send others there. A person takes it out of the assignments first.
async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let mut tx = state.pool.begin().await?;
    // The robot is locked first: a new update record waits on this row (its
    // foreign key), so none slips in between the check and the delete.
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM robot_instances
          WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)
          FOR UPDATE",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    if locked.is_none() {
        return Err(stale_or_missing(&mut *tx, "robot_instances", id).await);
    }
    // Unfinished: waiting, installing or failed, or settled with the outcome the
    // fleet has not answered for.
    let unfinished: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sw_update_signals
          WHERE robot_instance_id = $1
            AND (status IN ('pending', 'installing', 'failed') OR fleet_reported_at IS NULL)",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if unfinished > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::ROBOT_INSTANCE_UPDATES_UNFINISHED,
            [("count", unfinished.to_string())],
            format!(
                "this robot has {unfinished} unfinished software update(s) — finish them in the \
                 update history first"
            ),
        ));
    }
    // Before any solution row: a promotion holds this and then locks the rows in another
    // order than the one below.
    crate::solution_fleets::lock(&mut tx).await?;
    // The assignments have no FK behind them (they are JSON). A save of one locks its
    // robots, so it has either committed by now or waits for this delete and is refused.
    // Every solution that names the robot is held, whatever it stands at: a start or a
    // promotion under way locks nothing but its row, and is waited for or waits.
    let naming: Vec<(String, bool)> = sqlx::query_as(
        "SELECT name, lifecycle = 'live' OR state LIKE 'Running%' OR state = 'Stopping'
           FROM solutions
          WHERE robot_assignments @> $1
          ORDER BY id
          FOR SHARE",
    )
    .bind(serde_json::json!([{ "instances": [id] }]))
    .fetch_all(&mut *tx)
    .await?;
    let mut assigned: Vec<String> = naming
        .into_iter()
        .filter_map(|(name, in_use)| in_use.then_some(name))
        .collect();
    assigned.sort_unstable();
    if !assigned.is_empty() {
        let names = assigned.join(", ");
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::ROBOT_INSTANCE_ASSIGNED,
            [
                ("count", assigned.len().to_string()),
                ("names", names.clone()),
            ],
            format!(
                "this robot is assigned in {} live or running solution(s): {names} — take it out \
                 of their robot assignments first",
                assigned.len()
            ),
        ));
    }
    sqlx::query("DELETE FROM robot_instances WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|err| {
            still_held(
                err,
                &[(
                    "sw_instances_robot_instance_id_fkey",
                    codes::ROBOT_INSTANCE_HAS_INSTALL,
                    "a software install is bound to this robot — delete it first",
                )],
            )
        })?;
    tx.commit().await?;
    // The unit is gone from master data, so its declaration leaves the running
    // fleets too. See ADR-039.
    crate::fleet_client::resync_running_solutions(&state.pool, crate::fleet_client::Scope::Robots)
        .await;
    Ok(StatusCode::NO_CONTENT)
}

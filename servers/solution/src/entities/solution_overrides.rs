//! `solution_overrides`: the live layer of `enabled`. See ADR-068.
//!
//! `enabled` is the one attribute a running site changes without a promotion. When a
//! piece of equipment goes in for repair, the link past it has to be cut so robots
//! stop going near it; without this layer that means editing the layout and
//! promoting, which is a release for a repair.
//!
//! So it lives in two layers. The **design value** sits in the overlay, freezes into
//! the world pack at promotion and changes in the editor; this **operational
//! override** attaches to the live solution, changes from the fleet map and takes
//! effect at once. The effective value is the override when one exists and the
//! design value otherwise, which makes `DELETE` the way back to the design rather
//! than a second "restore" verb.
//!
//! The live overlay is never touched: the world-pack hash stays the identity of the
//! design, and "what is off right now" is this list.
//!
//! **Six kinds**: zone, node, link, port, equipment and robot. Only `robot` has no
//! design layer; robots reach a solution by assignment, not by layout. A robot is
//! named by its instance id, so correcting its serial leaves it as it was set.
//! Its row also outlives its removal from master data: it may still be connected,
//! and must not come back into service by that.
//!
//! **Who and when**: Manager or above, live solutions only, while the fleet has
//! taken the solution's start (ADR-084), and every write lands in `audit_log`.
//! Each committed change is then pushed to the running Fleet.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::audit;
use super::solutions::fetch_solution;
use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp, require_override_write};
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;

/// The objects an override may name. Mirrored by the DB CHECK; the constraint is
/// the backstop, this gives the 422 message.
const KINDS: [&str; 6] = ["zone", "node", "link", "port", "equipment", ROBOT];

/// The one kind that is not a layout object.
const ROBOT: &str = "robot";

/// One override, as the fleet console lists it.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SolutionOverride {
    pub solution_id: Uuid,
    /// One of `KINDS`.
    pub kind: String,
    /// What the override names, and it differs by kind.
    ///
    /// For the five layout objects it is the **overlay object's id**: the uuid the editor
    /// stamps, which is what the fleet's world IR carries.
    ///
    /// For a robot it is the **instance id** (`robot_instances.id`) in lower-case
    /// hyphenated form. A write naming no robot is refused.
    pub object_id: String,
    /// The value that overrides the design one. Usually `false`, but a design
    /// value of `false` can be overridden back on.
    pub enabled: bool,
    /// Why it was set, in the operator's words. Optional — a repair often needs
    /// no explanation on the spot, and demanding one would make people type
    /// nothing useful.
    pub reason: Option<String>,
    pub changed_by: Option<Uuid>,
    /// Derived: the list shows a name, not an id. `null` when the account is gone;
    /// the audit log still has the name it was set under.
    pub changed_by_name: Option<String>,
    pub changed_at: DateTime<Utc>,
}

/// Body of `PUT /solutions/{id}/overrides/{kind}/{object_id}`: the value and,
/// optionally, why. A blank `reason` is stored as none.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetOverride {
    pub enabled: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

/// `/solutions/{id}/overrides` routes: the list, and set or clear one override.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/solutions/{id}/overrides", get(list))
        .route("/solutions/{id}/overrides/delivery", get(delivery))
        .route(
            "/solutions/{id}/overrides/{kind}/{object_id}",
            axum::routing::put(set).delete(clear),
        )
}

/// Every override on this solution, newest change first.
///
/// Not paged: this is "what is turned off right now", and a site with enough
/// of those to need paging has a bigger problem than a scrollbar.
async fn list(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    _user: AuthUser,
) -> ApiResult<Json<Vec<SolutionOverride>>> {
    // 404 for an unknown solution rather than an empty list: "no overrides" and "no
    // such solution" are different answers.
    fetch_solution(&state, id).await?;
    let rows = sqlx::query_as::<_, SolutionOverride>(
        "SELECT o.solution_id, o.kind, o.object_id, o.enabled, o.reason,
                o.changed_by, u.username AS changed_by_name, o.changed_at
         FROM solution_overrides o
         LEFT JOIN users u ON u.id = o.changed_by
         WHERE o.solution_id = $1
         ORDER BY o.changed_at DESC, o.kind, o.object_id",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

/// Whether the running fleet has this solution's overrides.
///
/// The list above is what the Solution saved; this says whether the fleet acts
/// on it yet. While it is behind, the console says so next to the list.
async fn delivery(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    _user: AuthUser,
) -> ApiResult<Json<crate::override_delivery::OverrideDelivery>> {
    fetch_solution(&state, id).await?;
    let ready = crate::fleet_client::fleet_ready(&state.pool, id)
        .await
        .map_err(fleet_state_unknown)?;
    Ok(Json(
        crate::override_delivery::status(&state.pool, id, ready).await?,
    ))
}

/// Set (or replace) one override.
///
/// Live solutions only: a draft's `enabled` is edited in the layout editor,
/// where it belongs, and letting a draft carry overrides would give the same
/// value two homes before anything was even running.
async fn set(
    State(state): State<AppState>,
    Path((id, kind, object_id)): Path<(Uuid, String, String)>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<SetOverride>,
) -> ApiResult<Json<SolutionOverride>> {
    require_override_write(&user)?;
    let kind = check_kind(&kind)?;
    let object_id = check_object_id(kind, &object_id)?;
    let send = require_live(&state, id).await?;
    let reason = body.reason.and_then(|r| {
        let trimmed = r.trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    });

    let mut tx = state.pool.begin().await?;
    let serial = robot_serial(&mut tx, kind, &object_id).await?;
    if kind == ROBOT && serial.is_none() {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::OVERRIDE_ROBOT_UNKNOWN,
            [("id", object_id.clone())],
            format!("no robot has the id `{object_id}`"),
        ));
    }
    sqlx::query(
        "INSERT INTO solution_overrides
            (solution_id, kind, object_id, enabled, reason, changed_by, changed_at)
         VALUES ($1, $2, $3, $4, $5, $6, now())
         ON CONFLICT (solution_id, kind, object_id) DO UPDATE
            SET enabled = EXCLUDED.enabled,
                reason = EXCLUDED.reason,
                changed_by = EXCLUDED.changed_by,
                changed_at = now()",
    )
    .bind(id)
    .bind(kind)
    .bind(&object_id)
    .bind(body.enabled)
    .bind(&reason)
    .bind(user.user_id)
    .execute(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "solution.override.set",
        "solution",
        id,
        with_serial(
            serde_json::json!({
                "kind": kind,
                "object_id": object_id,
                "enabled": body.enabled,
                "reason": reason,
            }),
            serial,
        ),
        ip.0.as_deref(),
    )
    .await?;
    crate::override_delivery::bump(&mut tx, id).await?;
    tx.commit().await?;
    // Notify after the commit. Whether the fleet accepts it does not decide this
    // write; a send it missed is retried and shown as not yet with the fleet.
    if send {
        crate::fleet_client::notify_overrides_changed(&state.pool, id).await;
    }

    Ok(Json(read_one(&state, id, kind, &object_id).await?))
}

/// Remove one override — the object goes back to its design value.
///
/// Idempotent: clearing what is already clear is the state the caller asked
/// for, so it answers 204 rather than 404. A robot is named by its id here too,
/// whether or not master data still has it.
async fn clear(
    State(state): State<AppState>,
    Path((id, kind, object_id)): Path<(Uuid, String, String)>,
    user: AuthUser,
    ip: ClientIp,
) -> ApiResult<StatusCode> {
    require_override_write(&user)?;
    let kind = check_kind(&kind)?;
    let object_id = check_object_id(kind, &object_id)?;
    let send = require_live(&state, id).await?;

    let mut tx = state.pool.begin().await?;
    let removed = sqlx::query(
        "DELETE FROM solution_overrides
         WHERE solution_id = $1 AND kind = $2 AND object_id = $3",
    )
    .bind(id)
    .bind(kind)
    .bind(&object_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    // Only record what happened. An audit row for a no-op would make the log
    // say someone changed something when nobody did.
    if removed > 0 {
        let serial = robot_serial(&mut tx, kind, &object_id).await?;
        audit::record(
            &mut *tx,
            user.user_id,
            "solution.override.clear",
            "solution",
            id,
            with_serial(
                serde_json::json!({ "kind": kind, "object_id": object_id }),
                serial,
            ),
            ip.0.as_deref(),
        )
        .await?;
        crate::override_delivery::bump(&mut tx, id).await?;
    }
    tx.commit().await?;
    // Nothing removed, nothing to notify: the live layer is unchanged.
    if removed > 0 && send {
        crate::fleet_client::notify_overrides_changed(&state.pool, id).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Read back the row we just wrote, with the author's name joined in.
async fn read_one(
    state: &AppState,
    id: Uuid,
    kind: &str,
    object_id: &str,
) -> ApiResult<SolutionOverride> {
    sqlx::query_as::<_, SolutionOverride>(
        "SELECT o.solution_id, o.kind, o.object_id, o.enabled, o.reason,
                o.changed_by, u.username AS changed_by_name, o.changed_at
         FROM solution_overrides o
         LEFT JOIN users u ON u.id = o.changed_by
         WHERE o.solution_id = $1 AND o.kind = $2 AND o.object_id = $3",
    )
    .bind(id)
    .bind(kind)
    .bind(object_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)
}

/// Names the vocabulary in the refusal: an unknown kind is a typo or an old
/// client, and either way the caller needs to see the six.
fn check_kind(kind: &str) -> ApiResult<&'static str> {
    KINDS
        .iter()
        .find(|known| **known == kind)
        .copied()
        .ok_or_else(|| {
            ApiError::Validation(format!(
                "unknown override kind `{kind}` — expected one of {}",
                KINDS.join(", ")
            ))
        })
}

/// The id a row is stored under. A robot is named by its instance id, kept in
/// lower-case hyphenated form so that one robot has one row. Any other object's
/// id is kept as sent; the column is `VARCHAR(200)`, and refusing a longer one
/// here beats a 500 from the driver.
fn check_object_id(kind: &str, object_id: &str) -> ApiResult<String> {
    let trimmed = object_id.trim();
    if trimmed.is_empty() {
        return Err(ApiError::Validation(
            "object_id must not be empty".to_owned(),
        ));
    }
    if trimmed.chars().count() > 200 {
        return Err(ApiError::Validation(
            "object_id is longer than 200 characters".to_owned(),
        ));
    }
    if kind != ROBOT {
        return Ok(trimmed.to_owned());
    }
    Uuid::parse_str(trimmed)
        .map(|robot| robot.to_string())
        .map_err(|_| {
            ApiError::Validation(format!(
                "a robot override names the robot by its id, and `{trimmed}` is not one"
            ))
        })
}

/// The serial the robot `object_id` goes by. `None` for another kind, or when
/// master data has no such robot.
async fn robot_serial(
    conn: &mut sqlx::PgConnection,
    kind: &str,
    object_id: &str,
) -> Result<Option<String>, sqlx::Error> {
    if kind != ROBOT {
        return Ok(None);
    }
    sqlx::query_scalar("SELECT serial_number FROM robot_instances WHERE id = $1::uuid")
        .bind(object_id)
        .fetch_optional(conn)
        .await
}

/// An audit entry's `detail` with the robot's serial of the time, so the history
/// reads without looking the id up.
fn with_serial(mut detail: serde_json::Value, serial: Option<String>) -> serde_json::Value {
    if let Some(serial) = serial {
        detail["serial_number"] = serde_json::Value::String(serial);
    }
    detail
}

/// Overrides are an operating surface, so they exist only where operating
/// happens. The refusal says where the value is changed instead.
///
/// A stopped solution takes them and only keeps them: the next start's
/// `InitFleet` carries them. That is when a site repairs, and a link closed for
/// the repair is closed the moment the line starts again. What is refused
/// `fleet_not_ready` is the time a running solution's start has not finished
/// (ADR-084 D2), so a change is never overtaken by the start's own layer.
/// Returns whether the change is to be sent now: only while the solution runs,
/// so a stopped one's change never reaches a fleet serving another solution.
async fn require_live(state: &AppState, id: Uuid) -> ApiResult<bool> {
    let solution = fetch_solution(state, id).await?;
    if solution.lifecycle != "live" {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::OVERRIDE_LIVE_ONLY,
            [],
            "only a live solution carries operational overrides — a draft's `enabled` \
             is edited in the layout editor",
        ));
    }
    if !solution.state.starts_with("Running") {
        return Ok(false);
    }
    if !crate::fleet_client::fleet_ready(&state.pool, id)
        .await
        .map_err(fleet_state_unknown)?
    {
        return Err(fleet_not_ready());
    }
    Ok(true)
}

/// The refusal when the solution's fleet session cannot be read.
pub(crate) fn fleet_state_unknown(reason: String) -> ApiError {
    ApiError::coded(
        StatusCode::CONFLICT,
        codes::OVERRIDE_FLEET_STATE_UNKNOWN,
        [("reason", reason.clone())],
        reason,
    )
}

/// The refusal while the solution's fleet does not take operating changes:
/// the solution is not running, or its start has not finished.
pub(crate) fn fleet_not_ready() -> ApiError {
    ApiError::Refused(Box::new(crate::error::Refusal {
        status: StatusCode::CONFLICT,
        message: "the fleet is not ready for this solution: it is not running, or its start \
                  has not finished"
            .to_owned(),
        code: codes::FLEET_NOT_READY.to_owned(),
        params: std::collections::BTreeMap::new(),
        retry_after_secs: 0,
    }))
}

/// What a promotion did with the outgoing live's overrides.
#[derive(Debug, Default)]
pub(crate) struct Carried {
    /// Rows that moved and still point at an object of the new drawing.
    pub kept: u64,
    /// Rows the new drawing has no object for. Deleted, and named here
    /// (`{kind, object_id, reason}`) so the promotion record still says what was off and
    /// why.
    pub dropped: Vec<serde_json::Value>,
}

/// Hands the overrides to the solution that is taking over the site.
///
/// A re-promotion keeps them: a repair that is not finished is still not finished
/// under the new design. They **move** rather than copy; a retired solution's
/// overrides would otherwise show up as a second "off right now" list that nobody
/// can act on.
///
/// Object ids survive because a clone copies the overlay verbatim, ids and all. A
/// row whose object the new drawing does not have (deleted in the editor, a port key
/// the type no longer declares, an unrelated lineage) is dropped here. A live
/// drawing is frozen, so this is the one moment an object can vanish, and an "off"
/// that points at nothing would only sit in the list as a bare id. Robots are not
/// drawing objects (they are named by instance id) and are kept regardless. See
/// ADR-068.
///
/// # Errors
///
/// Propagates the transaction's error.
pub(crate) async fn carry_across_promotion(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    from: Uuid,
    to: Uuid,
) -> ApiResult<Carried> {
    // The incoming solution was a draft, and a draft cannot hold overrides, but
    // clearing first makes the move total instead of trusting that.
    sqlx::query("DELETE FROM solution_overrides WHERE solution_id = $1")
        .bind(to)
        .execute(&mut **tx)
        .await?;
    let moved =
        sqlx::query("UPDATE solution_overrides SET solution_id = $1 WHERE solution_id = $2")
            .bind(to)
            .bind(from)
            .execute(&mut **tx)
            .await?
            .rows_affected();
    // The overlay names its collections by the plural of the kind (`zone` to
    // `zones`, `equipment` to `equipments`). A solution with no overlay row yet is an
    // empty drawing, so every drawing-object row goes.
    let dropped: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "DELETE FROM solution_overrides AS o
         WHERE o.solution_id = $1 AND o.kind <> 'robot'
           AND NOT EXISTS (
               SELECT 1
               FROM overlays AS ov,
                    jsonb_array_elements(coalesce(ov.data -> (o.kind || 's'), '[]'::jsonb)) AS obj
               WHERE ov.solution_id = o.solution_id AND obj ->> 'id' = o.object_id)
         RETURNING o.kind, o.object_id, o.reason",
    )
    .bind(to)
    .fetch_all(&mut **tx)
    .await?;
    // The incoming solution's fleet has yet to hear of what it took over; its
    // start carries the layer and marks it delivered.
    if moved > 0 {
        crate::override_delivery::bump(tx, to).await?;
    }
    let kept = moved.saturating_sub(dropped.len() as u64);
    let dropped = dropped
        .into_iter()
        .map(|(kind, object_id, reason)| {
            serde_json::json!({ "kind": kind, "object_id": object_id, "reason": reason })
        })
        .collect();
    Ok(Carried { kept, dropped })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_six_kinds_are_the_vocabulary() {
        for kind in ["zone", "node", "link", "port", "equipment", "robot"] {
            assert_eq!(check_kind(kind).expect("known"), kind);
        }
        let message = check_kind("aisle").unwrap_err().to_string();
        assert!(message.contains("aisle"), "names what was sent: {message}");
        assert!(message.contains("equipment"), "lists the six: {message}");
    }

    #[test]
    fn object_ids_are_trimmed_and_bounded() {
        assert_eq!(check_object_id("node", "  n-1  ").expect("trimmed"), "n-1");
        assert!(
            check_object_id("node", "   ").is_err(),
            "empty after trimming"
        );
        assert!(
            check_object_id("node", &"x".repeat(201)).is_err(),
            "over the column"
        );
        assert!(
            check_object_id("node", &"x".repeat(200)).is_ok(),
            "at the column"
        );
    }

    #[test]
    fn a_robot_object_id_is_a_uuid_in_one_spelling() {
        let robot = Uuid::new_v4();
        let spelled = format!(" {} ", robot.simple().to_string().to_uppercase());
        assert_eq!(
            check_object_id("robot", &spelled).expect("an id"),
            robot.to_string()
        );
        assert!(check_object_id("robot", "AMR-07").is_err(), "a serial");
    }
}

//! `users`: user master data and credentials.
//!
//! Passwords are accepted in plaintext on write and bcrypt-hashed at once; the hash
//! is never serialized back out. Delete is logical: the row moves to state `Deleted`
//! and its username stays taken, but for an account that signed up and was never
//! activated ([`super::signups`]), whose row goes. Authentication and the account-lock fields
//! (`failed_login_count`, `locked_until`) are handled in [`crate::auth`].
//!
//! Reads are open to every authenticated role. Every write needs Administrator or
//! above, and the actor must reach both the role it assigns and the target's current
//! role: an Administrator can neither create nor act on a Developer.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::audit;
use crate::app::AppState;
use crate::auth::{
    AuthUser, ClientIp, STATE_INACTIVE, hash_password, require_role_within_reach,
    require_user_admin, reserved_username, valid_role, validate_password, validate_username,
};
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
};

const SPEC: ListSpec = ListSpec {
    table: "users",
    sortable: &["username", "role", "state", "created_at", "updated_at"],
    filter_exact: &[
        ("role", ExactKind::Text),
        ("state", ExactKind::Text),
        ("organization_id", ExactKind::Uuid),
    ],
    filter_like: &["username"],
};

/// Requires the target account's current role to be within the actor's reach.
///
/// Every write that acts on an existing account needs it, password and lock
/// included, or an Administrator could reset a Developer's password and sign in as
/// that Developer. A missing or deleted target passes here; the write that follows
/// answers 404.
async fn require_target_within_reach(
    conn: &mut sqlx::PgConnection,
    user: &AuthUser,
    id: Uuid,
    code: &str,
    what: &str,
) -> ApiResult<()> {
    let role: Option<String> = sqlx::query_scalar(
        "SELECT role FROM users WHERE id = $1 AND state <> 'Deleted' FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    match role.as_deref() {
        Some(role) => require_role_within_reach(user, role, code, what),
        None => Ok(()),
    }
}

/// Disambiguates a zero-row conditional write on `users`: a live (non-deleted) row
/// still exists, so the `If-Match` predicate failed (412); a missing or logically
/// deleted row is 404. The generic `page::stale_or_missing` would report a deleted
/// user as 412.
async fn stale_or_missing_user(state: &AppState, id: Uuid) -> ApiError {
    let exists: Result<Option<i32>, sqlx::Error> =
        sqlx::query_scalar("SELECT 1 FROM users WHERE id = $1 AND state <> 'Deleted'")
            .bind(id)
            .fetch_optional(&state.pool)
            .await;
    match exists {
        Ok(Some(_)) => ApiError::PreconditionFailed,
        Ok(None) => ApiError::NotFound,
        Err(err) => err.into(),
    }
}

/// A user account as the reads return it; the password hash never leaves the server.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    /// Present so `SELECT *` maps cleanly; never leaves the server.
    #[serde(skip_serializing)]
    #[schema(ignore)]
    pub password_hash: String,
    /// Of an `Inactive` account the lowest one, which it is not given: its activation names
    /// the role.
    pub role: String,
    /// `Active`; `Inactive` = it signed up and waits for `PUT /users/{id}/activation`; or
    /// `Deleted`.
    pub state: String,
    /// Organization the account belongs to. Nullable in the database: the console
    /// requires it on the user form, but that is an operating policy, not a schema
    /// invariant, and a NOT NULL here would force a sentinel organization onto every
    /// future import path.
    pub organization_id: Option<Uuid>,
    /// Free-text contact (extension, phone, mail). Of an `Inactive` account only user
    /// administrators are told it; it is `null` for anyone else.
    pub contact: Option<String>,
    /// Free-text note on the account, at most [`NOTE_MAX_CHARS`] characters.
    pub note: Option<String>,
    pub failed_login_count: i32,
    /// End of the auto-lock window after repeated failed logins, or the far-future
    /// end of an administrator's lock (`PUT /users/{id}/lock`). `null` or past = not
    /// locked.
    pub locked_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Body of `POST /users`. `role` must be one the caller can assign.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateUser {
    pub username: String,
    pub password: String,
    pub role: String,
    /// Organization label; optional on the wire (see [`User::organization_id`]).
    pub organization_id: Option<Uuid>,
    #[serde(default)]
    pub contact: Option<String>,
    /// Free-text note, at most [`NOTE_MAX_CHARS`] characters; blank = none.
    #[serde(default)]
    pub note: Option<String>,
}

/// Body of `PUT /users/{id}`: replaces the account's fields, the password only when
/// one is sent. A field left out is cleared as if sent `null`, the password
/// aside: a client sends every field it shows, or what it does not show is lost.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUser {
    pub username: String,
    pub role: String,
    /// Optional: when present the password is rotated, when absent it is kept.
    pub password: Option<String>,
    /// Organization label; `null` or left out clears it.
    pub organization_id: Option<Uuid>,
    /// `null` or left out clears it.
    #[serde(default)]
    pub contact: Option<String>,
    /// Free-text note, at most [`NOTE_MAX_CHARS`] characters; `null`, blank or
    /// left out clears it.
    #[serde(default)]
    pub note: Option<String>,
}

/// Body of `PUT /users/{id}/password`: an administrator sets a new password.
/// There is no reset mail; sites are intranets.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetPassword {
    pub password: String,
}

/// Body of `PUT /users/{id}/lock`: lock or unlock an account by hand. Either way
/// the failed-login count restarts at zero.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetLock {
    pub locked: bool,
}

/// One row of a user's history (`GET /users/{id}/activities`): what this account
/// did, newest first, with the lane the console filters by.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UserActivity {
    pub id: i64,
    /// `login` (`auth.*` actions), `permission` (an update that changed the role) or
    /// `action` (the rest).
    pub kind: String,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<Uuid>,
    pub detail: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
}

/// The activity lanes the console filters by (`?kind=`).
const ACTIVITY_KINDS: &[&str] = &["login", "action", "permission"];

/// SQL deriving the lane from the audit row — one place, so the filter and the
/// label a row carries cannot disagree.
const ACTIVITY_LANE: &str = "CASE
        WHEN action LIKE 'auth.%' THEN 'login'
        WHEN action = 'user.update' AND COALESCE((detail->>'role_changed')::boolean, false)
            THEN 'permission'
        ELSE 'action'
     END";

/// `/users` routes: CRUD, password, lock and activity history.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(list).post(create))
        .route("/users/{id}", get(get_one).put(update).delete(delete))
        .route("/users/{id}/password", put(set_password))
        .route("/users/{id}/lock", put(set_lock))
        .route("/users/{id}/activities", get(activities))
}

/// Far-future sentinel for an administrator's lock: the login path already
/// honours `locked_until`, so a manual lock needs no second mechanism.
fn indefinite_lock() -> DateTime<Utc> {
    chrono::DateTime::<Utc>::MAX_UTC
}

/// `row` as `user` may read it: what someone wrote to the administrators to get an account is
/// not told to everyone who has one.
fn as_read_by(user: &AuthUser, mut row: User) -> User {
    if row.state == STATE_INACTIVE && require_user_admin(user).is_err() {
        row.contact = None;
    }
    row
}

/// Refuses to change an account that signed up and is not activated yet: its activation gives
/// it its role, and says so in the trail.
async fn refuse_awaiting(conn: &mut sqlx::PgConnection, id: Uuid) -> ApiResult<()> {
    let waits: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND state = $2)")
            .bind(id)
            .bind(STATE_INACTIVE)
            .fetch_one(conn)
            .await?;
    if waits {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::USER_AWAITING_ACTIVATION,
            [],
            "the account signed up and is not activated yet — activate it first",
        ));
    }
    Ok(())
}

fn tidy(value: Option<String>) -> Option<String> {
    value.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// The longest note an account takes, in characters.
pub const NOTE_MAX_CHARS: usize = 1_000;

/// The note as stored: trimmed, blank as none, refused past [`NOTE_MAX_CHARS`].
fn tidy_note(value: Option<String>) -> ApiResult<Option<String>> {
    let note = tidy(value);
    match &note {
        Some(text) if text.chars().count() > NOTE_MAX_CHARS => Err(ApiError::Validation(format!(
            "note is longer than {NOTE_MAX_CHARS} characters"
        ))),
        _ => Ok(note),
    }
}

async fn set_password(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    Json(body): Json<SetPassword>,
) -> ApiResult<StatusCode> {
    require_user_admin(&user)?;
    validate_password(&body.password)?;
    let hash = hash_password(&body.password).await?;
    let mut tx = state.pool.begin().await?;
    require_target_within_reach(
        &mut tx,
        &user,
        id,
        codes::PERMISSION_SET_PASSWORD,
        "setting the password of an account holding",
    )
    .await?;
    refuse_awaiting(&mut tx, id).await?;
    let updated = sqlx::query(
        "UPDATE users SET password_hash = $2, updated_at = now()
         WHERE id = $1 AND state <> 'Deleted'",
    )
    .bind(id)
    .bind(&hash)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        tx.rollback().await?;
        return Err(ApiError::NotFound);
    }
    audit::record(
        &mut *tx,
        user.user_id,
        "user.password_change",
        "user",
        id,
        serde_json::json!({ "by": user.user_id }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_lock(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    Json(body): Json<SetLock>,
) -> ApiResult<Response> {
    require_user_admin(&user)?;
    if body.locked && id == user.user_id {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::USER_LOCK_SELF,
            [],
            "cannot lock your own account",
        ));
    }
    let mut tx = state.pool.begin().await?;
    require_target_within_reach(
        &mut tx,
        &user,
        id,
        codes::PERMISSION_LOCK_ACCOUNT,
        "locking an account holding",
    )
    .await?;
    refuse_awaiting(&mut tx, id).await?;
    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET locked_until = $2, failed_login_count = 0, updated_at = now()
         WHERE id = $1 AND state <> 'Deleted'
         RETURNING *",
    )
    .bind(id)
    .bind(body.locked.then(indefinite_lock))
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(ApiError::NotFound);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        if body.locked {
            "user.lock"
        } else {
            "user.unlock"
        },
        "user",
        row.id,
        serde_json::json!({ "username": row.username }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(json_with_etag(row.updated_at, row))
}

/// `GET /users/{id}/activities?page&page_size&kind=`: the account's own trail
/// from `audit_log` (`user_id` = actor; logins, failed ones included, are recorded
/// with the account as its own actor). The lane is derived in SQL
/// ([`ACTIVITY_LANE`]) so the filter and the label cannot disagree.
///
/// The trail holds failed logins and role changes, so another account's trail is
/// for user administrators (Administrator and above); everyone may read their own.
async fn activities(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<UserActivity>>> {
    if id != user.user_id {
        require_user_admin(&user)?;
    }
    let params = PageParams::from_query(&raw)?;
    let kind = match raw.get("kind").map(String::as_str) {
        None | Some("") => None,
        Some(k) if ACTIVITY_KINDS.contains(&k) => Some(k.to_owned()),
        Some(k) => {
            return Err(ApiError::BadRequest(format!(
                "unknown kind '{k}' — one of {}",
                ACTIVITY_KINDS.join(", ")
            )));
        }
    };
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id = $1)")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    if !exists {
        return Err(ApiError::NotFound);
    }
    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM (SELECT {ACTIVITY_LANE} AS kind FROM audit_log WHERE user_id = $1) t
         WHERE $2::text IS NULL OR kind = $2"
    ))
    .bind(id)
    .bind(&kind)
    .fetch_one(&state.pool)
    .await?;
    let items = sqlx::query_as::<_, UserActivity>(&format!(
        "SELECT id, kind, action, target_type, target_id, detail, created_at FROM (
            SELECT id, {ACTIVITY_LANE} AS kind, action, target_type, target_id, detail, created_at
            FROM audit_log WHERE user_id = $1) t
         WHERE $2::text IS NULL OR kind = $2
         ORDER BY created_at DESC, id DESC
         LIMIT $3 OFFSET $4"
    ))
    .bind(id)
    .bind(&kind)
    .bind(params.page_size)
    .bind(params.page * params.page_size)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(Paged {
        items,
        page: params.page,
        page_size: params.page_size,
        total,
    }))
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<User>>> {
    let params = PageParams::from_query(&raw)?;
    let mut page: Paged<User> = fetch_page(&state.pool, &SPEC, &params, None).await?;
    page.items = page
        .items
        .into_iter()
        .map(|row| as_read_by(&user, row))
        .collect();
    Ok(Json(page))
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, as_read_by(&user, row)))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<CreateUser>,
) -> ApiResult<(StatusCode, Json<User>)> {
    require_user_admin(&user)?;
    if !valid_role(&body.role) {
        return Err(ApiError::Validation(format!("unknown role: {}", body.role)));
    }
    require_role_within_reach(
        &user,
        &body.role,
        codes::PERMISSION_ASSIGN_ROLE,
        "assigning",
    )?;
    validate_username(&body.username)?;
    validate_password(&body.password)?;
    let note = tidy_note(body.note.clone())?;
    let password_hash = hash_password(&body.password).await?;
    // The account change and its audit row commit together: user management is a
    // privilege-granting surface, so it gets the same governance trail as solution
    // lifecycle transitions.
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, User>(
        "INSERT INTO users (username, password_hash, role, organization_id, contact, note)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING *",
    )
    .bind(&body.username)
    .bind(&password_hash)
    .bind(&body.role)
    .bind(body.organization_id)
    .bind(tidy(body.contact.clone()))
    .bind(note)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "user.create",
        "user",
        row.id,
        serde_json::json!({ "username": row.username, "role": row.role }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// Whether `id` is currently the last active Administrator: the non-retryable
/// reason a guarded users UPDATE can match zero rows.
///
/// Run only on that rare zero-row path, since a pre-check on the happy path would be
/// both racy and an extra round trip. One combined query, so the two facts cannot
/// disagree with each other under concurrency.
async fn is_last_active_admin(state: &AppState, id: Uuid) -> ApiResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT (SELECT role = ANY($2) FROM users WHERE id = $1 AND state <> 'Deleted')
                IS NOT DISTINCT FROM TRUE
            AND NOT EXISTS (SELECT 1 FROM users
                            WHERE id <> $1 AND state <> 'Deleted' AND role = ANY($2))",
    )
    .bind(id)
    .bind(guarded_roles())
    .fetch_one(&state.pool)
    .await?)
}

/// The role whose last active holder cannot be deleted or moved to another role,
/// bindable as a `TEXT[]` parameter.
///
/// It is exactly the role the bootstrap re-seeder counts
/// ([`crate::BOOTSTRAP_GUARD_ROLE`]): without it the next start would seed the
/// default account again. Developer does not count, even though it outranks
/// Administrator: it is the supplier seat that leaves at handover.
fn guarded_roles() -> Vec<String> {
    vec![crate::BOOTSTRAP_GUARD_ROLE.to_owned()]
}

#[allow(
    clippy::too_many_lines,
    reason = "one guard after another around a single write"
)]
async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpdateUser>,
) -> ApiResult<Response> {
    require_user_admin(&user)?;
    let expected = expected_updated_at(&headers)?;
    if !valid_role(&body.role) {
        return Err(ApiError::Validation(format!("unknown role: {}", body.role)));
    }
    require_role_within_reach(
        &user,
        &body.role,
        codes::PERMISSION_ASSIGN_ROLE,
        "assigning",
    )?;
    // Renaming TO a reserved name is rejected, but a row that already holds one (the
    // bootstrap `admin`) may keep it; otherwise rotating that account's password would
    // be impossible. The exemption is exact-match only: login and the unique index are
    // case-sensitive, so a case-changed variant ('admin' to 'ADMIN') is a real rename
    // and must be rejected. Deleted rows are excluded so this pre-check keeps the 404
    // contract of `stale_or_missing_user`.
    if reserved_username(&body.username) {
        let current: Option<String> =
            sqlx::query_scalar("SELECT username FROM users WHERE id = $1 AND state <> 'Deleted'")
                .bind(id)
                .fetch_optional(&state.pool)
                .await?;
        match current {
            Some(current) if current == body.username => {}
            // Always an error here: this branch is only reached for reserved names.
            Some(_) => validate_username(&body.username)?,
            None => return Err(ApiError::NotFound),
        }
    } else {
        validate_username(&body.username)?;
    }
    if let Some(password) = body.password.as_deref() {
        validate_password(password)?;
    }

    // Rotate the password only when one was supplied; otherwise leave it. A single
    // statement with COALESCE keeps this to one round trip. The `state <> 'Deleted'`
    // guard prevents reviving a logically deleted user.
    //
    // The last predicate is the atomic role-change guard: the new role is still
    // Administrator, or the target never was one, or another active Administrator
    // remains. Moving the last Administrator off the role would make the next start
    // seed the default account again.
    let new_hash = match body.password.as_deref() {
        Some(password) => Some(hash_password(password).await?),
        None => None,
    };
    let password_rotated = new_hash.is_some();
    let mut tx = state.pool.begin().await?;
    refuse_awaiting(&mut tx, id).await?;
    // The role before the write, so the audit row can say whether this was a
    // permission change (the `permission` lane of the user's history).
    let previous_role: Option<String> =
        sqlx::query_scalar("SELECT role FROM users WHERE id = $1 AND state <> 'Deleted'")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    // The account's *current* role must also be within reach; otherwise an
    // Administrator could demote a Developer to Operator and the assignment rule above
    // would be hollow.
    if let Some(previous) = previous_role.as_deref() {
        require_role_within_reach(
            &user,
            previous,
            codes::PERMISSION_EDIT_ACCOUNT,
            "editing an account holding",
        )?;
    }
    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET
            username = $2,
            role = $3,
            password_hash = COALESCE($4, password_hash),
            organization_id = $7,
            contact = $8,
            note = $9,
            updated_at = now()
         WHERE id = $1 AND state <> 'Deleted'
           AND ($5::timestamptz IS NULL OR updated_at = $5)
           AND ($3 = ANY($6) OR role <> ALL($6)
                OR EXISTS (SELECT 1 FROM users other
                           WHERE other.id <> users.id AND other.state <> 'Deleted'
                             AND other.role = ANY($6)))
         RETURNING *",
    )
    .bind(id)
    .bind(&body.username)
    .bind(&body.role)
    .bind(new_hash)
    .bind(expected)
    .bind(guarded_roles())
    .bind(body.organization_id)
    .bind(tidy(body.contact.clone()))
    .bind(tidy_note(body.note.clone())?)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        // Zero rows: the demotion guard, a stale If-Match, or a gone row. Report the
        // guard first: it is the non-retryable condition, and a 412 would send the client
        // into a refetch-and-retry loop against a guard that never lifts.
        if body.role != crate::BOOTSTRAP_GUARD_ROLE && is_last_active_admin(&state, id).await? {
            return Err(ApiError::coded(
                StatusCode::CONFLICT,
                codes::USER_LAST_ADMINISTRATOR_ROLE,
                [],
                "cannot move the last Administrator to another role",
            ));
        }
        return Err(stale_or_missing_user(&state, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "user.update",
        "user",
        row.id,
        serde_json::json!({
            "username": row.username,
            "role": row.role,
            "role_changed": previous_role.as_deref() != Some(row.role.as_str()),
            "password_rotated": password_rotated,
        }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(json_with_etag(row.updated_at, row))
}

/// Removes `id` when it is an account that signed up and was never activated, which frees its
/// name for the next one who asks. What was recorded with it as the actor, its failed logins,
/// stays without one. The username when it was removed.
async fn turn_down(
    conn: &mut sqlx::PgConnection,
    id: Uuid,
    expected: Option<DateTime<Utc>>,
) -> Result<Option<String>, sqlx::Error> {
    let waits: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM users WHERE id = $1 AND state = $2
            AND ($3::timestamptz IS NULL OR updated_at = $3) FOR UPDATE",
    )
    .bind(id)
    .bind(STATE_INACTIVE)
    .bind(expected)
    .fetch_optional(&mut *conn)
    .await?;
    if waits.is_none() {
        return Ok(None);
    }
    sqlx::query("UPDATE audit_log SET user_id = NULL WHERE user_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    sqlx::query_scalar("DELETE FROM users WHERE id = $1 RETURNING username")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
}

/// Logical delete: the row moves to state `Deleted` and the username stays taken,
/// so it cannot be registered again. A missing or already deleted row is a 404. One that
/// waits for its activation is turned down instead ([`turn_down`]).
async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    require_user_admin(&user)?;
    let expected = expected_updated_at(&headers)?;
    // Guarded on the server, not only by the console's disabled icons: no
    // self-delete, and no deleting the last Administrator (the bootstrap re-seeder
    // would bring back the default account, a downgrade disguised as recovery).
    if id == user.user_id {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::USER_DELETE_SELF,
            [],
            "cannot delete your own account",
        ));
    }
    let mut tx = state.pool.begin().await?;
    require_target_within_reach(
        &mut tx,
        &user,
        id,
        codes::PERMISSION_DELETE_ACCOUNT,
        "deleting an account holding",
    )
    .await?;
    if let Some(username) = turn_down(&mut tx, id, expected).await? {
        audit::record(
            &mut *tx,
            user.user_id,
            "user.signup_refuse",
            "user",
            id,
            serde_json::json!({ "username": username }),
            ip.0.as_deref(),
        )
        .await?;
        tx.commit().await?;
        return Ok(StatusCode::NO_CONTENT);
    }
    let deleted: Option<(Uuid, String)> = sqlx::query_as(
        "UPDATE users SET state = 'Deleted', updated_at = now()
         WHERE id = $1 AND state = 'Active'
           AND ($2::timestamptz IS NULL OR updated_at = $2)
           AND (role <> ALL($3)
                OR EXISTS (SELECT 1 FROM users other
                           WHERE other.id <> users.id AND other.state <> 'Deleted'
                             AND other.role = ANY($3)))
         RETURNING id, username",
    )
    .bind(id)
    .bind(expected)
    .bind(guarded_roles())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((_, username)) = deleted else {
        tx.rollback().await?;
        // Zero rows: the guard predicate, a stale If-Match, or a gone row. Report the
        // guard first: it is the non-retryable condition.
        if is_last_active_admin(&state, id).await? {
            return Err(ApiError::coded(
                StatusCode::CONFLICT,
                codes::USER_LAST_ADMINISTRATOR_DELETE,
                [],
                "cannot delete the last Administrator",
            ));
        }
        return Err(stale_or_missing_user(&state, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "user.delete",
        "user",
        id,
        serde_json::json!({ "username": username }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

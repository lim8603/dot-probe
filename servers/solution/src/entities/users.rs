//! `users` — user master data + credentials (`data_model.md` §2.1).
//!
//! Passwords are accepted in plaintext on write and immediately bcrypt-hashed;
//! the hash is never serialized back out. Delete is logical (BR-SOL-05): the row
//! moves to state `Deleted` and its username stays taken. Authentication and the
//! account-lock fields (`failed_login_count`, `locked_until`) are handled in
//! [`crate::auth`].

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::audit;
use crate::app::AppState;
use crate::auth::{
    AuthUser, ClientIp, MIN_ADMINISTRATOR, hash_password, require_user_admin, reserved_username,
    role_at_least, roles_at_least, valid_role, validate_password, validate_username,
};
use crate::error::{ApiError, ApiResult};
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

/// Disambiguate a zero-row conditional write on `users`: a live (non-deleted)
/// row still exists ⇒ the `If-Match` predicate failed (412); missing or
/// logically deleted ⇒ 404 (BR-SOL-05 semantics, unlike the generic
/// `page::stale_or_missing` which would report a deleted user as 412).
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

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    /// Present so `SELECT *` maps cleanly; never leaves the server.
    #[serde(skip_serializing)]
    #[schema(ignore)]
    pub password_hash: String,
    pub role: String,
    pub state: String,
    /// Organization label (ADR-030). Nullable in the database — the console
    /// requires it on the user form, but that is an operating policy, not a
    /// schema invariant, and a NOT NULL here would force a sentinel
    /// organization onto every future import path.
    pub organization_id: Option<Uuid>,
    pub failed_login_count: i32,
    pub locked_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateUser {
    pub username: String,
    pub password: String,
    pub role: String,
    /// Organization label; optional on the wire (see [`User::organization_id`]).
    pub organization_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUser {
    pub username: String,
    pub role: String,
    /// Optional — when present, the password is rotated; when absent, kept.
    pub password: Option<String>,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
}

/// `/users` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(list).post(create))
        .route("/users/{id}", get(get_one).put(update).delete(delete))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<User>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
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
    validate_username(&body.username)?;
    validate_password(&body.password)?;
    let password_hash = hash_password(&body.password)?;
    // Account change + its audit row commit together (#097 B1) — user
    // management is a privilege-granting surface, so it gets the same
    // governance trail as solution lifecycle transitions.
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, User>(
        "INSERT INTO users (username, password_hash, role, organization_id)
         VALUES ($1, $2, $3, $4)
         RETURNING *",
    )
    .bind(&body.username)
    .bind(&password_hash)
    .bind(&body.role)
    .bind(body.organization_id)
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

/// Whether `id` is currently the last active admin-capable account — the
/// non-retryable reason a guarded users UPDATE can match zero rows (#088
/// carry-over). Run only on that rare zero-row path (#101 Sage — a happy-path
/// pre-check was both racy and an extra round-trip); one combined query so
/// the two facts cannot disagree with each other under concurrency.
async fn is_last_active_admin(state: &AppState, id: Uuid) -> ApiResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT (SELECT role = ANY($2) FROM users WHERE id = $1 AND state <> 'Deleted')
                IS NOT DISTINCT FROM TRUE
            AND NOT EXISTS (SELECT 1 FROM users
                            WHERE id <> $1 AND state <> 'Deleted' AND role = ANY($2))",
    )
    .bind(id)
    .bind(admin_roles())
    .fetch_one(&state.pool)
    .await?)
}

/// Every admin-capable role, bindable as a `TEXT[]` parameter. Derived from the
/// ladder so a new rung cannot leave this guard behind (#142).
fn admin_roles() -> Vec<String> {
    roles_at_least(MIN_ADMINISTRATOR)
}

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
    // Renaming TO a reserved name is rejected, but a row that already holds
    // one (the bootstrap `admin`) may keep it — otherwise rotating that
    // account's password would be impossible. The exemption is exact-match
    // only: login and the unique index are case-sensitive, so a case-changed
    // variant ('admin' → 'ADMIN') is a real rename and must be rejected.
    // Deleted rows are excluded so this pre-check keeps the 404 contract of
    // `stale_or_missing_user` (BR-SOL-05).
    if reserved_username(&body.username) {
        let current: Option<String> =
            sqlx::query_scalar("SELECT username FROM users WHERE id = $1 AND state <> 'Deleted'")
                .bind(id)
                .fetch_optional(&state.pool)
                .await?;
        match current {
            Some(current) if current == body.username => {}
            // Always an error here — this branch is only reached for reserved names.
            Some(_) => validate_username(&body.username)?,
            None => return Err(ApiError::NotFound),
        }
    }
    if let Some(password) = body.password.as_deref() {
        validate_password(password)?;
    }

    // Rotate the password only when one was supplied; otherwise leave it. A
    // single statement with COALESCE keeps this to one round-trip. The
    // `state <> 'Deleted'` guard prevents reviving a logically-deleted user
    // (BR-SOL-05). The last predicate is the atomic demotion guard (#088
    // carry-over): the new role keeps admin capability, or the target never
    // had it, or another active admin remains — demoting the last
    // admin-capable account would strand user management behind the
    // bootstrap re-seeder.
    let new_hash = body.password.as_deref().map(hash_password).transpose()?;
    let password_rotated = new_hash.is_some();
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET
            username = $2,
            role = $3,
            password_hash = COALESCE($4, password_hash),
            organization_id = $7,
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
    .bind(admin_roles())
    .bind(body.organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        // Zero rows: the demotion guard, a stale If-Match, or a gone row.
        // Report the guard first — it is the non-retryable condition (#101
        // Sage: falling straight to 412 sent clients into a futile
        // refetch-and-retry loop against a guard that never lifts).
        if !role_at_least(&body.role, MIN_ADMINISTRATOR) && is_last_active_admin(&state, id).await?
        {
            return Err(ApiError::Conflict(
                "cannot demote the last administrator-capable account".to_owned(),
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
            "password_rotated": password_rotated,
        }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(json_with_etag(row.updated_at, row))
}

/// Logical delete (BR-SOL-05): move to state `Deleted`; the username stays taken
/// so the same id/username cannot be re-registered. A no-op on an already
/// deleted or missing row is a 404.
async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    require_user_admin(&user)?;
    let expected = expected_updated_at(&headers)?;
    // Server-side guards the client only mirrored as disabled icons until now
    // (#088 carry-over): no self-delete, and no deleting the last
    // admin-capable account (the bootstrap re-seeder would resurrect
    // admin/admin — a downgrade disguised as recovery).
    if id == user.user_id {
        return Err(ApiError::Conflict(
            "cannot delete your own account".to_owned(),
        ));
    }
    let mut tx = state.pool.begin().await?;
    let deleted: Option<(Uuid, String)> = sqlx::query_as(
        "UPDATE users SET state = 'Deleted', updated_at = now()
         WHERE id = $1 AND state <> 'Deleted'
           AND ($2::timestamptz IS NULL OR updated_at = $2)
           AND (role <> ALL($3)
                OR EXISTS (SELECT 1 FROM users other
                           WHERE other.id <> users.id AND other.state <> 'Deleted'
                             AND other.role = ANY($3)))
         RETURNING id, username",
    )
    .bind(id)
    .bind(expected)
    .bind(admin_roles())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((_, username)) = deleted else {
        tx.rollback().await?;
        // Zero rows: the guard predicate, a stale If-Match, or a gone row.
        // Report the guard first — it is the non-retryable condition.
        if is_last_active_admin(&state, id).await? {
            return Err(ApiError::Conflict(
                "cannot delete the last administrator-capable account".to_owned(),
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

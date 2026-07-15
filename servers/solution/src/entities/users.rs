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

use crate::app::AppState;
use crate::auth::{
    AuthUser, hash_password, require_user_admin, reserved_username, valid_role, validate_password,
    validate_username,
};
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
};

const SPEC: ListSpec = ListSpec {
    table: "users",
    sortable: &["username", "role", "state", "created_at", "updated_at"],
    filter_exact: &[("role", ExactKind::Text), ("state", ExactKind::Text)],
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
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUser {
    pub username: String,
    pub role: String,
    /// Optional — when present, the password is rotated; when absent, kept.
    pub password: Option<String>,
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
    Json(body): Json<CreateUser>,
) -> ApiResult<(StatusCode, Json<User>)> {
    require_user_admin(&user)?;
    if !valid_role(&body.role) {
        return Err(ApiError::Validation(format!("unknown role: {}", body.role)));
    }
    validate_username(&body.username)?;
    validate_password(&body.password)?;
    let password_hash = hash_password(&body.password)?;
    let row = sqlx::query_as::<_, User>(
        "INSERT INTO users (username, password_hash, role)
         VALUES ($1, $2, $3)
         RETURNING *",
    )
    .bind(&body.username)
    .bind(&password_hash)
    .bind(&body.role)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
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
    // (BR-SOL-05).
    let new_hash = body.password.as_deref().map(hash_password).transpose()?;
    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET
            username = $2,
            role = $3,
            password_hash = COALESCE($4, password_hash),
            updated_at = now()
         WHERE id = $1 AND state <> 'Deleted'
           AND ($5::timestamptz IS NULL OR updated_at = $5)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.username)
    .bind(&body.role)
    .bind(new_hash)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_etag(row.updated_at, row)),
        None => Err(stale_or_missing_user(&state, id).await),
    }
}

/// Logical delete (BR-SOL-05): move to state `Deleted`; the username stays taken
/// so the same id/username cannot be re-registered. A no-op on an already
/// deleted or missing row is a 404.
async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    require_user_admin(&user)?;
    let expected = expected_updated_at(&headers)?;
    let result = sqlx::query(
        "UPDATE users SET state = 'Deleted', updated_at = now()
         WHERE id = $1 AND state <> 'Deleted'
           AND ($2::timestamptz IS NULL OR updated_at = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing_user(&state, id).await);
    }
    Ok(StatusCode::NO_CONTENT)
}

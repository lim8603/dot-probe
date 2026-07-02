//! `users` — user master data + credentials (`data_model.md` §2.1).
//!
//! Passwords are accepted in plaintext on write and immediately bcrypt-hashed;
//! the hash is never serialized back out. Delete is logical (BR-SOL-05): the row
//! moves to state `Deleted` and its username stays taken. Authentication and the
//! account-lock fields (`failed_login_count`, `locked_until`) are handled in
//! [`crate::auth`].

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, hash_password, require_user_admin, valid_role, validate_password};
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Serialize, FromRow)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    /// Present so `SELECT *` maps cleanly; never leaves the server.
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub role: String,
    pub state: String,
    pub failed_login_count: i32,
    pub locked_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateUser {
    pub username: String,
    pub password: String,
    pub role: String,
}

#[derive(Debug, Deserialize)]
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

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<User>>> {
    let rows = sqlx::query_as::<_, User>("SELECT * FROM users ORDER BY created_at")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<User>> {
    let row = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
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
    Json(body): Json<UpdateUser>,
) -> ApiResult<Json<User>> {
    require_user_admin(&user)?;
    if !valid_role(&body.role) {
        return Err(ApiError::Validation(format!("unknown role: {}", body.role)));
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
         RETURNING *",
    )
    .bind(id)
    .bind(&body.username)
    .bind(&body.role)
    .bind(new_hash)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

/// Logical delete (BR-SOL-05): move to state `Deleted`; the username stays taken
/// so the same id/username cannot be re-registered. A no-op on an already
/// deleted or missing row is a 404.
async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    require_user_admin(&user)?;
    let result =
        sqlx::query("UPDATE users SET state = 'Deleted', updated_at = now() WHERE id = $1 AND state <> 'Deleted'")
            .bind(id)
            .execute(&state.pool)
            .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

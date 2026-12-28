//! Accounts people ask for themselves: signing up before login, and the
//! administrator's activation that gives such an account its role.
//!
//! An account that signed up is `Inactive`. It is given no token until it is
//! activated, whatever its password. Its row holds the lowest role until then, as
//! the column takes no blank; the role that counts is the one the activation names.
//!
//! Signing up is the one write open to anyone who reaches the server, so at most
//! [`MAX_PENDING`] accounts wait at a time: past that it is refused before a password
//! is hashed. One is taken after another, so that many at once neither pass that bound nor
//! hash passwords on every core. An administrator who turns one down deletes it, which removes the row
//! and frees the name (`users::delete`).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::put;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use super::audit;
use super::users::User;
use crate::app::AppState;
use crate::auth::{
    AuthUser, ClientIp, LOWEST_ROLE, STATE_ACTIVE, STATE_INACTIVE, hash_password,
    require_role_within_reach, require_user_admin, valid_role, validate_password,
    validate_username,
};
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::json_with_etag;

/// How many accounts may wait for activation at a time.
pub const MAX_PENDING: i64 = 100;

/// Held from the count of those who wait until the account is in. Waiting for it takes no
/// database connection.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The longest contact an account takes, in characters.
const CONTACT_MAX_CHARS: usize = 300;

/// Body of `POST /auth/signup`, which needs no token.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SignUp {
    pub username: String,
    pub password: String,
    /// Free-text contact (extension, phone, mail), so that an administrator can tell who
    /// asks; blank = none.
    #[serde(default)]
    pub contact: Option<String>,
}

/// The account that was asked for. It cannot sign in before an administrator activates it.
#[derive(Debug, Serialize, ToSchema)]
pub struct SignedUp {
    pub username: String,
}

/// Body of `PUT /users/{id}/activation`: what an account that signed up is given.
#[derive(Debug, Deserialize, ToSchema)]
pub struct Activate {
    /// One the caller can assign.
    pub role: String,
    pub organization_id: Option<Uuid>,
}

/// `/users/{id}/activation`. The other route is among the public ones of [`crate::auth`].
pub fn routes() -> Router<AppState> {
    Router::new().route("/users/{id}/activation", put(activate))
}

/// `POST /api/v1/auth/signup`: 201 with an account that waits for activation. 409
/// `user.username_taken`, also for the name of a deleted account; 429
/// `auth.signups_full` while [`MAX_PENDING`] wait.
pub(crate) async fn sign_up(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<SignUp>,
) -> ApiResult<(StatusCode, Json<SignedUp>)> {
    validate_username(&body.username)?;
    validate_password(&body.password)?;
    let contact = body
        .contact
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    if contact
        .as_ref()
        .is_some_and(|text| text.chars().count() > CONTACT_MAX_CHARS)
    {
        return Err(ApiError::Validation(format!(
            "contact is longer than {CONTACT_MAX_CHARS} characters"
        )));
    }
    // On a task of its own: one who hangs up would end the wait here, and let the next one in
    // while the hash still runs or the commit is still on its way.
    tokio::spawn(take_in(
        state.pool,
        body.username,
        body.password,
        contact,
        ip,
    ))
    .await
    .map_err(|e| ApiError::Internal(format!("signing up failed: {e}")))?
}

/// Makes the account that was asked for, unless as many as may wait already do.
async fn take_in(
    pool: PgPool,
    username: String,
    password: String,
    contact: Option<String>,
    ip: ClientIp,
) -> ApiResult<(StatusCode, Json<SignedUp>)> {
    let _turn = ONE_AT_A_TIME.lock().await;
    // Both before the hash, which costs a few hundred milliseconds of CPU. The unique
    // index still decides between this and an administrator who makes the same name.
    let (pending, taken): (i64, bool) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM users WHERE state = $1),
                EXISTS (SELECT 1 FROM users WHERE username = $2)",
    )
    .bind(STATE_INACTIVE)
    .bind(&username)
    .fetch_one(&pool)
    .await?;
    if pending >= MAX_PENDING {
        return Err(ApiError::coded(
            StatusCode::TOO_MANY_REQUESTS,
            codes::AUTH_SIGNUPS_FULL,
            [("max", MAX_PENDING.to_string())],
            format!(
                "{MAX_PENDING} accounts already wait for activation — an administrator activates \
                 or deletes some first"
            ),
        ));
    }
    if taken {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::USER_USERNAME_TAKEN,
            [],
            "username is taken",
        ));
    }
    let password_hash = hash_password(&password).await?;
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, role, state, contact)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(&username)
    .bind(&password_hash)
    .bind(LOWEST_ROLE)
    .bind(STATE_INACTIVE)
    .bind(contact)
    .fetch_one(&mut *tx)
    .await?;
    // Nobody is signed in, so the trail names no actor.
    audit::record(
        &mut *tx,
        None,
        "user.signup",
        "user",
        id,
        serde_json::json!({ "username": username }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(SignedUp { username })))
}

/// `PUT /api/v1/users/{id}/activation`: gives an account that signed up its role and
/// organization, from when on it can sign in. 409 `user.not_awaiting_activation` for any
/// other account, which `PUT /users/{id}` changes.
async fn activate(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    Json(body): Json<Activate>,
) -> ApiResult<Response> {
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
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, User>(
        "UPDATE users
            SET state = $2, role = $3, organization_id = $4, failed_login_count = 0,
                locked_until = NULL, updated_at = now()
          WHERE id = $1 AND state = $5
          RETURNING *",
    )
    .bind(id)
    .bind(STATE_ACTIVE)
    .bind(&body.role)
    .bind(body.organization_id)
    .bind(STATE_INACTIVE)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        let active: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND state = $2)")
                .bind(id)
                .bind(STATE_ACTIVE)
                .fetch_one(&mut *tx)
                .await?;
        return Err(if active {
            ApiError::coded(
                StatusCode::CONFLICT,
                codes::USER_NOT_AWAITING_ACTIVATION,
                [],
                "the account is active already",
            )
        } else {
            ApiError::NotFound
        });
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "user.activate",
        "user",
        row.id,
        serde_json::json!({ "username": row.username, "role": row.role }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(json_with_etag(row.updated_at, row))
}

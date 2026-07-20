//! REST error type — maps domain/database failures to HTTP responses.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// Errors surfaced by the Solution REST API.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// The requested row does not exist.
    #[error("not found")]
    NotFound,

    /// A malformed request (e.g. a missing multipart field or bad encoding).
    #[error("{0}")]
    BadRequest(String),

    /// Authentication failed — missing/invalid credentials or token (TASK-136).
    #[error("{0}")]
    Unauthorized(String),

    /// Authenticated but not permitted to perform the action (TASK-136).
    #[error("{0}")]
    Forbidden(String),

    /// The account is temporarily locked after too many failed logins
    /// (BR-SOL-06, TASK-136).
    #[error("{0}")]
    Locked(String),

    /// A uniqueness/constraint conflict (e.g. duplicate serial number).
    #[error("{0}")]
    Conflict(String),

    /// Optimistic-lock failure — the `If-Match` `ETag` no longer matches the row
    /// (`ui_spec` §7.4, TASK-058A).
    #[error("precondition failed: the resource was modified by someone else")]
    PreconditionFailed,

    /// A referenced row is missing or the payload violates a constraint.
    #[error("{0}")]
    Validation(String),

    /// An otherwise-unclassified database error.
    #[error("database error")]
    Database(#[source] sqlx::Error),

    /// An internal failure not tied to the database (e.g. package file IO).
    #[error("{0}")]
    Internal(String),
}

/// Convenience alias for handler results.
pub type ApiResult<T> = Result<T, ApiError>;

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        // Constraint-class errors surface the constraint NAME, never the raw
        // Postgres sentence (#102 Sage) — the driver message embeds column
        // values and table internals that do not belong in an API body.
        match &err {
            sqlx::Error::RowNotFound => Self::NotFound,
            sqlx::Error::Database(db) => {
                let constraint = || db.constraint().unwrap_or("unknown").to_owned();
                match db.code().as_deref() {
                    // 23505 unique, 23503 foreign key, 23514 check
                    Some("23505") => {
                        Self::Conflict(format!("duplicate value (constraint {})", constraint()))
                    }
                    Some("23503") => {
                        Self::Validation(format!("invalid reference (constraint {})", constraint()))
                    }
                    Some("23514") => {
                        Self::Validation(format!("constraint {} violated", constraint()))
                    }
                    _ => Self::Database(err),
                }
            }
            _ => Self::Database(err),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::Locked(_) => StatusCode::LOCKED,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::PreconditionFailed => StatusCode::PRECONDITION_FAILED,
            Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Database(ref err) => {
                tracing::error!(error = %err, "database error");
                StatusCode::INTERNAL_SERVER_ERROR
            }
            Self::Internal(ref msg) => {
                tracing::error!(error = %msg, "internal error");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(json!({ "error": self.to_string() }))).into_response()
    }
}

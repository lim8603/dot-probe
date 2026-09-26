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

    /// Authentication failed — missing/invalid credentials or token.
    #[error("{0}")]
    Unauthorized(String),

    /// Authenticated but not permitted to perform the action.
    #[error("{0}")]
    Forbidden(String),

    /// The account is temporarily locked after too many failed logins
    /// (BR-SOL-06).
    #[error("{0}")]
    Locked(String),

    /// A uniqueness/constraint conflict (e.g. duplicate serial number).
    #[error("{0}")]
    Conflict(String),

    /// Optimistic-lock failure — the `If-Match` `ETag` no longer matches the row
    /// (`ui_spec` §7.4).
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

    /// The managed software refused (409), with its reason as a code and values when it gave
    /// one, so the console words it in the operator's language.
    #[error("{}", .0.message)]
    Refused(Box<Refusal>),
}

/// A refusal by the managed software, as the operator reads it and as a code.
#[derive(Debug)]
pub struct Refusal {
    /// The sentence, read when the console has no words for `code`.
    pub message: String,
    /// Stable code; empty when the software gave none.
    pub code: String,
    /// The values the code names.
    pub params: std::collections::BTreeMap<String, String>,
    /// Seconds before asking again; 0 = no estimate.
    pub retry_after_secs: u32,
}

/// Convenience alias for handler results.
pub type ApiResult<T> = Result<T, ApiError>;

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        // Constraint-class errors surface the constraint NAME, never the raw
        // Postgres sentence — the driver message embeds column values and table
        // internals that do not belong in an API body.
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
            Self::Conflict(_) | Self::Refused(_) => StatusCode::CONFLICT,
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
        if let Self::Refused(refusal) = &self
            && !refusal.code.is_empty()
        {
            return (
                status,
                Json(json!({
                    "error": refusal.message,
                    "reason_code": refusal.code,
                    "reason_params": refusal.params,
                    "retry_after_secs": refusal.retry_after_secs,
                })),
            )
                .into_response();
        }
        (status, Json(json!({ "error": self.to_string() }))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn body_of(error: ApiError) -> (StatusCode, serde_json::Value) {
        let response = error.into_response();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    /// A coded refusal carries its code, values and retry hint beside the sentence; one
    /// without a code reads like any conflict.
    #[tokio::test]
    async fn a_refusal_carries_its_code_beside_the_sentence() {
        let refusal = |code: &str| {
            ApiError::Refused(Box::new(Refusal {
                message: "stop refused — fleet: busy".to_owned(),
                code: code.to_owned(),
                params: [("missions".to_owned(), "2".to_owned())]
                    .into_iter()
                    .collect(),
                retry_after_secs: 30,
            }))
        };
        let (status, body) = body_of(refusal("fleet_busy")).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"], "stop refused — fleet: busy");
        assert_eq!(body["reason_code"], "fleet_busy");
        assert_eq!(body["reason_params"]["missions"], "2");
        assert_eq!(body["retry_after_secs"], 30);

        let (status, body) = body_of(refusal("")).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body, json!({ "error": "stop refused — fleet: busy" }));
    }
}

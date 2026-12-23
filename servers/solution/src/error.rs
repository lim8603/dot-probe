//! REST error type — maps domain/database failures to HTTP responses.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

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

    /// A refusal with its reason as a code and values, so the console words it in the
    /// operator's language: this server's own, or one the managed software gave.
    #[error("{}", .0.message)]
    Refused(Box<Refusal>),
}

/// A refusal, as the operator reads it and as a code. See ADR-076.
#[derive(Debug)]
pub struct Refusal {
    /// The status it answers with.
    pub status: StatusCode,
    /// The sentence, read when the console has no words for `code`.
    pub message: String,
    /// Stable code; empty when the software gave none.
    pub code: String,
    /// The values the code names.
    pub params: std::collections::BTreeMap<String, String>,
    /// Seconds before asking again; 0 = no estimate.
    pub retry_after_secs: u32,
}

impl ApiError {
    /// An error the console words by `code`, one of [`crate::message_codes`], with
    /// `params` filling it in. `message` is the English sentence for logs and for a
    /// reader that does not know the code.
    #[must_use]
    pub fn coded<const N: usize>(
        status: StatusCode,
        code: &str,
        params: [(&str, String); N],
        message: impl Into<String>,
    ) -> Self {
        Self::Refused(Box::new(Refusal {
            status,
            message: message.into(),
            code: code.to_owned(),
            params: params
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
            retry_after_secs: 0,
        }))
    }
}

/// The body of every error this API answers.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ErrorBody {
    /// The reason as an English sentence, for logs and for a reader that does not know
    /// `reason_code`.
    pub error: String,
    /// The reason as a stable code, where it has one: a `MessageCode`, or the managed
    /// software's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
    /// The values the code's message names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_params: Option<std::collections::BTreeMap<String, String>>,
    /// Seconds before asking again; 0 = no estimate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u32>,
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
        let status = match &self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::Locked(_) => StatusCode::LOCKED,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Refused(refusal) => refusal.status,
            Self::PreconditionFailed => StatusCode::PRECONDITION_FAILED,
            Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Database(err) => {
                tracing::error!(error = %err, "database error");
                StatusCode::INTERNAL_SERVER_ERROR
            }
            Self::Internal(msg) => {
                tracing::error!(error = %msg, "internal error");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        let body = match self {
            Self::Refused(refusal) if !refusal.code.is_empty() => ErrorBody {
                error: refusal.message,
                reason_code: Some(refusal.code),
                reason_params: Some(refusal.params),
                retry_after_secs: Some(refusal.retry_after_secs),
            },
            other => ErrorBody {
                error: other.to_string(),
                reason_code: None,
                reason_params: None,
                retry_after_secs: None,
            },
        };
        (status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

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
                status: StatusCode::CONFLICT,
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

    /// A code goes with whatever status the error answers.
    #[tokio::test]
    async fn a_coded_error_keeps_its_own_status() {
        let (status, body) = body_of(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            "solution.simulators_missing",
            [("solution", "line-1".to_owned())],
            "choose the simulators first",
        ))
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"], "choose the simulators first");
        assert_eq!(body["reason_code"], "solution.simulators_missing");
        assert_eq!(body["reason_params"], json!({ "solution": "line-1" }));
    }
}

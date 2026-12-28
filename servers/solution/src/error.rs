//! REST error type — maps domain/database failures to HTTP responses.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use probe_rest::ErrorBody;

use crate::message_codes as codes;

/// The unique constraints a person runs into, each with the code that names what
/// is taken. Any other unique constraint answers [`codes::RECORD_DUPLICATE`].
const UNIQUE_CONSTRAINTS: &[(&str, &str)] = &[
    ("equipment_types_name_key", codes::EQUIPMENT_TYPE_NAME_TAKEN),
    ("organizations_code_key", codes::ORGANIZATION_CODE_TAKEN),
    ("organizations_name_unique", codes::ORGANIZATION_NAME_TAKEN),
    ("payload_tags_name_key", codes::PAYLOAD_TAG_NAME_TAKEN),
    ("payloads_name_unique", codes::PAYLOAD_NAME_TAKEN),
    ("protocols_name_per_owner", codes::PROTOCOL_NAME_TAKEN),
    (
        "idx_payload_instances_serial",
        codes::PAYLOAD_INSTANCE_SERIAL_TAKEN,
    ),
    (
        "idx_robot_instances_serial",
        codes::ROBOT_INSTANCE_SERIAL_TAKEN,
    ),
    ("idx_sw_packages_name", codes::SW_PACKAGE_NAME_TAKEN),
    (
        "idx_sw_releases_package_version",
        codes::RELEASE_VERSION_TAKEN,
    ),
    (
        "idx_sw_release_artifacts_release_os",
        codes::RELEASE_OS_REGISTERED,
    ),
    (
        "idx_sw_release_artifacts_hash",
        codes::RELEASE_BUILD_REGISTERED,
    ),
    ("idx_users_username", codes::USER_USERNAME_TAKEN),
    (
        "idx_sw_instances_agent_id",
        codes::SW_INSTANCE_AGENT_REGISTERED,
    ),
    (
        "idx_sw_instances_host_artifact",
        codes::SW_INSTANCE_DUPLICATE_ON_HOST,
    ),
    ("fleet_pairs_name_key", codes::FLEET_PAIR_NAME_TAKEN),
    (
        "fleet_pairs_main_install_id_key",
        codes::FLEET_PAIR_INSTALL_PAIRED,
    ),
    (
        "fleet_pairs_backup_install_id_key",
        codes::FLEET_PAIR_INSTALL_PAIRED,
    ),
    ("uniq_solutions_live_per_map", codes::SOLUTION_LIVE_EXISTS),
    (
        "simulation_jobs_one_active",
        codes::SIMULATION_JOB_ALREADY_ACTIVE,
    ),
];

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

/// Convenience alias for handler results.
pub type ApiResult<T> = Result<T, ApiError>;

/// What a delete answers when another row still holds the one being deleted:
/// `holders` names the foreign key, the code and the English sentence for each
/// way that happens. Any other error reads as it usually does.
pub(crate) fn still_held(err: sqlx::Error, holders: &[(&str, &str, &str)]) -> ApiError {
    let held = match &err {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23503") => holders
            .iter()
            .find(|(constraint, ..)| db.constraint() == Some(constraint)),
        _ => None,
    };
    match held {
        Some((_, code, message)) => {
            ApiError::coded(StatusCode::UNPROCESSABLE_ENTITY, code, [], *message)
        }
        None => err.into(),
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        // Constraint-class errors surface the constraint NAME, never the raw
        // Postgres sentence — the driver message embeds column values and table
        // internals that do not belong in an API body.
        match &err {
            sqlx::Error::RowNotFound => Self::NotFound,
            sqlx::Error::Database(db) => {
                let constraint = db.constraint().unwrap_or("unknown").to_owned();
                let (status, code, message) = match db.code().as_deref() {
                    // 23505 unique, 23503 foreign key, 23514 check
                    Some("23505") => (
                        StatusCode::CONFLICT,
                        UNIQUE_CONSTRAINTS
                            .iter()
                            .find(|(name, _)| *name == constraint)
                            .map_or(codes::RECORD_DUPLICATE, |(_, code)| code),
                        format!("duplicate value (constraint {constraint})"),
                    ),
                    Some("23503") => (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        codes::RECORD_REFERENCE_INVALID,
                        format!("invalid reference (constraint {constraint})"),
                    ),
                    Some("23514") => (
                        StatusCode::UNPROCESSABLE_ENTITY,
                        codes::RECORD_CHECK_VIOLATED,
                        format!("constraint {constraint} violated"),
                    ),
                    _ => return Self::Database(err),
                };
                Self::coded(status, code, [("constraint", constraint)], message)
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
                reason_params: Some(refusal.params),
                retry_after_secs: Some(refusal.retry_after_secs),
                ..ErrorBody::coded(&refusal.code, refusal.message)
            },
            Self::NotFound => {
                ErrorBody::coded(codes::RESOURCE_NOT_FOUND, Self::NotFound.to_string())
            }
            Self::PreconditionFailed => ErrorBody::coded(
                codes::RESOURCE_CHANGED,
                Self::PreconditionFailed.to_string(),
            ),
            other => ErrorBody::new(other.to_string()),
        };
        probe_rest::response(status, body)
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

    #[test]
    fn every_named_unique_constraint_is_in_the_schema() {
        let schema = include_str!("../migrations/0001_baseline.sql");
        for (name, _) in UNIQUE_CONSTRAINTS {
            assert!(schema.contains(&format!(" {name} ")), "{name}");
        }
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

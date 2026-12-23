//! The body every REST error of the Probe servers answers with: an English
//! sentence, and for a reason a person can act on, a stable code the console words
//! in the operator's language. See ADR-076.

#[cfg(feature = "axum")]
mod answer;

use std::collections::BTreeMap;

#[cfg(feature = "axum")]
pub use answer::{json_errors, response};

/// The body of every error a REST surface answers.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub struct ErrorBody {
    /// The reason as an English sentence, for logs and for a reader that does not
    /// know `reason_code`.
    pub error: String,
    /// The reason as a stable code, where it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
    /// The values the code's message names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_params: Option<BTreeMap<String, String>>,
    /// Seconds before asking again; 0 = no estimate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u32>,
}

impl ErrorBody {
    /// A reason only a developer reads: the sentence alone.
    #[must_use]
    pub fn new(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            reason_code: None,
            reason_params: None,
            retry_after_secs: None,
        }
    }

    /// A reason the console words by `code`; `error` is the sentence for logs and
    /// for a reader that does not know the code.
    #[must_use]
    pub fn coded(code: &str, error: impl Into<String>) -> Self {
        Self {
            reason_code: Some(code.to_owned()),
            ..Self::new(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_carries_only_what_it_has() {
        assert_eq!(
            serde_json::to_value(ErrorBody::new("bad")).expect("json"),
            serde_json::json!({ "error": "bad" })
        );
        assert_eq!(
            serde_json::to_value(ErrorBody::coded("fleet.starting", "starting")).expect("json"),
            serde_json::json!({ "error": "starting", "reason_code": "fleet.starting" })
        );
    }
}

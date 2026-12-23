//! Batch instance creation: a prefix, a start number and a count give `count`
//! serials, all inserted in one transaction or none at all.
//!
//! The contract every instance kind shares lives here; the per-table insert stays
//! with the table.

use serde::Deserialize;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use axum::http::StatusCode;

/// Upper bound on one batch. A site commissioning a fleet adds tens at a time;
/// anything past this is a typo in `count`.
pub const MAX_BATCH: u32 = 500;

/// How batch serials are generated.
///
/// Each serial is the prefix followed by the running number, zero-padded to at least
/// `digits` characters. When `digits` is omitted the width is the digit count of
/// `start_no` (`start_no = 7, count = 3` gives `7, 8, 9`; pass `digits: 3` for
/// `007`). A number wider than that keeps all its digits (`98, 99, 100`).
///
/// `count` is 1 to 500. `serial_prefix` is optional: when it is omitted or blank the
/// server's default applies (for robots the model's own prefix first, then the
/// solution-wide setting), and the batch is refused when neither exists.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SerialSpec {
    #[serde(default)]
    pub serial_prefix: Option<String>,
    pub start_no: u32,
    pub count: u32,
    #[serde(default)]
    pub digits: Option<u8>,
}

impl SerialSpec {
    /// The serials this spec produces, in order. `default_prefix` is used when
    /// the body carries no usable prefix of its own.
    ///
    /// # Errors
    ///
    /// 422 when the count is 0 or over [`MAX_BATCH`], or neither the body nor
    /// the default supplies a prefix.
    pub fn serials(&self, default_prefix: &str) -> ApiResult<Vec<String>> {
        let own = self.serial_prefix.as_deref().map_or("", str::trim);
        let prefix = if own.is_empty() {
            default_prefix.trim()
        } else {
            own
        };
        if prefix.is_empty() {
            return Err(ApiError::Validation(
                "serial_prefix must not be empty (and no default prefix is set)".to_owned(),
            ));
        }
        if self.count == 0 || self.count > MAX_BATCH {
            return Err(ApiError::Validation(format!(
                "count must be between 1 and {MAX_BATCH}"
            )));
        }
        let width = usize::from(self.digits.unwrap_or(0)).max(self.start_no.to_string().len());
        Ok((0..self.count)
            .map(|offset| {
                let number = u64::from(self.start_no) + u64::from(offset);
                format!("{prefix}{number:0width$}")
            })
            .collect())
    }
}

/// 409 naming the serials that are already taken — the operator changes the
/// start number and tries again; nothing was created.
#[must_use]
pub fn taken(serials: &[String]) -> ApiError {
    ApiError::coded(
        StatusCode::CONFLICT,
        codes::BATCH_SERIALS_TAKEN,
        [
            ("count", serials.len().to_string()),
            ("serials", serials.join(", ")),
        ],
        format!("{} already exist: {}", serials.len(), serials.join(", ")),
    )
}

#[cfg(test)]
mod tests {
    use super::SerialSpec;

    #[test]
    fn serials_keep_the_typed_width_or_the_requested_one() {
        let spec = SerialSpec {
            serial_prefix: Some("AMR-".into()),
            start_no: 98,
            count: 3,
            digits: None,
        };
        assert_eq!(spec.serials("").unwrap(), ["AMR-98", "AMR-99", "AMR-100"]);

        let padded = SerialSpec {
            digits: Some(4),
            ..spec
        };
        assert_eq!(
            padded.serials("").unwrap(),
            ["AMR-0098", "AMR-0099", "AMR-0100"]
        );
    }

    #[test]
    fn a_missing_prefix_falls_back_to_the_default_and_a_typed_one_wins() {
        let spec = SerialSpec {
            serial_prefix: None,
            start_no: 1,
            count: 2,
            digits: None,
        };
        assert_eq!(spec.serials("RBT-").unwrap(), ["RBT-1", "RBT-2"]);
        let typed = SerialSpec {
            serial_prefix: Some(" X- ".into()),
            ..spec
        };
        assert_eq!(typed.serials("RBT-").unwrap(), ["X-1", "X-2"]);
    }

    #[test]
    fn a_blank_prefix_or_a_bad_count_is_rejected() {
        assert!(
            SerialSpec {
                serial_prefix: Some("  ".into()),
                start_no: 1,
                count: 1,
                digits: None,
            }
            .serials("")
            .is_err()
        );
        assert!(
            SerialSpec {
                serial_prefix: Some("X".into()),
                start_no: 1,
                count: 0,
                digits: None,
            }
            .serials("")
            .is_err()
        );
        assert!(
            SerialSpec {
                serial_prefix: Some("X".into()),
                start_no: 1,
                count: super::MAX_BATCH + 1,
                digits: None,
            }
            .serials("")
            .is_err()
        );
    }
}

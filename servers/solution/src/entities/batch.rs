//! Batch instance creation (design 2nd revision ③, TASK-176).
//!
//! Prefix + start number + count → `count` serials, all inserted in one
//! transaction or none at all. The contract every instance kind shares lives
//! here; the per-table insert stays with the table.

use serde::Deserialize;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiResult};

/// Upper bound on one batch. A site commissioning a fleet adds tens at a time;
/// anything past this is a typo in `count`.
pub const MAX_BATCH: u32 = 500;

/// How serials are generated. `digits` zero-pads the running number; when
/// omitted it is the width `start_no` was typed with (`start_no = 7, count = 3`
/// → `7, 8, 9`; the operator who wants `007` passes `digits: 3`).
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SerialSpec {
    pub serial_prefix: String,
    pub start_no: u32,
    pub count: u32,
    #[serde(default)]
    pub digits: Option<u8>,
}

impl SerialSpec {
    /// The serials this spec produces, in order.
    ///
    /// # Errors
    ///
    /// 422 when the count is 0 or over [`MAX_BATCH`], or the prefix is blank.
    pub fn serials(&self) -> ApiResult<Vec<String>> {
        let prefix = self.serial_prefix.trim();
        if prefix.is_empty() {
            return Err(ApiError::Validation(
                "serial_prefix must not be empty".to_owned(),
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
    ApiError::Conflict(format!(
        "{} already exist: {}",
        serials.len(),
        serials.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::SerialSpec;

    #[test]
    fn serials_keep_the_typed_width_or_the_requested_one() {
        let spec = SerialSpec {
            serial_prefix: "AMR-".into(),
            start_no: 98,
            count: 3,
            digits: None,
        };
        assert_eq!(spec.serials().unwrap(), ["AMR-98", "AMR-99", "AMR-100"]);

        let padded = SerialSpec {
            digits: Some(4),
            ..spec
        };
        assert_eq!(
            padded.serials().unwrap(),
            ["AMR-0098", "AMR-0099", "AMR-0100"]
        );
    }

    #[test]
    fn a_blank_prefix_or_a_bad_count_is_rejected() {
        assert!(
            SerialSpec {
                serial_prefix: "  ".into(),
                start_no: 1,
                count: 1,
                digits: None,
            }
            .serials()
            .is_err()
        );
        assert!(
            SerialSpec {
                serial_prefix: "X".into(),
                start_no: 1,
                count: 0,
                digits: None,
            }
            .serials()
            .is_err()
        );
        assert!(
            SerialSpec {
                serial_prefix: "X".into(),
                start_no: 1,
                count: super::MAX_BATCH + 1,
                digits: None,
            }
            .serials()
            .is_err()
        );
    }
}

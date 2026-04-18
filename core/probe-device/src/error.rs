//! Validation errors for device data types.
//!
//! Drivers MUST call `validate()` before publishing sensor data to algorithm
//! ports. Validation catches structural/metadata corruption (e.g., impossible
//! angle ranges, length mismatches, non-finite metadata) that would otherwise
//! propagate as silent NaN or out-of-bounds errors into SLAM and
//! collision-avoidance pipelines.
//!
//! Valid data values — `f64::INFINITY` (no-return) and `NaN` (invalid) inside
//! `LaserScan2D::ranges`, `PointCloud3D::points`, and `DepthImage::depths` —
//! are explicitly permitted and do NOT trigger validation errors. Only
//! metadata fields (`angle_min`, `angle_max`, `range_min`, `range_max`,
//! intrinsics, dimensions) must be finite.

use thiserror::Error;

/// Structural validation error for device data types.
///
/// Returned from `validate()` on sensor data structs. Consumers treat these
/// as unrecoverable — data must be discarded and the driver notified.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ValidationError {
    /// `angle_min >= angle_max` — the scan has zero or negative angular span.
    #[error("angle_min ({min}) must be < angle_max ({max})")]
    InvalidAngleRange { min: f64, max: f64 },

    /// `angle_increment` is not a positive finite number.
    #[error("angle_increment must be a positive finite number, got {0}")]
    InvalidAngleIncrement(f64),

    /// A metadata field is NaN or infinite (only data values may be non-finite).
    #[error("metadata field `{field}` must be finite, got {value}")]
    NonFiniteMetadata { field: &'static str, value: f64 },

    /// `ranges.len()` does not match the implied sample count from the
    /// angular sweep. Tolerates rounding of one sample.
    #[error("ranges length {actual} inconsistent with angular sweep (expected {expected} ± 1)")]
    RangesCountMismatch { expected: usize, actual: usize },

    /// `intensities.len() != ranges.len()` when intensities are provided.
    #[error("intensities length {intensities} must match ranges length {ranges}")]
    IntensitiesLengthMismatch { ranges: usize, intensities: usize },

    /// `range_min < 0` or `range_max < range_min`.
    #[error("invalid range bounds: range_min={min}, range_max={max}")]
    InvalidRangeBounds { min: f64, max: f64 },

    /// `scan_time_ms` is not a non-negative finite number.
    #[error("scan_time_ms must be non-negative and finite, got {0}")]
    InvalidScanTime(f64),

    /// `PointCloud3D::is_dense == true` but points contain non-finite
    /// coordinates — the density contract is violated.
    #[error("is_dense=true contract violated: point {index} has non-finite coordinate")]
    DenseContractViolated { index: usize },

    /// `DepthImage::depths.len() != width * height`.
    #[error("depths length {actual} must equal width*height ({expected})")]
    DepthsLengthMismatch { expected: usize, actual: usize },

    /// `DepthImage::intensity.len() != width * height` when present.
    #[error("intensity length {actual} must equal width*height ({expected})")]
    IntensityLengthMismatch { expected: usize, actual: usize },

    /// Camera intrinsics are invalid (non-positive `fx`/`fy` or non-finite `cx`/`cy`).
    #[error("invalid camera intrinsics: fx={fx}, fy={fy}, cx={cx}, cy={cy}")]
    InvalidIntrinsics { fx: f64, fy: f64, cx: f64, cy: f64 },

    /// `DepthImage` has zero width or height.
    #[error("image dimensions must be non-zero, got {width}x{height}")]
    ZeroImageDimension { width: u32, height: u32 },

    /// `ImuData` field promised by capabilities is `None`.
    ///
    /// For C2: an IMU driver advertising `GYROSCOPE` in `capabilities()` must
    /// populate `angular_velocity = Some(_)` on every reading.
    #[error("capability {capability} is advertised but `{field}` is None")]
    MissingCapabilityField {
        capability: &'static str,
        field: &'static str,
    },
}

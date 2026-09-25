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
#[non_exhaustive]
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
    /// For example, an IMU driver advertising `GYROSCOPE` in `capabilities()`
    /// must populate `angular_velocity = Some(_)` on every reading.
    #[error("capability {capability} is advertised but `{field}` is None")]
    MissingCapabilityField {
        capability: &'static str,
        field: &'static str,
    },

    // ── BMS variants ──
    /// A BMS telemetry value is non-finite or outside its plausibility window.
    /// Used for SoC/SoH (must be in `[0, 1]`), cell/pack temperatures
    /// (must be in `[TEMPERATURE_MIN_C, TEMPERATURE_MAX_C]`), pack/cell
    /// voltages (must be non-negative), etc.
    #[error("BMS field `{field}` value {value} outside plausible range [{min}, {max}]")]
    BmsValueOutOfRange {
        field: &'static str,
        value: f64,
        min: f64,
        max: f64,
    },

    /// A `BmsTelemetry` cell vector length disagrees with the port's
    /// declared `cell_count` for a capability that promises per-cell data.
    #[error("BMS capability {capability} requires cell vector length {expected}, got {actual}")]
    BmsCellCountMismatch {
        capability: &'static str,
        expected: u32,
        actual: usize,
    },

    /// A `BmsCapability` was declared but the corresponding non-vector
    /// telemetry field is missing or NaN.
    #[error("BMS capability {capability} is advertised but `{field}` is missing or non-finite")]
    BmsMissingCapabilityField {
        capability: &'static str,
        field: &'static str,
    },

    /// Driver-supplied derived cell voltage fields (`min_cell_voltage_v`,
    /// `avg_cell_voltage_v`, `max_cell_voltage_v`) are inconsistent with
    /// each other or with the `cell_voltages_v` vector.
    #[error("BMS derived cell voltages inconsistent: min={min}, avg={avg}, max={max}")]
    BmsDerivedVoltageInconsistent { min: f32, avg: f32, max: f32 },

    // ── Contactor variants ──
    /// A Contactor telemetry value is non-finite or outside its plausibility window.
    /// Used for coil current (must be in `[0, COIL_CURRENT_MAX_MA]`) and
    /// coil / controller temperature (must be in
    /// `[COIL_TEMPERATURE_MIN_C, COIL_TEMPERATURE_MAX_C]`).
    #[error("Contactor field `{field}` value {value} outside plausible range [{min}, {max}]")]
    ContactorValueOutOfRange {
        field: &'static str,
        value: f64,
        min: f64,
        max: f64,
    },

    /// `ContactorTelemetry::snapshots` contains more than one entry with
    /// the same `ContactorId`.
    #[error("Contactor telemetry contains duplicate snapshot for id `{id}`")]
    ContactorDuplicateId { id: String },

    /// A `ContactorPort::supported_ids` entry has no matching snapshot in
    /// the current telemetry frame.
    #[error("Contactor telemetry is missing a snapshot for supported id `{id}`")]
    ContactorSnapshotMissingId { id: String },

    /// A `ContactorCapability` was declared but the corresponding
    /// telemetry field is missing on at least one snapshot, or a required
    /// [`ContactorId`](crate::contactor::ContactorId) is not exposed via
    /// `supported_ids`.
    #[error("Contactor capability {capability} is advertised but `{field}` is missing")]
    ContactorCapabilityFieldMissing {
        capability: &'static str,
        field: &'static str,
    },

    // ── IoMap variants ──
    /// An `IoMap` contains a signal with an empty tag key.
    #[error("IoMap signal key must be non-empty")]
    IoMapEmptySignalKey,

    // ── Vision variants ──
    /// `RgbFrame::data` length disagrees with `width * height *
    /// bytes_per_pixel` (or `width * height * 3 / 2` for YUV420).
    #[error(
        "vision frame buffer length {actual} does not match expected {expected} for format `{format}`"
    )]
    VisionBufferLengthMismatch {
        expected: usize,
        actual: usize,
        format: &'static str,
    },

    /// `StereoFrame::baseline_m` is non-finite or non-positive.
    #[error("stereo baseline must be finite and positive, got {0}")]
    StereoBaselineInvalid(f64),

    /// The frame kind does not match what the port's `VisionCapability`
    /// obliges (e.g., a bare `Rgb` frame on an `RGB | DEPTH` port).
    #[error("vision frame kind `{kind}` does not match the advertised capabilities")]
    VisionFrameKindMismatch { kind: &'static str },

    // ── Publish-order variants ──
    /// A sample is older than the one already published — ports require
    /// monotonically non-decreasing timestamps.
    #[error("timestamp regression: incoming {incoming_ms} ms < published {published_ms} ms")]
    TimestampRegression { published_ms: u64, incoming_ms: u64 },

    // ── Brake variants ──
    /// A Brake telemetry value is non-finite or outside its plausibility window.
    /// Used for coil current (must be in `[0, COIL_CURRENT_MAX_MA]`) and
    /// coil temperature (must be in
    /// `[COIL_TEMPERATURE_MIN_C, COIL_TEMPERATURE_MAX_C]`).
    #[error("Brake field `{field}` value {value} outside plausible range [{min}, {max}]")]
    BrakeValueOutOfRange {
        field: &'static str,
        value: f64,
        min: f64,
        max: f64,
    },

    /// `BrakeTelemetry::snapshots` contains more than one entry with the
    /// same `BrakeId`.
    #[error("Brake telemetry contains duplicate snapshot for id `{id}`")]
    BrakeDuplicateId { id: String },

    /// A `BrakePort::supported_ids` entry has no matching snapshot in the
    /// current telemetry frame.
    #[error("Brake telemetry is missing a snapshot for supported id `{id}`")]
    BrakeSnapshotMissingId { id: String },

    /// A `BrakeCapability` was declared but the corresponding telemetry
    /// field is missing on at least one snapshot.
    #[error("Brake capability {capability} is advertised but `{field}` is missing")]
    BrakeCapabilityFieldMissing {
        capability: &'static str,
        field: &'static str,
    },
}

/// Reject `incoming_ms` when it is older than the currently published
/// sample. Equal timestamps are allowed (republish of the same frame).
pub(crate) fn ensure_non_decreasing(
    published_ms: Option<u64>,
    incoming_ms: u64,
) -> Result<(), ValidationError> {
    match published_ms {
        Some(published_ms) if incoming_ms < published_ms => {
            Err(ValidationError::TimestampRegression {
                published_ms,
                incoming_ms,
            })
        }
        _ => Ok(()),
    }
}

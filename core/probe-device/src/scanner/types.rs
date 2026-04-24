//! Scanner data types — 2D/3D `LiDAR` and depth-camera frames.
//!
//! TASK-081C (MS-010 Phase 1): extracted from the monolithic
//! `sensor.rs` into the `scanner/` slot module to match the
//! four-file slot layout used by BMS / Contactor / Brake. `Point3D`
//! and `CameraIntrinsics` currently live here because Scanner
//! (`LiDAR` / `ToF`) is the only consumer; when `VisionPort` lands
//! (TASK-081B) these can be promoted to `crate::types` if sharing
//! is demonstrated.

use crate::error::ValidationError;
use serde::{Deserialize, Serialize};

/// Scanner hardware category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScannerType {
    /// Single-plane 2D `LiDAR` (SICK `TiM`, R2000, Hokuyo).
    Lidar2D,
    /// Multi-layer mechanical spinning 3D `LiDAR` (Ouster, Velodyne).
    Lidar3D,
    /// Solid-state 3D `LiDAR` — non-repetitive pattern (Livox).
    SolidState3D,
    /// SIL2/PLd certified safety scanner (SICK microScan3, Keyence SZ).
    SafetyScanner,
    /// Time-of-Flight depth camera (`RealSense`, Basler `ToF`).
    ToFCamera,
}

/// 2D laser scan — single-plane polar range array.
///
/// Covers both standard 2D `LiDAR` and safety scanners.
/// Angular samples are uniformly spaced: `angle_min + i * angle_increment`.
///
/// # Empty scans
///
/// `ranges.is_empty()` is allowed and represents:
/// - Sensor initialization (before the first sweep completes)
/// - Sensor error or timeout (accompanied by `SensorHealth::Error`)
///
/// Consumers MUST read `SensorHealth` to disambiguate these cases.
///
/// # Validation
///
/// Drivers MUST call [`validate`](Self::validate) before publishing. This
/// catches structural corruption (impossible angle ranges, length mismatches,
/// non-finite metadata) that would silently propagate into SLAM and
/// collision-avoidance pipelines. `NaN` / `INFINITY` in `ranges` itself is
/// explicitly allowed per the field contract.
#[derive(Debug, Clone, PartialEq)]
pub struct LaserScan2D {
    /// Distance measurements in meters (polar, uniformly spaced).
    /// `f64::INFINITY` for no-return, `NaN` for invalid.
    pub ranges: Vec<f64>,
    /// Per-point reflectance intensity. Critical for reflector localization.
    pub intensities: Option<Vec<f64>>,
    /// Start angle in radians.
    pub angle_min: f64,
    /// End angle in radians.
    pub angle_max: f64,
    /// Angular step between consecutive rays in radians.
    pub angle_increment: f64,
    /// Minimum valid range in meters.
    pub range_min: f64,
    /// Maximum valid range in meters.
    pub range_max: f64,
    /// Time taken for one complete scan in milliseconds.
    pub scan_time_ms: f64,
    /// Monotonic timestamp when this scan was captured.
    pub timestamp_ms: u64,
    /// Safety scanner zone status (only for `ScannerType::SafetyScanner`).
    pub safety_status: Option<SafetyFieldStatus>,
}

impl LaserScan2D {
    /// Validate structural consistency.
    ///
    /// Returns `Ok(())` when the scan is structurally sound. Data values
    /// (`ranges`, `intensities`) are NOT inspected element-by-element —
    /// `NaN` and `INFINITY` are valid per the field contract.
    ///
    /// Tolerates rounding of one sample in `ranges` length versus the
    /// implied sweep count, since drivers often trim one overlap sample at
    /// the `angle_max` boundary.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when metadata is non-finite, angles are
    /// out of order, range bounds are invalid, or `ranges`/`intensities`
    /// length disagrees with the sweep count (within the tolerated 1-sample
    /// overlap rounding).
    pub fn validate(&self) -> Result<(), ValidationError> {
        // Metadata finiteness.
        check_finite("angle_min", self.angle_min)?;
        check_finite("angle_max", self.angle_max)?;
        check_finite("range_min", self.range_min)?;
        check_finite("range_max", self.range_max)?;

        if !self.scan_time_ms.is_finite() || self.scan_time_ms < 0.0 {
            return Err(ValidationError::InvalidScanTime(self.scan_time_ms));
        }

        // Angular sweep.
        if self.angle_min >= self.angle_max {
            return Err(ValidationError::InvalidAngleRange {
                min: self.angle_min,
                max: self.angle_max,
            });
        }
        if !self.angle_increment.is_finite() || self.angle_increment <= 0.0 {
            return Err(ValidationError::InvalidAngleIncrement(self.angle_increment));
        }

        // Range bounds.
        if self.range_min < 0.0 || self.range_max < self.range_min {
            return Err(ValidationError::InvalidRangeBounds {
                min: self.range_min,
                max: self.range_max,
            });
        }

        // Length consistency (empty scans allowed → skip).
        if !self.ranges.is_empty() {
            let expected = expected_ray_count(self.angle_min, self.angle_max, self.angle_increment);
            let actual = self.ranges.len();
            if actual.abs_diff(expected) > 1 {
                return Err(ValidationError::RangesCountMismatch { expected, actual });
            }
        }

        if let Some(intensities) = &self.intensities
            && intensities.len() != self.ranges.len()
        {
            return Err(ValidationError::IntensitiesLengthMismatch {
                ranges: self.ranges.len(),
                intensities: intensities.len(),
            });
        }

        Ok(())
    }
}

fn check_finite(field: &'static str, value: f64) -> Result<(), ValidationError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(ValidationError::NonFiniteMetadata { field, value })
    }
}

#[allow(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
fn expected_ray_count(angle_min: f64, angle_max: f64, angle_increment: f64) -> usize {
    // Drivers typically emit `floor((max - min) / step) + 1` rays, but some
    // trim the trailing overlap. We compute the nominal count and let the
    // caller tolerate ±1 sample.
    let span = angle_max - angle_min;
    let count = (span / angle_increment).round();
    if count.is_finite() && count >= 0.0 {
        (count as usize).saturating_add(1)
    } else {
        0
    }
}

/// Safety scanner protective/warning field status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SafetyFieldStatus {
    /// Protective field (E-Stop zone) violated.
    pub protective_violated: bool,
    /// Warning field violated.
    pub warning_violated: bool,
    /// Sensor contamination level (0 = clean, 3 = critical).
    pub contamination_level: u8,
}

/// A single 3D point with optional metadata.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Reflectance intensity (0.0–1.0 normalized). `None` if not available.
    pub intensity: Option<f64>,
    /// Ring/layer index for multi-layer `LiDAR`. `None` for solid-state.
    pub ring_id: Option<u16>,
}

/// 3D point cloud — from spinning or solid-state `LiDAR`.
///
/// # Validation
///
/// Drivers MUST call [`validate`](Self::validate) before publishing. In
/// particular, setting `is_dense = true` is a contract: no point may contain
/// non-finite coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PointCloud3D {
    /// Unordered 3D points in sensor-centric Cartesian coordinates.
    pub points: Vec<Point3D>,
    /// `true` if all points are valid (no NaN). `false` if sparse/incomplete.
    pub is_dense: bool,
    /// Time taken for one complete frame in milliseconds.
    pub scan_time_ms: f64,
    /// Monotonic timestamp when this frame was captured.
    pub timestamp_ms: u64,
}

impl PointCloud3D {
    /// Validate structural consistency.
    ///
    /// When `is_dense == true`, every point's `x`/`y`/`z` must be finite.
    /// When `is_dense == false`, non-finite coordinates are permitted and
    /// signal missing returns that consumers must filter.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::InvalidScanTime`] when `scan_time_ms` is
    /// non-finite or negative. Returns
    /// [`ValidationError::DenseContractViolated`] when `is_dense == true`
    /// but any point contains a non-finite coordinate.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !self.scan_time_ms.is_finite() || self.scan_time_ms < 0.0 {
            return Err(ValidationError::InvalidScanTime(self.scan_time_ms));
        }
        if self.is_dense {
            for (index, p) in self.points.iter().enumerate() {
                if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                    return Err(ValidationError::DenseContractViolated { index });
                }
            }
        }
        Ok(())
    }
}

/// Camera intrinsic parameters for depth → 3D conversion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraIntrinsics {
    /// Focal length X in pixels.
    pub fx: f64,
    /// Focal length Y in pixels.
    pub fy: f64,
    /// Principal point X in pixels.
    pub cx: f64,
    /// Principal point Y in pixels.
    pub cy: f64,
}

/// Depth image from a Time-of-Flight camera.
///
/// # Layout
///
/// Depths are stored **row-major** (C-style). The value at pixel `(u, v)`
/// is `depths[v * width + u]`, with origin `(0, 0)` at the **top-left**
/// corner. Axis convention: `X` increases to the right, `Y` increases
/// downward — the standard image coordinate frame.
///
/// # Depth → 3D conversion
///
/// For a finite positive depth `z = depths[v * width + u]`, the 3D point
/// in the camera frame (Z forward, X right, Y down) is:
///
/// ```text
/// x = (u - cx) * z / fx
/// y = (v - cy) * z / fy
/// z = z
/// ```
///
/// Use [`pixel_to_point`](Self::pixel_to_point) for bounds-checked conversion.
///
/// # Validation
///
/// Drivers MUST call [`validate`](Self::validate) before publishing. This
/// catches `depths.len() != width * height`, non-finite or non-positive
/// intrinsics, and zero-dimension images. `NaN` inside `depths` is
/// explicitly permitted and signals invalid pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthImage {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Row-major depth values in meters. `f64::NAN` for invalid pixels.
    pub depths: Vec<f64>,
    /// Camera intrinsic parameters.
    pub intrinsics: CameraIntrinsics,
    /// Optional IR or grayscale intensity image (row-major, 0–255).
    pub intensity: Option<Vec<u8>>,
    /// Monotonic timestamp when this frame was captured.
    pub timestamp_ms: u64,
}

impl DepthImage {
    /// Validate structural consistency.
    ///
    /// Checks dimensions, row-major length, intensity length (if present),
    /// and intrinsic sanity. Does NOT inspect individual depth values —
    /// `NaN` is allowed per the field contract.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::ZeroImageDimension`] when either
    /// `width` or `height` is zero,
    /// [`ValidationError::DepthsLengthMismatch`] or
    /// [`ValidationError::IntensityLengthMismatch`] when buffer length
    /// disagrees with `width * height`, or
    /// [`ValidationError::InvalidIntrinsics`] when focal lengths are
    /// non-positive/non-finite or principal point is non-finite.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.width == 0 || self.height == 0 {
            return Err(ValidationError::ZeroImageDimension {
                width: self.width,
                height: self.height,
            });
        }

        let expected = (self.width as usize).saturating_mul(self.height as usize);
        if self.depths.len() != expected {
            return Err(ValidationError::DepthsLengthMismatch {
                expected,
                actual: self.depths.len(),
            });
        }

        if let Some(intensity) = &self.intensity
            && intensity.len() != expected
        {
            return Err(ValidationError::IntensityLengthMismatch {
                expected,
                actual: intensity.len(),
            });
        }

        let CameraIntrinsics { fx, fy, cx, cy } = self.intrinsics;
        if !fx.is_finite()
            || fx <= 0.0
            || !fy.is_finite()
            || fy <= 0.0
            || !cx.is_finite()
            || !cy.is_finite()
        {
            return Err(ValidationError::InvalidIntrinsics { fx, fy, cx, cy });
        }

        Ok(())
    }

    /// Convert pixel `(u, v)` to a 3D point in the camera frame.
    ///
    /// Returns `None` if the pixel is out of bounds or the depth sample is
    /// non-finite or non-positive. The returned point is in meters, with
    /// `Z` forward, `X` right, `Y` down.
    #[must_use]
    pub fn pixel_to_point(&self, u: u32, v: u32) -> Option<Point3D> {
        if u >= self.width || v >= self.height {
            return None;
        }
        let idx = (v as usize) * (self.width as usize) + (u as usize);
        let z = *self.depths.get(idx)?;
        if !z.is_finite() || z <= 0.0 {
            return None;
        }
        let CameraIntrinsics { fx, fy, cx, cy } = self.intrinsics;
        Some(Point3D {
            x: (f64::from(u) - cx) * z / fx,
            y: (f64::from(v) - cy) * z / fy,
            z,
            intensity: None,
            ring_id: None,
        })
    }
}

/// Scanner output data — polymorphic over scanner types.
///
/// Algorithms use `match` to handle supported data types.
#[derive(Debug, Clone, PartialEq)]
pub enum ScanData {
    /// Single-plane 2D `LiDAR` / safety scanner.
    Scan2D(LaserScan2D),
    /// 3D point cloud (spinning or solid-state `LiDAR`).
    Cloud3D(PointCloud3D),
    /// Depth image (`ToF` camera).
    Depth(DepthImage),
}

impl ScanData {
    /// Monotonic timestamp of the contained scan.
    #[must_use]
    pub fn timestamp_ms(&self) -> u64 {
        match self {
            Self::Scan2D(s) => s.timestamp_ms,
            Self::Cloud3D(c) => c.timestamp_ms,
            Self::Depth(d) => d.timestamp_ms,
        }
    }

    /// Validate the contained scan's structural integrity.
    ///
    /// Delegates to the variant-specific `validate()` method. Drivers MUST
    /// call this before forwarding data through a [`ScannerPort`].
    ///
    /// [`ScannerPort`]: crate::scanner::ScannerPort
    ///
    /// # Errors
    ///
    /// Forwards any [`ValidationError`] raised by the inner variant —
    /// see [`LaserScan2D::validate`], [`PointCloud3D::validate`], or
    /// [`DepthImage::validate`].
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Scan2D(s) => s.validate(),
            Self::Cloud3D(c) => c.validate(),
            Self::Depth(d) => d.validate(),
        }
    }
}

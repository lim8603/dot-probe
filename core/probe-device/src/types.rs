//! Device data types — sensor measurements, health, and mounting information.
//!
//! These types are shared across device drivers, algorithm ports, and UI layers.
//! They live in `probe-device` so that consumers don't need to depend on
//! `probe-robot` (which contains domain logic like kinematics and navigation).

use crate::error::ValidationError;
use serde::{Deserialize, Serialize};

// ── Scanner Types ──────────────────────────────────────────────────────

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
    #[allow(clippy::cast_precision_loss)]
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
    /// [`ScannerPort`]: crate::sensor::ScannerPort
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

// ── IMU Data Types ─────────────────────────────────────────────────────

/// IMU hardware capability flags.
///
/// Algorithms check capabilities at initialization to verify required
/// data is available. Use bitwise OR to combine: `GYROSCOPE | ACCELEROMETER`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImuCapability(u8);

impl ImuCapability {
    /// 3-axis angular velocity (rad/s).
    pub const GYROSCOPE: Self = Self(0b0000_0001);
    /// 3-axis linear acceleration (m/s²).
    pub const ACCELEROMETER: Self = Self(0b0000_0010);
    /// 3-axis magnetic field (Tesla).
    pub const MAGNETOMETER: Self = Self(0b0000_0100);
    /// Fused orientation quaternion (AHRS output).
    pub const ORIENTATION: Self = Self(0b0000_1000);

    /// No capabilities.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All capabilities.
    #[must_use]
    pub const fn all() -> Self {
        Self(0b0000_1111)
    }

    /// Combine two capability sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Check if all bits in `other` are present in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Check if any bits in `other` are present in `self`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Raw bits value.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for ImuCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for ImuCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for ImuCapability {
    type Output = Self;
    /// Bitwise complement across the declared capability bits (not the
    /// full `u8`) — only flags defined in [`ImuCapability::all`] can flip.
    /// This avoids unused high bits leaking into equality comparisons.
    fn not(self) -> Self {
        Self((!self.0) & Self::all().0)
    }
}

impl std::ops::Sub for ImuCapability {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`. Reads naturally at
    /// call sites: `ImuCapability::all() - ImuCapability::MAGNETOMETER`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

/// IMU measurement — all fields are `Option` gated by [`ImuCapability`].
///
/// Drivers provide calibrated SI-unit data. Bias/scale compensation
/// is the driver's responsibility, not the consumer's.
///
/// # Capability contract
///
/// Every capability advertised by [`ImuPort::capabilities`] MUST correspond to
/// `Some(_)` on every reading. Consumers rely on this invariant: code like
/// `reading.angular_velocity.unwrap()` after checking `capabilities().contains(GYROSCOPE)`
/// must never panic. Use [`validate_for_capabilities`](Self::validate_for_capabilities)
/// on the driver side before publishing.
///
/// [`ImuPort::capabilities`]: crate::sensor::ImuPort::capabilities
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImuData {
    /// 3-axis angular velocity in rad/s [`roll_rate`, `pitch_rate`, `yaw_rate`].
    pub angular_velocity: Option<[f64; 3]>,
    /// 3-axis linear acceleration in m/s² [ax, ay, az].
    pub linear_acceleration: Option<[f64; 3]>,
    /// 3-axis magnetic field in Tesla [mx, my, mz].
    pub magnetic_field: Option<[f64; 3]>,
    /// Fused orientation quaternion [w, x, y, z] (AHRS/INS output).
    pub orientation: Option<[f64; 4]>,
    /// Monotonic timestamp in milliseconds.
    pub timestamp_ms: u64,
}

impl ImuData {
    /// Verify that every field declared by `capabilities` is `Some`.
    ///
    /// Returns the first missing field as a [`ValidationError::MissingCapabilityField`].
    /// Fields NOT declared in `capabilities` are ignored regardless of whether
    /// they are `Some` or `None`.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::MissingCapabilityField`] for the first
    /// capability flag whose corresponding optional field is `None`.
    pub fn validate_for_capabilities(
        &self,
        capabilities: ImuCapability,
    ) -> Result<(), ValidationError> {
        if capabilities.contains(ImuCapability::GYROSCOPE) && self.angular_velocity.is_none() {
            return Err(ValidationError::MissingCapabilityField {
                capability: "GYROSCOPE",
                field: "angular_velocity",
            });
        }
        if capabilities.contains(ImuCapability::ACCELEROMETER) && self.linear_acceleration.is_none()
        {
            return Err(ValidationError::MissingCapabilityField {
                capability: "ACCELEROMETER",
                field: "linear_acceleration",
            });
        }
        if capabilities.contains(ImuCapability::MAGNETOMETER) && self.magnetic_field.is_none() {
            return Err(ValidationError::MissingCapabilityField {
                capability: "MAGNETOMETER",
                field: "magnetic_field",
            });
        }
        if capabilities.contains(ImuCapability::ORIENTATION) && self.orientation.is_none() {
            return Err(ValidationError::MissingCapabilityField {
                capability: "ORIENTATION",
                field: "orientation",
            });
        }
        Ok(())
    }
}

// ── Sensor Health ──────────────────────────────────────────────────────

/// Sensor data freshness status.
///
/// Read by algorithm ports each cycle. Written by sensor drivers or
/// the control thread staleness detector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SensorStatus {
    /// Data is fresh and within expected update interval.
    Ok,
    /// Data age exceeds staleness threshold — use last-known with degraded confidence.
    Stale,
    /// Sensor reported a fault or is unreachable.
    Error,
}

/// Stamped sensor health snapshot.
///
/// Embedded in algorithm port inputs. MS-010 `DeviceDriver` will write
/// to this via atomics; algorithm ports only read.
///
/// # Why return by value?
///
/// `SensorHealth` is a 16-byte `Copy` struct (`SensorStatus` + `u64` +
/// `u32`). [`ScannerPort::health`] and [`ImuPort::health`] return it by
/// value rather than reference because:
///
/// - Drivers update health out-of-band (atomic writes, watch channels).
///   Returning a reference would require the caller to hold a lock or
///   reason about snapshot-vs-live semantics.
/// - Copying 16 bytes is cheaper than the pointer indirection a
///   reference would introduce on access.
/// - Algorithms consume the snapshot once per tick and move on; there
///   is no benefit to sharing ownership.
///
/// [`ScannerPort::health`]: crate::sensor::ScannerPort::health
/// [`ImuPort::health`]: crate::sensor::ImuPort::health
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SensorHealth {
    /// Current status.
    pub status: SensorStatus,
    /// Monotonic timestamp of last successful data reception.
    pub last_update_ms: u64,
    /// Cumulative error count for diagnostics.
    pub error_count: u32,
}

impl SensorHealth {
    /// Healthy default — status Ok, no errors.
    #[must_use]
    pub const fn ok(timestamp_ms: u64) -> Self {
        Self {
            status: SensorStatus::Ok,
            last_update_ms: timestamp_ms,
            error_count: 0,
        }
    }

    /// Check if data is considered reliable for algorithm use.
    #[must_use]
    pub const fn is_usable(&self) -> bool {
        matches!(self.status, SensorStatus::Ok | SensorStatus::Stale)
    }
}

// ── Device Mounting ────────────────────────────────────────────────────

/// Physical mounting position of a device on the robot body.
///
/// Coordinates are expressed in the robot body frame (`base_link`).
///
/// # Transform convention — `T_base←sensor`
///
/// `MountingPosition` represents the homogeneous transform that maps a
/// point expressed in the sensor frame to the same point expressed in
/// the `base_link` frame. The canonical composition is
///
/// ```text
/// T_base←sensor = Translation(x, y, z) · RotationZ(yaw)
/// ```
///
/// That is, **rotation is applied first, then translation**. A point
/// `p_sensor = (px, py, pz)` in the sensor frame maps to `base_link` as
///
/// ```text
/// p_base = R_z(yaw) · p_sensor + (x, y, z)
/// ```
///
/// In 4×4 matrix form:
///
/// ```text
/// [ cos(yaw)  -sin(yaw)  0  x ]
/// [ sin(yaw)   cos(yaw)  0  y ]
/// [    0          0      1  z ]
/// [    0          0      0  1 ]
/// ```
///
/// Axes follow the ROS REP-103 right-handed `base_link` convention:
/// `X` forward, `Y` left, `Z` up; yaw is a positive rotation about the
/// `Z` axis (CCW viewed from above).
///
/// Use [`to_matrix`](Self::to_matrix) for the forward transform and
/// [`transform_point`](Self::transform_point) to map a sensor-frame
/// point into `base_link` without building the full matrix.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MountingPosition {
    /// X offset from `base_link` origin in meters (forward positive).
    pub x: f64,
    /// Y offset from `base_link` origin in meters (left positive).
    pub y: f64,
    /// Z offset from `base_link` origin in meters (up positive).
    pub z: f64,
    /// Yaw rotation in radians (positive CCW about Z).
    pub yaw: f64,
}

impl MountingPosition {
    pub const ORIGIN: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        yaw: 0.0,
    };

    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64, yaw: f64) -> Self {
        Self { x, y, z, yaw }
    }

    /// Homogeneous 4×4 transform `T_base←sensor`.
    ///
    /// Row-major, suitable for direct use with column vectors in
    /// `base_point = M · sensor_point`.
    #[must_use]
    pub fn to_matrix(&self) -> [[f64; 4]; 4] {
        let c = self.yaw.cos();
        let s = self.yaw.sin();
        [
            [c, -s, 0.0, self.x],
            [s, c, 0.0, self.y],
            [0.0, 0.0, 1.0, self.z],
            [0.0, 0.0, 0.0, 1.0],
        ]
    }

    /// Transform a point from the sensor frame into the `base_link` frame.
    ///
    /// Applies `R_z(yaw) · p + (x, y, z)` — rotation first, then
    /// translation.
    #[must_use]
    pub fn transform_point(&self, p_sensor: [f64; 3]) -> [f64; 3] {
        let c = self.yaw.cos();
        let s = self.yaw.sin();
        [
            c * p_sensor[0] - s * p_sensor[1] + self.x,
            s * p_sensor[0] + c * p_sensor[1] + self.y,
            p_sensor[2] + self.z,
        ]
    }

    /// Inverse transform: map a point from `base_link` back to the
    /// sensor frame.
    ///
    /// Equivalent to `R_z(-yaw) · (p - translation)`.
    #[must_use]
    pub fn inverse_transform_point(&self, p_base: [f64; 3]) -> [f64; 3] {
        let c = self.yaw.cos();
        let s = self.yaw.sin();
        let dx = p_base[0] - self.x;
        let dy = p_base[1] - self.y;
        [c * dx + s * dy, -s * dx + c * dy, p_base[2] - self.z]
    }
}

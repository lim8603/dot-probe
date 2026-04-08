//! Device data types — sensor measurements, health, and mounting information.
//!
//! These types are shared across device drivers, algorithm ports, and UI layers.
//! They live in `probe-device` so that consumers don't need to depend on
//! `probe-robot` (which contains domain logic like kinematics and navigation).

use serde::{Deserialize, Serialize};

// ── Scanner Types ──────────────────────────────────────────────────────

/// Scanner hardware category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScannerType {
    /// Single-plane 2D LiDAR (SICK TiM, R2000, Hokuyo).
    Lidar2D,
    /// Multi-layer mechanical spinning 3D LiDAR (Ouster, Velodyne).
    Lidar3D,
    /// Solid-state 3D LiDAR — non-repetitive pattern (Livox).
    SolidState3D,
    /// SIL2/PLd certified safety scanner (SICK microScan3, Keyence SZ).
    SafetyScanner,
    /// Time-of-Flight depth camera (RealSense, Basler ToF).
    ToFCamera,
}

/// 2D laser scan — single-plane polar range array.
///
/// Covers both standard 2D LiDAR and safety scanners.
/// Angular samples are uniformly spaced: `angle_min + i * angle_increment`.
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
    /// Ring/layer index for multi-layer LiDAR. `None` for solid-state.
    pub ring_id: Option<u16>,
}

/// 3D point cloud — from spinning or solid-state LiDAR.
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

/// Scanner output data — polymorphic over scanner types.
///
/// Algorithms use `match` to handle supported data types.
#[derive(Debug, Clone, PartialEq)]
pub enum ScanData {
    /// Single-plane 2D LiDAR / safety scanner.
    Scan2D(LaserScan2D),
    /// 3D point cloud (spinning or solid-state LiDAR).
    Cloud3D(PointCloud3D),
    /// Depth image (ToF camera).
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
    pub const fn empty() -> Self { Self(0) }

    /// All capabilities.
    #[must_use]
    pub const fn all() -> Self { Self(0b0000_1111) }

    /// Combine two capability sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self { Self(self.0 | other.0) }

    /// Check if all bits in `other` are present in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool { (self.0 & other.0) == other.0 }

    /// Check if any bits in `other` are present in `self`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool { (self.0 & other.0) != 0 }

    /// Raw bits value.
    #[must_use]
    pub const fn bits(self) -> u8 { self.0 }
}

impl std::ops::BitOr for ImuCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self { self.union(rhs) }
}

impl std::ops::BitAnd for ImuCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self { Self(self.0 & rhs.0) }
}

/// IMU measurement — all fields are `Option` gated by [`ImuCapability`].
///
/// Drivers provide calibrated SI-unit data. Bias/scale compensation
/// is the driver's responsibility, not the consumer's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImuData {
    /// 3-axis angular velocity in rad/s [roll_rate, pitch_rate, yaw_rate].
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
/// Used by UI layers (device health LED overlay) and algorithms
/// (sensor-to-robot frame transform). Coordinates are in the robot
/// body frame (base_link).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MountingPosition {
    /// X offset from base_link origin in meters (forward positive).
    pub x: f64,
    /// Y offset from base_link origin in meters (left positive).
    pub y: f64,
    /// Z offset from base_link origin in meters (up positive).
    pub z: f64,
    /// Yaw rotation in radians (mounting direction).
    pub yaw: f64,
}

impl MountingPosition {
    pub const ORIGIN: Self = Self { x: 0.0, y: 0.0, z: 0.0, yaw: 0.0 };

    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64, yaw: f64) -> Self {
        Self { x, y, z, yaw }
    }
}

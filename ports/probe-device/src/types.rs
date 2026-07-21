//! Shared device types — sensor health, status, physical mounting, and
//! 3D geometry primitives shared across Scanner / Vision slots.
//!
//! TASK-081C (MS-010 Phase 1): this module carries the device-agnostic
//! primitives that every slot (Scanner / IMU / BMS / Contactor / Brake)
//! shares. Category-specific frame types live in each slot's own
//! `types.rs` (`scanner::types`, `imu::types`, `bms::types`, ...).
//!
//! TASK-081B (MS-010 Phase 1): `Point3D` and `CameraIntrinsics` promoted
//! from `scanner::types` to this module — now shared by Scanner (depth →
//! 3D conversion) and Vision (stereo reconstruction / visual servoing).

use serde::{Deserialize, Serialize};

// ── Sensor Health ──────────────────────────────────────────────────────

/// Sensor data freshness status.
///
/// Read by algorithm ports each cycle. Written by sensor drivers or
/// the control thread staleness detector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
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
/// [`ScannerPort::health`]: crate::scanner::ScannerPort
/// [`ImuPort::health`]: crate::imu::ImuPort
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

// ── 3D Geometry Primitives ─────────────────────────────────────────────

/// A single 3D point with optional metadata.
///
/// Used by `ScanData::Cloud3D` for `LiDAR` points and by Vision
/// algorithms for stereo-reconstructed 3D points / visual-servoing
/// feature points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Reflectance intensity (0.0–1.0 normalized). `None` if not available.
    pub intensity: Option<f64>,
    /// Ring/layer index for multi-layer `LiDAR`. `None` for solid-state
    /// sensors and Vision-derived points.
    pub ring_id: Option<u16>,
}

/// Camera intrinsic parameters — shared by depth-camera `DepthImage`
/// (Scanner) and RGB / stereo frames (Vision).
///
/// For a finite positive depth `z` at pixel `(u, v)`, the 3D point in
/// the camera frame (Z forward, X right, Y down) is:
///
/// ```text
/// x = (u - cx) * z / fx
/// y = (v - cy) * z / fy
/// z = z
/// ```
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
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4) — construct via
/// [`new`](Self::new) / [`ORIGIN`](Self::ORIGIN).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensor_health_ok_is_usable() {
        let h = SensorHealth::ok(100);
        assert!(h.is_usable());
        assert_eq!(h.error_count, 0);
    }

    #[test]
    fn sensor_health_stale_is_usable() {
        let h = SensorHealth {
            status: SensorStatus::Stale,
            last_update_ms: 100,
            error_count: 0,
        };
        assert!(h.is_usable());
    }

    #[test]
    fn sensor_health_error_not_usable() {
        let h = SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 0,
            error_count: 3,
        };
        assert!(!h.is_usable());
    }
}

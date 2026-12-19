//! 3D rigid-body transforms (SE(3)) for the Probe transform tree.
//!
//! All transforms are represented as translation + unit quaternion rotation.
//! 2D AGV use is supported via convenience constructors that set z=0,
//! roll=pitch=0.

use crate::float;
use std::ops::Mul;

/// How far below 1 `|sin(pitch)|` may fall and still count as gimbal lock.
const GIMBAL_LOCK_MARGIN: f64 = 4.0 * f64::EPSILON;

// ── Quaternion ───────────────────────────────────────────────────────

/// Unit quaternion (w, x, y, z) for 3D rotation.
///
/// Convention: Hamilton product, right-hand rule.
/// Identity: `(1, 0, 0, 0)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quaternion {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Quaternion {
    /// Identity rotation.
    pub const IDENTITY: Self = Self {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    /// Create from components. Normalizes automatically.
    // RATIONALE: `w, x, y, z` is the canonical Hamilton-quaternion component
    // naming (see the convention on [`Quaternion`]).
    #[allow(clippy::many_single_char_names)]
    #[must_use]
    pub fn new(w: f64, x: f64, y: f64, z: f64) -> Self {
        let mut q = Self { w, x, y, z };
        q.normalize();
        q
    }

    /// Create from yaw angle only (2D rotation around Z axis).
    #[must_use]
    pub fn from_yaw(yaw: f64) -> Self {
        let half = yaw * 0.5;
        Self {
            w: float::cos(half),
            x: 0.0,
            y: 0.0,
            z: float::sin(half),
        }
    }

    /// Create from Euler angles (roll, pitch, yaw) in radians.
    /// Rotation order: Z(yaw) * Y(pitch) * X(roll).
    #[must_use]
    pub fn from_euler(roll: f64, pitch: f64, yaw: f64) -> Self {
        let (sr, cr) = float::sin_cos(roll * 0.5);
        let (sp, cp) = float::sin_cos(pitch * 0.5);
        let (sy, cy) = float::sin_cos(yaw * 0.5);

        Self::new(
            cr * cp * cy + sr * sp * sy,
            sr * cp * cy - cr * sp * sy,
            cr * sp * cy + sr * cp * sy,
            cr * cp * sy - sr * sp * cy,
        )
    }

    /// Extract yaw angle (rotation around Z). Suitable for 2D use.
    #[must_use]
    pub fn yaw(&self) -> f64 {
        let siny_cosp = 2.0 * (self.w * self.z + self.x * self.y);
        let cosy_cosp = 1.0 - 2.0 * (self.y * self.y + self.z * self.z);
        float::atan2(siny_cosp, cosy_cosp)
    }

    /// Extract (roll, pitch, yaw) Euler angles in radians.
    // RATIONALE: `sinr_cosp` / `siny_cosp` and `cosr_cosp` / `cosy_cosp`
    // are the standard Euler-from-quaternion intermediate names (see the
    // ZYX rotation sequence convention). Renaming would obscure the
    // symmetry between the roll and yaw formulas and break recognition
    // with published references.
    #[allow(clippy::similar_names)]
    #[must_use]
    pub fn to_euler(&self) -> (f64, f64, f64) {
        // Pitch (Y)
        let sinp = 2.0 * (self.w * self.y - self.z * self.x);

        // Gimbal lock: roll and yaw turn about the same axis, so only their
        // difference (pitch up) or sum (pitch down) is defined. Computing each
        // with `atan2` would divide rounding noise by rounding noise; instead
        // pin roll to 0 and take the combined angle from the half-angle
        // quaternion components, which stay well-conditioned. The threshold
        // is a few ULPs below 1, where `cos(pitch)` is about 3e-8 and the
        // `atan2` arguments of the regular branch are still above noise.
        if sinp.abs() >= 1.0 - GIMBAL_LOCK_MARGIN {
            let pitch = std::f64::consts::FRAC_PI_2.copysign(sinp);
            let combined = 2.0 * float::atan2(self.x, self.w);
            let yaw = if sinp > 0.0 { -combined } else { combined };
            // Twice an angle in (-π, π] spans (-2π, 2π]; fold it back so `q` and
            // `-q` give the same yaw, in the regular branch's range.
            return (0.0, pitch, crate::normalize_angle(yaw));
        }

        // Roll (X)
        let sinr_cosp = 2.0 * (self.w * self.x + self.y * self.z);
        let cosr_cosp = 1.0 - 2.0 * (self.x * self.x + self.y * self.y);
        let roll = float::atan2(sinr_cosp, cosr_cosp);
        let pitch = float::asin(sinp);

        // Yaw (Z)
        let siny_cosp = 2.0 * (self.w * self.z + self.x * self.y);
        let cosy_cosp = 1.0 - 2.0 * (self.y * self.y + self.z * self.z);
        let yaw = float::atan2(siny_cosp, cosy_cosp);

        (roll, pitch, yaw)
    }

    /// Squared norm (should be 1.0 for unit quaternions).
    #[must_use]
    pub fn norm_sq(&self) -> f64 {
        self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// Normalize in place.
    pub fn normalize(&mut self) {
        let n = self.norm_sq().sqrt();
        if n > 1e-15 {
            self.w /= n;
            self.x /= n;
            self.y /= n;
            self.z /= n;
        }
    }

    /// Conjugate (inverse for unit quaternions).
    #[must_use]
    pub fn conjugate(&self) -> Self {
        Self {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    /// Rotate a 3D point by this quaternion: q * p * q⁻¹.
    #[must_use]
    pub fn rotate_point(&self, px: f64, py: f64, pz: f64) -> (f64, f64, f64) {
        // Optimized: avoids full quaternion multiply
        let tx = 2.0 * (self.y * pz - self.z * py);
        let ty = 2.0 * (self.z * px - self.x * pz);
        let tz = 2.0 * (self.x * py - self.y * px);
        (
            px + self.w * tx + self.y * tz - self.z * ty,
            py + self.w * ty + self.z * tx - self.x * tz,
            pz + self.w * tz + self.x * ty - self.y * tx,
        )
    }
}

/// Hamilton product: `a * b` applies rotation `b` first, then `a`.
impl Mul for Quaternion {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        Self {
            w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
            x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
        }
    }
}

// ── Transform3D ──────────────────────────────────────────────────────

/// 3D rigid-body transform: translation + rotation.
///
/// Represents the pose of frame B relative to frame A.
/// Applying the transform converts a point in B's frame to A's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform3D {
    pub translation: [f64; 3],
    pub rotation: Quaternion,
}

impl Transform3D {
    /// Identity transform (no translation, no rotation).
    pub const IDENTITY: Self = Self {
        translation: [0.0, 0.0, 0.0],
        rotation: Quaternion::IDENTITY,
    };

    /// Create a full 3D transform.
    #[must_use]
    pub fn new(tx: f64, ty: f64, tz: f64, rotation: Quaternion) -> Self {
        Self {
            translation: [tx, ty, tz],
            rotation,
        }
    }

    /// Create from 2D pose (x, y, yaw). Sets z=0, roll=pitch=0.
    #[must_use]
    pub fn from_2d(x: f64, y: f64, yaw: f64) -> Self {
        Self {
            translation: [x, y, 0.0],
            rotation: Quaternion::from_yaw(yaw),
        }
    }

    /// Extract 2D pose (x, y, yaw) by projecting onto the XY plane.
    #[must_use]
    pub fn to_2d(&self) -> (f64, f64, f64) {
        (
            self.translation[0],
            self.translation[1],
            self.rotation.yaw(),
        )
    }

    /// Compose two transforms: `self * other`.
    ///
    /// If `self` is A→B and `other` is B→C, the result is A→C.
    #[must_use]
    pub fn compose(&self, other: &Transform3D) -> Transform3D {
        let (rx, ry, rz) = self.rotation.rotate_point(
            other.translation[0],
            other.translation[1],
            other.translation[2],
        );
        Transform3D {
            translation: [
                self.translation[0] + rx,
                self.translation[1] + ry,
                self.translation[2] + rz,
            ],
            rotation: self.rotation * other.rotation,
        }
    }

    /// Inverse transform. If `self` is A→B, the result is B→A.
    #[must_use]
    pub fn inverse(&self) -> Transform3D {
        let inv_rot = self.rotation.conjugate();
        let (rx, ry, rz) = inv_rot.rotate_point(
            self.translation[0],
            self.translation[1],
            self.translation[2],
        );
        Transform3D {
            translation: [-rx, -ry, -rz],
            rotation: inv_rot,
        }
    }

    /// Transform a 3D point from child frame to parent frame.
    #[must_use]
    pub fn transform_point(&self, px: f64, py: f64, pz: f64) -> (f64, f64, f64) {
        let (rx, ry, rz) = self.rotation.rotate_point(px, py, pz);
        (
            self.translation[0] + rx,
            self.translation[1] + ry,
            self.translation[2] + rz,
        )
    }

    /// X component of the translation.
    #[must_use]
    pub fn x(&self) -> f64 {
        self.translation[0]
    }
    #[must_use]
    pub fn y(&self) -> f64 {
        self.translation[1]
    }
    #[must_use]
    pub fn z(&self) -> f64 {
        self.translation[2]
    }
}

// ── Tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    const TOL: f64 = 1e-10;

    #[test]
    fn gimbal_lock_yaw_stays_in_range_for_either_sign_of_the_quaternion() {
        for pitch in [FRAC_PI_2, -FRAC_PI_2] {
            for yaw in [-3.0, -1.2, 0.0, 2.5, 3.1] {
                let q = Quaternion::from_euler(0.0, pitch, yaw);
                let negated = Quaternion::new(-q.w, -q.x, -q.y, -q.z);
                let (_, _, a) = q.to_euler();
                let (_, _, b) = negated.to_euler();
                assert!((-PI..=PI).contains(&a), "pitch {pitch} yaw {yaw}: {a}");
                assert!(
                    (-PI..=PI).contains(&b),
                    "pitch {pitch} yaw {yaw}: -q gives {b}"
                );
                assert!((a - b).abs() < 1e-12, "pitch {pitch} yaw {yaw}: {a} vs {b}");
            }
        }
    }

    // ── Quaternion tests ─────────────────────────────────────────

    #[test]
    fn quaternion_identity() {
        let q = Quaternion::IDENTITY;
        assert!((q.norm_sq() - 1.0).abs() < TOL);
        let (px, py, pz) = q.rotate_point(1.0, 2.0, 3.0);
        assert!((px - 1.0).abs() < TOL);
        assert!((py - 2.0).abs() < TOL);
        assert!((pz - 3.0).abs() < TOL);
    }

    #[test]
    fn quaternion_yaw_90() {
        let q = Quaternion::from_yaw(FRAC_PI_2);
        // Rotate (1, 0, 0) by 90° around Z → (0, 1, 0)
        let (px, py, pz) = q.rotate_point(1.0, 0.0, 0.0);
        assert!(px.abs() < TOL, "px={px}");
        assert!((py - 1.0).abs() < TOL, "py={py}");
        assert!(pz.abs() < TOL);
    }

    #[test]
    fn quaternion_yaw_roundtrip() {
        let yaw = 1.23;
        let q = Quaternion::from_yaw(yaw);
        assert!((q.yaw() - yaw).abs() < TOL);
    }

    #[test]
    fn quaternion_euler_roundtrip() {
        let (r, p, y) = (0.1, 0.2, 0.3);
        let q = Quaternion::from_euler(r, p, y);
        let (r2, p2, y2) = q.to_euler();
        assert!((r - r2).abs() < TOL, "roll: {r} vs {r2}");
        assert!((p - p2).abs() < TOL, "pitch: {p} vs {p2}");
        assert!((y - y2).abs() < TOL, "yaw: {y} vs {y2}");
    }

    #[test]
    fn quaternion_euler_roundtrip_at_gimbal_lock() {
        for pitch in [FRAC_PI_2, -FRAC_PI_2] {
            let q = Quaternion::from_euler(0.3, pitch, -1.2);
            let (r, p, y) = q.to_euler();
            let back = Quaternion::from_euler(r, p, y);
            // A quaternion and its negation are the same rotation.
            let sign = if q.w * back.w + q.x * back.x + q.y * back.y + q.z * back.z < 0.0 {
                -1.0
            } else {
                1.0
            };
            for (a, b) in [(q.w, back.w), (q.x, back.x), (q.y, back.y), (q.z, back.z)] {
                assert!(
                    (a - sign * b).abs() < 1e-12,
                    "pitch {pitch}: {q:?} vs {back:?}"
                );
            }
        }
    }

    #[test]
    fn quaternion_conjugate_is_inverse() {
        let q = Quaternion::from_euler(0.3, 0.5, 1.0);
        let qi = q.conjugate();
        let product = q * qi;
        assert!((product.w - 1.0).abs() < TOL);
        assert!(product.x.abs() < TOL);
        assert!(product.y.abs() < TOL);
        assert!(product.z.abs() < TOL);
    }

    #[test]
    fn quaternion_compose_yaw() {
        let q1 = Quaternion::from_yaw(FRAC_PI_4);
        let q2 = Quaternion::from_yaw(FRAC_PI_4);
        let q12 = q1 * q2;
        assert!((q12.yaw() - FRAC_PI_2).abs() < TOL);
    }

    #[test]
    fn quaternion_normalization() {
        let q = Quaternion::new(2.0, 0.0, 0.0, 0.0);
        assert!((q.norm_sq() - 1.0).abs() < TOL);
    }

    // ── Transform3D tests ────────────────────────────────────────

    #[test]
    fn transform_identity() {
        let t = Transform3D::IDENTITY;
        let (px, py, pz) = t.transform_point(1.0, 2.0, 3.0);
        assert!((px - 1.0).abs() < TOL);
        assert!((py - 2.0).abs() < TOL);
        assert!((pz - 3.0).abs() < TOL);
    }

    #[test]
    fn transform_pure_translation() {
        let t = Transform3D::new(10.0, 20.0, 30.0, Quaternion::IDENTITY);
        let (px, py, pz) = t.transform_point(1.0, 2.0, 3.0);
        assert!((px - 11.0).abs() < TOL);
        assert!((py - 22.0).abs() < TOL);
        assert!((pz - 33.0).abs() < TOL);
    }

    #[test]
    fn transform_2d_convenience() {
        let t = Transform3D::from_2d(5.0, 3.0, FRAC_PI_2);
        let (x, y, yaw) = t.to_2d();
        assert!((x - 5.0).abs() < TOL);
        assert!((y - 3.0).abs() < TOL);
        assert!((yaw - FRAC_PI_2).abs() < TOL);
    }

    #[test]
    fn transform_compose_translations() {
        let a = Transform3D::new(1.0, 0.0, 0.0, Quaternion::IDENTITY);
        let b = Transform3D::new(0.0, 2.0, 0.0, Quaternion::IDENTITY);
        let ab = a.compose(&b);
        assert!((ab.x() - 1.0).abs() < TOL);
        assert!((ab.y() - 2.0).abs() < TOL);
    }

    #[test]
    fn transform_compose_rotation_then_translation() {
        // A: rotate 90° around Z
        let a = Transform3D::new(0.0, 0.0, 0.0, Quaternion::from_yaw(FRAC_PI_2));
        // B: translate (1, 0, 0) in B's frame
        let b = Transform3D::new(1.0, 0.0, 0.0, Quaternion::IDENTITY);
        let ab = a.compose(&b);
        // After rotation, B's X becomes A's Y
        assert!(ab.x().abs() < TOL, "x={}", ab.x());
        assert!((ab.y() - 1.0).abs() < TOL, "y={}", ab.y());
    }

    #[test]
    fn transform_inverse_roundtrip() {
        let t = Transform3D::new(3.0, 4.0, 5.0, Quaternion::from_euler(0.1, 0.2, 0.3));
        let ti = t.inverse();
        let identity = t.compose(&ti);
        assert!(identity.x().abs() < TOL, "x={}", identity.x());
        assert!(identity.y().abs() < TOL, "y={}", identity.y());
        assert!(identity.z().abs() < TOL, "z={}", identity.z());
        assert!((identity.rotation.w - 1.0).abs() < TOL);
    }

    #[test]
    fn transform_2d_compose_matches_manual() {
        // Robot at (2, 3) heading 90°, scanner at (0.5, 0, 0) in robot frame
        let map_to_robot = Transform3D::from_2d(2.0, 3.0, FRAC_PI_2);
        let robot_to_scanner = Transform3D::from_2d(0.5, 0.0, 0.0);
        let map_to_scanner = map_to_robot.compose(&robot_to_scanner);

        let (sx, sy, _) = map_to_scanner.to_2d();
        // Scanner at (0.5, 0) in robot frame, robot heading +Y
        // World: scanner X = 2 + 0.5*cos(90°) = 2, Y = 3 + 0.5*sin(90°) = 3.5
        assert!((sx - 2.0).abs() < TOL, "sx={sx}");
        assert!((sy - 3.5).abs() < TOL, "sy={sy}");
    }

    #[test]
    fn transform_chain_three_frames() {
        // map → odom → base_link
        let map_to_odom = Transform3D::from_2d(10.0, 0.0, 0.0);
        let odom_to_base = Transform3D::from_2d(1.0, 0.0, FRAC_PI_2);
        let map_to_base = map_to_odom.compose(&odom_to_base);

        let (x, y, yaw) = map_to_base.to_2d();
        assert!((x - 11.0).abs() < TOL);
        assert!(y.abs() < TOL);
        assert!((yaw - FRAC_PI_2).abs() < TOL);
    }

    #[test]
    fn transform_point_with_rotation_and_translation() {
        // Frame at (1, 2, 0) rotated 90° around Z
        let t = Transform3D::from_2d(1.0, 2.0, FRAC_PI_2);
        // Point (1, 0, 0) in child frame → world
        let (px, py, _) = t.transform_point(1.0, 0.0, 0.0);
        // Rotated: (1,0) → (0,1), then translated: (1, 3)
        assert!((px - 1.0).abs() < TOL, "px={px}");
        assert!((py - 3.0).abs() < TOL, "py={py}");
    }
}

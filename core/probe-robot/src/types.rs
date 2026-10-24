use serde::{Deserialize, Serialize};

// ── KinematicsModel ─────────────────────────────────────────────────────

/// Motor kinematics model variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum KinematicsModel {
    /// Tractor-style: front steering + rear drive.
    SingleSteer,
    /// Tank/wheelbase: independent left/right drive.
    Differential,
    /// Omnidirectional: 4 mecanum wheels.
    Mecanum,
    /// Quad-steer: front + rear steering, front + rear drive.
    /// Enables tight turning and crab (lateral) movement.
    DoubleSteer,
}

// ── DoubleSteerMode ────────────────────────────────────────────────────

/// Drive mode automatically selected by `DoubleSteer` IK based on the
/// commanded velocity. This is a diagnostic output, not a user input.
///
/// Currently defined for future diagnostic use — IK auto-detects the
/// mode but does not yet populate it in `WheelVelocities`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DoubleSteerMode {
    /// No steering, both axles drive forward.
    Straight,
    /// Front/rear steer in opposite directions for tight turning.
    CounterSteer,
    /// Only front axle steers (rear stays at 0).
    FrontSteer,
    /// Only rear axle steers (front stays at 0).
    RearSteer,
    /// Front/rear steer in the same direction — lateral movement, no rotation.
    CrabSteer,
    /// Spin in place — front/rear at max opposing angles, v=0.
    PivotTurn,
}

// ── DriveMethod ────────────────────────────────────────────────────────

/// Driving method — determines which [`DriveProfile`] to apply.
///
/// The planner or operator selects a method, and the motion shaper
/// uses the corresponding acceleration/speed profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DriveMethod {
    /// Manual joystick control (gentle limits).
    Manual,
    /// Straight-line segment (high speed, moderate accel).
    Straight,
    /// Curved segment (reduced speed, smooth accel).
    Curve,
    /// Precise positioning (low speed, tight tolerance).
    Accurate,
    /// In-place rotation to align heading (angular only).
    AlignAngle,
}

// ── DriveProfile ───────────────────────────────────────────────────────

/// Acceleration and speed limits for a specific [`DriveMethod`].
///
/// All fields use SI units: m/s, m/s², rad/s, rad/s².
/// Acceleration and deceleration are **asymmetric** — real vehicles
/// brake harder than they accelerate due to friction/load differences.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DriveProfile {
    pub max_linear_speed: f64,
    /// Minimum linear speed (m/s). Serves two roles:
    ///
    /// 1. Dead-zone threshold — speeds below this snap to zero when stopping.
    /// 2. Arrival approach speed — minimum speed maintained during final deceleration.
    pub min_linear_speed: f64,
    pub max_angular_speed: f64,
    pub min_angular_speed: f64,
    /// Linear acceleration (m/s²). Applied when speeding up.
    pub linear_accel: f64,
    /// Linear deceleration (m/s²). Applied when slowing down. Typically > accel.
    pub linear_decel: f64,
    /// Angular acceleration (rad/s²).
    pub angular_accel: f64,
    /// Angular deceleration (rad/s²).
    pub angular_decel: f64,
    /// Linear jerk limit (m/s³). Rate of change of acceleration.
    /// `0.0` = trapezoidal profile (instant accel transitions).
    /// Positive values enable S-curve smoothing for load safety.
    #[serde(default)]
    pub linear_jerk: f64,
    /// Angular jerk limit (rad/s³). `0.0` = trapezoidal.
    #[serde(default)]
    pub angular_jerk: f64,
}

impl DriveProfile {
    /// Default profile for a given drive method.
    #[must_use]
    pub fn for_method(method: DriveMethod) -> Self {
        match method {
            DriveMethod::Manual => Self {
                max_linear_speed: 0.5,
                min_linear_speed: 0.0,
                max_angular_speed: 0.5,
                min_angular_speed: 0.0,
                linear_accel: 0.3,
                linear_decel: 0.5,
                angular_accel: 0.3,
                angular_decel: 0.5,
                linear_jerk: 0.0,
                angular_jerk: 0.0,
            },
            DriveMethod::Straight => Self {
                max_linear_speed: 1.5,
                min_linear_speed: 0.05,
                max_angular_speed: 0.8,
                min_angular_speed: 0.0,
                linear_accel: 0.8,
                linear_decel: 1.2,
                angular_accel: 0.6,
                angular_decel: 1.0,
                linear_jerk: 0.0,
                angular_jerk: 0.0,
            },
            DriveMethod::Curve => Self {
                max_linear_speed: 0.8,
                min_linear_speed: 0.05,
                max_angular_speed: 1.0,
                min_angular_speed: 0.0,
                linear_accel: 0.5,
                linear_decel: 0.8,
                angular_accel: 0.5,
                angular_decel: 0.8,
                linear_jerk: 0.0,
                angular_jerk: 0.0,
            },
            DriveMethod::Accurate => Self {
                max_linear_speed: 0.3,
                min_linear_speed: 0.02,
                max_angular_speed: 0.3,
                min_angular_speed: 0.0,
                linear_accel: 0.3,
                linear_decel: 0.5,
                angular_accel: 0.3,
                angular_decel: 0.5,
                linear_jerk: 0.0,
                angular_jerk: 0.0,
            },
            DriveMethod::AlignAngle => Self {
                max_linear_speed: 0.0,
                min_linear_speed: 0.0,
                max_angular_speed: 1.0,
                min_angular_speed: 0.02,
                linear_accel: 0.0,
                linear_decel: 0.0,
                angular_accel: 0.8,
                angular_decel: 1.2,
                linear_jerk: 0.0,
                angular_jerk: 0.0,
            },
        }
    }
}

// ── LocalizationStrategy ────────────────────────────────────────────────

/// Localization strategy variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LocalizationStrategy {
    /// Retroreflector triangulation (AGV).
    Reflector,
    /// 2D `LiDAR` + IMU + encoder fusion (AMR).
    Slam2d,
    /// Hybrid: reflector-priority with SLAM fallback (AGV/AMR).
    ReflectorSlamFusion,
    /// 3D `LiDAR` for unstructured terrain (Humanoid/Quadruped).
    Slam3d,
    /// Camera-based SLAM (Humanoid/Quadruped).
    VisualSlam,
}

// ── AlarmGrade ──────────────────────────────────────────────────────────

/// Safety alarm severity — 5 levels from operational degradation to
/// service-required shutdown.
///
/// - `Critical` → service/repair required, robot must not operate.
/// - `Emergency` → immediate motor stop, transition to `EmergencyStop`.
/// - `Danger` → near-critical condition, aggressive deceleration.
/// - `Warning` → significant degradation, moderate deceleration.
/// - `Caution` → minor anomaly, slight deceleration.
///
/// Used system-wide: speed limit decisions (ISO 3691-4), alarm event
/// recording, and UI/operator notification.
///
/// # Ordering (`Critical > Emergency`)
///
/// Variant declaration order defines severity:
/// `Caution` (lowest) → `Critical` (highest).
/// `PartialOrd`/`Ord` are derived from this order —
/// **do not reorder variants** without updating all ordering-dependent code.
///
/// `Critical` ranks above `Emergency` by design: `Emergency` is a
/// recoverable hard-stop (e.g., an obstacle enters a safety zone — motors
/// stop now, but operation resumes when the zone clears). `Critical` is
/// terminal until a human services the robot (e.g., encoder failure,
/// persistent fault). Speed-limit behaviour is identical (both produce
/// factor = 0.0 in `SafetySpeedLimit::for_grade`), but lifecycle and
/// operator-notification semantics differ — `highest_grade()` on a manager
/// that holds both returns `Critical`, which correctly signals "do not
/// resume automatically even if Emergency clears."
///
/// Prefer [`is_full_stop`](Self::is_full_stop) and
/// [`is_operational`](Self::is_operational) over raw ordering comparisons
/// when the caller wants a stop/move decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AlarmGrade {
    /// Minor anomaly — slight speed reduction (factor 0.8 + cap).
    Caution,
    /// Significant degradation — moderate speed reduction (factor 0.5 + cap).
    Warning,
    /// Near-critical — the robot pauses, keeping its work, and goes on once the
    /// condition clears.
    Danger,
    /// Immediate stop — E-Stop, safety scanner breach. Latched: a person clears it
    /// once the condition has cleared.
    Emergency,
    /// Service required — robot must not operate until serviced by a human.
    /// NOT automatically recoverable; higher priority than `Emergency` so
    /// `highest_grade()` does not let an Emergency clear mask a Critical fault.
    Critical,
}

impl AlarmGrade {
    /// Whether this grade requires the robot to fully stop (factor 0.0).
    ///
    /// Returns `true` for [`Emergency`](Self::Emergency) and
    /// [`Critical`](Self::Critical). Use this in control code instead of
    /// `grade >= AlarmGrade::Emergency` so the predicate survives any
    /// future reordering of variants.
    #[must_use]
    pub const fn is_full_stop(self) -> bool {
        matches!(self, Self::Emergency | Self::Critical)
    }

    /// Whether the robot may still move (possibly at reduced speed) under
    /// this grade.
    ///
    /// Logical inverse of [`is_full_stop`](Self::is_full_stop):
    /// returns `true` for `Caution`, `Warning`, `Danger`.
    #[must_use]
    pub const fn is_operational(self) -> bool {
        !self.is_full_stop()
    }
}

impl std::fmt::Display for AlarmGrade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Caution => write!(f, "Caution"),
            Self::Warning => write!(f, "Warning"),
            Self::Danger => write!(f, "Danger"),
            Self::Emergency => write!(f, "Emergency"),
            Self::Critical => write!(f, "Critical"),
        }
    }
}

// ── VelocityCommand ─────────────────────────────────────────────────────

/// Velocity command: linear (m/s) + lateral (m/s) + angular (rad/s).
///
/// `lateral` is the Y-axis (strafing) component. Used by Mecanum (full
/// 3-axis) and `DoubleSteer` (crab steering). For Differential and
/// `SingleSteer`, `lateral` is ignored by the inverse kinematics.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VelocityCommand {
    /// Forward linear velocity in m/s (robot X-axis).
    pub linear: f64,
    /// Lateral velocity in m/s (robot Y-axis, Mecanum strafing).
    #[serde(default)]
    pub lateral: f64,
    /// Angular velocity in rad/s (positive = counter-clockwise).
    pub angular: f64,
}

impl VelocityCommand {
    pub const ZERO: Self = Self {
        linear: 0.0,
        lateral: 0.0,
        angular: 0.0,
    };

    /// Create a 2-axis command (linear + angular). `lateral` defaults to 0.
    #[must_use]
    pub const fn new(linear: f64, angular: f64) -> Self {
        Self {
            linear,
            lateral: 0.0,
            angular,
        }
    }

    /// Create a 3-axis command (linear + lateral + angular) for Mecanum.
    #[must_use]
    pub const fn new_3axis(linear: f64, lateral: f64, angular: f64) -> Self {
        Self {
            linear,
            lateral,
            angular,
        }
    }

    /// Linear speed magnitude (forward axis only).
    #[must_use]
    pub fn speed(&self) -> f64 {
        self.linear.abs()
    }

    /// Total ground speed magnitude including lateral component.
    #[must_use]
    pub fn ground_speed(&self) -> f64 {
        (self.linear.powi(2) + self.lateral.powi(2)).sqrt()
    }

    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.linear.abs() < 1e-9 && self.lateral.abs() < 1e-9 && self.angular.abs() < 1e-9
    }

    /// Scale all axes by a uniform factor.
    #[must_use]
    pub fn scaled(&self, factor: f64) -> Self {
        Self {
            linear: self.linear * factor,
            lateral: self.lateral * factor,
            angular: self.angular * factor,
        }
    }

    /// Clamp each axis magnitude to the given absolute limits.
    ///
    /// Lateral axis shares `max_linear` limit. For independent lateral
    /// limiting, use `clamped_3axis`.
    #[must_use]
    pub fn clamped(&self, max_linear: f64, max_angular: f64) -> Self {
        Self {
            linear: self.linear.clamp(-max_linear, max_linear),
            lateral: self.lateral.clamp(-max_linear, max_linear),
            angular: self.angular.clamp(-max_angular, max_angular),
        }
    }

    /// Clamp each axis independently (Mecanum lateral has different max).
    #[must_use]
    pub fn clamped_3axis(&self, max_linear: f64, max_lateral: f64, max_angular: f64) -> Self {
        Self {
            linear: self.linear.clamp(-max_linear, max_linear),
            lateral: self.lateral.clamp(-max_lateral, max_lateral),
            angular: self.angular.clamp(-max_angular, max_angular),
        }
    }
}

// ── WheelVelocities ─────────────────────────────────────────────────────

/// Output of kinematics computation — wheel-level velocities.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum WheelVelocities {
    /// Differential drive output.
    Differential { left: f64, right: f64 },
    /// Single-steer drive output.
    ///
    /// `drive_speed` is measured at the tire contact point (not the
    /// steering axis). This matches the FK model in `kinematics.rs`.
    SingleSteer {
        steering_angle: f64,
        drive_speed: f64,
    },
    /// Mecanum 4-wheel output.
    Mecanum {
        front_left: f64,
        front_right: f64,
        rear_left: f64,
        rear_right: f64,
    },
    /// Double-steer (quad) output: front/rear steering angles + front/rear drive speeds.
    DoubleSteer {
        front_steering: f64,
        rear_steering: f64,
        front_drive: f64,
        rear_drive: f64,
    },
}

// ── Pose ────────────────────────────────────────────────────────────────

/// 2D pose: position (x, y) + orientation (theta).
///
/// Used for odometry integration and position estimation.
/// Theta is in radians. Callers should keep theta in `[-π, π]`; use
/// [`normalized()`](Self::normalized) to enforce this after arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    /// X position in meters.
    pub x: f64,
    /// Y position in meters.
    pub y: f64,
    /// Orientation in radians (positive = counter-clockwise).
    pub theta: f64,
}

impl Pose {
    pub const ORIGIN: Self = Self {
        x: 0.0,
        y: 0.0,
        theta: 0.0,
    };

    #[must_use]
    pub const fn new(x: f64, y: f64, theta: f64) -> Self {
        Self { x, y, theta }
    }

    /// Return a copy with theta normalized to `[-π, π]`.
    #[must_use]
    pub fn normalized(self) -> Self {
        Self {
            x: self.x,
            y: self.y,
            theta: probe_math::angle::normalize_angle(self.theta),
        }
    }

    /// Euclidean distance to another point.
    #[must_use]
    pub fn distance_to(&self, other: &Self) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

// ── RobotVelocity ──────────────────────────────────────────────────────

/// Robot-frame velocity output from forward kinematics.
///
/// 3-axis representation (vx, vy, omega) supports all drive types
/// including Mecanum strafing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RobotVelocity {
    /// Forward velocity in m/s (robot X-axis).
    pub vx: f64,
    /// Lateral velocity in m/s (robot Y-axis, non-zero for Mecanum).
    pub vy: f64,
    /// Angular velocity in rad/s (positive = counter-clockwise).
    pub omega: f64,
}

impl RobotVelocity {
    pub const ZERO: Self = Self {
        vx: 0.0,
        vy: 0.0,
        omega: 0.0,
    };

    #[must_use]
    pub const fn new(vx: f64, vy: f64, omega: f64) -> Self {
        Self { vx, vy, omega }
    }

    /// Linear speed magnitude (ignoring direction).
    #[must_use]
    pub fn speed(&self) -> f64 {
        (self.vx.powi(2) + self.vy.powi(2)).sqrt()
    }

    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.vx.abs() < 1e-9 && self.vy.abs() < 1e-9 && self.omega.abs() < 1e-9
    }
}

// ── Device types (re-exported from probe-device) ──────────────────────
pub use probe_device::{
    CameraIntrinsics, DepthImage, ImuCapability, ImuData, LaserScan2D, MountingPosition, Point3D,
    PointCloud3D, SafetyFieldStatus, ScanData, ScannerType, SensorHealth, SensorStatus,
};

// ── Traversal Constants ─────────────────────────────────────────────────

/// Well-known cost values for `TraversalGrid` cells.
///
/// Cell values range 0–255:
/// - `FREE` (0)         — fully traversable.
/// - 1–252              — graduated traversal difficulty (inflation zone).
/// - `INSCRIBED` (253)  — robot inscribed-radius boundary.
/// - `LETHAL` (254)     — definite collision.
/// - `UNKNOWN` (255)    — unmapped / outside walkable area.
pub mod traversal_cost {
    pub const FREE: u8 = 0;
    pub const INSCRIBED: u8 = 253;
    pub const LETHAL: u8 = 254;
    pub const UNKNOWN: u8 = 255;
}

/// Metadata shared by all traversal-grid layers and queries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridMetadata {
    /// Number of cells along the X axis.
    pub width: usize,
    /// Number of cells along the Y axis.
    pub height: usize,
    /// Meters per cell edge.
    pub resolution: f64,
    /// World X coordinate of cell (0, 0) center.
    pub origin_x: f64,
    /// World Y coordinate of cell (0, 0) center.
    pub origin_y: f64,
}

impl GridMetadata {
    /// Convert world coordinates to grid cell indices.
    /// Returns `None` if the point is outside the grid.
    #[must_use]
    pub fn world_to_grid(&self, wx: f64, wy: f64) -> Option<(usize, usize)> {
        let gx = ((wx - self.origin_x) / self.resolution).floor();
        let gy = ((wy - self.origin_y) / self.resolution).floor();
        if gx < 0.0 || gy < 0.0 {
            return None;
        }
        // The casts below are in range: the guard above rejects negatives,
        // this check rejects NaN (which passes `< 0.0`) and infinities, and
        // the bounds check rejects anything outside the grid.
        if !gx.is_finite() || !gy.is_finite() {
            return None;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let gx = gx as usize;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let gy = gy as usize;
        if gx >= self.width || gy >= self.height {
            return None;
        }
        Some((gx, gy))
    }

    /// Convert grid cell indices to world coordinates (cell center).
    #[must_use]
    #[allow(clippy::similar_names)]
    pub fn grid_to_world(&self, gx: usize, gy: usize) -> (f64, f64) {
        // Lossless: expected grid sizes (≤ 10^5 cells per side) fit within
        // the f64 mantissa (2^52).
        // RATIONALE: `gx_f` / `gy_f` mirror the `gx` / `gy` parameter
        //            naming by design (grid X/Y as f64); renaming would
        //            hurt the symmetry with `world_to_grid`.
        #[allow(clippy::cast_precision_loss)]
        let gx_f = gx as f64;
        #[allow(clippy::cast_precision_loss)]
        let gy_f = gy as f64;
        let wx = self.origin_x + (gx_f + 0.5) * self.resolution;
        let wy = self.origin_y + (gy_f + 0.5) * self.resolution;
        (wx, wy)
    }

    /// Total number of cells.
    #[must_use]
    pub fn cell_count(&self) -> usize {
        self.width * self.height
    }

    /// Flat index from (gx, gy).
    #[must_use]
    pub fn index(&self, gx: usize, gy: usize) -> usize {
        debug_assert!(
            gx < self.width && gy < self.height,
            "index out of bounds: ({gx}, {gy}) in {}x{}",
            self.width,
            self.height
        );
        gy * self.width + gx
    }
}

/// A single observed obstacle point (from sensors).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ObstaclePoint {
    /// World X in meters.
    pub x: f64,
    /// World Y in meters.
    pub y: f64,
    /// Monotonic timestamp when this point was observed.
    pub timestamp_ms: u64,
}

// ── Waypoint ────────────────────────────────────────────────────────────

/// A navigation waypoint in 2D space, with the rule for the leg that ends at it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Waypoint {
    pub x: f64,
    pub y: f64,
    /// Optional desired orientation at this waypoint. A leg with an attitude
    /// rule takes its heading from the rule instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theta: Option<f64>,
    /// How the robot drives the leg from the previous waypoint (or, for the
    /// first, from [`Self::from`] or where it stands) to this one.
    #[serde(default, skip_serializing_if = "Leg::is_free")]
    pub leg: Leg,
    /// Metres within which the robot counts as having reached this waypoint at the
    /// end of a leg that is not precise; `None` = the follower's own threshold. A
    /// precise leg ends on its precise stop instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival_m: Option<f64>,
    /// The curve the leg follows when its link is drawn as one, from the previous
    /// waypoint to this one; `None` = a straight leg. See ADR-096.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<crate::curve::LegCurve>,
    /// Where the leg starts when this is a path's first waypoint: the start of
    /// the link the robot stands on, so it drives on along the link as drawn,
    /// not from where it stands straight to this waypoint, and must be on it.
    /// `None` = the first leg starts where the robot stands. A later leg starts
    /// at the waypoint before it, whatever this says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<(f64, f64)>,
    /// A miss at the end of this waypoint's precise leg is for whoever sent the path
    /// to retry: the path drops as missed, and no work fault stands for it. A drive
    /// into a dock before a transfer sets it, backing out to try again. See ADR-085.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retry_miss: bool,
}

/// How the robot drives one leg of a path. See ADR-089.
///
/// A leg with an [`Attitude`] other than [`Attitude::Free`] is a straight line
/// driven with the heading the rule gives: the robot turns only at the start of
/// the leg, and only when [`Leg::turn_at_start`] allows it. A docking leg is one
/// such leg with a fixed heading and [`Leg::precise`]. A leg along a curve
/// ([`Waypoint::curve`]) follows the curve instead of the line, its tangent
/// taking the line's place in the rule; one without a rule is driven facing
/// along it, and none is precise.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Leg {
    /// The heading the robot keeps along the leg.
    pub attitude: Attitude,
    /// The robot may turn on the spot at the start of the leg to take the
    /// attitude. Without it a heading off by more than the model's departure
    /// tolerance makes the leg one the robot cannot drive.
    pub turn_at_start: bool,
    /// The leg ends with the model's precise approach: slow inside the approach
    /// zone and a stop to the millimetre.
    pub precise: bool,
    /// The fastest the robot may drive the leg, m/s, as the link it follows sets
    /// it; `None` sets no limit of the leg's own. The robot is down to it by the
    /// time the leg begins. See ADR-094.
    pub speed_limit: Option<f64>,
}

impl Leg {
    /// Turn toward the waypoint and drive, as a path without leg rules does.
    pub const FREE: Self = Self {
        attitude: Attitude::Free,
        turn_at_start: true,
        precise: false,
        speed_limit: None,
    };

    /// Whether this leg carries no rule.
    #[must_use]
    pub fn is_free(&self) -> bool {
        *self == Self::FREE
    }
}

impl Default for Leg {
    fn default() -> Self {
        Self::FREE
    }
}

/// The heading rule of a [`Leg`]. Angles in radians, world frame
/// counter-clockwise from +x.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Attitude {
    /// No rule: a differential robot turns toward the waypoint and drives; an
    /// omnidirectional one translates and gently faces the way it travels.
    #[default]
    Free,
    /// The heading is the leg's direction plus `offset`: 0 drives forward, π
    /// backward, ±π/2 sideways.
    Tangent { offset: f64 },
    /// The heading is `heading` for the whole leg, whichever way the leg runs.
    Fixed { heading: f64 },
}

/// A face of the robot that a transfer device works through: a dock is driven
/// into with one of them facing into it. Where the robot stands is the dock's
/// contact node, so the face's distance from the body centre plays no part. See
/// ADR-094.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TransferSide {
    /// Which way the device faces on the body, counter-clockwise from the
    /// robot's forward axis: front 0, left π/2, back π, right −π/2 (rad).
    pub angle_rad: f64,
}

impl TransferSide {
    /// A device at the front.
    pub const FRONT: Self = Self { angle_rad: 0.0 };
}

/// Whether the robot carries a payload, as its own load sensor tells: one judgement
/// for everything that asks. A robot with no load sensor, or whose sensor cannot
/// tell now, does not know, and is never taken to carry nothing. See ADR-099.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    Present,
    Absent,
    Unknown,
}

impl Load {
    /// What a robot makes of its load sensor's `reading`, `None` where it cannot
    /// tell; `senses` says the model has a sensor to trust at all.
    #[must_use]
    pub const fn sensed(senses: bool, reading: Option<bool>) -> Self {
        match reading {
            Some(true) if senses => Self::Present,
            Some(false) if senses => Self::Absent,
            _ => Self::Unknown,
        }
    }

    /// As the fleet is told: `None` where it is not known.
    #[must_use]
    pub const fn reported(self) -> Option<bool> {
        match self {
            Self::Present => Some(true),
            Self::Absent => Some(false),
            Self::Unknown => None,
        }
    }
}

impl Waypoint {
    #[must_use]
    pub fn new(x: f64, y: f64) -> Self {
        Self {
            x,
            y,
            theta: None,
            leg: Leg::FREE,
            arrival_m: None,
            curve: None,
            from: None,
            retry_miss: false,
        }
    }

    /// This waypoint reached by `leg`.
    #[must_use]
    pub fn with_leg(mut self, leg: Leg) -> Self {
        self.leg = leg;
        self
    }

    /// This waypoint reached along `curve`.
    #[must_use]
    pub fn with_curve(mut self, curve: crate::curve::LegCurve) -> Self {
        self.curve = Some(curve);
        self
    }

    /// This waypoint reached within `metres`.
    #[must_use]
    pub fn with_arrival(mut self, metres: f64) -> Self {
        self.arrival_m = Some(metres);
        self
    }

    /// This waypoint, as a path's first, reached along the leg from `(x, y)`.
    #[must_use]
    pub fn with_from(mut self, x: f64, y: f64) -> Self {
        self.from = Some((x, y));
        self
    }

    /// This waypoint with a miss at its precise stop left to the sender to retry.
    #[must_use]
    pub fn with_retry_miss(mut self) -> Self {
        self.retry_miss = true;
        self
    }

    /// Distance to a point given by raw coordinates.
    #[must_use]
    pub fn distance_to(&self, other_x: f64, other_y: f64) -> f64 {
        ((self.x - other_x).powi(2) + (self.y - other_y).powi(2)).sqrt()
    }

    /// Distance to another waypoint.
    #[must_use]
    pub fn distance_to_waypoint(&self, other: &Self) -> f64 {
        self.distance_to(other.x, other.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RATIONALE: `VelocityCommand::ZERO` is a literal `0.0` sentinel —
    //            `speed()` must return the stored `0.0` bit-exact.
    #[allow(clippy::float_cmp)]
    #[test]
    fn velocity_command_zero() {
        assert!(VelocityCommand::ZERO.is_stopped());
        assert_eq!(VelocityCommand::ZERO.speed(), 0.0);
    }

    #[test]
    fn velocity_command_speed() {
        let cmd = VelocityCommand::new(1.5, 0.3);
        assert!((cmd.speed() - 1.5).abs() < 1e-10);
        assert!(!cmd.is_stopped());
    }

    #[test]
    fn kinematics_model_serde() {
        for model in [
            KinematicsModel::SingleSteer,
            KinematicsModel::Differential,
            KinematicsModel::Mecanum,
            KinematicsModel::DoubleSteer,
        ] {
            let json = serde_json::to_string(&model).unwrap();
            let parsed: KinematicsModel = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, model);
        }
    }

    #[test]
    fn localization_strategy_serde() {
        for s in [
            LocalizationStrategy::Reflector,
            LocalizationStrategy::Slam2d,
            LocalizationStrategy::ReflectorSlamFusion,
            LocalizationStrategy::Slam3d,
            LocalizationStrategy::VisualSlam,
        ] {
            let json = serde_json::to_string(&s).unwrap();
            let parsed: LocalizationStrategy = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, s);
        }
    }

    #[test]
    fn alarm_grade_serde() {
        for g in [
            AlarmGrade::Caution,
            AlarmGrade::Warning,
            AlarmGrade::Danger,
            AlarmGrade::Emergency,
            AlarmGrade::Critical,
        ] {
            let json = serde_json::to_string(&g).unwrap();
            let parsed: AlarmGrade = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, g);
        }
    }

    #[test]
    fn alarm_grade_ordering_is_ascending_severity() {
        // Declaration order defines severity; Critical is the highest so a
        // terminal fault wins over a recoverable Emergency when both are active.
        assert!(AlarmGrade::Caution < AlarmGrade::Warning);
        assert!(AlarmGrade::Warning < AlarmGrade::Danger);
        assert!(AlarmGrade::Danger < AlarmGrade::Emergency);
        assert!(AlarmGrade::Emergency < AlarmGrade::Critical);
    }

    #[test]
    fn alarm_grade_is_full_stop_covers_both_critical_and_emergency() {
        assert!(AlarmGrade::Emergency.is_full_stop());
        assert!(AlarmGrade::Critical.is_full_stop());
        assert!(!AlarmGrade::Danger.is_full_stop());
        assert!(!AlarmGrade::Warning.is_full_stop());
        assert!(!AlarmGrade::Caution.is_full_stop());
    }

    #[test]
    fn alarm_grade_is_operational_is_inverse_of_full_stop() {
        for g in [
            AlarmGrade::Caution,
            AlarmGrade::Warning,
            AlarmGrade::Danger,
            AlarmGrade::Emergency,
            AlarmGrade::Critical,
        ] {
            assert_eq!(g.is_operational(), !g.is_full_stop(), "{g:?}");
        }
    }

    #[test]
    fn alarm_grade_max_of_critical_and_emergency_is_critical() {
        // Guards against accidental variant reordering: if someone swaps the
        // order, this test fails and we catch it before it masks a Critical
        // fault in `highest_grade()`.
        let grades = [AlarmGrade::Emergency, AlarmGrade::Critical];
        assert_eq!(grades.iter().copied().max(), Some(AlarmGrade::Critical));
    }

    #[test]
    fn wheel_velocities_differential_serde() {
        let wv = WheelVelocities::Differential {
            left: 1.0,
            right: 1.2,
        };
        let json = serde_json::to_string(&wv).unwrap();
        let parsed: WheelVelocities = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, wv);
    }

    #[test]
    fn waypoint_distance() {
        let wp = Waypoint::new(3.0, 4.0);
        assert!((wp.distance_to(0.0, 0.0) - 5.0).abs() < 1e-10);
    }

    /// A robot knows its load only from a sensor it has and that can tell, and
    /// reports what it does not know as unknown, never as empty.
    #[test]
    fn a_load_is_known_only_from_a_sensor_that_can_tell() {
        for (senses, reading, load, reported) in [
            (true, Some(true), Load::Present, Some(true)),
            (true, Some(false), Load::Absent, Some(false)),
            (true, None, Load::Unknown, None),
            (false, Some(false), Load::Unknown, None),
            (false, Some(true), Load::Unknown, None),
        ] {
            assert_eq!(Load::sensed(senses, reading), load, "{senses} {reading:?}");
            assert_eq!(load.reported(), reported);
        }
    }
}

//! Forward kinematics, exact odometry integration, and wheel speed saturation
//! compensation for all drive types.
//!
//! This module is the **forward** counterpart to [`crate::motor`] (inverse kinematics).
//! The same physics runs in both simulation and production — Simulation-First.

use crate::types::{KinematicsModel, Pose, RobotVelocity, WheelVelocities};

// Re-export angle utilities from probe-math for public API compatibility.
pub use probe_math::angle::{delta_theta, normalize_angle};

// ── Tolerance ──────────────────────────────────────────────────────────

/// Below this angular velocity the robot is considered moving in a straight line.
const OMEGA_EPSILON: f64 = 1e-9;

/// Below this length (meters) a denominator is considered zero.
/// Used for zero-division guards in length-dimension calculations.
const LENGTH_EPSILON: f64 = 1e-9;

// ── ForwardKinematics trait ────────────────────────────────────────────

/// Forward kinematics interface for all drive types.
pub trait ForwardKinematics: std::fmt::Debug {
    /// Wheel velocities → robot-frame velocity.
    fn forward(&self, wheels: &WheelVelocities) -> RobotVelocity;

    /// Exact odometry: integrate wheel velocities over `dt` seconds to produce
    /// a new pose. Uses arc integration (not Euler) for curved paths.
    fn integrate_odometry(&self, pose: &Pose, wheels: &WheelVelocities, dt: f64) -> Pose;

    /// Saturate wheel velocities so none exceeds `max_speed` (m/s),
    /// prioritizing angular velocity preservation over linear.
    fn compensate_saturation(&self, wheels: &WheelVelocities, max_speed: f64) -> WheelVelocities;
}

// ── Factory ────────────────────────────────────────────────────────────

/// The tightest radius a robot of `model` turns at about its reference point when
/// it cannot turn on the spot: a single-steer one whose wheel steers short of
/// across, to `max_steer` (rad), its wheel `offset` (m) beside its steering axis;
/// `None` for any other.
///
/// From the bicycle model, `R = (L·cos δ + e·cos 2δ) / sin δ` at the steering
/// limit `δ`.
#[must_use]
pub fn corner_radius(
    model: KinematicsModel,
    wheelbase: f64,
    max_steer: f64,
    offset: f64,
) -> Option<f64> {
    if model != KinematicsModel::SingleSteer || max_steer >= std::f64::consts::FRAC_PI_2 - 1e-9 {
        return None;
    }
    let limit = max_steer.max(1e-3);
    let (sin, cos) = limit.sin_cos();
    Some(wheelbase.mul_add(cos, offset * (2.0 * limit).cos()) / sin)
}

/// Create the appropriate FK implementation for a kinematics model.
///
/// `wheelbase` must be positive. Uses default parameters (symmetric
/// geometry, no eccentric offset). For custom settings, construct the
/// FK struct directly.
#[must_use]
pub fn create_forward_kinematics(
    model: KinematicsModel,
    wheelbase: f64,
) -> Box<dyn ForwardKinematics + Send + Sync> {
    debug_assert!(
        wheelbase > 0.0,
        "wheelbase must be positive, got {wheelbase}"
    );
    match model {
        KinematicsModel::Differential => Box::new(DifferentialFK { wheelbase }),
        KinematicsModel::SingleSteer => Box::new(SingleSteerFK::ideal(wheelbase)),
        KinematicsModel::DoubleSteer => Box::new(DoubleSteerFK::symmetric(wheelbase)),
        KinematicsModel::Mecanum => Box::new(MecanumFK { wheelbase }),
    }
}

// ── Shared exact integration ───────────────────────────────────────────

/// Arc-based odometry integration shared by all drive types.
///
/// When `|ω| < ε` → straight-line. Otherwise circular arc.
fn integrate_exact(pose: &Pose, vel: &RobotVelocity, dt: f64) -> Pose {
    debug_assert!(dt >= 0.0, "dt must be non-negative, got {dt}");
    let omega = vel.omega;
    let theta_old = pose.theta;

    if omega.abs() < OMEGA_EPSILON {
        // Straight line
        Pose::new(
            pose.x + vel.vx * theta_old.cos() * dt - vel.vy * theta_old.sin() * dt,
            pose.y + vel.vx * theta_old.sin() * dt + vel.vy * theta_old.cos() * dt,
            normalize_angle(theta_old),
        )
    } else {
        // Circular arc — exact integration of
        //   dx/dt = vx·cos(θ(t)) - vy·sin(θ(t))
        //   dy/dt = vx·sin(θ(t)) + vy·cos(θ(t))
        // over t ∈ [0, dt] with θ(t) = θ_old + ω·t, ω ≠ 0.
        //
        // Using ∫cos(θ_old+ωt)dt = (sin(θ_new) - sin(θ_old))/ω
        //   and ∫sin(θ_old+ωt)dt = (cos(θ_old) - cos(θ_new))/ω:
        //
        //   Δx = (vx·(sin_new - sin_old) + vy·(cos_new - cos_old)) / ω
        //   Δy = (vx·(cos_old - cos_new) + vy·(sin_new - sin_old)) / ω
        //
        // The `+vy·(cos_new - cos_old)` sign comes from
        //   ∫-vy·sin(θ(t))dt = -vy·(cos_old - cos_new)/ω = vy·(cos_new - cos_old)/ω.
        let theta_new = theta_old + omega * dt;
        let sin_new = theta_new.sin();
        let sin_old = theta_old.sin();
        let cos_new = theta_new.cos();
        let cos_old = theta_old.cos();

        let dx = (vel.vx * (sin_new - sin_old) + vel.vy * (cos_new - cos_old)) / omega;
        let dy = (vel.vx * (cos_old - cos_new) + vel.vy * (sin_new - sin_old)) / omega;

        Pose::new(pose.x + dx, pose.y + dy, normalize_angle(theta_new))
    }
}

// ── Differential ───────────────────────────────────────────────────────

/// Forward kinematics for differential (two-wheel) drive.
#[derive(Debug)]
pub struct DifferentialFK {
    /// Distance between left and right wheels (meters).
    pub wheelbase: f64,
}

impl ForwardKinematics for DifferentialFK {
    fn forward(&self, wheels: &WheelVelocities) -> RobotVelocity {
        if let WheelVelocities::Differential { left, right } = *wheels {
            let vx = f64::midpoint(left, right);
            let omega = (right - left) / self.wheelbase;
            RobotVelocity::new(vx, 0.0, omega)
        } else {
            debug_assert!(
                false,
                "DifferentialFK received non-Differential WheelVelocities"
            );
            RobotVelocity::ZERO
        }
    }

    fn integrate_odometry(&self, pose: &Pose, wheels: &WheelVelocities, dt: f64) -> Pose {
        let vel = self.forward(wheels);
        integrate_exact(pose, &vel, dt)
    }

    fn compensate_saturation(&self, wheels: &WheelVelocities, max_speed: f64) -> WheelVelocities {
        debug_assert!(
            max_speed > 0.0,
            "max_speed must be positive, got {max_speed}"
        );
        match *wheels {
            WheelVelocities::Differential { left, right } => {
                let max_abs = left.abs().max(right.abs());
                if max_abs <= max_speed {
                    return *wheels;
                }
                // Preserve omega (right - left), scale down v (right + left)
                let omega_component = (right - left) / 2.0;
                let v_component = f64::midpoint(right, left);

                // First keep omega, see how much room is left for v
                let omega_wheel = omega_component.abs();
                if omega_wheel > max_speed {
                    // Even omega alone exceeds limit — scale omega proportionally
                    let scale = max_speed / omega_wheel;
                    let new_omega = omega_component * scale;
                    WheelVelocities::Differential {
                        left: -new_omega,
                        right: new_omega,
                    }
                } else {
                    // Room left for linear component
                    let v_room = max_speed - omega_wheel;
                    let new_v = v_component.clamp(-v_room, v_room);
                    WheelVelocities::Differential {
                        left: new_v - omega_component,
                        right: new_v + omega_component,
                    }
                }
            }
            _ => *wheels,
        }
    }
}

// ── SingleSteer ────────────────────────────────────────────────────────

/// Forward kinematics for single-steer (bicycle model) drive with
/// eccentric offset compensation.
///
/// ## Eccentric offset
/// ```text
///        steering axis
///             |
///    offset → ●───● contact point
///             |
///   ─────────┴─────────── front axle line
///             |
///             | wheelbase (L)
///             |
///   ────────────────────── rear axle
/// ```
///
/// In real vehicles, the steering pivot and the tire contact point are
/// not co-located. The `eccentric_offset` (meters) is the lateral
/// distance between them. This shifts the effective turning radius
/// and must be compensated in both FK and IK.
///
/// When `eccentric_offset == 0`, this reduces to the standard bicycle model.
#[derive(Debug)]
pub struct SingleSteerFK {
    /// Distance between front and rear axles (meters).
    pub wheelbase: f64,
    /// Lateral distance between steering axis and tire contact point (meters).
    /// Positive = contact point is to the right of the steering axis.
    /// Set to 0.0 for ideal bicycle model.
    pub eccentric_offset: f64,
    /// Maximum steering angle (radians). Default: 45° ≈ 0.785 rad.
    /// FK ignores this field: the IK in `MotorController` clamps with the
    /// model's limit, `MotorController::max_steer_angle`.
    pub max_steer_angle: f64,
}

impl SingleSteerFK {
    /// Create with no eccentric offset (ideal bicycle model).
    #[must_use]
    pub fn ideal(wheelbase: f64) -> Self {
        Self {
            wheelbase,
            eccentric_offset: 0.0,
            max_steer_angle: 45.0_f64.to_radians(),
        }
    }

    /// Create with eccentric offset.
    #[must_use]
    pub fn with_offset(wheelbase: f64, eccentric_offset: f64) -> Self {
        Self {
            wheelbase,
            eccentric_offset,
            max_steer_angle: 45.0_f64.to_radians(),
        }
    }
}

impl ForwardKinematics for SingleSteerFK {
    fn forward(&self, wheels: &WheelVelocities) -> RobotVelocity {
        if let WheelVelocities::SingleSteer {
            steering_angle,
            drive_speed,
        } = *wheels
        {
            // With eccentric offset e, the effective turning geometry changes.
            // The contact point traces a circle at distance e from the steering axis.
            //
            // Effective front-wheel velocity decomposition:
            //   vx_wheel = drive_speed · cos(δ)
            //   vy_wheel = drive_speed · sin(δ)
            //
            // The eccentric offset shifts the effective lateral velocity:
            //   vy_effective = drive_speed · sin(δ) + ω · e
            //
            // From the bicycle constraint (rear axle is fixed):
            //   ω = drive_speed · sin(δ) / (L + e · cos(δ))
            //   vx = drive_speed · cos(δ) - ω · e · sin(δ)

            let sin_d = steering_angle.sin();
            let cos_d = steering_angle.cos();
            let e = self.eccentric_offset;

            let denominator = self.wheelbase + e * cos_d;

            let omega = if denominator.abs() > LENGTH_EPSILON {
                drive_speed * sin_d / denominator
            } else {
                0.0
            };

            let vx = drive_speed * cos_d - omega * e * sin_d;

            RobotVelocity::new(vx, 0.0, omega)
        } else {
            debug_assert!(
                false,
                "SingleSteerFK received non-SingleSteer WheelVelocities"
            );
            RobotVelocity::ZERO
        }
    }

    fn integrate_odometry(&self, pose: &Pose, wheels: &WheelVelocities, dt: f64) -> Pose {
        let vel = self.forward(wheels);
        integrate_exact(pose, &vel, dt)
    }

    fn compensate_saturation(&self, wheels: &WheelVelocities, max_speed: f64) -> WheelVelocities {
        debug_assert!(
            max_speed > 0.0,
            "max_speed must be positive, got {max_speed}"
        );
        match *wheels {
            WheelVelocities::SingleSteer {
                steering_angle,
                drive_speed,
            } => WheelVelocities::SingleSteer {
                steering_angle,
                drive_speed: drive_speed.clamp(-max_speed, max_speed),
            },
            _ => *wheels,
        }
    }
}

// ── DoubleSteer ────────────────────────────────────────────────────────

/// Forward kinematics for double-steer (quad) drive.
///
/// Uses proper ICC (Instantaneous Center of Curvature) geometry with
/// wheel-center / robot-center coordinate separation. Supports all 6
/// drive modes: Straight, `CounterSteer`, `FrontSteer`, `RearSteer`, `CrabSteer`,
/// `PivotTurn`.
///
/// ## Geometry
/// ```text
///   Front axle ──── L_f ────┐
///                           │ Robot center
///   Rear axle  ──── L_r ────┘
///
///   wheelbase = L_f + L_r
/// ```
///
/// Each axle has a steering angle and a drive speed. The wheel velocity
/// is along the wheel heading: `(v·cos(δ), v·sin(δ))` in the robot frame.
#[derive(Debug)]
pub struct DoubleSteerFK {
    /// Distance between front and rear axles (meters).
    pub wheelbase: f64,
    /// Front axle distance from robot center (meters). Default: wheelbase / 2.
    pub front_offset: f64,
    /// Rear axle distance from robot center (meters). Default: wheelbase / 2.
    pub rear_offset: f64,
    /// Maximum steering angle (radians). Default: 98° ≈ 1.71 rad.
    pub max_steer_angle: f64,
}

impl DoubleSteerFK {
    /// Create with symmetric geometry (robot center at midpoint).
    ///
    /// Invariant: `front_offset + rear_offset == wheelbase`.
    #[must_use]
    pub fn symmetric(wheelbase: f64) -> Self {
        debug_assert!(
            wheelbase > 0.0,
            "wheelbase must be positive, got {wheelbase}"
        );
        Self {
            wheelbase,
            front_offset: wheelbase / 2.0,
            rear_offset: wheelbase / 2.0,
            max_steer_angle: 98.0_f64.to_radians(),
        }
    }
}

impl ForwardKinematics for DoubleSteerFK {
    // RATIONALE: quadsteer FK domain convention — (vx_f, vy_f) and
    //            (vx_r, vy_r) are standard front/rear axle velocity
    //            components; renaming would reduce formula clarity.
    #[allow(clippy::similar_names)]
    fn forward(&self, wheels: &WheelVelocities) -> RobotVelocity {
        if let WheelVelocities::DoubleSteer {
            front_steering,
            rear_steering,
            front_drive,
            rear_drive,
        } = *wheels
        {
            // Front axle velocity in robot frame:
            //   vx_f = v_f · cos(δf)
            //   vy_f = v_f · sin(δf)
            // Robot center velocity from front axle:
            //   vx = vx_f,  vy = vy_f - ω · L_f
            //
            // Similarly from rear:
            //   vx = v_r · cos(δr),  vy = v_r · sin(δr) + ω · L_r
            //
            // From the two vy equations:
            //   ω = (v_f·sin(δf) - v_r·sin(δr)) / (L_f + L_r)

            let vx_f = front_drive * front_steering.cos();
            let vy_f = front_drive * front_steering.sin();
            let vx_r = rear_drive * rear_steering.cos();
            let vy_r = rear_drive * rear_steering.sin();

            let vx = f64::midpoint(vx_f, vx_r);

            let omega = if self.wheelbase.abs() > OMEGA_EPSILON {
                (vy_f - vy_r) / self.wheelbase
            } else {
                0.0
            };

            // Average of front/rear vy estimates for robustness when
            // inputs are slightly inconsistent (over-determined system).
            let vy_from_front = vy_f - omega * self.front_offset;
            let vy_from_rear = vy_r + omega * self.rear_offset;
            let vy = f64::midpoint(vy_from_front, vy_from_rear);

            RobotVelocity::new(vx, vy, omega)
        } else {
            debug_assert!(
                false,
                "DoubleSteerFK received non-DoubleSteer WheelVelocities"
            );
            RobotVelocity::ZERO
        }
    }

    fn integrate_odometry(&self, pose: &Pose, wheels: &WheelVelocities, dt: f64) -> Pose {
        let vel = self.forward(wheels);
        integrate_exact(pose, &vel, dt)
    }

    fn compensate_saturation(&self, wheels: &WheelVelocities, max_speed: f64) -> WheelVelocities {
        debug_assert!(
            max_speed > 0.0,
            "max_speed must be positive, got {max_speed}"
        );
        match *wheels {
            WheelVelocities::DoubleSteer {
                front_steering,
                rear_steering,
                front_drive,
                rear_drive,
            } => {
                let max_abs = front_drive.abs().max(rear_drive.abs());
                if max_abs <= max_speed {
                    return *wheels;
                }
                // Scale drive speeds proportionally, preserve steering angles
                let scale = max_speed / max_abs;
                WheelVelocities::DoubleSteer {
                    front_steering,
                    rear_steering,
                    front_drive: front_drive * scale,
                    rear_drive: rear_drive * scale,
                }
            }
            _ => *wheels,
        }
    }
}

// ── Mecanum ────────────────────────────────────────────────────────────

/// Forward kinematics for Mecanum (omnidirectional) drive.
///
/// Full 3-axis (vx, vy, omega) support. Wheel layout assumes:
/// ```text
///   FL ──── FR      +x (forward)
///   |        |       ↑
///   RL ──── RR    +y ← robot center
/// ```
/// Wheelbase = distance between left and right wheels.
/// We assume a square chassis where track width ≈ wheelbase for simplicity.
#[derive(Debug)]
pub struct MecanumFK {
    /// Distance between left-right wheel centers (meters).
    /// For a square chassis, this also approximates front-rear distance.
    pub wheelbase: f64,
}

impl ForwardKinematics for MecanumFK {
    fn forward(&self, wheels: &WheelVelocities) -> RobotVelocity {
        if let WheelVelocities::Mecanum {
            front_left,
            front_right,
            rear_left,
            rear_right,
        } = *wheels
        {
            // Standard Mecanum inverse matrix (each wheel at 45°):
            //   FL = vx - vy - (lx+ly)·ω
            //   FR = vx + vy + (lx+ly)·ω
            //   RL = vx + vy - (lx+ly)·ω
            //   RR = vx - vy + (lx+ly)·ω
            //
            // Forward (pseudoinverse): average of 4 wheels
            let vx = (front_left + front_right + rear_left + rear_right) / 4.0;
            let vy = (-front_left + front_right + rear_left - rear_right) / 4.0;
            // lx + ly ≈ wheelbase (square chassis assumption)
            let omega =
                (-front_left + front_right - rear_left + rear_right) / (4.0 * self.wheelbase);

            RobotVelocity::new(vx, vy, omega)
        } else {
            debug_assert!(false, "MecanumFK received non-Mecanum WheelVelocities");
            RobotVelocity::ZERO
        }
    }

    fn integrate_odometry(&self, pose: &Pose, wheels: &WheelVelocities, dt: f64) -> Pose {
        let vel = self.forward(wheels);
        integrate_exact(pose, &vel, dt)
    }

    fn compensate_saturation(&self, wheels: &WheelVelocities, max_speed: f64) -> WheelVelocities {
        debug_assert!(
            max_speed > 0.0,
            "max_speed must be positive, got {max_speed}"
        );
        match *wheels {
            WheelVelocities::Mecanum {
                front_left,
                front_right,
                rear_left,
                rear_right,
            } => {
                let max_abs = front_left
                    .abs()
                    .max(front_right.abs())
                    .max(rear_left.abs())
                    .max(rear_right.abs());
                if max_abs <= max_speed {
                    return *wheels;
                }
                // Uniform scaling preserves the vx:vy:omega ratio
                let scale = max_speed / max_abs;
                WheelVelocities::Mecanum {
                    front_left: front_left * scale,
                    front_right: front_right * scale,
                    rear_left: rear_left * scale,
                    rear_right: rear_right * scale,
                }
            }
            _ => *wheels,
        }
    }
}

// ── Tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::VelocityCommand;
    use std::f64::consts::{FRAC_PI_2, PI};

    const TOL: f64 = 1e-9;

    // ── Angle utilities ────────────────────────────────────────────

    #[test]
    fn normalize_angle_within_range() {
        assert!((normalize_angle(0.5) - 0.5).abs() < TOL);
        assert!((normalize_angle(-0.5) - (-0.5)).abs() < TOL);
    }

    #[test]
    fn normalize_angle_wraps_positive() {
        let a = normalize_angle(4.0);
        assert!(a > -PI && a <= PI);
        assert!((a - (4.0 - 2.0 * PI)).abs() < TOL);
    }

    #[test]
    fn normalize_angle_wraps_negative() {
        let a = normalize_angle(-4.0);
        assert!(a > -PI && a <= PI);
        assert!((a - (-4.0 + 2.0 * PI)).abs() < TOL);
    }

    #[test]
    fn delta_theta_shortest_path() {
        // 0 → π/2 = +π/2
        assert!((delta_theta(0.0, FRAC_PI_2) - FRAC_PI_2).abs() < TOL);
        // π/2 → 0 = -π/2
        assert!((delta_theta(FRAC_PI_2, 0.0) - (-FRAC_PI_2)).abs() < TOL);
        // Wrapping: 3.0 → -3.0 should go the short way
        let d = delta_theta(3.0, -3.0);
        assert!(d.abs() < PI + TOL);
    }

    // ── Differential FK ────────────────────────────────────────────

    #[test]
    fn diff_fk_straight() {
        let fk = DifferentialFK { wheelbase: 0.5 };
        let wv = WheelVelocities::Differential {
            left: 1.0,
            right: 1.0,
        };
        let vel = fk.forward(&wv);
        assert!((vel.vx - 1.0).abs() < TOL);
        assert!(vel.vy.abs() < TOL);
        assert!(vel.omega.abs() < TOL);
    }

    #[test]
    fn diff_fk_turn_in_place() {
        let fk = DifferentialFK { wheelbase: 0.5 };
        let wv = WheelVelocities::Differential {
            left: -0.25,
            right: 0.25,
        };
        let vel = fk.forward(&wv);
        assert!(vel.vx.abs() < TOL);
        assert!((vel.omega - 1.0).abs() < TOL);
    }

    #[test]
    fn diff_fk_curve() {
        let fk = DifferentialFK { wheelbase: 0.5 };
        let wv = WheelVelocities::Differential {
            left: 0.75,
            right: 1.25,
        };
        let vel = fk.forward(&wv);
        assert!((vel.vx - 1.0).abs() < TOL);
        assert!((vel.omega - 1.0).abs() < TOL); // (1.25 - 0.75) / 0.5
    }

    #[test]
    fn diff_odometry_straight_line() {
        let fk = DifferentialFK { wheelbase: 0.5 };
        let pose = Pose::ORIGIN;
        let wv = WheelVelocities::Differential {
            left: 1.0,
            right: 1.0,
        };
        let new_pose = fk.integrate_odometry(&pose, &wv, 1.0);
        assert!((new_pose.x - 1.0).abs() < TOL);
        assert!(new_pose.y.abs() < TOL);
        assert!(new_pose.theta.abs() < TOL);
    }

    #[test]
    fn diff_odometry_quarter_circle() {
        // Turn in a circle: ω = 1 rad/s, v = 1 m/s → R = 1m
        // After π/2 seconds: should be at roughly (1, 1) facing π/2
        let fk = DifferentialFK { wheelbase: 0.5 };
        let pose = Pose::ORIGIN;
        // v=1, ω=1 → left = v - ω*L/2 = 0.75, right = v + ω*L/2 = 1.25
        let wv = WheelVelocities::Differential {
            left: 0.75,
            right: 1.25,
        };
        let dt = FRAC_PI_2; // π/2 seconds
        let new_pose = fk.integrate_odometry(&pose, &wv, dt);

        // R = v/ω = 1.0, after π/2 rad: x = R·sin(π/2) = 1, y = R·(1 - cos(π/2)) = 1
        assert!((new_pose.x - 1.0).abs() < 1e-6);
        assert!((new_pose.y - 1.0).abs() < 1e-6);
        assert!((new_pose.theta - FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn diff_saturation_no_change_within_limit() {
        let fk = DifferentialFK { wheelbase: 0.5 };
        let wv = WheelVelocities::Differential {
            left: 0.5,
            right: 0.8,
        };
        let result = fk.compensate_saturation(&wv, 1.0);
        assert_eq!(result, wv);
    }

    #[test]
    fn diff_saturation_preserves_omega() {
        let fk = DifferentialFK { wheelbase: 0.5 };
        // left=0.5, right=1.5 → omega_component = (1.5-0.5)/2 = 0.5
        let wv = WheelVelocities::Differential {
            left: 0.5,
            right: 1.5,
        };
        let result = fk.compensate_saturation(&wv, 1.0);
        if let WheelVelocities::Differential { left, right } = result {
            // ω should be preserved
            let original_omega = (1.5 - 0.5) / 0.5;
            let new_omega = (right - left) / 0.5;
            assert!((new_omega - original_omega).abs() < TOL);
            // Both within limit
            assert!(left.abs() <= 1.0 + TOL);
            assert!(right.abs() <= 1.0 + TOL);
        } else {
            panic!("expected Differential");
        }
    }

    // ── SingleSteer FK ─────────────────────────────────────────────

    #[test]
    fn single_steer_fk_straight() {
        let fk = SingleSteerFK::ideal(1.0);
        let wv = WheelVelocities::SingleSteer {
            steering_angle: 0.0,
            drive_speed: 1.0,
        };
        let vel = fk.forward(&wv);
        assert!((vel.vx - 1.0).abs() < TOL);
        assert!(vel.omega.abs() < TOL);
    }

    #[test]
    fn single_steer_fk_turning() {
        let fk = SingleSteerFK::ideal(1.0);
        let angle = 0.5_f64.atan(); // atan(0.5)
        // drive_speed = wheel speed along steering direction
        let wv = WheelVelocities::SingleSteer {
            steering_angle: angle,
            drive_speed: 1.0,
        };
        let vel = fk.forward(&wv);
        // ω = drive_speed · sin(δ) / L
        let expected_omega = angle.sin() / 1.0;
        assert!((vel.omega - expected_omega).abs() < TOL);
        // vx = drive_speed · cos(δ)
        assert!((vel.vx - angle.cos()).abs() < TOL);
    }

    #[test]
    fn single_steer_fk_with_eccentric_offset() {
        let fk = SingleSteerFK::with_offset(1.0, 0.1);
        let angle = 0.3;
        let wv = WheelVelocities::SingleSteer {
            steering_angle: angle,
            drive_speed: 1.0,
        };
        let vel = fk.forward(&wv);
        let vel_ideal = SingleSteerFK::ideal(1.0).forward(&wv);
        // Eccentric offset shifts omega — should differ from ideal
        assert!(
            (vel.omega - vel_ideal.omega).abs() > 1e-4,
            "eccentric should differ: {} vs {}",
            vel.omega,
            vel_ideal.omega,
        );
    }

    #[test]
    fn single_steer_saturation_clamps() {
        let fk = SingleSteerFK::ideal(1.0);
        let wv = WheelVelocities::SingleSteer {
            steering_angle: 0.3,
            drive_speed: 2.0,
        };
        let result = fk.compensate_saturation(&wv, 1.0);
        if let WheelVelocities::SingleSteer {
            steering_angle,
            drive_speed,
        } = result
        {
            assert!((steering_angle - 0.3).abs() < TOL); // angle preserved
            assert!((drive_speed - 1.0).abs() < TOL); // speed clamped
        } else {
            panic!("expected SingleSteer");
        }
    }

    // ── DoubleSteer FK ─────────────────────────────────────────────

    #[test]
    fn double_steer_fk_straight() {
        let fk = DoubleSteerFK::symmetric(1.0);
        let wv = WheelVelocities::DoubleSteer {
            front_steering: 0.0,
            rear_steering: 0.0,
            front_drive: 1.0,
            rear_drive: 1.0,
        };
        let vel = fk.forward(&wv);
        assert!((vel.vx - 1.0).abs() < TOL);
        assert!(vel.omega.abs() < TOL);
    }

    #[test]
    fn double_steer_fk_symmetric_turn() {
        let fk = DoubleSteerFK::symmetric(1.0);
        let angle = 0.3;
        let wv = WheelVelocities::DoubleSteer {
            front_steering: angle,
            rear_steering: -angle,
            front_drive: 1.0,
            rear_drive: 1.0,
        };
        let vel = fk.forward(&wv);
        // ω = (v_f·sin(δf) - v_r·sin(δr)) / L
        //   = (sin(0.3) - sin(-0.3)) / 1.0 = 2·sin(0.3)
        let expected_omega = 2.0 * angle.sin();
        assert!((vel.omega - expected_omega).abs() < TOL);
        // vx = (cos(0.3) + cos(0.3)) / 2 = cos(0.3)
        assert!((vel.vx - angle.cos()).abs() < TOL);
    }

    #[test]
    fn double_steer_fk_crab_steer() {
        let fk = DoubleSteerFK::symmetric(1.0);
        let angle = 0.3;
        // CrabSteer: front = rear = same angle → lateral movement, no rotation
        let wv = WheelVelocities::DoubleSteer {
            front_steering: angle,
            rear_steering: angle,
            front_drive: 1.0,
            rear_drive: 1.0,
        };
        let vel = fk.forward(&wv);
        // ω = (sin(0.3) - sin(0.3)) / 1.0 = 0
        assert!(
            vel.omega.abs() < TOL,
            "crab should not rotate, got ω={}",
            vel.omega
        );
        // vy = sin(0.3) - 0 * 0.5 = sin(0.3)
        assert!((vel.vy - angle.sin()).abs() < TOL, "crab vy={}", vel.vy);
        // vx = cos(0.3)
        assert!((vel.vx - angle.cos()).abs() < TOL, "crab vx={}", vel.vx);
    }

    #[test]
    fn double_steer_fk_pivot_turn() {
        let fk = DoubleSteerFK::symmetric(1.0);
        let half_pi = std::f64::consts::FRAC_PI_2;
        // PivotTurn: front steers +90°, rear steers -90°
        // Front drives forward, rear drives backward (or both forward — axle velocities oppose)
        let speed = 0.5;
        let wv = WheelVelocities::DoubleSteer {
            front_steering: half_pi,
            rear_steering: -half_pi,
            front_drive: speed,
            rear_drive: speed,
        };
        let vel = fk.forward(&wv);
        // vx = (0 + 0) / 2 = 0  (cos(90°) = 0)
        assert!(vel.vx.abs() < TOL, "pivot vx should be 0, got {}", vel.vx);
        // ω = (0.5·sin(90°) - 0.5·sin(-90°)) / 1.0 = (0.5 + 0.5) / 1.0 = 1.0
        assert!((vel.omega - 1.0).abs() < TOL, "pivot ω={}", vel.omega);
    }

    #[test]
    fn double_steer_saturation_scales() {
        let fk = DoubleSteerFK::symmetric(1.0);
        let wv = WheelVelocities::DoubleSteer {
            front_steering: 0.2,
            rear_steering: -0.2,
            front_drive: 2.0,
            rear_drive: 1.5,
        };
        let result = fk.compensate_saturation(&wv, 1.0);
        if let WheelVelocities::DoubleSteer {
            front_steering,
            rear_steering,
            front_drive,
            rear_drive,
        } = result
        {
            assert!((front_steering - 0.2).abs() < TOL);
            assert!((rear_steering - (-0.2)).abs() < TOL);
            assert!(front_drive.abs() <= 1.0 + TOL);
            assert!(rear_drive.abs() <= 1.0 + TOL);
            // Ratio preserved
            assert!(((front_drive / rear_drive) - (2.0 / 1.5)).abs() < TOL);
        } else {
            panic!("expected DoubleSteer");
        }
    }

    // ── Mecanum FK ─────────────────────────────────────────────────

    #[test]
    fn mecanum_fk_straight() {
        let fk = MecanumFK { wheelbase: 0.5 };
        let wv = WheelVelocities::Mecanum {
            front_left: 1.0,
            front_right: 1.0,
            rear_left: 1.0,
            rear_right: 1.0,
        };
        let vel = fk.forward(&wv);
        assert!((vel.vx - 1.0).abs() < TOL);
        assert!(vel.vy.abs() < TOL);
        assert!(vel.omega.abs() < TOL);
    }

    #[test]
    fn mecanum_fk_strafe_right() {
        // Pure strafe: FL=-1, FR=+1, RL=+1, RR=-1
        let fk = MecanumFK { wheelbase: 0.5 };
        let wv = WheelVelocities::Mecanum {
            front_left: -1.0,
            front_right: 1.0,
            rear_left: 1.0,
            rear_right: -1.0,
        };
        let vel = fk.forward(&wv);
        assert!(vel.vx.abs() < TOL);
        assert!((vel.vy - 1.0).abs() < TOL);
        assert!(vel.omega.abs() < TOL);
    }

    #[test]
    fn mecanum_fk_rotation() {
        // Pure rotation: FL=-1, FR=+1, RL=-1, RR=+1
        let fk = MecanumFK { wheelbase: 0.5 };
        let wv = WheelVelocities::Mecanum {
            front_left: -1.0,
            front_right: 1.0,
            rear_left: -1.0,
            rear_right: 1.0,
        };
        let vel = fk.forward(&wv);
        assert!(vel.vx.abs() < TOL);
        assert!(vel.vy.abs() < TOL);
        // omega = (-(-1)+1-(-1)+1) / (4*0.5) = 4/2 = 2
        assert!((vel.omega - 2.0).abs() < TOL);
    }

    #[test]
    fn mecanum_odometry_strafe() {
        let fk = MecanumFK { wheelbase: 0.5 };
        let pose = Pose::ORIGIN;
        // Pure strafe right at 1 m/s for 1 second
        let wv = WheelVelocities::Mecanum {
            front_left: -1.0,
            front_right: 1.0,
            rear_left: 1.0,
            rear_right: -1.0,
        };
        let new_pose = fk.integrate_odometry(&pose, &wv, 1.0);
        // At theta=0, vy=1 maps to global +y (vy perpendicular to heading)
        // With heading 0: dx = -vy·sin(0)·dt = 0, dy = vy·cos(0)·dt = 1
        // But in our integrate_exact: straight-line case (omega=0)
        //   x += vx·cos(0) - vy·sin(0) = 0
        //   y += vx·sin(0) + vy·cos(0) = 1
        assert!(new_pose.x.abs() < TOL);
        assert!((new_pose.y - 1.0).abs() < TOL);
    }

    /// Arc + lateral regression test.
    ///
    /// With ω=1 rad/s and pure lateral vy=1 m/s starting at (0,0,0), after
    /// dt=π/2 the robot has rotated a quarter turn CCW while strafing. The
    /// closed-form exact integral gives (−1, 1, π/2), verified against
    /// a 100k-step midpoint numerical integration. A sign error on the `vy`
    /// term would give (+1, 1); tests with ω=0 or vy=0 alone cannot see it.
    #[test]
    fn arc_integration_with_lateral_velocity() {
        use std::f64::consts::FRAC_PI_2;
        let fk = MecanumFK { wheelbase: 0.5 };
        let pose = Pose::ORIGIN;
        // Target (vx=0, vy=1, ω=1) with wheelbase=0.5. Solving the MecanumFK
        // forward equations yields fl=-1, fr=2, rl=0, rr=-1.
        let wv = WheelVelocities::Mecanum {
            front_left: -1.0,
            front_right: 2.0,
            rear_left: 0.0,
            rear_right: -1.0,
        };
        let vel = fk.forward(&wv);
        assert!(vel.vx.abs() < 1e-9, "setup: expected vx=0, got {}", vel.vx);
        assert!(
            (vel.vy - 1.0).abs() < 1e-9,
            "setup: expected vy=1, got {}",
            vel.vy
        );
        assert!(
            (vel.omega - 1.0).abs() < 1e-9,
            "setup: expected ω=1, got {}",
            vel.omega
        );

        let new_pose = fk.integrate_odometry(&pose, &wv, FRAC_PI_2);
        // Closed-form expected: (−1, 1, π/2).
        assert!((new_pose.x - (-1.0)).abs() < 1e-9, "x={}", new_pose.x);
        assert!((new_pose.y - 1.0).abs() < 1e-9, "y={}", new_pose.y);
        assert!(
            (new_pose.theta - FRAC_PI_2).abs() < 1e-9,
            "θ={}",
            new_pose.theta
        );
    }

    #[test]
    fn mecanum_saturation_scales_uniformly() {
        let fk = MecanumFK { wheelbase: 0.5 };
        let wv = WheelVelocities::Mecanum {
            front_left: 2.0,
            front_right: 1.0,
            rear_left: 1.5,
            rear_right: 0.5,
        };
        let result = fk.compensate_saturation(&wv, 1.0);
        if let WheelVelocities::Mecanum {
            front_left,
            front_right,
            rear_left,
            rear_right,
        } = result
        {
            assert!((front_left - 1.0).abs() < TOL); // 2.0 * 0.5
            assert!((front_right - 0.5).abs() < TOL);
            assert!((rear_left - 0.75).abs() < TOL);
            assert!((rear_right - 0.25).abs() < TOL);
        } else {
            panic!("expected Mecanum");
        }
    }

    // ── Factory ────────────────────────────────────────────────────

    #[test]
    fn factory_creates_correct_types() {
        for model in [
            KinematicsModel::Differential,
            KinematicsModel::SingleSteer,
            KinematicsModel::DoubleSteer,
            KinematicsModel::Mecanum,
        ] {
            let fk = create_forward_kinematics(model, 0.5);
            // Smoke test: forward of zero wheels should give zero velocity
            let zero_wv = match model {
                KinematicsModel::Differential => WheelVelocities::Differential {
                    left: 0.0,
                    right: 0.0,
                },
                KinematicsModel::SingleSteer => WheelVelocities::SingleSteer {
                    steering_angle: 0.0,
                    drive_speed: 0.0,
                },
                KinematicsModel::DoubleSteer => WheelVelocities::DoubleSteer {
                    front_steering: 0.0,
                    rear_steering: 0.0,
                    front_drive: 0.0,
                    rear_drive: 0.0,
                },
                KinematicsModel::Mecanum => WheelVelocities::Mecanum {
                    front_left: 0.0,
                    front_right: 0.0,
                    rear_left: 0.0,
                    rear_right: 0.0,
                },
            };
            let vel = fk.forward(&zero_wv);
            assert!(
                vel.is_stopped(),
                "zero wheels should produce zero velocity for {model:?}"
            );
        }
    }

    // ── Inverse ↔ Forward round-trip ───────────────────────────────

    #[test]
    fn diff_inverse_forward_roundtrip() {
        use crate::motor::MotorController;
        let mc = MotorController::new(KinematicsModel::Differential, 0.5);
        let fk = DifferentialFK { wheelbase: 0.5 };

        let cmd = VelocityCommand::new(1.0, 0.5);
        let wheels = mc.compute(&cmd);
        let vel = fk.forward(&wheels);
        assert!((vel.vx - cmd.linear).abs() < TOL);
        assert!((vel.omega - cmd.angular).abs() < TOL);
    }

    // ── FK-IK roundtrip for all drive types ────────────────────

    #[test]
    fn single_steer_inverse_forward_roundtrip() {
        use crate::motor::MotorController;
        let mc = MotorController::new(KinematicsModel::SingleSteer, 1.0);
        let fk = SingleSteerFK::ideal(1.0);

        let cmd = VelocityCommand::new(1.0, 0.3);
        let wheels = mc.compute(&cmd);
        let vel = fk.forward(&wheels);
        assert!((vel.vx - cmd.linear).abs() < 0.05, "vx: {}", vel.vx);
        assert!(
            (vel.omega - cmd.angular).abs() < 0.05,
            "omega: {}",
            vel.omega
        );
    }

    #[test]
    fn mecanum_inverse_forward_roundtrip() {
        use crate::motor::MotorController;
        let mc = MotorController::new(KinematicsModel::Mecanum, 0.6);
        let fk = MecanumFK { wheelbase: 0.6 };

        let cmd = VelocityCommand::new_3axis(1.0, 0.5, 0.3);
        let wheels = mc.compute(&cmd);
        let vel = fk.forward(&wheels);
        assert!((vel.vx - cmd.linear).abs() < TOL, "vx: {}", vel.vx);
        assert!((vel.vy - cmd.lateral).abs() < TOL, "vy: {}", vel.vy);
        assert!(
            (vel.omega - cmd.angular).abs() < TOL,
            "omega: {}",
            vel.omega
        );
    }
}

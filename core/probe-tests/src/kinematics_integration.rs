//! Integration: Forward kinematics + `RobotRuntime` odometry accuracy.
//!
//! Validates that the exact arc integration produces physically correct
//! trajectories when driven through the full `RobotRuntime` tick loop.

use probe_fleet_interface::types::{Capabilities, capability};
use probe_robot::{
    DifferentialFK, ForwardKinematics, KinematicsModel, MecanumFK, Pose, RobotRuntime,
    RobotRuntimeConfig, RuntimeEvent, Waypoint, WheelVelocities, create_forward_kinematics,
    delta_theta, normalize_angle,
};
use uuid::Uuid;

fn make_runtime_with(model: KinematicsModel, wheelbase: f64) -> RobotRuntime {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let config = RobotRuntimeConfig::new(Uuid::new_v4(), caps)
        .with_kinematics(model, wheelbase)
        .with_position(0.0, 0.0, 0.0);
    let mut rt = RobotRuntime::new(config);
    rt.initialize().unwrap();
    rt
}

// ── Differential: full circle returns to origin ────────────────────

#[test]
fn differential_full_circle_returns_to_origin() {
    let fk = DifferentialFK { wheelbase: 0.5 };
    let mut pose = Pose::ORIGIN;

    // v=1 m/s, ω=1 rad/s → R=1m. Full circle = 2π seconds.
    let wv = WheelVelocities::Differential {
        left: 0.75,
        right: 1.25,
    };

    // Integrate in small steps for accuracy
    let steps = 1000;
    let total_time = 2.0 * std::f64::consts::PI;
    let dt = total_time / f64::from(steps);

    for _ in 0..steps {
        pose = fk.integrate_odometry(&pose, &wv, dt);
    }

    // Should return near origin after a full circle
    assert!(pose.x.abs() < 0.01, "x should be ~0, got {}", pose.x);
    assert!(pose.y.abs() < 0.01, "y should be ~0, got {}", pose.y);
    assert!(
        normalize_angle(pose.theta).abs() < 0.01,
        "theta should be ~0, got {}",
        pose.theta,
    );
}

// ── Mecanum: diagonal movement ─────────────────────────────────────

#[test]
fn mecanum_diagonal_movement() {
    let fk = MecanumFK { wheelbase: 0.5 };
    let mut pose = Pose::ORIGIN;

    // Combine forward + strafe: vx=1, vy=1 → 45° diagonal
    // FL = vx - vy - ω·L = 1 - 1 - 0 = 0
    // FR = vx + vy + ω·L = 1 + 1 + 0 = 2
    // RL = vx + vy - ω·L = 1 + 1 - 0 = 2
    // RR = vx - vy + ω·L = 1 - 1 + 0 = 0
    let wv = WheelVelocities::Mecanum {
        front_left: 0.0,
        front_right: 2.0,
        rear_left: 2.0,
        rear_right: 0.0,
    };

    let vel = fk.forward(&wv);
    assert!((vel.vx - 1.0).abs() < 1e-9);
    assert!((vel.vy - 1.0).abs() < 1e-9);
    assert!(vel.omega.abs() < 1e-9);

    // Move for 1 second: should end at (1, 1)
    pose = fk.integrate_odometry(&pose, &wv, 1.0);
    assert!((pose.x - 1.0).abs() < 1e-9, "x={}", pose.x);
    assert!((pose.y - 1.0).abs() < 1e-9, "y={}", pose.y);
}

// ── Runtime navigation uses exact odometry ─────────────────────────

#[test]
fn runtime_navigation_uses_exact_odometry() {
    let mut rt = make_runtime_with(KinematicsModel::Differential, 0.5);
    let task = probe_fleet_interface::types::TaskSpec::new(Uuid::new_v4(), "nav");
    rt.start_navigation(&task, vec![Waypoint::new(2.0, 0.0)])
        .unwrap();

    // Tick for sufficient time to reach waypoint
    let mut completed = false;
    for _ in 0..200 {
        let events = rt.tick(50);
        for e in &events {
            if matches!(e, RuntimeEvent::NavigationCompleted { .. }) {
                completed = true;
            }
        }
        if completed {
            break;
        }
    }

    assert!(completed, "navigation should complete with exact odometry");
    // Robot should be near the target
    assert!(
        (rt.x() - 2.0).abs() < 0.5,
        "x should be near 2.0, got {}",
        rt.x(),
    );
}

// ── Mecanum strafing navigation ────────────────────────────────────

#[test]
fn mecanum_navigates_to_lateral_target() {
    // Target is directly to the side — Mecanum should strafe there
    let mut rt = make_runtime_with(KinematicsModel::Mecanum, 0.5);
    let task = probe_fleet_interface::types::TaskSpec::new(Uuid::new_v4(), "nav");
    rt.start_navigation(&task, vec![Waypoint::new(0.0, 2.0)])
        .unwrap();

    let mut completed = false;
    for _ in 0..300 {
        let events = rt.tick(50);
        for e in &events {
            if matches!(e, RuntimeEvent::NavigationCompleted { .. }) {
                completed = true;
            }
        }
        if completed {
            break;
        }
    }

    assert!(
        completed,
        "Mecanum should reach lateral target via strafing"
    );
    assert!(
        (rt.y() - 2.0).abs() < 0.5,
        "y should be near 2.0, got {}",
        rt.y(),
    );
}

#[test]
fn mecanum_diagonal_navigation() {
    let mut rt = make_runtime_with(KinematicsModel::Mecanum, 0.5);
    let task = probe_fleet_interface::types::TaskSpec::new(Uuid::new_v4(), "nav");
    rt.start_navigation(&task, vec![Waypoint::new(2.0, 2.0)])
        .unwrap();

    let mut completed = false;
    for _ in 0..300 {
        let events = rt.tick(50);
        for e in &events {
            if matches!(e, RuntimeEvent::NavigationCompleted { .. }) {
                completed = true;
            }
        }
        if completed {
            break;
        }
    }

    assert!(completed, "Mecanum should reach diagonal target");
    assert!((rt.x() - 2.0).abs() < 0.5, "x near 2.0, got {}", rt.x());
    assert!((rt.y() - 2.0).abs() < 0.5, "y near 2.0, got {}", rt.y());
}

#[test]
fn mecanum_3axis_ik_fk_roundtrip() {
    use probe_robot::{MotorController, VelocityCommand};

    let mc = MotorController::new(KinematicsModel::Mecanum, 0.5);
    let fk = create_forward_kinematics(KinematicsModel::Mecanum, 0.5);

    // 3-axis command: forward + strafe + rotate
    let cmd = VelocityCommand::new_3axis(1.0, 0.5, 0.3);
    let wheels = mc.compute(&cmd);
    let vel = fk.forward(&wheels);

    assert!(
        (vel.vx - cmd.linear).abs() < 1e-6,
        "vx: {} vs {}",
        vel.vx,
        cmd.linear,
    );
    assert!(
        (vel.vy - cmd.lateral).abs() < 1e-6,
        "vy: {} vs {}",
        vel.vy,
        cmd.lateral,
    );
    assert!(
        (vel.omega - cmd.angular).abs() < 1e-6,
        "omega: {} vs {}",
        vel.omega,
        cmd.angular,
    );
}

// ── DoubleSteer ICC-based kinematics ───────────────────────────────

#[test]
fn double_steer_ik_fk_roundtrip() {
    use probe_robot::{MotorController, VelocityCommand};

    let mc = MotorController::new(KinematicsModel::DoubleSteer, 1.0);
    let fk = create_forward_kinematics(KinematicsModel::DoubleSteer, 1.0);

    // CounterSteer: forward + turn
    let cmd = VelocityCommand::new(1.0, 0.5);
    let wheels = mc.compute(&cmd);
    let vel = fk.forward(&wheels);
    assert!(
        (vel.vx - cmd.linear).abs() < 0.01,
        "CounterSteer vx: {} vs {}",
        vel.vx,
        cmd.linear,
    );
    assert!(
        (vel.omega - cmd.angular).abs() < 0.01,
        "CounterSteer omega: {} vs {}",
        vel.omega,
        cmd.angular,
    );

    // CrabSteer: forward + lateral
    let cmd = VelocityCommand::new_3axis(1.0, 0.5, 0.0);
    let wheels = mc.compute(&cmd);
    let vel = fk.forward(&wheels);
    assert!(
        (vel.vx - cmd.linear).abs() < 0.01,
        "CrabSteer vx: {} vs {}",
        vel.vx,
        cmd.linear,
    );
    assert!(
        (vel.vy - cmd.lateral).abs() < 0.01,
        "CrabSteer vy: {} vs {}",
        vel.vy,
        cmd.lateral,
    );
    assert!(
        vel.omega.abs() < 0.01,
        "CrabSteer omega should be ~0, got {}",
        vel.omega,
    );

    // PivotTurn: pure rotation
    let cmd = VelocityCommand::new(0.0, 1.0);
    let wheels = mc.compute(&cmd);
    let vel = fk.forward(&wheels);
    assert!(
        vel.vx.abs() < 0.01,
        "PivotTurn vx should be ~0, got {}",
        vel.vx
    );
    assert!(
        (vel.omega - cmd.angular).abs() < 0.01,
        "PivotTurn omega: {} vs {}",
        vel.omega,
        cmd.angular,
    );
}

#[test]
fn double_steer_navigation_completes() {
    let mut rt = make_runtime_with(KinematicsModel::DoubleSteer, 1.0);
    let task = probe_fleet_interface::types::TaskSpec::new(Uuid::new_v4(), "nav");
    rt.start_navigation(&task, vec![Waypoint::new(2.0, 0.0)])
        .unwrap();

    let mut completed = false;
    for _ in 0..300 {
        let events = rt.tick(50);
        for e in &events {
            if matches!(e, RuntimeEvent::NavigationCompleted { .. }) {
                completed = true;
            }
        }
        if completed {
            break;
        }
    }

    assert!(
        completed,
        "DoubleSteer should complete navigation with ICC kinematics",
    );
}

// ── Determinism: same input, same output ───────────────────────────

#[test]
fn kinematics_deterministic_across_runs() {
    let run = || {
        let fk = create_forward_kinematics(KinematicsModel::Differential, 0.5);
        let mut pose = Pose::ORIGIN;
        let wv = WheelVelocities::Differential {
            left: 0.8,
            right: 1.2,
        };
        let mut positions = Vec::new();
        for _ in 0..100 {
            pose = fk.integrate_odometry(&pose, &wv, 0.01);
            positions.push((pose.x, pose.y, pose.theta));
        }
        positions
    };

    let a = run();
    let b = run();
    assert_eq!(a, b, "identical inputs must produce identical trajectories");
}

// ── Inverse ↔ Forward round-trip for all types ─────────────────────

#[test]
fn inverse_forward_roundtrip_all_types() {
    use probe_robot::{MotorController, VelocityCommand};

    for (model, wheelbase) in [
        (KinematicsModel::Differential, 0.5),
        (KinematicsModel::SingleSteer, 1.0),
        (KinematicsModel::Mecanum, 0.5),
    ] {
        let mc = MotorController::new(model, wheelbase);
        let fk = create_forward_kinematics(model, wheelbase);

        let cmd = VelocityCommand::new(1.0, 0.3);
        let wheels = mc.compute(&cmd);
        let vel = fk.forward(&wheels);

        assert!(
            (vel.vx - cmd.linear).abs() < 1e-6,
            "{model:?}: vx mismatch: {} vs {}",
            vel.vx,
            cmd.linear,
        );
        assert!(
            (vel.omega - cmd.angular).abs() < 1e-6,
            "{model:?}: omega mismatch: {} vs {}",
            vel.omega,
            cmd.angular,
        );
    }
}

// ── Angle utilities ────────────────────────────────────────────────

#[test]
fn delta_theta_integration_test() {
    // Simulate turning: from 170° to -170° should be +20°, not -340°
    let from = 170.0_f64.to_radians();
    let to = (-170.0_f64).to_radians();
    let d = delta_theta(from, to);
    assert!(
        (d - 20.0_f64.to_radians()).abs() < 1e-6,
        "expected ~20°, got {}°",
        d.to_degrees(),
    );
}

// ── Saturation compensation under runtime ──────────────────────────

#[test]
fn saturation_does_not_break_navigation() {
    // Use a very low max speed to trigger saturation frequently
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let config = RobotRuntimeConfig::new(Uuid::new_v4(), caps)
        .with_kinematics(KinematicsModel::Differential, 0.5)
        .with_velocity_limits(0.3, 0.3)
        .with_position(0.0, 0.0, 0.0);
    let mut rt = RobotRuntime::new(config);
    rt.initialize().unwrap();

    let task = probe_fleet_interface::types::TaskSpec::new(Uuid::new_v4(), "nav");
    rt.start_navigation(&task, vec![Waypoint::new(1.0, 0.0)])
        .unwrap();

    let mut completed = false;
    for _ in 0..500 {
        let events = rt.tick(50);
        for e in &events {
            if matches!(e, RuntimeEvent::NavigationCompleted { .. }) {
                completed = true;
            }
        }
        if completed {
            break;
        }
    }

    assert!(
        completed,
        "navigation should complete even with tight saturation limits",
    );
}

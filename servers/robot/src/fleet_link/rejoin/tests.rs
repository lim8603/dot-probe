use probe_fleet_interface::handover::{REJOIN_NEEDS_TURN, REJOIN_OUT_OF_REACH};
use probe_robot::kinematics::delta_theta;
use probe_robot::types::{Attitude, Pose, Waypoint};

use super::{ON_NODE_M, Rejoin, rejoin};
use crate::port_work::DockingModel;

const TOL: f64 = 1e-6;

/// A model whose follower drives curves, as the robot's models do.
fn curving() -> DockingModel {
    let mut model = DockingModel::default();
    model.tuning.curve_lateral_accel = Some(0.5);
    model
}

/// The node `distance` from a robot at the origin heading +x, `bearing` off its
/// heading.
fn node_at(distance: f64, bearing_deg: f64) -> (f64, f64) {
    let (s, c) = bearing_deg.to_radians().sin_cos();
    (distance * c, distance * s)
}

fn at_origin() -> Pose {
    Pose::new(0.0, 0.0, 0.0)
}

fn drive(result: Result<Rejoin, String>) -> Waypoint {
    match result {
        Ok(Rejoin::Drive(waypoint)) => waypoint,
        other => panic!("expected a leg, got {other:?}"),
    }
}

#[test]
fn a_robot_on_the_node_already_does_not_move() {
    let here = rejoin(at_origin(), node_at(ON_NODE_M, 80.0), &curving());
    assert!(matches!(here, Ok(Rejoin::Here)), "{here:?}");
}

#[test]
fn a_node_out_of_reach_is_refused() {
    let far = rejoin(at_origin(), node_at(1.01, 0.0), &curving());
    assert_eq!(far.unwrap_err(), REJOIN_OUT_OF_REACH);
    drive(rejoin(at_origin(), node_at(1.0, 0.0), &curving()));
}

/// Within the off-axis limit ahead, the leg is an arc driven forward from the
/// robot's heading, ending on the node turned by twice the angle it lay off.
#[test]
fn a_node_ahead_off_the_axis_is_reached_on_an_arc_driven_forward() {
    let node = node_at(0.8, 20.0);
    let leg = drive(rejoin(at_origin(), node, &curving()));
    assert!((leg.x - node.0).abs() < TOL && (leg.y - node.1).abs() < TOL);
    assert_eq!(leg.leg.attitude, Attitude::Tangent { offset: 0.0 });
    assert!(!leg.leg.turn_at_start, "no turn off the node");
    assert!(!leg.leg.precise, "no precise stop on a bend");
    assert_eq!(leg.arrival_m, Some(ON_NODE_M));
    assert_eq!(
        leg.leg.speed_limit,
        Some(DockingModel::default().tuning.creep_mps)
    );
    let curve = leg.curve.expect("an arc");
    assert!(delta_theta(curve.start_heading(), 0.0).abs() < TOL);
    assert!(delta_theta(curve.end_heading(), 40f64.to_radians()).abs() < 1e-3);
    let end = curve.end();
    assert!((end[0] - node.0).abs() < TOL && (end[1] - node.1).abs() < TOL);
}

/// A node behind the robot is reached backing up the arc, the robot facing the
/// way it faced.
#[test]
fn a_node_behind_off_the_axis_is_reached_on_an_arc_driven_backward() {
    let node = node_at(0.6, 160.0);
    let leg = drive(rejoin(at_origin(), node, &curving()));
    assert_eq!(
        leg.leg.attitude,
        Attitude::Tangent {
            offset: std::f64::consts::PI
        }
    );
    let curve = leg.curve.expect("an arc");
    assert!(delta_theta(curve.start_heading(), std::f64::consts::PI).abs() < TOL);
    // Travelling 20 degrees off its tail, the robot ends turned 40 degrees.
    let travel = std::f64::consts::PI - 40f64.to_radians();
    assert!(delta_theta(curve.end_heading(), travel).abs() < 1e-3);
}

#[test]
fn a_node_just_inside_the_off_axis_limit_is_reached_and_one_past_it_is_refused() {
    drive(rejoin(at_origin(), node_at(0.5, 29.9), &curving()));
    drive(rejoin(at_origin(), node_at(0.5, -150.1), &curving()));
    for bearing in [30.1, -30.1, 90.0, 149.9, -149.9] {
        let refused = rejoin(at_origin(), node_at(0.5, bearing), &curving());
        assert_eq!(refused.unwrap_err(), REJOIN_NEEDS_TURN, "at {bearing}°");
    }
}

/// The limits are judged against the robot's heading, wherever it faces.
#[test]
fn the_limits_turn_with_the_robot() {
    let pose = Pose::new(2.0, -1.0, 2.0);
    let (s, c) = (2.0f64 + 0.3).sin_cos();
    let node = (2.0 + 0.7 * c, -1.0 + 0.7 * s);
    let leg = drive(rejoin(pose, node, &curving()));
    assert!(delta_theta(leg.curve.expect("an arc").start_heading(), 2.0).abs() < TOL);
}

/// What a drive of a rejoin leg on the runtime did.
#[derive(Debug)]
struct Driven {
    /// The pose it ended at.
    end: (f64, f64, f64),
    /// The most the heading turned on one tick while the robot stood where it
    /// was, rad.
    turned_standing: f64,
    /// The longest it stood before it first moved, ms.
    held_ms: u64,
}

const TICK_MS: u64 = 20;

/// A robot of `model`'s kinematics and tuning, warning `warning_ms` before a
/// start after a long standstill, at the origin heading +x.
fn runtime_of(model: &DockingModel, warning_ms: u64) -> probe_robot::runtime::RobotRuntime {
    use probe_fleet_interface::types::Capabilities;
    use probe_robot::runtime::{RobotRuntime, RobotRuntimeConfig};
    let config = RobotRuntimeConfig::new(uuid::Uuid::nil(), Capabilities::new())
        .with_kinematics(model.kinematics, 0.5)
        .with_leg_tuning(model.tuning)
        .with_start_warning(probe_robot::StartWarningConfig {
            warning_ms,
            ..probe_robot::StartWarningConfig::default()
        });
    let mut rt = RobotRuntime::new(config);
    rt.initialize().unwrap();
    rt
}

/// Drives `leg` on `rt` to its end, the start warning given first when `warned`.
fn drive_on(rt: &mut probe_robot::runtime::RobotRuntime, leg: Waypoint, warned: bool) -> Driven {
    use probe_fleet_interface::types::TaskSpec;
    if warned {
        rt.warn_next_start();
    }
    rt.start_navigation(&TaskSpec::new(uuid::Uuid::new_v4(), "navigate"), vec![leg])
        .expect("the leg is drivable from where the robot stands");
    let (mut turned_standing, mut held_ms, mut moved) = (0.0f64, 0, false);
    let mut last = (rt.x(), rt.y(), rt.theta());
    for _ in 0..2_000 {
        rt.tick(TICK_MS);
        let now = (rt.x(), rt.y(), rt.theta());
        let step = (now.0 - last.0).hypot(now.1 - last.1);
        if step < 1e-6 {
            turned_standing = turned_standing.max(delta_theta(last.2, now.2).abs());
            if !moved {
                held_ms += TICK_MS;
            }
        } else {
            moved = true;
        }
        last = now;
        if rt.run_state() == probe_robot::RobotRunState::Idle {
            return Driven {
                end: now,
                turned_standing,
                held_ms,
            };
        }
    }
    panic!("the leg never ended; at {last:?}");
}

/// How far from the node's centre a rejoin of `model` may end, m: its node stop,
/// and what its last tick at the precise approach speed carried it past.
fn centre_of(model: &DockingModel) -> f64 {
    model.tuning.creep_mps.mul_add(
        std::time::Duration::from_millis(TICK_MS).as_secs_f64(),
        model.tuning.node_stop_m,
    )
}

/// Driven on the runtime, an arc ahead ends at the node's centre turned by twice
/// the angle the node lay off, having turned nowhere standing.
#[test]
fn the_runtime_drives_an_arc_ahead_onto_the_node_without_turning_standing() {
    let model = curving();
    let node = node_at(0.8, 20.0);
    let leg = drive(rejoin(at_origin(), node, &model));
    let driven = drive_on(&mut runtime_of(&model, 0), leg, false);
    let (x, y, theta) = driven.end;
    assert!(
        (x - node.0).hypot(y - node.1) <= centre_of(&model),
        "at the node's centre: {driven:?}"
    );
    assert!(
        driven.turned_standing < 1e-3,
        "no turn standing: {driven:?}"
    );
    assert!(
        delta_theta(theta, 40f64.to_radians()).abs() < 3f64.to_radians(),
        "turned by the arc: {driven:?}"
    );
}

/// Driven on the runtime, an arc behind is backed up onto the node.
#[test]
fn the_runtime_backs_an_arc_behind_onto_the_node_without_turning_standing() {
    let model = curving();
    let node = node_at(0.6, -165.0);
    let leg = drive(rejoin(at_origin(), node, &model));
    let driven = drive_on(&mut runtime_of(&model, 0), leg, false);
    let (x, y, theta) = driven.end;
    assert!(
        (x - node.0).hypot(y - node.1) <= centre_of(&model),
        "at the node's centre: {driven:?}"
    );
    assert!(
        driven.turned_standing < 1e-3,
        "no turn standing: {driven:?}"
    );
    // Travelling 15 degrees left of its tail, the arc turns its way of travel, and
    // its heading with it, 30 degrees counter-clockwise.
    assert!(
        delta_theta(theta, 30f64.to_radians()).abs() < 3f64.to_radians(),
        "turned by the arc: {driven:?}"
    );
}

/// The start warning goes ahead of a rejoin even after a brief stop, for the
/// model's warning time; a plain start after so brief a stop is not warned.
#[test]
fn a_rejoin_after_a_brief_stop_is_warned_and_a_plain_start_is_not() {
    let model = curving();
    let mut rt = runtime_of(&model, 1_000);
    // The first start after power-up is warned in any case.
    let first = drive(rejoin(at_origin(), node_at(0.5, 0.0), &model));
    let driven = drive_on(&mut rt, first, false);
    assert!(driven.held_ms >= 1_000, "{driven:?}");

    let (x, y, theta) = (rt.x(), rt.y(), rt.theta());
    let ahead = |distance: f64| {
        let (s, c) = (theta + 0.2).sin_cos();
        (x + distance * c, y + distance * s)
    };
    let pose = Pose::new(x, y, theta);
    let plain = drive(rejoin(pose, ahead(0.4), &model));
    let driven = drive_on(&mut rt, plain, false);
    assert!(
        driven.held_ms < 200,
        "a brief stop starts at once: {driven:?}"
    );

    let (x, y, theta) = (rt.x(), rt.y(), rt.theta());
    let (s, c) = (theta + 0.2).sin_cos();
    let warned = drive(rejoin(
        Pose::new(x, y, theta),
        (x + 0.4 * c, y + 0.4 * s),
        &model,
    ));
    let driven = drive_on(&mut rt, warned, true);
    assert!(driven.held_ms >= 1_000, "warned: {driven:?}");
}

/// A model whose follower drives no curve reaches only a node nearly in line,
/// straight, and refuses one its follower could reach only on an arc.
#[test]
fn a_model_that_drives_no_curve_rejoins_only_nearly_in_line() {
    let model = DockingModel::default();
    let straight = drive(rejoin(at_origin(), node_at(0.7, 3.0), &model));
    assert!(straight.curve.is_none());
    let refused = rejoin(at_origin(), node_at(0.7, 20.0), &model);
    assert_eq!(refused.unwrap_err(), REJOIN_NEEDS_TURN);
}

fn mecanum() -> DockingModel {
    DockingModel {
        kinematics: probe_robot::types::KinematicsModel::Mecanum,
        ..DockingModel::default()
    }
}

/// A mecanum robot slides onto a node at any bearing on a straight leg that keeps
/// the heading it stands at, the fleet's own judgement; the reach still holds.
#[test]
fn a_mecanum_robot_slides_onto_a_node_at_any_bearing_keeping_its_heading() {
    let model = mecanum();
    for bearing in [0.0, 45.0, 90.0, -90.0, 135.0, 180.0] {
        let node = node_at(0.6, bearing);
        let leg = drive(rejoin(at_origin(), node, &model));
        assert!((leg.x - node.0).abs() < TOL && (leg.y - node.1).abs() < TOL);
        assert_eq!(
            leg.leg.attitude,
            Attitude::Fixed { heading: 0.0 },
            "at {bearing}°"
        );
        assert!(leg.curve.is_none(), "straight at {bearing}°");
        assert!(!leg.leg.turn_at_start, "no turn off the node at {bearing}°");
        assert_eq!(leg.arrival_m, Some(ON_NODE_M));
        assert_eq!(leg.leg.speed_limit, Some(model.tuning.creep_mps));
    }
    let leg = drive(rejoin(Pose::new(2.0, -1.0, 2.0), (2.0, -0.4), &model));
    assert_eq!(leg.leg.attitude, Attitude::Fixed { heading: 2.0 });
    let far = rejoin(at_origin(), node_at(1.01, 90.0), &model);
    assert_eq!(far.unwrap_err(), REJOIN_OUT_OF_REACH);
}

/// Driven on the runtime, a mecanum robot slides sideways onto a node beside it
/// and ends on its centre facing the way it faced, having turned nowhere.
#[test]
fn the_runtime_slides_a_mecanum_robot_sideways_onto_the_node_keeping_its_heading() {
    let model = mecanum();
    let node = node_at(0.6, 90.0);
    let leg = drive(rejoin(at_origin(), node, &model));
    let driven = drive_on(&mut runtime_of(&model, 0), leg, false);
    let (x, y, theta) = driven.end;
    assert!(
        (x - node.0).hypot(y - node.1) <= centre_of(&model),
        "at the node's centre: {driven:?}"
    );
    assert!(
        driven.turned_standing < 1e-3,
        "no turn standing: {driven:?}"
    );
    assert!(
        delta_theta(theta, 0.0).abs() < 1f64.to_radians(),
        "the heading kept: {driven:?}"
    );
}

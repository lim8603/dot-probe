//! A robot whose operating switch leaves automatic as it drives, slows to a stand by
//! itself and is touched by nobody: back on automatic it is not taken for moved, or a
//! robot in equipment would wait there for a route it does not need. See ADR-018.

use super::*;
use crate::LegCurve;
use crate::types::{Attitude, Leg};

const TICK_MS: u64 = 20;

/// Wheels that follow what they are asked by a first-order lag.
#[derive(Debug)]
struct Lagging {
    model: KinematicsModel,
    lag_s: f64,
    now: WheelVelocities,
}

impl WheelDrive for Lagging {
    fn drive(&mut self, target: &WheelVelocities, dt: f64) -> WheelVelocities {
        let near = |now: f64, asked: f64| now + (asked - now) * (1.0 - (-dt / self.lag_s).exp());
        self.now = match (self.now, *target) {
            (
                WheelVelocities::Differential { left, right },
                WheelVelocities::Differential { left: l, right: r },
            ) => WheelVelocities::Differential {
                left: near(left, l),
                right: near(right, r),
            },
            (_, target) => target,
        };
        self.now
    }

    fn feedback(&self) -> WheelVelocities {
        assert_eq!(self.model, KinematicsModel::Differential);
        self.now
    }
}

fn leg(precise: bool) -> Leg {
    Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        turn_at_start: !precise,
        precise,
        speed_limit: None,
    }
}

/// The paths a robot slows on: straight, straight in equipment, round a bend of 2 m, and
/// turning on the spot first.
fn paths() -> [(&'static str, Vec<Waypoint>); 4] {
    let arc = probe_math::nurbs::Nurbs::arc([1.0, 0.0], 0.0, [3.0, 2.0]).unwrap();
    [
        (
            "straight",
            vec![Waypoint::new(6.0, 0.0).with_leg(leg(false))],
        ),
        (
            "in equipment",
            vec![Waypoint::new(3.0, 0.0).with_leg(leg(true))],
        ),
        (
            "round a bend",
            vec![
                Waypoint::new(1.0, 0.0).with_leg(leg(false)),
                Waypoint::new(3.0, 2.0)
                    .with_leg(leg(false))
                    .with_curve(LegCurve::new(arc).unwrap()),
                Waypoint::new(3.0, 5.0).with_leg(leg(false)),
            ],
        ),
        (
            "turning first",
            vec![Waypoint::new(-3.0, 1.0).with_leg(leg(false))],
        ),
    ]
}

/// Whatever it drove, wherever the switch was turned and however far its wheels lag, it
/// goes on to the end of its path, from its stand and from its way there.
#[test]
fn a_robot_nobody_touched_is_not_taken_for_moved() {
    for (told, path) in paths() {
        for lag_s in [0.01, 0.1, 0.3] {
            for taken_at_ms in (400..6_000).step_by(400) {
                for away_ms in [TICK_MS, 200, 5_000] {
                    let told = format!(
                        "{told}, lag {lag_s} s, taken at {taken_at_ms} ms for {away_ms} ms"
                    );
                    let mut rt = make_runtime();
                    rt.set_leg_tuning(crate::path_follower::LegTuning {
                        curve_lateral_accel: Some(0.5),
                        ..crate::path_follower::LegTuning::default()
                    });
                    rt.set_drive(Box::new(Lagging {
                        model: KinematicsModel::Differential,
                        lag_s,
                        now: WheelVelocities::Differential {
                            left: 0.0,
                            right: 0.0,
                        },
                    }));
                    let task = TaskSpec::new(Uuid::new_v4(), "navigate");
                    rt.start_navigation(&task, path.clone()).unwrap();
                    for _ in 0..taken_at_ms / TICK_MS {
                        rt.tick(TICK_MS);
                    }
                    if rt.run_state() == RobotRunState::Idle {
                        continue;
                    }
                    rt.set_mode(RobotModeState::Manual);
                    for _ in 0..away_ms / TICK_MS {
                        rt.tick(TICK_MS);
                    }
                    rt.set_mode(RobotModeState::Automatic);
                    rt.tick(TICK_MS);
                    assert!(!rt.hands.moved && !rt.hands.swept, "{told}");
                    assert!(!rt.awaits_route(), "{told}");
                }
            }
        }
    }
}

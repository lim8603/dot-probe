//! A drill on the robot's side: one path driven empty, under a heavy load, a load
//! that slops and one the robot cannot name, its limits worked out as the robot
//! server works them out, from drive settings, what the fleet says is aboard and
//! the load sensor. See ADR-099.

use super::*;
use crate::payload_limits::{CarriedLimits, DriveComposer};
use crate::types::{Attitude, Leg, Load};
use probe_fleet_interface::DriveSettings;
use probe_fleet_interface::types::LoadAboard;
use probe_motion::drive_limits::{
    Axes, Axis, Declared, DriveLimits, Limit, LoadLimits, Source, Tag, VibrationBand,
};

/// The band the slopping load shakes in.
const SLOPS: VibrationBand = VibrationBand {
    low_mps: 0.4,
    high_mps: 0.6,
    min_accel_mps2: 0.35,
};

/// The slow leg's link speed, m/s.
const SLOW_MPS: f64 = 0.3;

/// Index of the slow leg in [`path`].
const SLOW_LEG: usize = 4;

/// Index of the precise end in [`path`].
const PRECISE_LEG: usize = 6;

/// A robot model of 250 kg rated for 500 kg on a 500 mm track, the site tuning
/// its empty profile's jerk to 2 m/s³, able to carry [`coil`] and [`drum`].
fn settings() -> DriveSettings {
    DriveSettings {
        tuned: Axes {
            jerk_mps3: Some(2.0),
            ..Axes::default()
        },
        body_mass_kg: Some(250.0),
        max_payload_kg: Some(500.0),
        support_width_mm: Some(500.0),
        deck_height_mm: Some(300.0),
        body_cog_height_mm: Some(200.0),
        stability_margin: None,
        loads: vec![coil(), drum()],
    }
}

/// A heavy load near the robot's rating, declaring nothing: its gross mass sets
/// its limits.
fn coil() -> LoadLimits {
    LoadLimits {
        payload: "coil".into(),
        weight_kg: Some(450.0),
        length_mm: Some(1000.0),
        width_mm: Some(800.0),
        height_mm: Some(600.0),
        ..LoadLimits::default()
    }
}

/// A tall drum of liquid whose `slops` tag holds it gentle and shakes it in
/// [`SLOPS`].
fn drum() -> LoadLimits {
    let limits = Axes {
        speed_mps: Some(1.0),
        accel_mps2: Some(0.2),
        decel_mps2: Some(0.3),
        lateral_accel_mps2: Some(0.2),
        jerk_mps3: Some(0.5),
        lateral_jerk_mps3: Some(0.3),
        ..Axes::default()
    };
    LoadLimits {
        payload: "drum".into(),
        weight_kg: Some(200.0),
        length_mm: Some(600.0),
        width_mm: Some(600.0),
        height_mm: Some(1000.0),
        tags: vec![Tag {
            name: "slops".into(),
            declared: Declared {
                limits,
                bands: vec![SLOPS],
            },
            friction: None,
        }],
        ..LoadLimits::default()
    }
}

/// The drill's four loads: what the fleet says is aboard and what the sensor
/// reads.
fn loads() -> [(&'static str, LoadAboard, Load); 4] {
    [
        ("empty", LoadAboard::Unknown, Load::Absent),
        (
            "coil",
            LoadAboard::Laden(vec!["coil".into()]),
            Load::Present,
        ),
        (
            "drum",
            LoadAboard::Laden(vec!["drum".into()]),
            Load::Present,
        ),
        ("unnamed", LoadAboard::Unknown, Load::Present),
    ]
}

/// A runtime of `kinematics` standing at the origin facing +x, its limits
/// composed as the robot server composes them for `aboard` and `load`.
fn drill_runtime(
    kinematics: KinematicsModel,
    aboard: LoadAboard,
    load: Load,
) -> (RobotRuntime, CarriedLimits) {
    let config = make_config()
        .with_kinematics(kinematics, 0.5)
        .with_velocity_limits(1.5, 3.0)
        .with_leg_tuning(crate::path_follower::LegTuning {
            curve_lateral_accel: Some(0.5),
            ..crate::path_follower::LegTuning::default()
        });
    let mut rt = RobotRuntime::new(config);
    let mut profile = crate::types::DriveProfile::for_method(crate::types::DriveMethod::Straight);
    profile.angular_accel = 1.5;
    profile.angular_decel = 1.5;
    profile.max_angular_speed = 3.0;
    rt.shaper.set_profile(profile);
    rt.initialize().unwrap();
    let mut composer = DriveComposer::new(rt.hardware_limits());
    composer.set_settings(Some(&settings()));
    composer.set_aboard(aboard);
    let limits = composer.compose(load).unwrap().unwrap();
    rt.set_drive_limits(limits.clone());
    (rt, limits)
}

/// One piece of the drill's path as drawn: a line between two points, or an arc
/// round a centre of a radius between two angles (rad).
enum Piece {
    Line([f64; 2], [f64; 2]),
    Arc([f64; 2], f64, f64, f64),
}

impl Piece {
    /// How far `p` stands from this piece, m.
    fn off(&self, p: [f64; 2]) -> f64 {
        match *self {
            Self::Line(a, b) => {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / dx.hypot(dy).powi(2))
                    .clamp(0.0, 1.0);
                (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
            }
            Self::Arc(c, r, from, to) => {
                let angle = (p[1] - c[1]).atan2(p[0] - c[0]);
                let (low, high) = if from < to { (from, to) } else { (to, from) };
                if (angle - low).rem_euclid(std::f64::consts::TAU) <= high - low {
                    ((p[0] - c[0]).hypot(p[1] - c[1]) - r).abs()
                } else {
                    let end = |a: f64| (p[0] - c[0] - r * a.cos()).hypot(p[1] - c[1] - r * a.sin());
                    end(from).min(end(to))
                }
            }
        }
    }
}

/// [`path`] as drawn: a line, a left bend of 1 m, a line, a right bend of 2 m and
/// a line on to the end at (13, 6).
fn drawn() -> [Piece; 5] {
    use std::f64::consts::{FRAC_PI_2, PI};
    [
        Piece::Line([0.0, 0.0], [4.0, 0.0]),
        Piece::Arc([4.0, 1.0], 1.0, -FRAC_PI_2, 0.0),
        Piece::Line([5.0, 1.0], [5.0, 4.0]),
        Piece::Arc([7.0, 4.0], 2.0, PI, FRAC_PI_2),
        Piece::Line([7.0, 6.0], [13.0, 6.0]),
    ]
}

/// The drill's path, turning round its bends or with `slides` sliding round them
/// with one heading: the last line runs a slow leg, a leg at speed again and a
/// precise end.
fn path(slides: bool) -> Vec<Waypoint> {
    let along = Leg {
        attitude: if slides {
            Attitude::Fixed { heading: 0.0 }
        } else {
            Attitude::Tangent { offset: 0.0 }
        },
        turn_at_start: false,
        ..Leg::FREE
    };
    let arc = |from: [f64; 2], heading: f64, to: [f64; 2]| {
        crate::curve::LegCurve::new(probe_math::nurbs::Nurbs::arc(from, heading, to).unwrap())
            .unwrap()
    };
    vec![
        Waypoint::new(4.0, 0.0).with_leg(Leg {
            turn_at_start: true,
            ..along
        }),
        Waypoint::new(5.0, 1.0)
            .with_leg(along)
            .with_curve(arc([4.0, 0.0], 0.0, [5.0, 1.0])),
        Waypoint::new(5.0, 4.0).with_leg(along),
        Waypoint::new(7.0, 6.0)
            .with_leg(along)
            .with_curve(arc([5.0, 4.0], FRAC_PI_2, [7.0, 6.0])),
        Waypoint::new(9.0, 6.0).with_leg(Leg {
            speed_limit: Some(SLOW_MPS),
            ..along
        }),
        Waypoint::new(12.0, 6.0).with_leg(along),
        Waypoint::new(13.0, 6.0).with_leg(Leg {
            attitude: Attitude::Fixed { heading: 0.0 },
            precise: true,
            ..along
        }),
    ]
}

/// How a robot drove [`drill`]. Each axis is the hardest it drove there as a
/// share of what it was allowed: above 1 is past the limit, NaN where nothing
/// limits the axis.
#[derive(Debug, Default)]
struct DrillRun {
    seconds: f64,
    speed: f64,
    accel: f64,
    decel: f64,
    lateral: f64,
    /// Away from the precise end's settling: see [`Self::settle_jerk`].
    jerk: f64,
    /// The hardest the jerk along the way ran, m/s³, settling onto the precise
    /// end at no more than its creeping speed: the precise stop closes there at
    /// creeping and settling speeds, not a slowdown planned under the jerk.
    settle_jerk: f64,
    lateral_jerk: f64,
    /// How hard the heading's turn sped up or slowed down; a turning robot's only.
    angular: f64,
    /// The slow leg's top speed by odometry against its link's.
    slow: f64,
    /// How far off the drawn path it ran, mm.
    off_mm: f64,
    /// How far from the path's end it stood, mm.
    end_mm: f64,
    end: Option<PathEnd>,
    /// How many commands found a point ahead no step the jerk allows lands on.
    overruns: u64,
}

/// `axis`'s value in `limits`, infinite where nothing limits it.
fn value(limits: &DriveLimits, axis: Axis) -> f64 {
    limits
        .axes
        .get(axis)
        .as_ref()
        .map_or(f64::INFINITY, |limit| limit.value)
}

/// Drives [`path`] carrying the load of [`loads`] named `name`, a tick every
/// `period_ms`, until the robot stands at its end.
///
/// Crossing a band, speeding up and slowing down may rise to its rate short of
/// the ceiling and the jerk to the ceiling's, the rate built up before the band
/// so the robot crosses at it from the band's edge. A tick either end of which
/// is inside a band, or as near it as building the rate up at the ceiling's
/// jerk takes the robot, and a tick on, is held to those instead.
fn drill(kinematics: KinematicsModel, name: &str, period_ms: u32) -> DrillRun {
    let (_, aboard, load) = loads().into_iter().find(|(n, ..)| *n == name).unwrap();
    let slides = kinematics == KinematicsModel::Mecanum;
    let (mut rt, limits) = drill_runtime(kinematics, aboard, load);
    let dt = f64::from(period_ms) / 1000.0;
    let held = |axis| value(&limits.limits, axis);
    let ceiling = |axis| value(&limits.ceiling, axis);
    let inside = |v: f64, was: f64| {
        limits
            .limits
            .bands
            .iter()
            .find(|b| {
                let rate = b.min_accel_mps2;
                let near = rate.mul_add(rate / ceiling(Axis::Jerk), 2.0 * rate * dt);
                let within = |s: f64| s > b.low_mps - near && s < b.high_mps + near;
                within(v) || within(was)
            })
            .map(|b| b.min_accel_mps2)
    };
    let allowed = |axis: Axis, band: Option<f64>| match (axis, band) {
        (Axis::Accel | Axis::Decel, Some(rate)) => held(axis).max(rate.min(ceiling(axis))),
        (Axis::Jerk, Some(_)) => held(axis).max(ceiling(axis)),
        _ => held(axis),
    };

    rt.start_navigation(&TaskSpec::new(Uuid::nil(), "drill"), path(slides))
        .unwrap();
    let pieces = drawn();
    let mut run = DrillRun::default();
    let (mut last_v, mut last_a, mut last_lat, mut last_w) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let mut was_world = (0.0_f64, 0.0_f64);
    let creep = crate::path_follower::LegTuning::default().creep_mps;
    for _ in 0..300_000 / period_ms {
        let mut end = None;
        rt.tick_into(
            u64::from(period_ms),
            MotionEnvelope::UNRESTRICTED,
            &ActiveAlarms::NONE,
            |e| match e {
                RuntimeEvent::NavigationCompleted { .. } => end = Some(PathEnd::Done),
                RuntimeEvent::NavigationFailed { .. } => end = Some(PathEnd::Failed),
                _ => {}
            },
        );
        let vel = rt.current_velocity();
        let v = vel.ground_speed();
        let (sin, cos) = rt.theta().sin_cos();
        let world = (
            vel.linear * cos - vel.lateral * sin,
            vel.linear * sin + vel.lateral * cos,
        );
        let lat = if slides {
            across_the_way(was_world, world, dt)
        } else {
            vel.linear * vel.angular
        };
        was_world = world;
        let a = (v - last_v) / dt;
        // The last tick's snap to a stop is the shaper's dead zone, not a rate.
        let snap = v == 0.0 && last_v > 0.0;
        if run.end.is_none() && !snap {
            let band = inside(v, last_v);
            let share = |measured: f64, axis: Axis| measured / allowed(axis, band);
            run.speed = run.speed.max(share(v, Axis::Speed));
            run.accel = run.accel.max(share(a, Axis::Accel));
            run.decel = run.decel.max(share(-a, Axis::Decel));
            run.lateral = run.lateral.max(share(lat.abs(), Axis::LateralAccel));
            let jerk = ((a - last_a) / dt).abs();
            if rt.path_follower.leg_index() == PRECISE_LEG && v.max(last_v) <= creep {
                run.settle_jerk = run.settle_jerk.max(jerk);
            } else {
                run.jerk = run.jerk.max(share(jerk, Axis::Jerk));
            }
            run.lateral_jerk = run
                .lateral_jerk
                .max(share(((lat - last_lat) / dt).abs(), Axis::LateralJerk));
            if !slides {
                let alpha = ((vel.angular - last_w) / dt).abs();
                run.angular = run.angular.max(share(alpha, Axis::AngularAccel));
            }
            if rt.run == RobotRunState::Navigating && rt.path_follower.leg_index() == SLOW_LEG {
                run.slow = run.slow.max(rt.measured_velocity().speed() / SLOW_MPS);
            }
            run.seconds += dt;
        }
        (last_v, last_a, last_lat, last_w) = (v, if snap { 0.0 } else { a }, lat, vel.angular);
        let off = pieces
            .iter()
            .map(|piece| piece.off([rt.x(), rt.y()]))
            .fold(f64::INFINITY, f64::min);
        run.off_mm = run.off_mm.max(off * 1e3);
        if run.end.is_none() {
            run.end = end;
        }
        if run.end.is_some() && rt.measured_velocity().speed() < 1e-6 {
            break;
        }
    }
    run.end_mm = (rt.x() - 13.0).hypot(rt.y() - 6.0) * 1e3;
    run.unheld(&limits.limits);
    run.overruns = rt.path_follower.braking_overruns();
    run
}

impl DrillRun {
    /// Marks each axis nothing in `limits` limits as NaN.
    fn unheld(&mut self, limits: &DriveLimits) {
        for (axis, share) in [
            (Axis::Accel, &mut self.accel),
            (Axis::Decel, &mut self.decel),
            (Axis::AngularAccel, &mut self.angular),
            (Axis::LateralAccel, &mut self.lateral),
            (Axis::Jerk, &mut self.jerk),
            (Axis::LateralJerk, &mut self.lateral_jerk),
        ] {
            if value(limits, axis).is_infinite() {
                *share = f64::NAN;
            }
        }
    }
}

/// A limit as the table shows it: its value and what set it.
fn shown(limit: Option<&Limit>) -> String {
    let Some(limit) = limit else {
        return "—".into();
    };
    let source = match &limit.source {
        Source::Hardware => "hardware".to_owned(),
        Source::SiteTuning => "site".to_owned(),
        Source::GrossMass => "gross mass".to_owned(),
        Source::Pair { payload } => format!("pair {payload}"),
        Source::Pinned { payload } => format!("pinned {payload}"),
        Source::Tag { payload, tag } => format!("{payload} · {tag}"),
        Source::Calculated { payload, rule } => format!("{payload} · {rule:?}"),
    };
    format!("{:.3} {source}", limit.value)
}

/// A robot sliding round its bends with one heading, under a jerk along its way
/// and nothing that holds it across, keeps within its path's join offset and
/// slows no harder than it may: the jerk holds the speed along, not how fast the
/// way turns.
#[test]
fn a_robot_sliding_under_a_jerk_along_its_way_keeps_to_its_bends() {
    let offset_mm = crate::path_follower::LegTuning::default().join_offset_m * 1e3;
    for period_ms in PERIODS {
        for name in ["empty", "coil"] {
            let run = drill(KinematicsModel::Mecanum, name, period_ms);
            let case = format!("{name}, P {period_ms}");
            assert_eq!(run.end, Some(PathEnd::Done), "{case}");
            assert!(run.off_mm <= offset_mm, "{case}: off by {} mm", run.off_mm);
            assert!(run.decel <= 1.0 + 1e-6, "{case}: slowed at {}", run.decel);
        }
    }
}

/// Under a jerk along its way the robot slows into a slower leg and onto a stop
/// changing its acceleration no faster than the jerk allows, at every period:
/// it plans each step from the state it is in, rather than following a speed
/// set as if it were to begin slowing afresh. The last tick's snap to a stop is
/// the shaper's dead zone, not a rate.
#[test]
fn a_jerk_along_the_way_holds_into_a_slow_leg_and_onto_a_stop() {
    let along = Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        turn_at_start: false,
        ..Leg::FREE
    };
    for period_ms in PERIODS {
        let (mut rt, limits) = drill_runtime(
            KinematicsModel::Differential,
            LoadAboard::Unknown,
            Load::Absent,
        );
        let jerk = value(&limits.limits, Axis::Jerk);
        let path = vec![
            Waypoint::new(6.0, 0.0).with_leg(Leg {
                turn_at_start: true,
                ..along
            }),
            Waypoint::new(8.0, 0.0).with_leg(Leg {
                speed_limit: Some(SLOW_MPS),
                ..along
            }),
            Waypoint::new(12.0, 0.0).with_leg(along),
        ];
        rt.start_navigation(&TaskSpec::new(Uuid::nil(), "line"), path)
            .unwrap();
        let dt = f64::from(period_ms) / 1000.0;
        let (mut last_v, mut last_a, mut worst, mut slow) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        let mut done = false;
        for _ in 0..60_000 / period_ms {
            rt.tick_into(
                u64::from(period_ms),
                MotionEnvelope::UNRESTRICTED,
                &ActiveAlarms::NONE,
                |e| done |= matches!(e, RuntimeEvent::NavigationCompleted { .. }),
            );
            let v = rt.current_velocity().ground_speed();
            let a = (v - last_v) / dt;
            if v > 0.0 {
                worst = worst.max(((a - last_a) / dt).abs());
            }
            if rt.path_follower.leg_index() == 1 {
                slow = slow.max(v);
            }
            (last_v, last_a) = (v, a);
            if done {
                break;
            }
        }
        assert!(done, "P {period_ms}");
        assert!(worst <= jerk * 1.05, "P {period_ms}: jerk {worst}");
        // Within the slack a jerk-limited ramp eases back from rather than snap.
        assert!(
            slow <= SLOW_MPS + 0.002,
            "P {period_ms}: slow leg at {slow}"
        );
        assert_eq!(rt.path_follower.braking_overruns(), 0, "P {period_ms}");
    }
}

/// Round the drill's path, empty and turning or sliding round its bends, and
/// under the heavy load turning round them, the robot's jerk along its way stays
/// within a tenth of its tuning at every period.
#[test]
fn a_jerk_along_the_way_holds_round_the_drill_path() {
    let runs = [
        (KinematicsModel::Differential, "empty"),
        (KinematicsModel::Mecanum, "empty"),
        (KinematicsModel::Differential, "coil"),
    ];
    for period_ms in PERIODS {
        for (kinematics, name) in runs {
            let run = drill(kinematics, name, period_ms);
            let case = format!("{name}, {kinematics:?}, P {period_ms}");
            assert_eq!(run.end, Some(PathEnd::Done), "{case}");
            assert!(run.jerk <= 1.1, "{case}: jerk at {} of its limit", run.jerk);
        }
    }
}

/// Round the drill's path carrying the slopping load, turning round its bends
/// and sliding round them, the robot's jerk along its way stays within a tenth
/// of what it is allowed, inside its band and out, at every period from 10 ms
/// on: it crosses the band at the band's rate slowing down onto the precise end
/// as well as speeding up.
#[test]
fn a_jerk_along_the_way_holds_through_a_band_round_the_drill_path() {
    for period_ms in [10, 20, 40] {
        for kinematics in [KinematicsModel::Differential, KinematicsModel::Mecanum] {
            let run = drill(kinematics, "drum", period_ms);
            let case = format!("{kinematics:?}, P {period_ms}");
            assert_eq!(run.end, Some(PathEnd::Done), "{case}");
            assert!(run.jerk <= 1.1, "{case}: jerk at {} of its limit", run.jerk);
        }
    }
}

/// Measures [`path`] driven carrying each of [`loads`] at each of [`PERIODS`],
/// turning round its bends and sliding round them: first the limits each load
/// sets and what set them, then how hard the robot drove on each axis against
/// them, the jerk settling onto the precise end apart, the slow leg against its
/// link, how far off its path and its end it ran, and how long it took. Run with
/// `cargo test -p probe-robot --release --lib drive_drill_table -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement printed as a table, not a check"]
fn drive_drill_table() {
    println!(
        "| load | speed | accel | decel | angular accel | lateral accel | jerk | lateral jerk | bands | load mass |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|");
    for (name, aboard, load) in loads() {
        let (_, limits) = drill_runtime(KinematicsModel::Differential, aboard, load);
        let axes = &limits.limits.axes;
        let bands: Vec<String> = limits
            .limits
            .bands
            .iter()
            .map(|b| format!("{}–{} @ {}", b.low_mps, b.high_mps, b.min_accel_mps2))
            .collect();
        println!(
            "| {name} | {} | {} | {} | {} | {} | {} | {} | {} | {:?} |",
            shown(axes.speed_mps.as_ref()),
            shown(axes.accel_mps2.as_ref()),
            shown(axes.decel_mps2.as_ref()),
            shown(axes.angular_accel_radps2.as_ref()),
            shown(axes.lateral_accel_mps2.as_ref()),
            shown(axes.jerk_mps3.as_ref()),
            shown(axes.lateral_jerk_mps3.as_ref()),
            if bands.is_empty() {
                "—".into()
            } else {
                bands.join(", ")
            },
            limits.limits.load_mass,
        );
    }
    println!();
    println!(
        "| P, ms | round the bends | load | run, s | speed | accel | decel | angular | lateral | jerk | settling jerk, m/s³ | lateral jerk | slow leg | off the path, mm | off the end, mm | overruns | end |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    let ratio = |r: f64| {
        if r.is_finite() {
            format!("{r:.3}")
        } else {
            "—".into()
        }
    };
    for period_ms in PERIODS {
        for kinematics in [KinematicsModel::Differential, KinematicsModel::Mecanum] {
            let slides = kinematics == KinematicsModel::Mecanum;
            let way = if slides { "slides" } else { "turns" };
            for (name, ..) in loads() {
                let run = drill(kinematics, name, period_ms);
                println!(
                    "| {period_ms} | {way} | {name} | {:.2} | {} | {} | {} | {} | {} | {} | {:.2} | {} | {} | {:.2} | {:.2} | {} | {:?} |",
                    run.seconds,
                    ratio(run.speed),
                    ratio(run.accel),
                    ratio(run.decel),
                    if slides {
                        "—".into()
                    } else {
                        ratio(run.angular)
                    },
                    ratio(run.lateral),
                    ratio(run.jerk),
                    run.settle_jerk,
                    ratio(run.lateral_jerk),
                    ratio(run.slow),
                    run.off_mm,
                    run.end_mm,
                    run.overruns,
                    run.end,
                );
            }
        }
    }
}

#[test]
#[ignore = "temp trace"]
fn zz_trace_drum() {
    let period_ms: u32 = std::env::var("P")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);
    let slides = std::env::var("TURN").is_err();
    let kin = if slides {
        KinematicsModel::Mecanum
    } else {
        KinematicsModel::Differential
    };
    let name = std::env::var("LOAD").unwrap_or_else(|_| "drum".into());
    let (_, aboard, load) = loads().into_iter().find(|(n, ..)| *n == name).unwrap();
    let (mut rt, limits) = drill_runtime(kin, aboard, load);
    let lim_j = value(&limits.limits, Axis::Jerk);
    let dt = f64::from(period_ms) / 1000.0;
    rt.start_navigation(&TaskSpec::new(Uuid::nil(), "drill"), path(slides))
        .unwrap();
    let (mut last_v, mut last_a) = (0.0_f64, 0.0_f64);
    let mut ring: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    let mut after = 0;
    let mut done = false;
    let mut t = 0.0;
    let mut last_over = 0;
    for _ in 0..300_000 / period_ms {
        rt.tick_into(
            u64::from(period_ms),
            MotionEnvelope::UNRESTRICTED,
            &ActiveAlarms::NONE,
            |e| {
                done |= matches!(e, RuntimeEvent::NavigationCompleted { .. });
            },
        );
        t += dt;
        let v = rt.current_velocity().ground_speed();
        let a = (v - last_v) / dt;
        let j = (a - last_a) / dt;
        let over = rt.path_follower.braking_overruns();
        let row = format!(
            "t {t:7.3} leg {} x {:6.3} y {:6.3} v {v:.4} a {a:+.4} j {j:+8.3} plan {:?} ceil {:.4} over {} shaped {:.5} w {:.4}",
            rt.path_follower.leg_index(),
            rt.x(),
            rt.y(),
            rt.path_follower
                .planned_step()
                .map(|(s, a)| (format!("{s:.4}"), format!("{a:+.4}"))),
            rt.path_follower.planned_ceiling(),
            over - last_over,
            rt.shaper.current_velocity().linear,
            rt.current_velocity().angular,
        ) + &format!(" blocked {:.3}", rt.path_follower.band_blocked());
        last_over = over;
        (last_v, last_a) = (v, a);
        let bad = v > 0.0
            && j.abs() > 0.5 * 1.1
            && !(v < 0.4 - 0.2 || v > 0.6 + 0.2) == false
            && j.abs() > 0.55;
        let _ = bad;
        let bad = (v > 0.0 && j.abs() > lim_j * 1.1) || (t * 1000.0).round() as i64 % 400 == 0;
        if bad {
            for r in ring.drain(..) {
                println!("  {r}");
            }
            println!("* {row}");
            after = 4;
        } else if after > 0 {
            println!("  {row}");
            after -= 1;
            if after == 0 {
                println!("---");
            }
        } else {
            ring.push_back(row);
            if ring.len() > 6 {
                ring.pop_front();
            }
        }
        if done && v < 1e-6 {
            break;
        }
    }
}

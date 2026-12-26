//! A robot on a task that a person turns to manual, moves and turns back to
//! automatic: whether it goes on along the path it held, which alarms it raises and
//! what its state frames tell the fleet. The robot's own runtime and link run here,
//! joined as the control loop and the link's worker join them, on a clock the test
//! steps. See ADR-018.

use std::sync::{Arc, Mutex};

use probe_fleet_interface::types::LoadAboard;
use probe_fleet_interface::{DeviationLimits, DriveSettings};
use probe_robot::StartWarningConfig;
use probe_robot::drive::{VirtualDrive, WheelDrive};
use probe_robot::envelope::MotionEnvelope;
use probe_robot::payload_limits::DriveComposer;
use probe_robot::runtime::{RobotRuntime, RobotRuntimeConfig, RuntimeEvent};
use probe_robot::types::{KinematicsModel, Load, WheelVelocities};
use probe_runtime::safety_thread::WorkFault;

use super::*;

const TICK_MS: u64 = 20;
/// How far apart the wheels stand, m.
const TRACK_M: f64 = 0.5;
/// How fast a person drives the robot, m/s and rad/s.
const BY_HAND_MPS: f64 = 0.5;
const BY_HAND_RADPS: f64 = 0.5;
/// Slow enough that a laden robot stops as short as an empty one, mm/s.
const CAP_MMPS: u32 = 300;
/// Where on the route the person takes the robot over: between `B` and `C`.
const TAKEN_OVER_AT_X: f64 = 2.8;
/// The limits the reference sites set.
const LIMITS: DeviationLimits = DeviationLimits {
    path_mm: 500,
    heading_mrad: 785,
};

/// Wheels a person can turn: their feedback reads what the person drives them at,
/// or what the runtime asks of them while nobody does.
#[derive(Debug)]
struct Wheels {
    own: VirtualDrive,
    by_hand: Arc<Mutex<Option<WheelVelocities>>>,
}

impl WheelDrive for Wheels {
    fn drive(&mut self, target: &WheelVelocities, dt: f64) -> WheelVelocities {
        let own = self.own.drive(target, dt);
        self.by_hand.lock().unwrap().unwrap_or(own)
    }

    fn feedback(&self) -> WheelVelocities {
        self.by_hand
            .lock()
            .unwrap()
            .unwrap_or_else(|| self.own.feedback())
    }
}

/// What the robot takes with it to a scene.
#[derive(Debug, Clone, Copy)]
struct Setting {
    laden: bool,
    limits: Option<DeviationLimits>,
    /// The route index the fleet let the robot drive to; `None` = all of it.
    released: Option<u32>,
}

impl Setting {
    const EMPTY: Self = Self {
        laden: false,
        limits: Some(LIMITS),
        released: None,
    };

    const LADEN: Self = Self {
        laden: true,
        ..Self::EMPTY
    };
}

/// A robot on the task of driving `A` to `E`, 8 m along x.
struct Robot {
    runtime: RobotRuntime,
    link: Link,
    run: Run,
    path: Uuid,
    by_hand: Arc<Mutex<Option<WheelVelocities>>>,
    mode: RobotModeState,
    lost: bool,
    laden: bool,
    /// The work faults standing until a person's reset.
    faults: ActiveAlarms,
    /// How the task ended, as the link tells the fleet; `None` while held.
    ended: Option<String>,
    /// Every alarm raised since the start, with the mode it was raised in.
    raised: Vec<(probe_robot::AlarmCode, RobotModeState)>,
}

impl Robot {
    /// The robot under way on its task, between `B` and `C` unless released short
    /// of there.
    fn under_way(setting: Setting) -> Self {
        let mut robot = Self::on_task(setting);
        robot.runtime.set_fleet_speed_cap(1, Some(CAP_MMPS));
        for _ in 0..20_000 / TICK_MS {
            if robot.runtime.x() >= TAKEN_OVER_AT_X {
                break;
            }
            robot.step();
        }
        robot
    }

    fn on_task(setting: Setting) -> Self {
        let on = row("f1");
        let mut link = ready(&on);
        let mut msg = navigate(&task(1), MISSION, &["A", "B", "C", "D", "E"], &on.0);
        msg.released_until = setting.released;
        let job = job(&mut link, &msg);

        let mut capabilities = probe_fleet_interface::types::Capabilities::new();
        capabilities.add(probe_fleet_interface::types::capability::NAVIGATION);
        let config = RobotRuntimeConfig::new(ROBOT, capabilities)
            .with_kinematics(KinematicsModel::Differential, TRACK_M)
            .with_start_warning(StartWarningConfig::default());
        let mut runtime = RobotRuntime::new(config);
        let by_hand = Arc::new(Mutex::new(None));
        runtime.set_drive(Box::new(Wheels {
            own: VirtualDrive::new(KinematicsModel::Differential, 0.0),
            by_hand: Arc::clone(&by_hand),
        }));
        runtime.set_leg_deviation(setting.limits.map(crate::fleet_link::leg_deviation));
        let mut composer = DriveComposer::new(runtime.hardware_limits());
        composer.set_settings(Some(&DriveSettings {
            body_mass_kg: Some(250.0),
            max_payload_kg: Some(500.0),
            support_width_mm: Some(500.0),
            deck_height_mm: Some(300.0),
            body_cog_height_mm: Some(200.0),
            ..DriveSettings::default()
        }));
        composer.set_aboard(LoadAboard::Unknown);
        let load = if setting.laden {
            Load::Present
        } else {
            Load::Absent
        };
        runtime.set_drive_limits(composer.compose(load).unwrap().unwrap());
        runtime.initialize().unwrap();

        let mut robot = Self {
            runtime,
            link,
            run: job.run,
            path: job.path_id,
            by_hand,
            mode: RobotModeState::Automatic,
            lost: false,
            laden: setting.laden,
            faults: ActiveAlarms::NONE,
            ended: None,
            raised: Vec::new(),
        };
        robot.runtime.set_mode(robot.mode);
        for command in super::super::mqtt::path_commands(&job)
            .into_iter()
            .flatten()
        {
            robot.command(command);
        }
        robot
    }

    fn command(&mut self, command: ControlCommand) {
        match command {
            ControlCommand::StartNavigation {
                task_id,
                waypoints,
                released,
            } => {
                if let Some(count) = released {
                    self.runtime.release_path(task_id, count);
                }
                self.runtime.start_path(task_id, waypoints).0.unwrap();
            }
            ControlCommand::ReleasePath { task_id, count } => {
                self.runtime.release_path(task_id, count);
            }
            other => panic!("no scene sends {other:?}"),
        }
    }

    /// One tick, in the control loop's order: the mode, the full stop the safety
    /// loop's alarms call for, the runtime, and what its events mean for the task.
    fn step(&mut self) {
        self.runtime.set_mode(self.mode);
        self.runtime.full_stop(&self.faults);
        let mut alarms = self.faults;
        alarms.set(codes::LOCALIZATION_LOST, self.lost);
        let mut events = Vec::new();
        self.runtime
            .tick_into(TICK_MS, MotionEnvelope::UNRESTRICTED, &alarms, |event| {
                events.push(event);
            });
        for event in events {
            match event {
                RuntimeEvent::AlarmRaised { code, .. } => self.raised.push((code, self.mode)),
                RuntimeEvent::NavigationCompleted { task_id } if task_id == self.path => {
                    self.link.path_driven(self.run);
                    assert!(self.link.completed(self.run));
                    self.ended = Some("done".to_owned());
                }
                RuntimeEvent::NavigationFailed { task_id, fault, .. } if task_id == self.path => {
                    self.faults.raise(WorkFault::of_leg(fault.fault).code());
                    let told = self.link.failed(self.run, PATH_FAILED, None, None);
                    self.ended = told.map(|told| told.error);
                }
                RuntimeEvent::NavigationDropped { task_id, .. } if task_id == self.path => {
                    let told = self.link.failed(self.run, EMERGENCY_STOP, None, None);
                    self.ended = told.map(|told| told.error);
                }
                _ => {}
            }
        }
    }

    fn wait(&mut self, ms: u64) {
        for _ in 0..ms / TICK_MS {
            self.step();
        }
    }

    /// A person turns the switch to manual and waits for the robot to stand.
    fn take_over(&mut self) {
        self.mode = RobotModeState::Manual;
        self.wait(5_000);
        self.runtime.set_fleet_speed_cap(1, None);
        assert!(self.runtime.current_velocity().is_stopped());
    }

    /// Drives the wheels by hand at `linear` m/s and `angular` rad/s for `seconds`.
    fn by_hand(&mut self, linear: f64, angular: f64, seconds: f64) {
        let spin = angular * TRACK_M / 2.0;
        *self.by_hand.lock().unwrap() = Some(WheelVelocities::Differential {
            left: linear - spin,
            right: linear + spin,
        });
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        self.wait((seconds * 1_000.0).round() as u64);
        *self.by_hand.lock().unwrap() = None;
    }

    /// Drives `metres` along the heading by hand, backward when negative.
    fn push(&mut self, metres: f64) {
        self.by_hand(
            BY_HAND_MPS.copysign(metres),
            0.0,
            metres.abs() / BY_HAND_MPS,
        );
    }

    fn turn(&mut self, radians: f64) {
        self.by_hand(
            0.0,
            BY_HAND_RADPS.copysign(radians),
            radians.abs() / BY_HAND_RADPS,
        );
    }

    /// Drives the robot by hand `metres` to the left of its path, never turned as
    /// far off it as the heading limit, and faces it along the path again.
    fn push_aside(&mut self, metres: f64) {
        let lean = 40_f64.to_radians();
        self.turn(lean);
        self.push(metres / lean.sin());
        self.turn(-lean);
    }

    /// Drives the robot by hand `metres` straight away from its path, turned square
    /// to it, and faces it along the path again.
    fn carry_off(&mut self, metres: f64) {
        self.turn(std::f64::consts::FRAC_PI_2);
        self.push(metres);
        self.turn(-std::f64::consts::FRAC_PI_2);
    }

    /// Turns the switch back to automatic and waits `ms`.
    fn back_to_automatic(&mut self, ms: u64) -> Return {
        let from = (self.runtime.x(), self.runtime.y());
        self.mode = RobotModeState::Automatic;
        let mut back = Return::default();
        for _ in 0..ms / TICK_MS {
            self.step();
            if self.runtime.indicator_mode() == probe_device::IndicatorMode::StartWarning {
                back.warned_ms += TICK_MS;
            }
            let off = (self.runtime.x() - from.0).hypot(self.runtime.y() - from.1);
            back.farthest_m = back.farthest_m.max(off);
        }
        back
    }

    fn frame(&self) -> pb::RobotState {
        let duty = DutySample {
            run: self.runtime.run_state(),
            fault: self.runtime.fault(),
            task: self.runtime.current_task(),
            paused: self.runtime.is_safety_paused(),
            held: self.runtime.is_held(),
            mode: self.runtime.mode(),
            localized: !self.lost,
            battery: None,
            path: self.runtime.path_progress(),
            ..DutySample::START
        };
        self.link.state(
            &Observed {
                pose: Pose::new(self.runtime.x(), self.runtime.y(), self.runtime.theta()),
                velocity: self.runtime.measured_velocity(),
                duty,
                alarms: self.runtime.active_alarms(),
                load: Some(self.laden),
                utc_offset_s: 0,
                self_check: None,
                drive: None,
                field_stand_reach_m: None,
                counters_revision: None,
                alarm_params: None,
                link: None,
                ending_for_system_reset: false,
            },
            WALL_MS,
        )
    }
}

/// What the robot did once back on automatic.
#[derive(Debug, Default)]
struct Return {
    warned_ms: u64,
    farthest_m: f64,
}

/// Checks that the robot, on manual, still holds its task, stands under no stop and
/// tells the fleet so, from where it was moved to.
fn holds_its_task(robot: &Robot, told: &str) {
    let frame = robot.frame();
    assert_eq!(robot.ended, None, "{told}: the task is held");
    assert_eq!(frame.executing_task, task(1), "{told}");
    assert_eq!(
        frame.mode,
        i32::from(pb::OperatingMode::Manual),
        "{told}: on manual"
    );
    assert_eq!(
        (frame.x, frame.y),
        (robot.runtime.x(), robot.runtime.y()),
        "{told}: where the wheels say it was moved to"
    );
    assert_eq!(
        robot.runtime.fault(),
        RobotFaultState::None,
        "{told}: no stop for what a person did, raised {:?}",
        robot.raised
    );
}

/// Whether the robot drove its route to the end, at `E`.
fn reached_the_end(robot: &Robot) -> bool {
    robot.ended.as_deref() == Some("done")
        && (robot.runtime.x() - 8.0).hypot(robot.runtime.y()) < 0.2
}

/// Turned to manual and back where it stands, the robot keeps its task and drives on
/// along its path; after a long standstill it gives the start warning first.
#[test]
fn a_robot_not_moved_drives_on_along_its_path() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        for (stood_ms, warned_ms) in [(2_000, 0), (15_000, 2_000)] {
            let told = format!("{setting:?}, stood {stood_ms} ms");
            let mut robot = Robot::under_way(setting);
            robot.take_over();
            robot.wait(stood_ms);
            holds_its_task(&robot, &told);

            let back = robot.back_to_automatic(30_000);
            assert!(reached_the_end(&robot), "{told}: {:?}", robot.ended);
            assert_eq!(back.warned_ms, warned_ms, "{told}");
            assert!(robot.raised.is_empty(), "{told}: {:?}", robot.raised);
        }
    }
}

/// Driven by hand along its path, ahead on its leg, past a node or back behind one,
/// the robot keeps its task and drives on to the end.
#[test]
fn a_robot_moved_along_its_path_drives_on_from_there() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        for metres in [0.6, 2.2, -0.3, -2.0] {
            let told = format!("{setting:?}, pushed {metres} m");
            let mut robot = Robot::under_way(setting);
            robot.take_over();
            robot.push(metres);
            holds_its_task(&robot, &told);

            robot.back_to_automatic(30_000);
            assert!(reached_the_end(&robot), "{told}: {:?}", robot.ended);
            assert!(robot.raised.is_empty(), "{told}: {:?}", robot.raised);
        }
    }
}

/// Driven by hand aside of its path within the limits its model sets, the robot
/// drives on to its next node from where it stands.
#[test]
fn a_robot_moved_aside_within_its_limits_drives_on() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        for metres in [0.3, 0.45] {
            let told = format!("{setting:?}, {metres} m aside");
            let mut robot = Robot::under_way(setting);
            robot.take_over();
            robot.push_aside(metres);
            holds_its_task(&robot, &told);

            robot.back_to_automatic(30_000);
            assert!(reached_the_end(&robot), "{told}: {:?}", robot.ended);
            assert!(robot.raised.is_empty(), "{told}: {:?}", robot.raised);
        }
    }
}

/// Turned back to automatic without its pose, the robot stands with its task until
/// it finds itself, and drives on after the resume hold.
#[test]
fn a_robot_that_lost_its_pose_stands_on_automatic_until_it_is_found() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        let mut robot = Robot::under_way(setting);
        robot.take_over();
        robot.lost = true;
        robot.push_aside(0.3);
        holds_its_task(&robot, "lost");
        assert_eq!(robot.frame().localized, Some(false));

        let back = robot.back_to_automatic(20_000);
        assert!(back.farthest_m < 1e-9, "stands while lost: {back:?}");
        assert_eq!(robot.frame().executing_task, task(1));

        robot.lost = false;
        let back = robot.back_to_automatic(2_900);
        assert!(back.farthest_m < 1e-9, "the resume hold: {back:?}");
        robot.back_to_automatic(30_000);
        assert!(reached_the_end(&robot), "{:?}", robot.ended);
    }
}

/// Turned on the spot by a person and faced along its path again, the robot stands
/// where it stood: it keeps its task and drives on.
#[test]
#[ignore = "the path is watched on manual too: a person turning the robot past its \
            model's heading limit raises PATH_DEVIATION and ends the task"]
fn a_robot_turned_about_by_hand_keeps_its_task() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        let mut robot = Robot::under_way(setting);
        robot.take_over();
        robot.carry_off(0.0);
        holds_its_task(&robot, &format!("{setting:?}"));

        robot.back_to_automatic(30_000);
        assert!(reached_the_end(&robot), "{:?}", robot.ended);
    }
}

/// Left facing off its path by a person, within its heading limit, the robot turns
/// back on the spot before it drives: it runs no wider of its path than an arrival.
#[test]
#[ignore = "the leg counts as begun and the robot as faced along it: turned by hand, the \
            robot drives off the way it faces, up to PATH_DEVIATION"]
fn a_robot_left_facing_off_its_path_turns_back_before_it_drives() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        let mut robot = Robot::under_way(setting);
        robot.take_over();
        robot.turn(40_f64.to_radians());
        holds_its_task(&robot, &format!("{setting:?}"));

        robot.back_to_automatic(30_000);
        assert!(
            reached_the_end(&robot),
            "{setting:?}: {:?} at ({:.2}, {:.2}), raised {:?}",
            robot.ended,
            robot.runtime.x(),
            robot.runtime.y(),
            robot.raised
        );
    }
}

/// Moved off its path by a person, near or far, its pose known or lost on the way,
/// the robot keeps its task and drives nowhere on the path it held: it waits for
/// one from where it stands.
#[test]
#[ignore = "the path is watched on manual too: a person moving the robot off it raises \
            PATH_DEVIATION, an emergency stop a person resets, and ends the task"]
fn a_robot_moved_off_its_path_keeps_its_task_and_waits_for_a_new_one() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        for metres in [0.8, 5.0] {
            for lost in [false, true] {
                let told = format!("{setting:?}, {metres} m off, lost {lost}");
                let mut robot = Robot::under_way(setting);
                robot.take_over();
                robot.lost = lost;
                robot.push_aside(metres);
                robot.lost = false;
                holds_its_task(&robot, &told);

                let back = robot.back_to_automatic(30_000);
                assert!(back.farthest_m < 1e-9, "{told}: {back:?}");
                assert_eq!(robot.frame().executing_task, task(1), "{told}");
            }
        }
    }
}

/// The same for a robot that stood at the end of what the fleet let it drive: the
/// next release does not send it on along the path it was moved off.
#[test]
#[ignore = "a robot waiting for its release does not see that it was moved off its path; \
            the release that comes raises PATH_DEVIATION and ends the task"]
fn a_robot_moved_off_its_path_at_the_end_of_its_release_keeps_its_task() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        let setting = Setting {
            released: Some(1),
            ..setting
        };
        let mut robot = Robot::under_way(setting);
        robot.take_over();
        robot.push_aside(0.8);
        holds_its_task(&robot, &format!("{setting:?}"));
        robot.back_to_automatic(5_000);
        assert_eq!(robot.frame().executing_task, task(1));

        robot.runtime.release_path(robot.path, 5);
        let back = robot.back_to_automatic(30_000);
        assert_eq!(robot.ended, None, "raised {:?}", robot.raised);
        assert!(back.farthest_m < 1e-9, "{back:?}");
    }
}

/// A robot a person has just driven gives the start warning before it sets off,
/// however briefly it was away from automatic.
#[test]
#[ignore = "the start warning is given after a standstill of 10 s only, and a robot \
            taken over for less sets off unwarned"]
fn a_robot_moved_by_hand_warns_before_it_sets_off() {
    let mut robot = Robot::under_way(Setting::EMPTY);
    robot.take_over();
    robot.push(0.6);
    let back = robot.back_to_automatic(5_000);
    assert_eq!(back.warned_ms, 2_000, "{back:?}");
}

/// Driven by hand past its route's end, the robot has not done its task: the fleet
/// would read it standing at a node it is metres past.
#[test]
#[ignore = "the path is advanced on manual too: a robot driven by hand past its last \
            node completes the task there"]
fn a_robot_pushed_past_its_routes_end_has_not_done_its_task() {
    let mut robot = Robot::under_way(Setting::EMPTY);
    robot.take_over();
    robot.push(8.0);
    assert_eq!(robot.ended, None, "at x {:.2} m, E at 8", robot.runtime.x());
}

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

    /// Takes the task again along `route`, as the fleet sends it on from where the
    /// robot stands.
    fn sent_again(&mut self, route: &[&str]) {
        let msg = pb::DispatchRequest {
            attempt: 3,
            ..navigate(&task(1), MISSION, route, &row("f1").0)
        };
        let job = job(&mut self.link, &msg);
        (self.run, self.path, self.ended) = (job.run, job.path_id, None);
        for command in super::super::mqtt::path_commands(&job)
            .into_iter()
            .flatten()
        {
            self.command(command);
        }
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
                RuntimeEvent::NavigationCancelled { task_id } if task_id == self.path => {
                    let told = self.link.failed(self.run, CANCELLED, None, None);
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
            awaits_route: self.runtime.awaits_route(),
            ..DutySample::START
        };
        self.link.state(
            &Observed {
                pose: Pose::new(self.runtime.x(), self.runtime.y(), self.runtime.theta()),
                velocity: self.runtime.measured_velocity(),
                duty,
                alarms: self.runtime.active_alarms(),
                load: Some(self.laden),
                slot_loads: &[],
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

/// Checks that the robot, back on automatic for `ms`, stands with its task and asks
/// the fleet for a route from there, with no alarm of its own for it.
fn waits_for_a_route(robot: &mut Robot, ms: u64, told: &str) {
    let back = robot.back_to_automatic(ms);
    assert!(back.farthest_m < 1e-9, "{told}: {back:?}");
    assert_eq!(back.warned_ms, 0, "{told}: it is not to set off");
    let frame = robot.frame();
    assert_eq!(frame.executing_task, task(1), "{told}");
    assert_eq!(frame.awaits_route, Some(true), "{told}");
    assert_eq!(robot.ended, None, "{told}");
    assert!(robot.faults.is_empty(), "{told}: {:?}", robot.raised);
}

/// Whether the robot drove its route to the end, at `E`.
fn reached_the_end(robot: &Robot) -> bool {
    robot.ended.as_deref() == Some("done")
        && (robot.runtime.x() - 8.0).hypot(robot.runtime.y()) < 0.2
}

/// Turned to manual and back where it stands, the robot keeps its task and drives on
/// along its path, the start warning given first.
#[test]
fn a_robot_not_moved_drives_on_along_its_path() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        for stood_ms in [2_000, 15_000] {
            let told = format!("{setting:?}, stood {stood_ms} ms");
            let mut robot = Robot::under_way(setting);
            robot.take_over();
            robot.wait(stood_ms);
            holds_its_task(&robot, &told);

            let back = robot.back_to_automatic(30_000);
            assert!(reached_the_end(&robot), "{told}: {:?}", robot.ended);
            assert_eq!(back.warned_ms, 2_000, "{told}");
            assert!(robot.raised.is_empty(), "{told}: {:?}", robot.raised);
        }
    }
}

/// Driven by hand along its path, ahead on its leg, past a node or back a little, the
/// robot keeps its task and drives on to the end.
#[test]
fn a_robot_moved_along_its_path_drives_on_from_there() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        for metres in [0.6, 2.2, -0.3] {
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

/// Moved off its path while it still slows down after the switch left automatic, the
/// robot is off it, whether it came to a stand off automatic or was turned back before.
#[test]
fn a_robot_moved_off_its_path_as_it_slows_waits_for_a_route() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        for stands_first in [false, true] {
            let told = format!("{setting:?}, stands first: {stands_first}");
            let mut robot = Robot::under_way(setting);
            robot.mode = RobotModeState::Manual;
            robot.step();
            // A metre aside within a few ticks, faced along the path again.
            robot.by_hand(0.0, 40.0, 0.04);
            robot.by_hand(12.5, 0.0, 0.08);
            robot.by_hand(0.0, -40.0, 0.04);
            assert!(!robot.runtime.current_velocity().is_stopped(), "{told}");
            if stands_first {
                robot.wait(5_000);
            }
            let y = robot.runtime.y();
            assert!(y > 0.8, "{told}: {y} m aside");
            robot.back_to_automatic(20_000);
            assert_eq!(robot.frame().awaits_route, Some(true), "{told}");
            assert!((robot.runtime.y() - y).abs() < 0.1, "{told}: no way back");
            assert_eq!(robot.ended, None, "{told}");
            assert!(robot.faults.is_empty(), "{told}: {:?}", robot.raised);
        }
    }
}

/// Moved on along its path while it still slows down, the robot stands before it is
/// judged, warns and drives on to the end.
#[test]
fn a_robot_moved_along_its_path_as_it_slows_stands_and_warns_first() {
    let mut robot = Robot::under_way(Setting::EMPTY);
    robot.mode = RobotModeState::Manual;
    robot.step();
    robot.by_hand(12.5, 0.0, 0.08);
    assert!(!robot.runtime.current_velocity().is_stopped());
    let back = robot.back_to_automatic(40_000);
    assert_eq!(back.warned_ms, 2_000, "{:?}", robot.raised);
    assert!(reached_the_end(&robot), "{:?}", robot.ended);
}

/// Turned on the spot by a person and faced along its path again, the robot stands
/// where it stood: it keeps its task and drives on.
#[test]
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

                waits_for_a_route(&mut robot, 30_000, &told);
            }
        }
    }
}

/// The same for a robot that stood at the end of what the fleet let it drive: the
/// next release does not send it on along the path it was moved off.
#[test]
fn a_robot_moved_off_its_path_at_the_end_of_its_release_keeps_its_task() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        let setting = Setting {
            released: Some(1),
            ..setting
        };
        let mut robot = Robot::under_way(setting);
        robot.take_over();
        robot.push_aside(0.8);
        let told = format!("{setting:?}");
        holds_its_task(&robot, &told);
        waits_for_a_route(&mut robot, 5_000, &told);

        robot.runtime.release_path(robot.path, 5);
        waits_for_a_route(&mut robot, 30_000, &told);
    }
}

/// A robot a person has just driven gives the start warning before it sets off,
/// however briefly it was away from automatic.
#[test]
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
fn a_robot_pushed_past_its_routes_end_has_not_done_its_task() {
    let mut robot = Robot::under_way(Setting::EMPTY);
    robot.take_over();
    robot.push(8.0);
    assert_eq!(robot.ended, None, "at x {:.2} m, E at 8", robot.runtime.x());
    waits_for_a_route(&mut robot, 30_000, "past the end");
}

/// Put back behind the node its leg starts at, the robot waits for a new route: the
/// fleet gives the nodes a robot has passed to others.
#[test]
fn a_robot_put_back_on_a_leg_it_has_driven_waits_for_a_new_route() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        let mut robot = Robot::under_way(setting);
        robot.take_over();
        robot.push(-2.0);
        holds_its_task(&robot, "put back");
        waits_for_a_route(&mut robot, 30_000, "put back");
    }
}

/// Put back on its path, the robot no longer waits for a new route and drives on.
#[test]
fn a_robot_put_back_on_its_path_drives_on() {
    let mut robot = Robot::under_way(Setting::EMPTY);
    robot.take_over();
    robot.push_aside(0.8);
    waits_for_a_route(&mut robot, 5_000, "moved off");

    robot.take_over();
    robot.push_aside(-0.8);
    let back = robot.back_to_automatic(30_000);
    assert!(reached_the_end(&robot), "{:?}", robot.ended);
    assert_eq!(back.warned_ms, 2_000);
    assert_eq!(robot.frame().awaits_route, Some(false));
    assert!(robot.raised.is_empty(), "{:?}", robot.raised);
}

/// Moved ahead past what the fleet let it drive, the robot waits; once that much of
/// its path is released, it stands on it and drives on.
#[test]
fn a_robot_moved_ahead_of_its_release_drives_on_once_it_is_released_there() {
    let mut robot = Robot::under_way(Setting {
        released: Some(1),
        ..Setting::EMPTY
    });
    robot.take_over();
    robot.push(2.2);
    waits_for_a_route(&mut robot, 5_000, "past its release");
    robot.take_over();
    let waits = robot.frame().awaits_route;
    assert_eq!(waits, Some(false), "a person has it again");
    waits_for_a_route(&mut robot, 5_000, "left where it was");

    robot.runtime.release_path(robot.path, 5);
    robot.back_to_automatic(30_000);
    assert!(reached_the_end(&robot), "{:?}", robot.ended);
}

/// The fleet withdraws the task of a robot that waits for a route and sends it again
/// from where the robot stands: the withdrawal ends at once, whatever the robot was
/// doing as it was taken over, and the payload is aboard throughout.
#[test]
fn a_robot_waiting_for_a_route_gives_its_task_up_and_takes_it_again() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        let told = format!("{setting:?}");
        let mut robot = Robot::under_way(setting);
        robot.take_over();
        robot.push_aside(0.8);
        waits_for_a_route(&mut robot, 5_000, &told);
        let load = robot.frame().load;
        let limits = robot.runtime.drive_report().0.cloned();

        robot.runtime.cancel_task();
        robot.wait(TICK_MS);
        assert_eq!(robot.ended.as_deref(), Some(CANCELLED), "{told}");
        let frame = robot.frame();
        assert_eq!(frame.awaits_route, Some(false), "{told}");
        assert_eq!(frame.load, load, "{told}");
        assert_eq!(robot.runtime.drive_report().0.cloned(), limits, "{told}");

        robot.sent_again(&["C", "D", "E"]);
        assert_eq!(robot.frame().executing_task, task(1), "{told}");
        let back = robot.back_to_automatic(40_000);
        assert!(reached_the_end(&robot), "{told}: {:?}", robot.ended);
        assert_eq!(back.warned_ms, 2_000, "{told}: warned of the first start");
        assert!(robot.raised.is_empty(), "{told}: {:?}", robot.raised);
    }
}

/// Left aside of the node its route turns at, a hair short of it and facing off, the
/// robot turns, finds itself beside the node and waits for a route: the fleet's
/// withdrawal ends its task there, though the turn was the last it drove.
#[test]
fn a_robot_waiting_beside_a_node_it_turned_at_gives_its_task_up() {
    for short in [0.002, 0.005, 0.009, 0.02] {
        let mut robot = Robot::under_way(Setting::EMPTY);
        robot.take_over();
        robot
            .runtime
            .correct_pose(probe_robot::Pose::new(8.0 - short, 0.35, 0.7));
        robot.wait(100);
        robot.back_to_automatic(20_000);
        assert_eq!(robot.frame().awaits_route, Some(true), "{short} m short");
        robot.runtime.cancel_task();
        robot.wait(1_000);
        assert_eq!(robot.ended.as_deref(), Some(CANCELLED), "{short} m short");
        assert!(robot.runtime.current_task().is_none(), "{short} m short");
    }
}

/// The switch turned away and back again and again, the robot moved a little each
/// time, or on the way still slowing: it warns, drives on, and ends its task once.
#[test]
fn a_switch_turned_back_and_forth_loses_nothing() {
    for setting in [Setting::EMPTY, Setting::LADEN] {
        for away_ms in [TICK_MS, 100, 1_000] {
            let told = format!("{setting:?}, {away_ms} ms away");
            let mut robot = Robot::under_way(setting);
            for turn in 0..10 {
                robot.mode = RobotModeState::Manual;
                robot.wait(away_ms);
                if robot.runtime.current_velocity().is_stopped() {
                    robot.push(if turn % 2 == 0 { 0.1 } else { -0.05 });
                }
                robot.mode = RobotModeState::Automatic;
                robot.wait(away_ms);
                assert_eq!(robot.ended, None, "{told}");
                assert_eq!(robot.frame().awaits_route, Some(false), "{told}");
            }
            robot.back_to_automatic(40_000);
            assert!(reached_the_end(&robot), "{told}: {:?}", robot.ended);
            assert!(robot.raised.is_empty(), "{told}: {:?}", robot.raised);
        }
    }
}

/// A robot started again while it waited holds no task and waits for no route: the
/// path went with the runtime, and its last frame before says the work it had done.
#[test]
fn a_robot_started_again_while_it_waited_for_a_route_waits_for_none() {
    let mut robot = Robot::under_way(Setting::LADEN);
    robot.take_over();
    robot.push_aside(0.8);
    waits_for_a_route(&mut robot, 5_000, "moved off");

    let mut again = link();
    again.restore(&robot.link.kept());
    let frame = frame(&again, idle_automatic(), &ActiveAlarms::NONE);
    assert_eq!(frame.executing_task, "");
    assert_eq!(frame.awaits_route, Some(false));
}

/// Left aside of its path too near the end to close on it by there, the robot has not
/// done its task: it stands beside the node and waits for a route onto it.
#[test]
fn a_robot_that_ends_beside_its_last_node_waits_for_a_route_onto_it() {
    let mut robot = Robot::under_way(Setting::EMPTY);
    robot.take_over();
    robot.push(3.9);
    robot.push_aside(0.45);
    robot.back_to_automatic(30_000);
    assert_eq!(robot.ended, None, "at y {:.2} m", robot.runtime.y());
    waits_for_a_route(&mut robot, 5_000, "beside the end");

    robot.runtime.cancel_task();
    robot.wait(TICK_MS);
    robot.sent_again(&["E"]);
    robot.back_to_automatic(30_000);
    assert!(reached_the_end(&robot), "{:?}", robot.ended);
}

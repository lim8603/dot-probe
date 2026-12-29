//! A person who drives a virtual robot by hand: with its key turned to manual, straight
//! over the floor to a place, as somebody moves a robot out of the way or to another part
//! of the site. The robot's odometry and pose follow its wheels, so all it makes of it is
//! the real runtime's. See ADR-101.
//!
//! The person judges nothing: they drive where they are told, through walls and robots
//! alike, and what the robot meets on the way is recorded as it is for a robot that drives
//! itself.

use std::f64::consts::{PI, TAU};
use std::time::Duration;

use probe_robot::{HandOnWheels, RobotModeState, VelocityCommand};
use probe_runtime::attachment_runtime::{AttachmentCommand, AttachmentEnds};
use probe_runtime::control_thread::{DutySample, MotionSample};
use probe_runtime::teleop::AttachmentAction;
use serde::Deserialize;
use tokio::sync::watch;

/// How fast a person drives and turns the robot, m/s and rad/s.
const DRIVES_MPS: f64 = 0.5;
const TURNS_RADPS: f64 = 0.5;
/// How slowly the last of the way is driven and turned, m/s and rad/s.
const EASES_MPS: f64 = 0.03;
const EASES_RADPS: f64 = 0.05;
/// How near the place, m, and the heading, rad, the robot is left.
const THERE_M: f64 = 0.03;
const THERE_RAD: f64 = 0.02;
/// How far off the way to the place the robot may head while it drives, rad.
const TURNS_FIRST_RAD: f64 = 0.3;
/// How often the person looks where the robot is.
const LOOKS_EVERY: Duration = Duration::from_millis(20);
/// How long the robot takes to come out of an automatic drive before the person takes the
/// wheels.
const STANDS_WITHIN: Duration = Duration::from_secs(10);
/// How near the height the lift is left, mm, and how long it may take there.
const LIFTED_MM: i32 = 5;
const LIFTS_WITHIN: Duration = Duration::from_secs(20);

/// A place on the robot's map.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    /// Radians; without one the robot is left as it came.
    pub theta: Option<f64>,
}

impl Place {
    pub fn is_finite(self) -> bool {
        [self.x, self.y, self.theta.unwrap_or(0.0)]
            .iter()
            .all(|v| v.is_finite())
    }
}

/// Why the robot was not driven all the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotThere {
    /// Its key is not turned to manual, or was turned back on the way.
    NotManual,
    /// Somebody else drives it.
    Busy,
    /// It did not stand, or did not come to the place, in the time that takes.
    Late,
}

impl NotThere {
    pub const fn why(self) -> &'static str {
        match self {
            Self::NotManual => "the robot is not on manual, or was turned back on the way",
            Self::Busy => "somebody else drives the robot",
            Self::Late => "the robot did not come to the place in time",
        }
    }
}

/// The way to drive one robot by hand.
pub struct Hand {
    pub wheels: HandOnWheels,
    pub motion: watch::Receiver<MotionSample>,
    pub duty: watch::Receiver<DutySample>,
}

impl Hand {
    /// Drives the robot to `place` and returns once it stands there. Given up before,
    /// the robot stands where it got to: the wheels are let go with the future.
    ///
    /// # Errors
    /// [`NotThere`]; the robot then stands where it got to.
    pub async fn drive_to(&self, place: Place) -> Result<(), NotThere> {
        if !self.on_manual() {
            return Err(NotThere::NotManual);
        }
        let grip = self.wheels.take().ok_or(NotThere::Busy)?;
        let stood = async {
            while !self.stands() {
                if !self.on_manual() {
                    return Err(NotThere::NotManual);
                }
                tokio::time::sleep(LOOKS_EVERY).await;
            }
            Ok(())
        };
        tokio::time::timeout(STANDS_WITHIN, stood)
            .await
            .map_err(|_| NotThere::Late)??;
        let from = self.motion.borrow().pose;
        let way = (place.x - from.x).hypot(place.y - from.y);
        // Twice what the way and two full turns take.
        let within = Duration::from_secs_f64(2.0 * (way / DRIVES_MPS + 2.0 * TAU / TURNS_RADPS));
        let driven = async {
            loop {
                if !self.on_manual() {
                    return Err(NotThere::NotManual);
                }
                let at = self.motion.borrow().pose;
                match steers(place, (at.x, at.y, at.theta)) {
                    Some(next) => grip.drives(&next),
                    None if self.stands() => return Ok(()),
                    None => grip.drives(&VelocityCommand::ZERO),
                }
                tokio::time::sleep(LOOKS_EVERY).await;
            }
        };
        tokio::time::timeout(within, driven)
            .await
            .map_err(|_| NotThere::Late)?
    }

    fn on_manual(&self) -> bool {
        self.duty.borrow().mode == RobotModeState::Manual
    }

    fn stands(&self) -> bool {
        let velocity = self.motion.borrow().velocity;
        velocity.vx == 0.0 && velocity.vy == 0.0 && velocity.omega == 0.0
    }
}

/// The way to move one robot's lift by hand, as somebody does at its panel.
pub struct LiftByHand {
    /// The robot's transfer device, a lift or not.
    pub device: AttachmentEnds,
    pub duty: watch::Receiver<DutySample>,
}

impl LiftByHand {
    /// How high the lift stands above its down end-stop, in mm; `None` for a robot whose
    /// transfer device is no lift.
    pub fn stands_at(&self) -> Option<i32> {
        self.device.snapshot().lift_height_mm
    }

    /// Moves the lift to `height_mm` and returns once it stands there.
    ///
    /// # Errors
    /// [`NotThere`]; the lift is then left on its way.
    pub async fn move_to(&self, height_mm: i32) -> Result<(), NotThere> {
        let on_manual = || self.duty.borrow().mode == RobotModeState::Manual;
        if !on_manual() {
            return Err(NotThere::NotManual);
        }
        let lift = AttachmentCommand::Action(AttachmentAction::LiftTo { height_mm });
        self.device.send(lift).map_err(|_| NotThere::Busy)?;
        let lifted = async {
            while (self.stands_at()).is_none_or(|mm| (mm - height_mm).abs() > LIFTED_MM) {
                if !on_manual() {
                    return Err(NotThere::NotManual);
                }
                tokio::time::sleep(LOOKS_EVERY).await;
            }
            Ok(())
        };
        tokio::time::timeout(LIFTS_WITHIN, lifted)
            .await
            .map_err(|_| NotThere::Late)?
    }
}

/// The nearest way round from `from` to `to`, rad.
fn turn(from: f64, to: f64) -> f64 {
    (to - from + PI).rem_euclid(TAU) - PI
}

/// How a person drives a robot that stands `at` (x, y, heading) on toward `place`: it
/// turns to the place, drives up to it and turns as it is to be left; `None` once there.
fn steers(place: Place, at: (f64, f64, f64)) -> Option<VelocityCommand> {
    let (x, y, heading) = at;
    let left = (place.x - x).hypot(place.y - y);
    if left > THERE_M {
        let off = turn(heading, (place.y - y).atan2(place.x - x));
        let turns = (2.0 * off).clamp(-TURNS_RADPS, TURNS_RADPS);
        let drives = if off.abs() > TURNS_FIRST_RAD {
            0.0
        } else {
            left.clamp(EASES_MPS, DRIVES_MPS)
        };
        return Some(VelocityCommand::new(drives, turns));
    }
    let off = turn(heading, place.theta?);
    (off.abs() > THERE_RAD).then(|| {
        let turns = (2.0 * off.abs()).clamp(EASES_RADPS, TURNS_RADPS);
        VelocityCommand::new(0.0, turns.copysign(off))
    })
}

#[cfg(test)]
mod tests {
    use probe_robot_server::assembly::{self, AssembledRobot, RobotSpec};
    use probe_robot_server::causes::{Cause, CauseBoard};
    use probe_runtime::config::ModelConfig;

    use super::*;

    /// A robot with an operating switch, a safety scanner and a brake.
    const BRAKED: &str = include_str!("../../robot/models/virtual_safety_fields.toml");
    /// The one a drill has a person move.
    const DRILLED: &str = include_str!("../../../deploy/robot-sim/hands-drill.toml");

    struct Driven {
        robot: AssembledRobot,
        board: CauseBoard,
        hand: Hand,
    }

    impl Driven {
        async fn started(model: &str) -> Self {
            let mut config = ModelConfig::from_toml_str(model).unwrap();
            config.realtime.mode = probe_runtime::realtime::RealtimeMode::Off;
            let spec = RobotSpec {
                robot_id: uuid::Uuid::new_v4(),
                brokers: None,
                data_dir: None,
                boot: probe_robot_server::boot::Boot::start(),
                restarted_on_reset: false,
            };
            let mut robot = Box::pin(assembly::assemble(&config, spec)).await.unwrap();
            let board = CauseBoard::new(std::mem::take(&mut robot.causes));
            let hand = Hand {
                wheels: robot.by_hand.clone().expect("a simulated robot"),
                motion: robot.process.async_handle.motion_rx.clone(),
                duty: robot.process.async_handle.duty_rx.clone(),
            };
            robot.start().await.unwrap();
            let mut duty = hand.duty.clone();
            let idle = duty.wait_for(|d| d.run == probe_robot::RobotRunState::Idle);
            tokio::time::timeout(Duration::from_secs(20), idle)
                .await
                .expect("started")
                .unwrap_or_else(|_| {
                    let why = robot.process.liveness();
                    panic!("the robot stopped: {:?}", why.why_stopped())
                });
            Self { robot, board, hand }
        }

        /// Turns the key and waits until the robot reads it so.
        async fn turn_key(&self, to: &str, mode: RobotModeState) {
            let position = serde_json::json!({ "position": to });
            let cause = Cause::parse("switch_position", &position).unwrap();
            self.board.put(cause, 0).unwrap();
            let mut duty = self.hand.duty.clone();
            tokio::time::timeout(Duration::from_secs(5), duty.wait_for(|d| d.mode == mode))
                .await
                .expect("the key is read")
                .unwrap();
        }

        fn at(&self) -> (f64, f64, f64) {
            let pose = self.hand.motion.borrow().pose;
            (pose.x, pose.y, pose.theta)
        }
    }

    /// The robot goes where the person drives it and is left there as they turn it, with
    /// no alarm of its own; its wheels are its own again after.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_person_drives_a_robot_on_manual_to_a_place_and_leaves_it_there() {
        let driven = Box::pin(Driven::started(BRAKED)).await;
        let (x, y, _) = driven.at();
        let place = Place {
            x: x - 0.4,
            y: y + 0.6,
            theta: Some(-1.0),
        };
        assert_eq!(
            driven.hand.drive_to(place).await,
            Err(NotThere::NotManual),
            "nobody drives a robot on automatic"
        );
        driven.turn_key("manual", RobotModeState::Manual).await;
        assert_eq!(driven.hand.drive_to(place).await, Ok(()));
        assert!(driven.hand.stands(), "it stands there, not only came there");
        let (x, y, heading) = driven.at();
        assert!(
            (x - place.x).hypot(y - place.y) < 2.0 * THERE_M && turn(heading, -1.0).abs() < 0.1,
            "left at ({x:.3}, {y:.3}, {heading:.3})"
        );
        let raised = *driven.robot.process.async_handle.alarms_rx.borrow();
        assert!(raised.is_empty(), "{raised:?}");
        driven.robot.process.shutdown().await.unwrap();
    }

    /// A key turned back takes the robot out of the person's hands, and so does a person
    /// who gives up; one at a time drives it.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_wheels_are_let_go_when_the_key_is_turned_back_or_the_person_gives_up() {
        let driven = Box::pin(Driven::started(DRILLED)).await;
        let (x, y, _) = driven.at();
        let far = Place {
            x: x + 50.0,
            y,
            theta: None,
        };
        driven.turn_key("manual", RobotModeState::Manual).await;
        let gives_up = tokio::time::timeout(Duration::from_secs(1), async {
            tokio::join!(driven.hand.drive_to(far), async {
                tokio::time::sleep(Duration::from_millis(200)).await;
                assert_eq!(driven.hand.drive_to(far).await, Err(NotThere::Busy));
            })
        });
        assert!(gives_up.await.is_err());
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(driven.hand.stands());
        assert!(driven.at().0 > x, "it was driven until then");

        let (ended, ()) = tokio::join!(driven.hand.drive_to(far), async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            driven.turn_key("auto", RobotModeState::Automatic).await;
        });
        assert_eq!(ended, Err(NotThere::NotManual));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(driven.hand.stands());
        driven.robot.process.shutdown().await.unwrap();
    }

    /// A key turned back while the person still waits for the robot to stand takes it out of
    /// their hands as one turned back on the way does.
    #[tokio::test]
    async fn a_key_turned_back_before_the_robot_stands_lets_the_wheels_go() {
        let driving = MotionSample {
            pose: probe_robot::Pose::ORIGIN,
            speed: 0.5,
            velocity: probe_robot::types::RobotVelocity {
                vx: 0.5,
                ..probe_robot::types::RobotVelocity::ZERO
            },
            drive: probe_robot::payload_limits::DriveOverlay::OPEN,
        };
        let motion = watch::Sender::new(driving);
        let duty = watch::Sender::new(DutySample {
            mode: RobotModeState::Manual,
            ..DutySample::START
        });
        let hand = Hand {
            wheels: HandOnWheels::default(),
            motion: motion.subscribe(),
            duty: duty.subscribe(),
        };
        let place = Place {
            x: 1.0,
            y: 0.0,
            theta: None,
        };
        let drives = tokio::time::timeout(Duration::from_secs(1), hand.drive_to(place));
        let (ended, ()) = tokio::join!(drives, async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            duty.send_modify(|d| d.mode = RobotModeState::Automatic);
        });
        assert_eq!(ended, Ok(Err(NotThere::NotManual)));
        assert!(hand.wheels.take().is_some(), "nobody holds the wheels");
    }

    /// A robot that lost its place stands under its alarm and knows it again only once a
    /// person says one near where it stands: there, and not where they pointed.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_robot_that_lost_its_place_finds_it_by_a_word_near_it_alone() {
        use probe_robot::Pose;
        use probe_robot::alarm::codes::LOCALIZATION_LOST;
        use probe_runtime::control_thread::ControlCommand;

        let driven = Box::pin(Driven::started(DRILLED)).await;
        let (x, y, theta) = driven.at();
        let says = async |place| {
            let command = ControlCommand::SetPose(place);
            driven.robot.process.send_command(command).await.unwrap();
        };
        let lost = || {
            let alarms = driven.robot.process.async_handle.alarms_rx.borrow();
            alarms.contains(LOCALIZATION_LOST) && !driven.hand.duty.borrow().localized
        };
        let cause = Cause::parse("place_lost", &serde_json::Value::Null).unwrap();
        driven.board.put(cause, 0).unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !lost() {
                tokio::time::sleep(LOOKS_EVERY).await;
            }
        })
        .await
        .expect("lost");

        says(Pose::new(x + 5.0, y, theta)).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert!(lost(), "told a wrong place");
        assert_eq!(driven.board.standing().len(), 1);
        says(Pose::new(x + 0.6, y - 0.4, theta + 0.3)).await;
        let mut duty = driven.hand.duty.clone();
        tokio::time::timeout(Duration::from_secs(10), duty.wait_for(|d| d.localized))
            .await
            .expect("found")
            .unwrap();
        let (found_x, found_y, found) = driven.at();
        assert!(
            (found_x - x).hypot(found_y - y) < 0.01 && turn(found, theta).abs() < 0.01,
            "at ({found_x:.3}, {found_y:.3}, {found:.3})"
        );
        assert!(driven.board.standing().is_empty(), "nothing is wrong now");
        driven.robot.process.shutdown().await.unwrap();
    }
}

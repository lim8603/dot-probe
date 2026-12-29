//! Handshakes on an assembled robot: its own runtime, conveyor, PIO module and panel.

use std::time::Duration;

use probe_robot::RobotFaultState;
use probe_robot::alarm::codes;
use probe_runtime::RobotProcess;
use probe_runtime::config::ModelConfig;

use super::*;
use crate::causes::CauseBoard;
use crate::factory::Fitted;
use crate::port_work::{self, AboutToLeave, Ended, LeftInDock, Robot, StaysInDock};
use crate::sim_equipment::MovedTo;

/// A simulated robot with a conveyor and a panel, whose equipment behaves as `scenario`
/// says.
fn model(scenario: &str) -> String {
    format!(
        r#"
[robot]
name = "port-worker"
control_interval_ms = 20

[self_test]
brake = "none"
brake_release_test = false
main_contactor = "none"
localization_motion = "none"

[simulation]
level = "localization"

[[devices]]
id = "panel"
type = "virtual_system_panel"

[[devices]]
id = "pio"
type = "virtual_pio"
scenario = "{scenario}"

[attachment]
id = "conveyor-1"
type = "virtual_conveyor"
transfer_ms = 400
"#
    )
}

/// An assembled robot started up at the entry node.
struct Assembled {
    process: RobotProcess,
    fitted: Fitted,
    board: CauseBoard,
    /// What its last work left it with in the dock.
    in_dock: std::sync::Mutex<Option<LeftInDock>>,
}

impl Assembled {
    async fn start(scenario: &str) -> Self {
        let config = ModelConfig::from_toml_str(&model(scenario)).unwrap();
        let (mut process, _) =
            crate::assembly::spawn_robot(&config, Uuid::new_v4(), false).unwrap();
        let mut fitted = crate::assembly::attach_devices(&mut process, &config).unwrap();
        let sim = fitted.sim.as_mut().expect("simulated ports");
        let none = crate::factory::TransferPeer {
            port: Box::new(|| None),
            carried: std::sync::Arc::default(),
        };
        let mut peer = Some(std::mem::replace(&mut sim.transfer_peer, none));
        crate::assembly::attach_attachment(
            &mut process,
            &config,
            |_| peer.take(),
            &fitted.work_until,
        )
        .unwrap();
        let board = CauseBoard::new(std::mem::take(&mut fitted.causes));
        process
            .send_command(probe_runtime::ControlCommand::Initialize)
            .await
            .unwrap();
        let robot = Self {
            process,
            fitted,
            board,
            in_dock: std::sync::Mutex::default(),
        };
        assert!(robot.until(|d| d.run == RobotRunState::Idle).await);
        robot
    }

    /// Waits up to ten seconds for a duty that `holds`.
    async fn until(&self, holds: impl FnMut(&DutySample) -> bool) -> bool {
        let mut duty = self.process.async_handle.duty_rx.clone();
        let waited = tokio::time::timeout(Duration::from_secs(10), duty.wait_for(holds)).await;
        waited.is_ok_and(|seen| seen.is_ok())
    }

    /// Runs `step` through [`drawn_dock`] from where the robot stands.
    async fn work(&mut self, step: &EquipmentStep) -> Ended {
        (self.fitted.sim.as_ref().unwrap().set_up)(step).unwrap();
        let ends = self.process.attachment_handles()[0].ends();
        let pio = self.fitted.pio.as_mut().map(|pio| &mut pio.handle);
        let mut robot = Robot::of(&self.process.async_handle, pio, Some(&ends));
        robot.senses_load = true;
        robot.in_dock = Some(&self.in_dock);
        let docking = DockingModel::default();
        port_work::run(robot, step, &drawn_dock(), &docking)
            .await
            .unwrap()
            .unwrap()
    }
}

/// A person's reset clears a transfer that failed as the payload moved: the person has seen
/// to it, and the robot takes work again.
#[tokio::test(flavor = "multi_thread")]
async fn a_persons_reset_lets_a_robot_go_whose_transfer_failed_midway() {
    let mut robot = Assembled::start("error:6").await;
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);

    let ended = robot
        .work(&step(&spec, TransferDirection::Receive, 0))
        .await;

    assert_eq!(ended.result.unwrap_err().phase, TransferPhase::During);
    assert!(
        robot
            .until(|d| d.fault == RobotFaultState::EmergencyStop)
            .await
    );
    robot.board.reset().await.unwrap();
    assert!(
        robot.until(|d| d.fault == RobotFaultState::None).await,
        "still stopped after the reset: {:?}",
        *robot.process.async_handle.alarms_rx.borrow()
    );
    let alarms = *robot.process.async_handle.alarms_rx.borrow();
    assert!(!alarms.contains(codes::PIO_TRANSFER_FAULT));
}

/// Work given again that ends before it began, the equipment gone, leaves the payload the
/// work before stopped on its way where it may hang.
#[tokio::test(flavor = "multi_thread")]
async fn a_payload_that_may_hang_does_so_still_after_work_that_never_began() {
    let mut robot = Assembled::start("error:6").await;
    let [mut transfer, _, _] = seeded_bodies();
    // The robot waits as long as its way in may take for equipment that is not heard.
    for stage in &mut transfer.stages {
        if stage.action == Some(probe_world::protocol::StageAction::Dock) {
            stage.timeout_s = 20;
        }
    }
    let pick = step(&port(transfer, true), TransferDirection::Receive, 0);
    let ended = robot.work(&pick).await;
    assert_eq!(ended.result.unwrap_err().phase, TransferPhase::During);
    assert!(
        robot
            .until(|d| d.fault == RobotFaultState::EmergencyStop)
            .await
    );
    robot.board.reset().await.unwrap();
    assert!(robot.until(|d| d.fault == RobotFaultState::None).await);

    let silent = crate::causes::Cause::DeviceSilent("pio".into());
    robot.board.put(silent, 0).unwrap();
    let ended = robot.work(&pick).await;
    assert_eq!(ended.result.unwrap_err().phase, TransferPhase::Before);

    let unheard = AboutToLeave {
        device: Some(RuntimeMode::Idle),
        lift_mm: None,
        own_load: Some(true),
        pio: PioHeard::default(),
        told: probe_fleet_interface::types::LoadAboard::Unknown,
    };
    let left = robot.in_dock.lock().unwrap().clone().expect("in the dock");
    assert_eq!(left.stays(&unheard), Some(StaysInDock::PayloadBetween));
}

/// The equipment sees the error of a robot that fails with the payload on its way: the
/// lines its work ends with go out, though nothing works them any more.
#[tokio::test(flavor = "multi_thread")]
async fn the_equipment_sees_the_error_the_robots_work_ended_with() {
    let mut robot = Assembled::start("stall:6").await;
    let [mut transfer, _, _] = seeded_bodies();
    for stage in &mut transfer.stages {
        if stage.action.is_none() {
            stage.timeout_s = 5;
        }
    }
    let pick = step(&port(transfer, true), TransferDirection::Receive, 0);
    let plan = probe_handshake::dispatch::plan_for(&pick).unwrap().unwrap();
    let error = plan.to_lines(plan.roles.robot_error);
    let seen = std::sync::Arc::clone(&robot.fitted.sim.as_ref().unwrap().robot_lines);

    let ended = robot.work(&pick).await;

    assert_eq!(ended.result.unwrap_err().phase, TransferPhase::During);
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    let lines = || seen.load(std::sync::atomic::Ordering::Acquire);
    while lines() & error == 0 && tokio::time::Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_ne!(lines() & error, 0, "no error on {:#010b}", lines());
    assert_ne!(lines() & !error, 0, "its other lines stay up");
}

/// A payload that people put wholly on the robot after its transfer failed hangs no more:
/// the robot may drive out with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_payload_people_put_on_the_robot_lets_it_leave_the_dock() {
    let mut robot = Assembled::start("error:6").await;
    let [transfer, _, _] = seeded_bodies();
    let pick = step(&port(transfer, true), TransferDirection::Receive, 0);
    let ended = robot.work(&pick).await;
    assert_eq!(ended.result.unwrap_err().phase, TransferPhase::During);
    assert!(
        robot
            .until(|d| d.fault == RobotFaultState::EmergencyStop)
            .await
    );
    robot.board.reset().await.unwrap();
    assert!(robot.until(|d| d.fault == RobotFaultState::None).await);

    robot.board.move_payload(MovedTo::Robot).unwrap();

    let left = robot.in_dock.lock().unwrap().clone().expect("in the dock");
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let ends = robot.process.attachment_handles()[0].ends();
        let seen = AboutToLeave {
            device: Some(ends.mode()),
            lift_mm: None,
            own_load: ends.snapshot().loaded,
            pio: robot.fitted.pio.as_mut().unwrap().handle.heard(),
            told: probe_fleet_interface::types::LoadAboard::Unknown,
        };
        if left.stays(&seen).is_none() {
            break;
        }
        assert!(tokio::time::Instant::now() < until, "stays: {seen:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // What the module heard last tells nothing once it has fallen silent.
    let silent = crate::causes::Cause::DeviceSilent("pio".into());
    robot.board.put(silent, 0).unwrap();
    let mut alarms = robot.process.async_handle.alarms_rx.clone();
    let lost = alarms.wait_for(|raised| raised.contains(codes::PIO_DEVICE_COMM_LOSS));
    let lost = tokio::time::timeout(Duration::from_secs(10), lost).await;
    assert!(lost.is_ok_and(|seen| seen.is_ok()));
    let ends = robot.process.attachment_handles()[0].ends();
    let seen = AboutToLeave {
        device: Some(ends.mode()),
        lift_mm: None,
        own_load: ends.snapshot().loaded,
        pio: robot.fitted.pio.as_mut().unwrap().handle.heard(),
        told: probe_fleet_interface::types::LoadAboard::Unknown,
    };
    assert_eq!(
        left.stays(&seen),
        Some(StaysInDock::PayloadBetween),
        "{seen:?}"
    );
}

//! Handshakes on an assembled robot: its own runtime, conveyor, PIO module and panel.

use std::time::Duration;

use probe_robot::RobotFaultState;
use probe_robot::alarm::codes;
use probe_runtime::RobotProcess;
use probe_runtime::config::ModelConfig;

use super::*;
use crate::causes::CauseBoard;
use crate::factory::Fitted;
use crate::port_work::{self, Ended, Robot};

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
}

impl Assembled {
    async fn start(scenario: &str) -> Self {
        let config = ModelConfig::from_toml_str(&model(scenario)).unwrap();
        let (mut process, _) =
            crate::assembly::spawn_robot(&config, Uuid::new_v4(), false).unwrap();
        let mut fitted = crate::assembly::attach_devices(&mut process, &config).unwrap();
        let sim = fitted.sim.as_mut().expect("simulated ports");
        let peer = std::mem::replace(&mut sim.transfer_peer, Box::new(|| None));
        crate::assembly::attach_attachment(
            &mut process,
            &config,
            Some(peer),
            fitted.work_until.clone(),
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

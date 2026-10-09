//! `robot-serve --port-demo`: the robot runs one equipment handshake against
//! simulated equipment, start to end, and says how it ended.
//!
//! The step is the one a dispatch would carry. The world holds just its port, with
//! the payload where the task expects it: on the equipment for a pick, on the robot
//! for a drop. With one robot and no world geometry, the robot faces its port from
//! the start.

use std::sync::Arc;
use std::time::Duration;

use probe_device::PioCapability;
use probe_device_pio_virtual::VirtualPio;
use probe_device_pio_virtual::world::{EquipmentWorld, Facing, PortSpec};
use probe_fleet_interface::equipment::{DockTolerance, EquipmentStep, TransferDirection};
use probe_handshake::Scenario;
use probe_robot::RobotRunState;
use probe_runtime::RobotProcess;
use probe_runtime::control_thread::ControlCommand;
use probe_runtime::device_task::{DeviceTaskConfig, ReconnectConfig};
use probe_runtime::pio_binding::PioHandle;

use crate::factory::TransferPeer;
use crate::port_work::{self, Robot};

/// Reads of contact the virtual PIO module needs before a radio peer is heard.
const PAIRING_READS: u32 = 2;
/// How long the robot may take to start up before the demo gives up.
const START_UP: Duration = Duration::from_secs(30);

/// One handshake set up on a robot process. See the module documentation.
pub struct PortDemo {
    step: EquipmentStep,
    pio: PioHandle,
    facing: Facing,
}

impl PortDemo {
    /// Builds the world for `step_json`, an [`EquipmentStep`], with its port
    /// behaving as `equipment` says, and fits `process` with a virtual PIO module
    /// that reaches it.
    ///
    /// # Errors
    /// Why the step, the scenario or the port cannot be used, or the process refused
    /// the PIO module.
    pub fn set_up(
        process: &mut RobotProcess,
        step_json: &str,
        equipment: &str,
    ) -> Result<Self, String> {
        let step: EquipmentStep =
            serde_json::from_str(step_json).map_err(|e| format!("the step: {e}"))?;
        let scenario: Scenario = equipment.parse()?;
        let protocol = step
            .protocol
            .clone()
            .ok_or("the step runs no handshake: it carries no protocol")?;
        let world = Arc::new(
            EquipmentWorld::new([PortSpec {
                id: step.port.clone(),
                protocol,
                comm_id: step.comm_id.clone(),
                material: step.direction == TransferDirection::Receive,
            }])
            .map_err(|e| e.to_string())?,
        );
        world.set_scenario(&step.port, scenario);
        let robot = world.robot();
        let facing = robot.facing();
        if !facing.face(Some(&step.port)) {
            return Err(format!("the world has no port {:?}", step.port));
        }
        let pio = process
            .attach_pio(
                VirtualPio::new(
                    "pio",
                    PioCapability::IR | PioCapability::RF,
                    PAIRING_READS,
                    robot,
                ),
                DeviceTaskConfig {
                    device_id: "pio".into(),
                    cycle_interval_ms: 20,
                    reconnect: ReconnectConfig::default(),
                    auto_connect: true,
                },
            )
            .map_err(|e| e.to_string())?;
        Ok(Self { step, pio, facing })
    }

    /// Where the robot's virtual conveyor moves its payload: the port it faces.
    #[must_use]
    pub fn transfer_peer(&self) -> TransferPeer {
        let facing = self.facing.clone();
        Box::new(move || facing.material())
    }

    /// Starts the robot up, runs the handshake to its end and returns how it ended,
    /// in one line.
    ///
    /// # Errors
    /// The robot did not start up, or the step cannot run.
    pub async fn run(
        mut self,
        process: &RobotProcess,
        model_tolerance: Option<DockTolerance>,
    ) -> Result<String, String> {
        process
            .send_command(ControlCommand::Initialize)
            .await
            .map_err(|e| e.to_string())?;
        let mut duty = process.async_handle.duty_rx.clone();
        tokio::time::timeout(START_UP, duty.wait_for(|d| d.run == RobotRunState::Idle))
            .await
            .map_err(|_| format!("the robot did not start up in {}s", START_UP.as_secs()))?
            .map_err(|e| e.to_string())?;
        let robot = Robot {
            control: &process.async_handle,
            pio: &mut self.pio,
            transfer: process.attachment_handles().first(),
        };
        let ended = port_work::run(robot, &self.step, model_tolerance).await?;
        let loaded = process
            .attachment_handles()
            .first()
            .map(|t| t.snapshot().loaded);
        let pose = process.async_handle.motion_rx.borrow().pose;
        let at = format!(
            "loaded={loaded:?} pose=({:.2}, {:.2}, {:.2})",
            pose.x, pose.y, pose.theta
        );
        Ok(match ended {
            None => format!("no handshake at the port; {at}"),
            Some(Ok(())) => format!("done; {at}"),
            Some(Err(failure)) => format!(
                "failed phase={:?} stage={} cause={:?} payload={:?} retries_used={}; {at}",
                failure.phase, failure.stage, failure.cause, failure.payload, failure.retries_used
            ),
        })
    }
}

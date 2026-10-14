//! `robot-serve --port-demo`: the robot runs one equipment handshake against
//! simulated equipment, start to end, and says how it ended.
//!
//! The step is the one a dispatch would carry, and the robot works at it as a
//! simulated robot in serve mode does ([`SimulatedEquipment`]): with one robot and
//! no world geometry, it faces its port from the start.

use std::time::Duration;

use probe_device::PioCapability;
use probe_device_pio_virtual::VirtualPio;
use probe_fleet_interface::equipment::EquipmentStep;
use probe_handshake::Scenario;
use probe_robot::RobotRunState;
use probe_runtime::RobotProcess;
use probe_runtime::control_thread::ControlCommand;
use probe_runtime::device_task::{DeviceTaskConfig, ReconnectConfig};
use probe_runtime::pio_binding::PioHandle;

use crate::factory::TransferPeer;
use crate::port_work::{self, DockingModel, Robot};
use crate::sim_equipment::SimulatedEquipment;

/// Reads of contact the virtual PIO module needs before a radio peer is heard.
const PAIRING_READS: u32 = 2;
/// How long the robot may take to start up before the demo gives up.
const START_UP: Duration = Duration::from_secs(30);

/// One handshake set up on a robot process. See the module documentation.
pub struct PortDemo {
    step: EquipmentStep,
    pio: PioHandle,
    equipment: SimulatedEquipment,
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
        let equipment = SimulatedEquipment::new(scenario);
        equipment.set_up(&step)?;
        let pio = process
            .attach_pio(
                VirtualPio::new(
                    "pio",
                    PioCapability::IR | PioCapability::RF,
                    PAIRING_READS,
                    equipment.responder(),
                ),
                DeviceTaskConfig {
                    device_id: "pio".into(),
                    cycle_interval_ms: 20,
                    reconnect: ReconnectConfig::default(),
                    auto_connect: true,
                },
            )
            .map_err(|e| e.to_string())?;
        Ok(Self {
            step,
            pio,
            equipment,
        })
    }

    /// Where the robot's virtual conveyor moves its payload: the port it faces.
    #[must_use]
    pub fn transfer_peer(&self) -> TransferPeer {
        self.equipment.transfer_peer()
    }

    /// Starts the robot up, runs the handshake to its end and returns how it ended,
    /// in one line.
    ///
    /// # Errors
    /// The robot did not start up, or the step cannot run.
    pub async fn run(
        mut self,
        process: &RobotProcess,
        model: &DockingModel,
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
        let transfer = process
            .attachment_handles()
            .first()
            .map(probe_runtime::AttachmentRuntimeHandle::ends);
        let robot = Robot::of(&process.async_handle, &mut self.pio, transfer.as_ref());
        let ended =
            port_work::run(robot, &self.step, &port_work::Place::Legacy(None), model).await?;
        let loaded = process
            .attachment_handles()
            .first()
            .map(|t| t.snapshot().loaded);
        let pose = process.async_handle.motion_rx.borrow().pose;
        let at = format!(
            "loaded={loaded:?} pose=({:.2}, {:.2}, {:.2})",
            pose.x, pose.y, pose.theta
        );
        Ok(match ended.map(|e| e.result) {
            None => format!("no handshake at the port; {at}"),
            Some(Ok(())) => format!("done; {at}"),
            Some(Err(failure)) => format!(
                "failed phase={:?} stage={} cause={:?} payload={:?} retries_used={}; {at}",
                failure.phase, failure.stage, failure.cause, failure.payload, failure.retries_used
            ),
        })
    }
}

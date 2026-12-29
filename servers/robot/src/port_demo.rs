//! `robot-serve --port-demo`: the robot runs one equipment handshake against
//! simulated equipment, start to end, and says how it ended.
//!
//! The step is the one a dispatch would carry, and the robot works at it as a
//! simulated robot in serve mode does ([`SimulatedEquipment`]): with one robot and
//! no world to draw a dock in, the dock lies straight out from its transfer side
//! (`demo_dock`).

use std::time::Duration;

use probe_device::PioCapability;
use probe_device_pio_virtual::VirtualPio;
use probe_fleet_interface::equipment::EquipmentStep;
use probe_handshake::Scenario;
use probe_robot::RobotRunState;
use probe_robot::types::{Attitude, Leg, Pose, Waypoint};
use probe_runtime::RobotProcess;
use probe_runtime::control_thread::ControlCommand;
use probe_runtime::device_task::{DeviceTaskConfig, ReconnectConfig};
use probe_runtime::pio_binding::PioHandle;

use crate::factory::TransferPeer;
use crate::layout_store::Dock;
use crate::port_work::{self, DockingModel, Robot};
use crate::sim_equipment::SimulatedEquipment;

/// Reads of contact the virtual PIO module needs before a radio peer is heard.
const PAIRING_READS: u32 = 2;
/// How long the robot may take to start up before the demo gives up.
const START_UP: Duration = Duration::from_secs(30);
/// How far the demo's contact node lies from where the robot starts, in m.
const DOCK_DEPTH_M: f64 = 1.0;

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
    /// in one line: the robot's load sensor, the port's material, the lift's height
    /// and where the robot stands. `senses_load` says the transfer device has a load
    /// sensor.
    ///
    /// # Errors
    /// The robot did not start up, or the step cannot run.
    pub async fn run(
        mut self,
        process: &RobotProcess,
        model: &DockingModel,
        senses_load: bool,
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
        let at = process.async_handle.motion_rx.borrow().pose;
        let mut robot = Robot::of(
            &process.async_handle,
            Some(&mut self.pio),
            transfer.as_ref(),
        );
        robot.senses_load = senses_load;
        let dock = demo_dock(at, model);
        let ended = port_work::run(robot, &self.step, &dock, model).await?;
        let snapshot = process
            .attachment_handles()
            .first()
            .map(probe_runtime::AttachmentRuntimeHandle::snapshot);
        let loaded =
            probe_robot::Load::sensed(senses_load, snapshot.and_then(|s| s.loaded)).reported();
        let lift_mm = snapshot.and_then(|s| s.lift_height_mm);
        let port_loaded = (self.equipment.transfer_peer().port)()
            .map(|side| side.material.load(std::sync::atomic::Ordering::Acquire));
        let pose = process.async_handle.motion_rx.borrow().pose;
        let at = format!(
            "loaded={loaded:?} port_loaded={port_loaded:?} lift_mm={lift_mm:?} pose=({:.2}, {:.2}, {:.2})",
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

/// The dock the demo works at, for a robot standing at `at`: entered from where it
/// stands, straight out from its first transfer side, and left the same way back,
/// so the robot neither turns nor needs a layout.
fn demo_dock(at: Pose, model: &DockingModel) -> Dock {
    let side = model.sides.first().map_or(0.0, |side| side.angle_rad);
    let inward = at.theta + side;
    let leg = |offset, turn_at_start| Leg {
        attitude: Attitude::Tangent { offset },
        turn_at_start,
        precise: true,
        speed_limit: None,
    };
    Dock {
        entry: (at.x, at.y),
        into: Waypoint::new(
            at.x + DOCK_DEPTH_M * inward.cos(),
            at.y + DOCK_DEPTH_M * inward.sin(),
        )
        .with_leg(leg(-side, true)),
        out: Waypoint::new(at.x, at.y).with_leg(leg(-side - std::f64::consts::PI, false)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The robot keeps its heading in and out of the demo's dock and faces into it
    /// with its transfer side, whichever side that is.
    #[test]
    fn the_demo_dock_is_driven_without_a_turn_through_the_transfer_side() {
        let at = Pose {
            x: 1.0,
            y: 2.0,
            theta: 0.5,
        };
        let front = DockingModel::default();
        assert!(
            front
                .judge(&demo_dock(at, &front), false)
                .is_ok_and(|heading| (heading - at.theta).abs() < 1e-9)
        );
        let rear = DockingModel {
            sides: vec![probe_robot::types::TransferSide {
                angle_rad: std::f64::consts::PI,
            }],
            ..DockingModel::default()
        };
        assert!(
            rear.judge(&demo_dock(at, &rear), false)
                .is_ok_and(|heading| {
                    probe_math::angle::delta_theta(heading, at.theta).abs() < 1e-9
                })
        );
    }
}

//! The MQTT stand-in robot's work at an equipment port: the robot's own handshake
//! executor, run against a simulated world.
//!
//! The stand-in moves nothing, so the world around the executor is made up here,
//! one cycle at a time. A docking or undocking drive takes [`DRIVE_CYCLES`] and
//! lands within tolerance. The transfer device moves the payload in
//! [`TRANSFER_CYCLES`], and the payload leaves one side and reaches the other
//! halfway. [`SimEquipment`] answers the plan the way equipment keeping the
//! protocol does, or the way its [`Scenario`] says, and on a bidirectional
//! protocol it picks the branch going the task's way. The payload starts where the
//! task says: on the equipment for a pick, on the robot for a drop.
//!
//! Time is counted in cycles rather than read from a clock, so a slow host
//! stretches a handshake but never times one out. A Fleet pause holds the drive
//! and the transfer device; the handshake's own clock runs on, as it does on a
//! real robot. See ADR-085.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use probe_device::{PioLink, PioSample};
use probe_fleet_interface::equipment::{EquipmentStep, TransferDirection};
use probe_handshake::dispatch;
use probe_handshake::{
    Event, Executor, Inputs, Progress, Report, Scenario, SimEquipment, TransferCommand,
};
use probe_world::protocol::PinnedProtocol;

use crate::pb;

/// How often the executor runs, in ms.
pub(crate) const CYCLE_MS: u64 = 20;
/// Cycles a docking or undocking drive takes.
const DRIVE_CYCLES: u32 = 10;
/// Cycles the transfer device takes to move the payload.
const TRANSFER_CYCLES: u32 = 10;

/// How a cycle left the handshake.
pub(crate) enum Outcome {
    Running,
    Done,
    Failed(pb::HandshakeFailure),
}

/// One handshake in progress, with the simulated world it runs against.
pub(crate) struct PortWork {
    protocol: PinnedProtocol,
    executor: Executor,
    equipment: SimEquipment,
    /// The payload is on the equipment; shared with [`SimEquipment`].
    on_equipment: Arc<AtomicBool>,
    /// The robot's own load sensor.
    loaded: bool,
    now_ms: u64,
    lines: u8,
    /// Order id and cycles left.
    drive: Option<(u32, u32)>,
    drive_report: Option<Report>,
    transfer: Option<(u32, u32)>,
    transfer_report: Option<Report>,
    events: Vec<Event>,
}

impl PortWork {
    /// The handshake `step` asks for, or `None` when the robot runs none at the
    /// port.
    ///
    /// # Errors
    /// Why the protocol cannot run, for the robot to refuse the dispatch with.
    pub(crate) fn start(step: &EquipmentStep, scenario: Scenario) -> Result<Option<Self>, String> {
        if step.direction.is_none() && step.protocol.is_some() {
            // It has no charge contactor to close.
            return Err("equipment.protocol: this simulated robot does not charge".to_owned());
        }
        let plan = match dispatch::plan_for(step) {
            Ok(Some(plan)) => plan,
            Ok(None) => return Ok(None),
            Err(e) => return Err(format!("equipment.protocol: {e}")),
        };
        let Some(protocol) = step.protocol.clone() else {
            return Ok(None);
        };
        let receive = step.direction == Some(TransferDirection::Receive);
        let on_equipment = Arc::new(AtomicBool::new(receive));
        let mut equipment =
            SimEquipment::new(&plan, Arc::clone(&on_equipment)).with_scenario(scenario);
        if let Some(ours) = plan.branches.iter().position(|b| !b.opposite) {
            equipment = equipment.with_branch(ours);
        }
        let executor = Executor::new(plan, 0).map_err(|e| format!("equipment.protocol: {e}"))?;
        Ok(Some(Self {
            protocol,
            executor,
            equipment,
            on_equipment,
            loaded: !receive,
            now_ms: 0,
            lines: 0,
            drive: None,
            drive_report: None,
            transfer: None,
            transfer_report: None,
            events: Vec::new(),
        }))
    }

    /// The robot's own load sensor.
    pub(crate) const fn loaded(&self) -> bool {
        self.loaded
    }

    /// Runs one cycle: the equipment answers the robot's lines, the executor steps,
    /// and the drive and the transfer device move on unless `paused`.
    pub(crate) fn cycle(&mut self, paused: bool) -> Outcome {
        let pio = match self.equipment.respond(self.lines) {
            Some(bits) => PioSample {
                inputs: bits,
                link: PioLink::Connected,
            },
            None => PioSample {
                inputs: 0,
                link: PioLink::Connecting,
            },
        };
        let inputs = Inputs {
            now_ms: self.now_ms,
            pio: Some(pio),
            // The equipment answers the very lines in force.
            pio_current: true,
            // The equipment is read once a cycle.
            pio_read: self.now_ms / CYCLE_MS,
            own_load: Some(self.loaded),
            drive: self.drive_report,
            transfer: self.transfer_report,
            device_at_goal: true,
            docked: true,
            full_stop: false,
            mode: probe_handshake::Mode::Automatic,
            charge_contactor: None,
        };
        let out = self.executor.step(&inputs, &mut self.events);
        self.lines = if out.peer.is_some() { out.lines } else { 0 };
        if let Some(order) = out.drive
            && self.drive_report.is_none_or(|r| r.id != order.id)
        {
            self.drive = Some((order.id, DRIVE_CYCLES));
            self.drive_report = Some(Report {
                id: order.id,
                progress: Progress::Running,
            });
        }
        if let Some(order) = out.transfer
            && self.transfer_report.is_none_or(|r| r.id != order.id)
        {
            let running = order.kind == TransferCommand::Run;
            self.transfer = running.then_some((order.id, TRANSFER_CYCLES));
            self.transfer_report = Some(Report {
                id: order.id,
                progress: if running {
                    Progress::Running
                } else {
                    Progress::Done
                },
            });
        }
        if !paused {
            self.advance();
        }
        self.now_ms += CYCLE_MS;

        match self.events.iter().find_map(|e| match e {
            Event::Finished(result) => Some(*result),
            _ => None,
        }) {
            None => Outcome::Running,
            Some(Ok(())) => Outcome::Done,
            Some(Err(failure)) => Outcome::Failed(crate::handshake_to_pb(&dispatch::report(
                &failure,
                &self.protocol,
            ))),
        }
    }

    /// Moves the drive and the transfer device on by a cycle.
    fn advance(&mut self) {
        if let Some((id, left)) = self.drive {
            self.drive = left.checked_sub(1).map(|left| (id, left));
            if left == 0 {
                self.drive_report = Some(Report {
                    id,
                    progress: Progress::Done,
                });
            }
        }
        if let Some((id, left)) = self.transfer {
            if left == TRANSFER_CYCLES / 2 {
                let on = self.on_equipment.load(Ordering::Acquire);
                self.on_equipment.store(!on, Ordering::Release);
                self.loaded = !self.loaded;
            }
            self.transfer = left.checked_sub(1).map(|left| (id, left));
            if left == 0 {
                self.transfer_report = Some(Report {
                    id,
                    progress: Progress::Done,
                });
            }
        }
    }
}

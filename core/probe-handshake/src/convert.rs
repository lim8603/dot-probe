//! Turns a pinned protocol into a [`Plan`], once, when a task starts.
//!
//! A protocol body names its signals; a plan holds bit masks. The masks encode the
//! contract's matching rule (see [`probe_world::protocol::Stage`]): the signals a
//! stage expects are on, the request and level-held signals it does not list are
//! off, a state-mirror signal counts only where the stage names it, and the pause
//! and error signals are left to their roles.
//!
//! The body arrives resolved, with the port's timeout overrides and pause limit
//! already written in by whoever dispatched the task, so nothing here looks at the
//! port's own settings.
//!
//! # Which way a branch goes
//!
//! A bidirectional protocol's branches each move the payload one way, and the body
//! does not say which. The equipment's material signal does: before the transfer it
//! is on when the equipment hands the payload over and off when it takes one, so the
//! first stage of a branch that names it, up to the branch's transfer, tells the
//! way. The signal is found by its role, so a site that renames it changes nothing.
//! A branch going the other way than the task stays in the plan marked
//! [`Branch::opposite`]: the equipment picking it fails the handshake at once rather
//! than leaving the robot to wait out the step. See ADR-085.

use probe_device::pio::PioAddressError;
use probe_device::{PioAddress, PioPeer};
use probe_world::protocol::{PinnedProtocol, Signal, SignalRole, Stage, StageAction, TakenOver};

use crate::executor::PAUSE_LIMIT_MS;
use crate::plan::{Branch, Direction, Plan, PlanError, Roles, Step, StepAction};

/// Why a protocol could not be turned into a plan.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ConvertError {
    /// The protocol names a PIO medium the robot does not know.
    #[error("unknown PIO medium {0:?}")]
    UnknownMedium(String),
    /// A protocol over no medium names signals that nothing could carry: its steps
    /// would wait for them forever.
    #[error("a protocol over no medium names signals")]
    SignalsWithoutMedium,
    /// A radio port without a usable address.
    #[error("the port's PIO address: {0}")]
    Address(#[from] PioAddressError),
    /// A stage or branch names a signal the signal map does not define.
    #[error("signal {0:?} is not in the protocol's signal map")]
    UnknownSignal(String),
    /// A signal sits past the eighth bit of its byte.
    #[error("signal {name:?} sits on bit {bit}, past its byte")]
    BitOutOfRange {
        /// The signal's name.
        name: String,
        /// Its bit.
        bit: u8,
    },
    /// A branch names the equipment's material nowhere up to its transfer.
    #[error(
        "branch {0:?} does not say whether the equipment holds the material before its transfer"
    )]
    BranchDirectionUnknown(String),
    /// The plan built is refused.
    #[error(transparent)]
    Plan(#[from] PlanError),
    /// The work moves no payload and its protocol neither charges nor passes a door.
    #[error("the step moves no payload, and its protocol neither charges nor passes a door")]
    NoTransfer,
    /// A door's protocol does not pass a door: it would never drive the robot
    /// through.
    #[error("the door's protocol passes no door")]
    NotADoor,
    /// A door's protocol came as the work at a port: it runs on the route, at the
    /// door, and never at a dock.
    #[error("the port's protocol passes a door, which runs on the route and not at a port")]
    DoorAtPort,
}

/// One direction's signal map.
struct Side<'a>(&'a [Signal]);

impl Side<'_> {
    fn mask(signal: &Signal) -> Result<u8, ConvertError> {
        1u8.checked_shl(u32::from(signal.bit))
            .ok_or_else(|| ConvertError::BitOutOfRange {
                name: signal.name.clone(),
                bit: signal.bit,
            })
    }

    fn bits(&self, names: &[String]) -> Result<u8, ConvertError> {
        names.iter().try_fold(0, |bits, name| {
            let signal = self
                .0
                .iter()
                .find(|s| s.name == *name)
                .ok_or_else(|| ConvertError::UnknownSignal(name.clone()))?;
            Ok(bits | Self::mask(signal)?)
        })
    }

    fn role(&self, role: SignalRole) -> Result<u8, ConvertError> {
        self.0
            .iter()
            .filter(|s| s.role == Some(role))
            .try_fold(0, |bits, s| Ok(bits | Self::mask(s)?))
    }

    /// The signals that are off wherever a stage does not list them.
    fn off_unless_listed(&self) -> Result<u8, ConvertError> {
        self.behaving(&["REQ", "LEVEL_HOLD"])
    }

    /// The signals of any of `behaviors`.
    fn behaving(&self, behaviors: &[&str]) -> Result<u8, ConvertError> {
        self.0
            .iter()
            .filter(|s| behaviors.contains(&s.behavior.as_str()))
            .try_fold(0, |bits, s| Ok(bits | Self::mask(s)?))
    }
}

struct Builder<'a> {
    equipment: Side<'a>,
    robot: Side<'a>,
    off_unless_listed: u8,
    material: u8,
}

impl Builder<'_> {
    fn step(&self, stage: &Stage) -> Result<Step, ConvertError> {
        let must_on = self.equipment.bits(&stage.expect)?;
        Ok(Step {
            must_on,
            must_off: (self.off_unless_listed & !must_on)
                | self.equipment.bits(&stage.expect_off)?,
            outputs: self.robot.bits(&stage.output)?,
            timeout_ms: u64::from(stage.timeout_s) * 1000,
            action: stage.action.map(|action| match action {
                StageAction::Dock => StepAction::Dock,
                StageAction::Transfer => StepAction::Transfer,
                StageAction::TransferDone => StepAction::TransferDone,
                StageAction::ChargeConnect => StepAction::ChargeConnect,
                StageAction::ChargeDisconnect => StepAction::ChargeDisconnect,
                StageAction::Undock => StepAction::Undock,
                StageAction::Pass => StepAction::Pass,
            }),
        })
    }

    fn steps(&self, stages: &[Stage]) -> Result<Vec<Step>, ConvertError> {
        stages.iter().map(|s| self.step(s)).collect()
    }

    /// Which way the payload moves along `stages`, read from where they first name
    /// the equipment's material before it moves.
    fn direction(&self, stages: &[Stage]) -> Result<Option<Direction>, ConvertError> {
        if self.material == 0 {
            return Ok(None);
        }
        for stage in stages {
            if self.equipment.bits(&stage.expect)? & self.material != 0 {
                return Ok(Some(Direction::Receive));
            }
            if self.equipment.bits(&stage.expect_off)? & self.material != 0 {
                return Ok(Some(Direction::Deliver));
            }
            if stage.action == Some(StageAction::Transfer) {
                break;
            }
        }
        Ok(None)
    }
}

impl Plan {
    /// The plan for running `protocol` at a port, moving the payload `direction`, or
    /// charging or passing a door when the work moves none.
    ///
    /// `comm_id` is the port's radio address; an infrared protocol and one over no
    /// medium (`NONE`, equipment that trades no signals) ignore it.
    /// `retries` is how many times a failure before the transfer starts over.
    ///
    /// # Errors
    /// [`ConvertError`] when the medium is unknown, a protocol over no medium names
    /// signals, a radio port has no usable address, the body names a signal its map lacks, a branch's direction cannot
    /// be read, work that moves no payload meets a protocol that neither charges
    /// nor passes a door,
    /// or the plan built is refused.
    pub fn from_protocol(
        protocol: &PinnedProtocol,
        comm_id: Option<&str>,
        direction: Option<Direction>,
        retries: u8,
    ) -> Result<Self, ConvertError> {
        let body = &protocol.body;
        let peer = match protocol.medium.as_str() {
            "IR" => Some(PioPeer::ir()),
            "RF" => Some(PioPeer::rf(PioAddress::new(
                comm_id.unwrap_or_default().as_bytes(),
            )?)?),
            "NONE" => {
                if !(body.signals.equipment_to_robot.is_empty()
                    && body.signals.robot_to_equipment.is_empty())
                {
                    return Err(ConvertError::SignalsWithoutMedium);
                }
                None
            }
            other => return Err(ConvertError::UnknownMedium(other.to_owned())),
        };
        let equipment = Side(&body.signals.equipment_to_robot);
        let robot = Side(&body.signals.robot_to_equipment);
        let roles = Roles {
            material: equipment.role(SignalRole::Material)?,
            pause: equipment.role(SignalRole::Pause)?,
            error: equipment.role(SignalRole::Error)?,
            robot_error: robot.role(SignalRole::Error)?,
            charging: equipment.role(SignalRole::Charging)?,
            robot_mirror: robot.behaving(&["STATE_MIRROR"])?,
            door_open: equipment.role(SignalRole::DoorOpen)?,
            door_closed: equipment.role(SignalRole::DoorClosed)?,
        };
        let builder = Builder {
            off_unless_listed: equipment.off_unless_listed()?,
            material: roles.material,
            equipment,
            robot,
        };
        let branches = body
            .branches
            .iter()
            .map(|branch| {
                let going = builder
                    .direction(&branch.stages)?
                    .ok_or_else(|| ConvertError::BranchDirectionUnknown(branch.key.clone()))?;
                Ok(Branch {
                    when: builder.equipment.bits(&branch.when)?,
                    steps: builder.steps(&branch.stages)?,
                    opposite: Some(going) != direction,
                })
            })
            .collect::<Result<Vec<_>, ConvertError>>()?;
        let moves_nothing = body.stages.iter().any(|s| {
            matches!(
                s.action,
                Some(StageAction::ChargeConnect | StageAction::Pass)
            )
        });
        if direction.is_none() && !moves_nothing {
            return Err(ConvertError::NoTransfer);
        }
        let mut plan = Self {
            peer,
            active_low: protocol.active_low,
            direction,
            roles,
            steps: builder.steps(&body.stages)?,
            branches,
            retries,
            pause_limit_ms: body
                .pause_limit_s
                .map_or(PAUSE_LIMIT_MS, |s| u64::from(s) * 1_000),
            waits_for_people: body.taken_over == TakenOver::Wait && peer.is_some(),
        };
        plan.hold_close_request();
        plan.check()?;
        Ok(plan)
    }
}

//! `AttachmentRuntime` — Direct-Control attachment sub-runtime.
//!
//! The first concrete instance of the [`ControlRuntime<P>`](crate::control_runtime)
//! skeleton ([`ProfileFamily::Attachment`]). A Direct-Control attachment
//! (e.g. a hydraulic lift / fork driven by a proportional valve) is, per
//! ADR-006 §1.3, "a mini robot runtime": it needs its own state machine,
//! command handling, and safety interlock, distinct from the mobile base's
//! control loop. This module supplies that.
//!
//! # Pieces
//!
//! - [`AttachmentProfile`] — the [`ControlProfile`] for an attachment model.
//! - [`DirectActuator`] — the **device-binding seam**: maps the generic
//!   [`AttachmentAction`] vocabulary onto a concrete attachment Port. One
//!   adapter per category; [`LiftActuator`] is the reference implementation and
//!   [`ConveyorActuator`] drives a load / unload conveyor.
//! - [`AttachmentRuntime`] — owns the actuator + a
//!   [`ControlRuntime<AttachmentProfile>`], handles commands under a
//!   [`TeleopInterlock`], and tracks lifecycle.
//! - [`spawn`] — runs the runtime as a **tokio task**, so the dedicated RT
//!   threads stay Safety / Control / Joystick (ADR-006 §2).
//!
//! # Interlock binding
//!
//! Per-action interlock is consulted via [`TeleopInterlock::action_permitted`].
//! The spawned task uses only the interlock supplied at [`spawn`] time; it does
//! not consult its own [`DirectActuator::snapshot`]. That snapshot is exposed
//! for building the whole-robot
//! [`AttachmentSnapshot`], since a
//! rule such as "lift blocked while gripper gripped" needs *another*
//! attachment's state.

#![expect(
    clippy::disallowed_types,
    reason = "the attachment sequence runs on tokio (ADR-006 §2); its bus I/O moves to the real-time path in P7"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::Duration;

use crossbeam_channel as cbc;
use probe_attachment::{
    AttachmentError, AttachmentState, AttachmentType, ConveyorMotion, ConveyorPort, LiftMotion,
    LiftPort,
};
use probe_device::{DeviceInfo, SensorStatus};
use probe_profile::{ControlProfile, ProfileFamily};

use crate::control_runtime::{ControlRuntime, RuntimeMode};
use crate::control_thread::DutySample;
use crate::error::RuntimeError;
use crate::teleop::{AttachmentAction, TeleopInterlock};
use crate::teleop_interlock::AttachmentSnapshot;
use crate::thread::{Heartbeat, SharedHealth, ShutdownSignal, TickTimer};
use crate::write_turn::WriteTurn;

// ── AttachmentProfile ────────────────────────────────────────────────────

/// [`ControlProfile`] for a Direct-Control attachment model.
///
/// Carries the attachment category so the runtime and fleet telemetry can
/// report what is mounted, and a model name for diagnostics / config match.
#[derive(Debug, Clone)]
pub struct AttachmentProfile {
    name: String,
    attachment_type: AttachmentType,
}

impl AttachmentProfile {
    /// New profile for `attachment_type` identified by `name`.
    #[must_use]
    pub fn new(name: impl Into<String>, attachment_type: AttachmentType) -> Self {
        Self {
            name: name.into(),
            attachment_type,
        }
    }

    /// The mounted attachment category.
    #[must_use]
    pub fn attachment_type(&self) -> AttachmentType {
        self.attachment_type
    }
}

impl ControlProfile for AttachmentProfile {
    fn name(&self) -> &str {
        &self.name
    }
    fn family(&self) -> ProfileFamily {
        ProfileFamily::Attachment
    }
}

// ── DirectActuator ───────────────────────────────────────────────────────

/// Bridges the generic [`AttachmentAction`] vocabulary onto a concrete
/// attachment Port — the device-binding half of the control skeleton.
///
/// Each attachment category (lift, conveyor, gripper) implements this to map
/// the teleop / autonomy action vocabulary onto its Port methods, and to
/// expose its interlock-relevant [`snapshot`](DirectActuator::snapshot). The
/// runtime owns a `Box<dyn DirectActuator>` and stays category-agnostic.
///
/// `Send` is required so the runtime can run on a tokio task.
pub trait DirectActuator: Send {
    /// The attachment category this actuator drives.
    fn attachment_type(&self) -> AttachmentType;

    /// The attachment's coarse lifecycle state.
    fn state(&self) -> AttachmentState;

    /// Applies a teleop / autonomy action to the underlying Port.
    ///
    /// # Errors
    /// Returns [`AttachmentError::Unsupported`] if the action is not
    /// meaningful for this category, or a Port error otherwise.
    fn apply(&mut self, action: &AttachmentAction) -> Result<(), AttachmentError>;

    /// Stops any motion and brings the attachment to a safe resting state.
    ///
    /// # Errors
    /// Returns [`AttachmentError`] if the attachment cannot be made safe.
    fn cancel(&mut self) -> Result<(), AttachmentError>;

    /// The interlock-relevant safety snapshot of this attachment.
    ///
    /// Defaults to an all-`false` snapshot for categories that contribute no
    /// interlock signal.
    fn snapshot(&self) -> AttachmentSnapshot {
        AttachmentSnapshot::default()
    }
}

// ── LiftActuator (reference adapter) ─────────────────────────────────────

/// Reference [`DirectActuator`] adapter over any [`LiftPort`].
///
/// The hydraulic lift / fork is the canonical Direct-Control attachment
/// (ADR-006 §1.3). Conveyor / gripper adapters follow the same shape.
pub struct LiftActuator<L: LiftPort + Send> {
    lift: L,
}

impl<L: LiftPort + Send> LiftActuator<L> {
    /// Wraps `lift` as a Direct actuator.
    pub fn new(lift: L) -> Self {
        Self { lift }
    }

    /// Borrows the underlying lift Port (e.g. for height queries).
    pub fn lift(&self) -> &L {
        &self.lift
    }
}

impl<L: LiftPort + Send> DirectActuator for LiftActuator<L> {
    fn attachment_type(&self) -> AttachmentType {
        AttachmentType::Lift
    }

    fn state(&self) -> AttachmentState {
        self.lift.state()
    }

    fn apply(&mut self, action: &AttachmentAction) -> Result<(), AttachmentError> {
        match action {
            AttachmentAction::LiftUp => self.lift.set_motion(LiftMotion::Up),
            AttachmentAction::LiftDown => self.lift.set_motion(LiftMotion::Down),
            AttachmentAction::LiftTo { height_mm } => {
                self.lift.set_target(f64::from(*height_mm) / 1000.0)
            }
            _ => Err(AttachmentError::Unsupported),
        }
    }

    fn cancel(&mut self) -> Result<(), AttachmentError> {
        self.lift.cancel()
    }

    fn snapshot(&self) -> AttachmentSnapshot {
        AttachmentSnapshot {
            lift_up_complete: self.lift.is_up_complete(),
            lift_down_complete: self.lift.is_down_complete(),
            loaded: load_of(&self.lift, self.lift.is_loaded()),
            lift_height_mm: self.lift.height().and_then(height_mm),
            ..AttachmentSnapshot::default()
        }
    }
}

/// What `device`'s load sensor reads, `reading`, while its data is fresh; `None`
/// once it is stale or the device reports a fault, which would otherwise read as
/// whatever the driver last left there, empty included.
fn load_of(device: &impl DeviceInfo, reading: bool) -> Option<bool> {
    (device.health().status == SensorStatus::Ok).then_some(reading)
}

/// `height_m` in whole mm, `None` when it is no finite height an `i32` holds.
#[expect(
    clippy::cast_possible_truncation,
    reason = "range-checked against i32 just before"
)]
fn height_mm(height_m: f64) -> Option<i32> {
    let mm = (height_m * 1000.0).round();
    (mm.is_finite() && mm >= f64::from(i32::MIN) && mm <= f64::from(i32::MAX)).then_some(mm as i32)
}

// ── ConveyorActuator ─────────────────────────────────────────────────────

/// [`DirectActuator`] adapter over any [`ConveyorPort`].
///
/// A run forward loads and a run in reverse unloads; the conveyor stops itself once
/// its load sensor reads what the run is for, so the runtime only starts it and,
/// when told to, stops it.
pub struct ConveyorActuator<C: ConveyorPort + Send> {
    conveyor: C,
}

impl<C: ConveyorPort + Send> ConveyorActuator<C> {
    /// Wraps `conveyor` as a Direct actuator.
    pub fn new(conveyor: C) -> Self {
        Self { conveyor }
    }
}

impl<C: ConveyorPort + Send> DirectActuator for ConveyorActuator<C> {
    fn attachment_type(&self) -> AttachmentType {
        AttachmentType::Conveyor
    }

    fn state(&self) -> AttachmentState {
        self.conveyor.state()
    }

    fn apply(&mut self, action: &AttachmentAction) -> Result<(), AttachmentError> {
        match action {
            AttachmentAction::ConveyorForward => self.conveyor.set_motion(ConveyorMotion::Forward),
            AttachmentAction::ConveyorReverse => self.conveyor.set_motion(ConveyorMotion::Reverse),
            _ => Err(AttachmentError::Unsupported),
        }
    }

    fn cancel(&mut self) -> Result<(), AttachmentError> {
        self.conveyor.cancel()
    }

    fn snapshot(&self) -> AttachmentSnapshot {
        AttachmentSnapshot {
            loaded: load_of(&self.conveyor, self.conveyor.is_loaded()),
            ..AttachmentSnapshot::default()
        }
    }
}

// ── AttachmentCommand ────────────────────────────────────────────────────

/// A command into an [`AttachmentRuntime`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentCommand {
    /// Apply an attachment action (subject to the interlock).
    Action(AttachmentAction),
    /// Stop motion and return to a safe rest (does not fault the runtime).
    Cancel,
    /// Emergency-stop the attachment — latches until [`Clear`](Self::Clear).
    EmergencyStop,
    /// Clear a fault / emergency state back to idle. A spawned runtime refuses it while
    /// the robot's stop holds the attachment; the robot's release clears that one.
    Clear,
}

// ── AttachmentRuntime ────────────────────────────────────────────────────

/// Direct-Control attachment sub-runtime: a [`ControlRuntime<AttachmentProfile>`]
/// state machine bound to a [`DirectActuator`].
///
/// Pure / synchronous: [`handle`](AttachmentRuntime::handle) and
/// [`sync_mode`](AttachmentRuntime::sync_mode) make it fully unit-testable
/// without spawning a task. [`spawn`] drives these on a tokio task.
pub struct AttachmentRuntime {
    runtime: ControlRuntime<AttachmentProfile>,
    actuator: Box<dyn DirectActuator>,
}

impl AttachmentRuntime {
    /// Builds a runtime for `profile` driving `actuator`.
    #[must_use]
    pub fn new(profile: AttachmentProfile, actuator: Box<dyn DirectActuator>) -> Self {
        Self {
            runtime: ControlRuntime::new(profile),
            actuator,
        }
    }

    /// Convenience constructor: derives the [`AttachmentProfile`] name and
    /// category from a [`LiftPort`], wrapping it in a [`LiftActuator`].
    #[must_use]
    pub fn lift<L: LiftPort + Send + 'static>(name: impl Into<String>, lift: L) -> Self {
        Self::new(
            AttachmentProfile::new(name, AttachmentType::Lift),
            Box::new(LiftActuator::new(lift)),
        )
    }

    /// Convenience constructor: derives the [`AttachmentProfile`] name and
    /// category from a [`ConveyorPort`], wrapping it in a [`ConveyorActuator`].
    #[must_use]
    pub fn conveyor<C: ConveyorPort + Send + 'static>(
        name: impl Into<String>,
        conveyor: C,
    ) -> Self {
        Self::new(
            AttachmentProfile::new(name, AttachmentType::Conveyor),
            Box::new(ConveyorActuator::new(conveyor)),
        )
    }

    /// The current generic lifecycle mode.
    #[must_use]
    pub fn mode(&self) -> RuntimeMode {
        self.runtime.mode()
    }

    /// The underlying attachment's coarse state.
    #[must_use]
    pub fn attachment_state(&self) -> AttachmentState {
        self.actuator.state()
    }

    /// The attachment category.
    #[must_use]
    pub fn attachment_type(&self) -> AttachmentType {
        self.actuator.attachment_type()
    }

    /// The interlock-relevant snapshot of the bound attachment.
    #[must_use]
    pub fn snapshot(&self) -> AttachmentSnapshot {
        self.actuator.snapshot()
    }

    /// Handles one command, consulting `interlock` for actions.
    ///
    /// - [`Action`](AttachmentCommand::Action): rejected with
    ///   [`AttachmentError::NotReady`] unless the runtime is operational;
    ///   then vetted by [`TeleopInterlock::action_permitted`]
    ///   ([`AttachmentError::Interlocked`] on veto) before reaching the
    ///   actuator. The runtime mode is re-synced from the actuator state.
    /// - [`Cancel`](AttachmentCommand::Cancel): stops the actuator (no-op
    ///   while faulted / e-stopped).
    /// - [`EmergencyStop`](AttachmentCommand::EmergencyStop): cancels the
    ///   actuator (best-effort) and latches [`RuntimeMode::EStop`].
    /// - [`Clear`](AttachmentCommand::Clear): clears a fault / e-stop to idle.
    ///
    /// # Errors
    /// Returns [`AttachmentError`] when an action is rejected (not ready,
    /// interlocked, unsupported) or the actuator faults.
    pub fn handle(
        &mut self,
        cmd: &AttachmentCommand,
        interlock: &dyn TeleopInterlock,
    ) -> Result<(), AttachmentError> {
        match cmd {
            AttachmentCommand::EmergencyStop => {
                // Best-effort safe stop, then latch. EStop is never refused.
                let _ = self.actuator.cancel();
                self.runtime.emergency_stop();
                Ok(())
            }
            AttachmentCommand::Clear => self
                .runtime
                .clear()
                .map(|_| ())
                .map_err(|_| AttachmentError::NotReady),
            AttachmentCommand::Cancel => {
                if !self.runtime.is_operational() {
                    return Err(AttachmentError::NotReady);
                }
                let result = self.actuator.cancel();
                self.sync_mode();
                result
            }
            AttachmentCommand::Action(action) => {
                if !self.runtime.is_operational() {
                    return Err(AttachmentError::NotReady);
                }
                if let Err(reason) = interlock.action_permitted(action) {
                    return Err(AttachmentError::Interlocked(reason));
                }
                let result = self.actuator.apply(action);
                self.sync_mode();
                result
            }
        }
    }

    /// Re-syncs the generic [`RuntimeMode`] from the actuator's
    /// [`AttachmentState`]. Fail-safe states (`Error` / `EStop`) are held —
    /// only [`clear`](AttachmentCommand::Clear) leaves them.
    pub fn sync_mode(&mut self) {
        if !self.runtime.is_operational() {
            return;
        }
        let target = match self.actuator.state() {
            AttachmentState::Idle => RuntimeMode::Idle,
            AttachmentState::Working => RuntimeMode::Active,
            AttachmentState::Holding => RuntimeMode::Holding,
            // Error — and, since `AttachmentState` is `#[non_exhaustive]`,
            // any unknown state — maps to Error, held until an operator
            // `Clear`.
            _ => RuntimeMode::Error,
        };
        // Ignore rejection: target is always reachable from an operational mode.
        let _ = self.runtime.transition(target);
    }

    /// Brings the attachment to a safe rest on shutdown (best-effort cancel).
    fn on_shutdown(&mut self) {
        let _ = self.actuator.cancel();
        self.sync_mode();
    }
}

// ── SharedRuntimeMode ────────────────────────────────────────────────────

/// Lock-free [`RuntimeMode`] published by the runtime task and read by its
/// handle — the same `Arc<AtomicU8>` pattern as
/// [`SharedDeviceState`](crate::device_task::SharedDeviceState).
#[derive(Debug, Clone)]
pub struct SharedRuntimeMode {
    mode: Arc<AtomicU8>,
}

impl SharedRuntimeMode {
    /// New shared mode initialized to [`RuntimeMode::Idle`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            mode: Arc::new(AtomicU8::new(RuntimeMode::Idle.as_u8())),
        }
    }

    /// Publish the latest mode (called by the runtime task).
    pub fn set(&self, mode: RuntimeMode) {
        self.mode.store(mode.as_u8(), Ordering::Release);
    }

    /// Read the latest mode (called by the handle).
    #[must_use]
    pub fn get(&self) -> RuntimeMode {
        RuntimeMode::from_u8(self.mode.load(Ordering::Acquire))
    }
}

impl Default for SharedRuntimeMode {
    fn default() -> Self {
        Self::new()
    }
}

// ── SharedSnapshot ───────────────────────────────────────────────────────

/// Lock-free [`AttachmentSnapshot`] published by the runtime task every cycle and
/// read by its handle, so a reader outside the task, such as the handshake that
/// waits for the carrier's load sensor, never takes a lock.
///
/// One word holds it all, the flags and the runtime's mode in the low bits, the
/// commands handled before it ([`Answered`]) in the middle and the lift's height in
/// the high 32, so a reader never sees the flags or the mode of one publish with the
/// height or the commands of another: a lift reading holding is at the height it
/// holds, after the command it was read for. See ADR-108.
#[derive(Debug, Clone, Default)]
pub struct SharedSnapshot {
    bits: Arc<AtomicU64>,
}

impl SharedSnapshot {
    const AT_PORT_WITH_LOAD: u64 = 1 << 0;
    const LOADED: u64 = 1 << 1;
    const LIFT_UP_COMPLETE: u64 = 1 << 2;
    const LIFT_DOWN_COMPLETE: u64 = 1 << 3;
    const GRIPPED: u64 = 1 << 4;
    const HAS_HEIGHT: u64 = 1 << 5;
    const LOAD_KNOWN: u64 = 1 << 6;
    const MODE_SHIFT: u32 = 8;
    const MODE_MASK: u64 = 0b111;
    const ANSWERED_SHIFT: u32 = 12;
    const HEIGHT_SHIFT: u32 = 32;

    /// Publish the latest snapshot, with the mode at rest: for a publisher that
    /// runs no attachment's modes.
    pub fn set(&self, snapshot: AttachmentSnapshot) {
        self.set_with_mode(RuntimeMode::Idle, snapshot);
    }

    /// Publish the latest snapshot and the mode it goes with, in one word, answering
    /// no command.
    pub fn set_with_mode(&self, mode: RuntimeMode, snapshot: AttachmentSnapshot) {
        self.set_answering(mode, snapshot, Answered::default());
    }

    /// Publish the latest snapshot, the mode it goes with and the commands handled
    /// before it, in one word (called by the runtime task).
    pub fn set_answering(
        &self,
        mode: RuntimeMode,
        snapshot: AttachmentSnapshot,
        answered: Answered,
    ) {
        let bit = |on: bool, bit: u64| if on { bit } else { 0 };
        let height = snapshot.lift_height_mm.map_or(0, |mm| {
            Self::HAS_HEIGHT | u64::from(mm.cast_unsigned()) << Self::HEIGHT_SHIFT
        });
        let bits = bit(snapshot.at_port_with_load, Self::AT_PORT_WITH_LOAD)
            | bit(snapshot.loaded == Some(true), Self::LOADED)
            | bit(snapshot.loaded.is_some(), Self::LOAD_KNOWN)
            | bit(snapshot.lift_up_complete, Self::LIFT_UP_COMPLETE)
            | bit(snapshot.lift_down_complete, Self::LIFT_DOWN_COMPLETE)
            | bit(snapshot.gripped, Self::GRIPPED)
            | (u64::from(mode.as_u8()) & Self::MODE_MASK) << Self::MODE_SHIFT
            | u64::from(answered.0) << Self::ANSWERED_SHIFT
            | height;
        self.bits.store(bits, Ordering::Release);
    }

    /// Read the latest snapshot (called by the handle).
    #[must_use]
    pub fn get(&self) -> AttachmentSnapshot {
        self.get_with_mode().1
    }

    /// Read the latest snapshot and the mode published with it, in one read.
    #[must_use]
    pub fn get_with_mode(&self) -> (RuntimeMode, AttachmentSnapshot) {
        let (mode, snapshot, _) = self.get_answering();
        (mode, snapshot)
    }

    /// Read the latest snapshot, the mode published with it and the commands handled
    /// before it, in one read.
    #[must_use]
    pub fn get_answering(&self) -> (RuntimeMode, AttachmentSnapshot, Answered) {
        let bits = self.bits.load(Ordering::Acquire);
        let answered = Answered(
            u32::try_from(bits >> Self::ANSWERED_SHIFT & u64::from(Answered::MASK))
                .unwrap_or_default(),
        );
        let mode = u8::try_from(bits >> Self::MODE_SHIFT & Self::MODE_MASK).unwrap_or(u8::MAX);
        let height = u32::try_from(bits >> Self::HEIGHT_SHIFT).unwrap_or_default();
        let snapshot = AttachmentSnapshot {
            at_port_with_load: bits & Self::AT_PORT_WITH_LOAD != 0,
            loaded: (bits & Self::LOAD_KNOWN != 0).then_some(bits & Self::LOADED != 0),
            lift_up_complete: bits & Self::LIFT_UP_COMPLETE != 0,
            lift_down_complete: bits & Self::LIFT_DOWN_COMPLETE != 0,
            gripped: bits & Self::GRIPPED != 0,
            lift_height_mm: (bits & Self::HAS_HEIGHT != 0).then(|| height.cast_signed()),
        };
        (RuntimeMode::from_u8(mode), snapshot, answered)
    }
}

/// How many commands the runtime task had handled when it published, counted modulo
/// 2²⁰ to fit the published word: a publish confirms a command only once it answers
/// it ([`Self::answers`]). A publish read before the task took a command up shows
/// the attachment as the command before it left it — still running, or faulted
/// before a release — and read as the command's answer it would pass for the
/// command's own. See ADR-108.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Answered(u32);

impl Answered {
    const MASK: u32 = (1 << 20) - 1;

    /// The count after `handled` commands.
    #[must_use]
    pub fn after(handled: u64) -> Self {
        Self(u32::try_from(handled & u64::from(Self::MASK)).unwrap_or_default())
    }

    /// Whether this publish came after the task handled the command sent at `asked`.
    /// The counts wrap; a command up to half the count's range behind the publish
    /// counts as handled, far more than are ever in flight.
    #[must_use]
    pub fn answers(self, asked: WriteTurn) -> bool {
        let behind = self.0.wrapping_sub(Self::after(asked.get()).0) & Self::MASK;
        behind <= Self::MASK / 2
    }
}

// ── Config & handle ──────────────────────────────────────────────────────

/// Configuration for an [`AttachmentRuntime`] task.
#[derive(Debug, Clone)]
pub struct AttachmentRuntimeConfig {
    /// Human-readable attachment identifier (logs / state queries).
    pub attachment_id: String,
    /// Command-processing cycle interval in milliseconds.
    pub cycle_interval_ms: u64,
}

/// Handle to a spawned [`AttachmentRuntime`] tokio task.
pub struct AttachmentRuntimeHandle {
    attachment_id: String,
    mode: SharedRuntimeMode,
    snapshot: SharedSnapshot,
    heartbeat: Heartbeat,
    command_tx: cbc::Sender<AttachmentCommand>,
    sent: Arc<AtomicU64>,
    join: Option<tokio::task::JoinHandle<()>>,
}

/// Sends `cmd` down `tx` and returns its turn: the commands sent so far, this one
/// included, which a publish answers once the task has handled as many
/// ([`Answered::answers`]). The count is the order the task takes them in only while
/// one sender sends at a time; the port work is the one sender of a running robot.
fn send_counted(
    tx: &cbc::Sender<AttachmentCommand>,
    sent: &AtomicU64,
    cmd: AttachmentCommand,
) -> Result<WriteTurn, RuntimeError> {
    tx.try_send(cmd)
        .map_err(|_| RuntimeError::ChannelClosed("attachment-command".into()))?;
    Ok(WriteTurn::nth(sent.fetch_add(1, Ordering::AcqRel) + 1))
}

impl AttachmentRuntimeHandle {
    /// The attachment identifier from [`AttachmentRuntimeConfig`].
    #[must_use]
    pub fn attachment_id(&self) -> &str {
        &self.attachment_id
    }

    /// The latest published lifecycle mode.
    #[must_use]
    pub fn mode(&self) -> RuntimeMode {
        self.mode.get()
    }

    /// The published mode itself, for a reader that outlives a borrow of this handle.
    #[must_use]
    pub fn shared_mode(&self) -> SharedRuntimeMode {
        self.mode.clone()
    }

    /// The latest published interlock snapshot.
    #[must_use]
    pub fn snapshot(&self) -> AttachmentSnapshot {
        self.snapshot.get()
    }

    /// The published snapshot itself, for a reader that outlives a borrow of this
    /// handle.
    #[must_use]
    pub fn shared_snapshot(&self) -> SharedSnapshot {
        self.snapshot.clone()
    }

    /// The ends a task that outlives a borrow of this handle drives the runtime
    /// by: its mode, its snapshot and its commands.
    #[must_use]
    pub fn ends(&self) -> AttachmentEnds {
        AttachmentEnds {
            mode: self.mode.clone(),
            snapshot: self.snapshot.clone(),
            command_tx: self.command_tx.clone(),
            sent: Arc::clone(&self.sent),
        }
    }

    /// Heartbeat counter, advanced once per cycle.
    #[must_use]
    pub fn heartbeat(&self) -> &Heartbeat {
        &self.heartbeat
    }

    /// Sends a command to the runtime task (non-blocking) and returns its turn: a
    /// publish shows the command's effect only once it answers it
    /// ([`Answered::answers`]).
    ///
    /// # Errors
    /// Returns [`RuntimeError::ChannelClosed`] if the task has stopped and the
    /// command channel is closed.
    pub fn send(&self, cmd: AttachmentCommand) -> Result<WriteTurn, RuntimeError> {
        send_counted(&self.command_tx, &self.sent, cmd)
    }

    /// Awaits the runtime task's completion (after the shared
    /// [`ShutdownSignal`] is triggered).
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadPanic`] if the task panicked.
    pub async fn join(mut self) -> Result<(), RuntimeError> {
        if let Some(join) = self.join.take() {
            join.await.map_err(|e| RuntimeError::ThreadPanic {
                name: "AttachmentRuntime".into(),
                message: format!("{e}"),
            })
        } else {
            Ok(())
        }
    }
}

/// An attachment runtime's mode, snapshot and commands, cloneable: see
/// [`AttachmentRuntimeHandle::ends`].
#[derive(Debug, Clone)]
pub struct AttachmentEnds {
    mode: SharedRuntimeMode,
    snapshot: SharedSnapshot,
    command_tx: cbc::Sender<AttachmentCommand>,
    sent: Arc<AtomicU64>,
}

impl AttachmentEnds {
    /// As [`AttachmentRuntimeHandle::mode`].
    #[must_use]
    pub fn mode(&self) -> RuntimeMode {
        self.mode.get()
    }

    /// As [`AttachmentRuntimeHandle::snapshot`].
    #[must_use]
    pub fn snapshot(&self) -> AttachmentSnapshot {
        self.snapshot.get()
    }

    /// The mode and the snapshot of one publish, for a judgement on both: the
    /// mode and the snapshot read apart may come from different cycles. See
    /// ADR-108.
    #[must_use]
    pub fn state(&self) -> (RuntimeMode, AttachmentSnapshot) {
        self.snapshot.get_with_mode()
    }

    /// [`Self::state`] with the commands the runtime task had handled when it
    /// published: a judgement of a command's effect waits for a publish that answers
    /// the command ([`Answered::answers`]). See ADR-108.
    #[must_use]
    pub fn state_answering(&self) -> (RuntimeMode, AttachmentSnapshot, Answered) {
        self.snapshot.get_answering()
    }

    /// Ends over a mode and a snapshot the caller publishes, with no runtime behind
    /// them: a command fails as [`RuntimeError::ChannelClosed`]. For a test of a
    /// reader, which can then publish a mode a cycle ahead of the snapshot.
    #[cfg(feature = "test-support")]
    #[must_use]
    pub fn detached(mode: SharedRuntimeMode, snapshot: SharedSnapshot) -> Self {
        let (command_tx, _) = cbc::bounded(1);
        Self {
            mode,
            snapshot,
            command_tx,
            sent: Arc::default(),
        }
    }

    /// As [`AttachmentRuntimeHandle::send`].
    ///
    /// # Errors
    /// [`RuntimeError::ChannelClosed`] once the runtime task has stopped.
    pub fn send(&self, cmd: AttachmentCommand) -> Result<WriteTurn, RuntimeError> {
        send_counted(&self.command_tx, &self.sent, cmd)
    }
}

// ── Robot stop ───────────────────────────────────────────────────────────

/// The robot's stop as an attachment the robot drives follows it: stopped at once
/// with the robot and released with it (ADR-079 Amendment 2).
///
/// The safety thread's stop grade is the fast signal; the robot's latched E-Stop
/// holds the attachment until a person clears the robot, since the grade alone drops
/// as soon as its cause does.
#[derive(Clone)]
pub struct RobotStop {
    health: SharedHealth,
    duty: tokio::sync::watch::Receiver<DutySample>,
}

impl RobotStop {
    #[must_use]
    pub fn new(health: SharedHealth, duty: tokio::sync::watch::Receiver<DutySample>) -> Self {
        Self { health, duty }
    }

    fn is_stopped(&self) -> bool {
        self.health.snapshot().is_full_stop() || !self.duty.borrow().fault.is_clear()
    }
}

// ── spawn ────────────────────────────────────────────────────────────────

/// Spawns the attachment sub-runtime as a tokio task.
///
/// Each cycle the task drains pending [`AttachmentCommand`]s, handles them
/// under `interlock`, re-syncs the lifecycle mode, and publishes it. On
/// [`ShutdownSignal`] it brings the actuator to a safe rest and exits.
///
/// Must be called from within a tokio runtime context (as `RobotProcess`
/// operates). Pass [`PermissiveInterlock`](crate::teleop::PermissiveInterlock)
/// when no whole-robot interlock is bound yet.
#[must_use]
pub fn spawn(
    runtime: AttachmentRuntime,
    interlock: Box<dyn TeleopInterlock + Send>,
    config: AttachmentRuntimeConfig,
    shutdown: ShutdownSignal,
    robot: Option<RobotStop>,
) -> AttachmentRuntimeHandle {
    let heartbeat = Heartbeat::new();
    let mode = SharedRuntimeMode::new();
    let snapshot = SharedSnapshot::default();
    snapshot.set_with_mode(runtime.mode(), runtime.snapshot());
    let (command_tx, command_rx) = cbc::bounded::<AttachmentCommand>(64);
    let attachment_id = config.attachment_id.clone();

    let hb = heartbeat.clone();
    let published = Published {
        mode: mode.clone(),
        snapshot: snapshot.clone(),
    };
    let join = tokio::spawn(attachment_loop(
        runtime, interlock, config, command_rx, shutdown, hb, published, robot,
    ));

    AttachmentRuntimeHandle {
        attachment_id,
        mode,
        snapshot,
        heartbeat,
        command_tx,
        sent: Arc::default(),
        join: Some(join),
    }
}

/// What the runtime task publishes every cycle.
struct Published {
    mode: SharedRuntimeMode,
    snapshot: SharedSnapshot,
}

impl Published {
    /// Publishes `runtime`'s mode and snapshot after `handled` commands.
    fn publish(&self, runtime: &AttachmentRuntime, handled: u64) {
        let mode = runtime.mode();
        self.mode.set(mode);
        self.snapshot
            .set_answering(mode, runtime.snapshot(), Answered::after(handled));
    }
}

// RATIONALE: the task body owns every input for its lifetime.
#[allow(clippy::too_many_arguments)]
async fn attachment_loop(
    mut runtime: AttachmentRuntime,
    interlock: Box<dyn TeleopInterlock + Send>,
    config: AttachmentRuntimeConfig,
    command_rx: cbc::Receiver<AttachmentCommand>,
    shutdown: ShutdownSignal,
    heartbeat: Heartbeat,
    published: Published,
    robot: Option<RobotStop>,
) {
    let mut held_by_robot = false;
    let interval =
        Duration::from_millis(TickTimer::from_ms(config.cycle_interval_ms).interval_ms());

    tracing::info!(
        attachment = %config.attachment_id,
        kind = %runtime.attachment_type(),
        "attachment runtime started",
    );

    // Every command taken off the channel counts, refused or not: the publish after
    // it shows the attachment as the command left it.
    let mut handled: u64 = 0;
    while !shutdown.is_triggered() {
        cycle(
            &mut runtime,
            interlock.as_ref(),
            robot.as_ref(),
            &mut held_by_robot,
            || {
                let command = command_rx.try_recv().ok();
                handled += u64::from(command.is_some());
                command
            },
            &config.attachment_id,
        );
        published.publish(&runtime, handled);
        heartbeat.beat();
        tokio::time::sleep(interval).await;
    }

    // Safe rest on shutdown.
    runtime.on_shutdown();
    published.publish(&runtime, handled);
    tracing::info!(attachment = %config.attachment_id, "attachment runtime stopped");
}

/// One attachment cycle: follow the robot's stop, handle every pending command, re-sync
/// the mode. `held_by_robot` is whether this attachment's E-Stop came from the robot's,
/// so only that one is released with the robot.
///
/// The robot's stop is read again before every command, and a `Clear` is refused while
/// the robot holds the attachment: otherwise a `Clear` queued during a robot E-Stop would
/// release the attachment and let the action after it move the actuator while the robot
/// is still stopped.
fn cycle(
    runtime: &mut AttachmentRuntime,
    interlock: &dyn TeleopInterlock,
    robot: Option<&RobotStop>,
    held_by_robot: &mut bool,
    mut next_command: impl FnMut() -> Option<AttachmentCommand>,
    attachment_id: &str,
) {
    follow_robot(runtime, interlock, robot, held_by_robot, attachment_id);
    while let Some(cmd) = next_command() {
        follow_robot(runtime, interlock, robot, held_by_robot, attachment_id);
        let result = if *held_by_robot && cmd == AttachmentCommand::Clear {
            Err(AttachmentError::NotReady)
        } else {
            runtime.handle(&cmd, interlock)
        };
        if let Err(e) = result {
            tracing::warn!(
                attachment = %attachment_id,
                error = %e,
                "attachment command rejected",
            );
        }
    }
    runtime.sync_mode();
}

/// Stops the attachment when the robot stops, and releases it when the robot is released.
fn follow_robot(
    runtime: &mut AttachmentRuntime,
    interlock: &dyn TeleopInterlock,
    robot: Option<&RobotStop>,
    held_by_robot: &mut bool,
    attachment_id: &str,
) {
    let Some(robot) = robot else { return };
    let stopped = robot.is_stopped();
    if stopped && !*held_by_robot {
        *held_by_robot = true;
        if let Err(e) = runtime.handle(&AttachmentCommand::EmergencyStop, interlock) {
            tracing::warn!(attachment = %attachment_id, error = %e, "attachment E-Stop failed");
        }
    } else if !stopped && *held_by_robot {
        *held_by_robot = false;
        if runtime.mode() == RuntimeMode::EStop
            && let Err(e) = runtime.handle(&AttachmentCommand::Clear, interlock)
        {
            tracing::warn!(attachment = %attachment_id, error = %e, "attachment release failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::teleop::PermissiveInterlock;
    use crate::teleop_interlock::AttachmentInterlock;
    use probe_attachment::{ConveyorCapability, LiftCapability, StubConveyor, StubLift};

    fn lift_runtime() -> AttachmentRuntime {
        AttachmentRuntime::lift("fork-1", StubLift::new("lift-1", LiftCapability::all()))
    }

    #[test]
    fn profile_reports_attachment_family() {
        let p = AttachmentProfile::new("fork-1", AttachmentType::Lift);
        assert_eq!(p.family(), ProfileFamily::Attachment);
        assert_eq!(p.name(), "fork-1");
        assert_eq!(p.attachment_type(), AttachmentType::Lift);
    }

    #[test]
    fn lift_action_drives_port_and_syncs_mode() {
        let mut rt = lift_runtime();
        assert_eq!(rt.mode(), RuntimeMode::Idle);

        rt.handle(
            &AttachmentCommand::Action(AttachmentAction::LiftUp),
            &PermissiveInterlock,
        )
        .unwrap();
        // Stub lift transitions Idle → Working on motion.
        assert_eq!(rt.attachment_state(), AttachmentState::Working);
        assert_eq!(rt.mode(), RuntimeMode::Active);

        rt.handle(&AttachmentCommand::Cancel, &PermissiveInterlock)
            .unwrap();
        assert_eq!(rt.mode(), RuntimeMode::Idle);
    }

    #[test]
    fn unsupported_action_is_rejected() {
        let mut rt = lift_runtime();
        let err = rt
            .handle(
                &AttachmentCommand::Action(AttachmentAction::Grip),
                &PermissiveInterlock,
            )
            .unwrap_err();
        assert_eq!(err, AttachmentError::Unsupported);
    }

    #[test]
    fn emergency_stop_latches_and_blocks_actions() {
        let mut rt = lift_runtime();
        rt.handle(&AttachmentCommand::EmergencyStop, &PermissiveInterlock)
            .unwrap();
        assert_eq!(rt.mode(), RuntimeMode::EStop);

        // Actions refused while e-stopped.
        let err = rt
            .handle(
                &AttachmentCommand::Action(AttachmentAction::LiftUp),
                &PermissiveInterlock,
            )
            .unwrap_err();
        assert_eq!(err, AttachmentError::NotReady);

        // Clear returns to idle and re-enables actions.
        rt.handle(&AttachmentCommand::Clear, &PermissiveInterlock)
            .unwrap();
        assert_eq!(rt.mode(), RuntimeMode::Idle);
        rt.handle(
            &AttachmentCommand::Action(AttachmentAction::LiftUp),
            &PermissiveInterlock,
        )
        .unwrap();
    }

    #[test]
    fn interlock_vetoes_action_with_reason() {
        // A gripped snapshot blocks LiftUp via AttachmentInterlock.
        let mut rt = lift_runtime();
        let il = AttachmentInterlock::new(AttachmentSnapshot {
            gripped: true,
            ..AttachmentSnapshot::default()
        });
        let err = rt
            .handle(&AttachmentCommand::Action(AttachmentAction::LiftUp), &il)
            .unwrap_err();
        match err {
            AttachmentError::Interlocked(reason) => assert!(reason.contains("release")),
            other => panic!("expected Interlocked, got {other:?}"),
        }
        // Port was not actuated.
        assert_eq!(rt.attachment_state(), AttachmentState::Idle);
    }

    #[test]
    fn lift_snapshot_reflects_end_stops() {
        let mut lift = StubLift::new("lift-1", LiftCapability::all());
        lift.set_end_stops(true, false);
        let rt = AttachmentRuntime::lift("fork-1", lift);
        let snap = rt.snapshot();
        assert!(snap.lift_up_complete);
        assert!(!snap.lift_down_complete);
    }

    #[test]
    fn lift_to_sets_the_lifts_target_in_metres() {
        let mut rt =
            AttachmentRuntime::lift("fork-1", StubLift::new("lift-1", LiftCapability::all()));
        rt.handle(
            &AttachmentCommand::Action(AttachmentAction::LiftTo { height_mm: 1250 }),
            &PermissiveInterlock,
        )
        .unwrap();
        assert_eq!(rt.mode(), RuntimeMode::Active);

        let mut ends_only = AttachmentRuntime::lift(
            "fork-2",
            StubLift::new("lift-2", LiftCapability::HEIGHT_FEEDBACK),
        );
        assert_eq!(
            ends_only
                .handle(
                    &AttachmentCommand::Action(AttachmentAction::LiftTo { height_mm: 1250 }),
                    &PermissiveInterlock,
                )
                .unwrap_err(),
            AttachmentError::Unsupported
        );
    }

    #[test]
    fn shared_snapshot_carries_the_height_with_the_flags() {
        let shared = SharedSnapshot::default();
        assert_eq!(shared.get(), AttachmentSnapshot::default());
        for height in [
            Some(0),
            Some(1250),
            Some(-3),
            Some(i32::MAX),
            Some(i32::MIN),
            None,
        ] {
            let snapshot = AttachmentSnapshot {
                loaded: Some(true),
                lift_down_complete: true,
                lift_height_mm: height,
                ..AttachmentSnapshot::default()
            };
            shared.set(snapshot);
            assert_eq!(shared.get(), snapshot);
        }
    }

    /// The mode travels in the snapshot's word: every mode comes back with the
    /// height it was published with, and a snapshot published without one reads
    /// at rest.
    #[test]
    fn shared_snapshot_carries_the_mode_with_the_height() {
        let shared = SharedSnapshot::default();
        for mode in [
            RuntimeMode::Idle,
            RuntimeMode::Active,
            RuntimeMode::Holding,
            RuntimeMode::Error,
            RuntimeMode::EStop,
        ] {
            for height in [None, Some(0), Some(-7), Some(i32::MAX), Some(i32::MIN)] {
                let snapshot = AttachmentSnapshot {
                    loaded: Some(false),
                    lift_up_complete: true,
                    gripped: true,
                    lift_height_mm: height,
                    ..AttachmentSnapshot::default()
                };
                shared.set_with_mode(mode, snapshot);
                assert_eq!(shared.get_with_mode(), (mode, snapshot));
                assert_eq!(shared.get(), snapshot);
            }
        }
        shared.set(AttachmentSnapshot::default());
        assert_eq!(shared.get_with_mode().0, RuntimeMode::Idle);
    }

    /// Between the runtime's two stores of a publish, its mode alone is a cycle
    /// ahead of its snapshot: a lift read holding there would read the height it
    /// had before it got there. The state a judgement reads is one publish's mode
    /// and snapshot. See ADR-108.
    #[test]
    fn an_attachments_state_is_one_publishs_mode_and_snapshot() {
        let (command_tx, _commands) = cbc::bounded(1);
        let ends = AttachmentEnds {
            mode: SharedRuntimeMode::new(),
            snapshot: SharedSnapshot::default(),
            command_tx,
            sent: Arc::default(),
        };
        let short = AttachmentSnapshot {
            lift_height_mm: Some(990),
            ..AttachmentSnapshot::default()
        };
        ends.snapshot.set_with_mode(RuntimeMode::Active, short);
        ends.mode.set(RuntimeMode::Holding);
        assert_eq!(ends.mode(), RuntimeMode::Holding, "the next publish begun");
        assert_eq!(ends.state(), (RuntimeMode::Active, short));
    }

    /// The commands handled ride in the published word with the mode and the
    /// snapshot, untouched by either, and a publish answers a command only once it
    /// has handled it, across the count's wrap. See ADR-108.
    #[test]
    fn a_publish_answers_a_command_only_once_it_was_handled() {
        let shared = SharedSnapshot::default();
        let snapshot = AttachmentSnapshot {
            loaded: Some(true),
            lift_height_mm: Some(-12),
            gripped: true,
            ..AttachmentSnapshot::default()
        };
        for handled in [0, 1, 7, (1 << 20) - 1, 1 << 20, (1 << 20) + 3, u64::MAX] {
            shared.set_answering(RuntimeMode::Holding, snapshot, Answered::after(handled));
            let (mode, read, answered) = shared.get_answering();
            assert_eq!((mode, read), (RuntimeMode::Holding, snapshot), "{handled}");
            assert_eq!(answered, Answered::after(handled));
            assert!(answered.answers(WriteTurn::nth(handled)), "{handled}");
            assert!(
                !answered.answers(WriteTurn::nth(handled.wrapping_add(1))),
                "{handled}: the next command is not handled yet"
            );
            assert!(
                answered.answers(WriteTurn::nth(handled.wrapping_sub(3))),
                "{handled}: an earlier one is"
            );
        }
    }

    /// The runtime task counts each command it takes up, and the publish after it
    /// answers that command's turn; a publish before it does not. See ADR-108.
    #[tokio::test]
    async fn the_task_publishes_the_commands_it_handled() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(
            lift_runtime(),
            Box::new(PermissiveInterlock),
            AttachmentRuntimeConfig {
                attachment_id: "fork-1".into(),
                cycle_interval_ms: 5,
            },
            shutdown.clone(),
            None,
        );
        let ends = handle.ends();
        assert!(!ends.state_answering().2.answers(WriteTurn::nth(1)));
        let first = ends
            .send(AttachmentCommand::Action(AttachmentAction::LiftUp))
            .unwrap();
        let second = handle.send(AttachmentCommand::Cancel).unwrap();
        assert!(first < second, "one count for the handle and its ends");
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while !ends.state_answering().2.answers(second) {
            assert!(tokio::time::Instant::now() < deadline, "never answered");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(ends.state_answering().2.answers(first));
        shutdown.trigger();
        handle.join().await.unwrap();
    }

    #[test]
    fn height_mm_rounds_and_refuses_what_no_i32_holds() {
        assert_eq!(height_mm(1.2504), Some(1250));
        assert_eq!(height_mm(-0.0006), Some(-1));
        assert_eq!(height_mm(f64::NAN), None);
        assert_eq!(height_mm(1e10), None);
    }

    #[test]
    fn shared_runtime_mode_roundtrip() {
        let m = SharedRuntimeMode::new();
        assert_eq!(m.get(), RuntimeMode::Idle);
        m.set(RuntimeMode::Holding);
        assert_eq!(m.get(), RuntimeMode::Holding);
    }

    /// A device that reports a fault cannot tell the robot's load: its sensor's last
    /// value is not read as empty.
    #[test]
    fn a_lift_that_reports_a_fault_cannot_tell_the_load() {
        use probe_attachment::{LiftCapability, StubLift};
        let healthy = StubLift::new("lift-1", LiftCapability::empty());
        assert_eq!(
            AttachmentRuntime::lift("lift-1", healthy).snapshot().loaded,
            Some(false)
        );
        let mut lift = StubLift::new("lift-1", LiftCapability::empty());
        lift.set_state(AttachmentState::Error);
        assert_eq!(
            AttachmentRuntime::lift("lift-1", lift).snapshot().loaded,
            None
        );
    }

    #[test]
    fn conveyor_actions_run_the_port_and_its_load_sensor_feeds_the_snapshot() {
        let mut conveyor = StubConveyor::new("conveyor-1", ConveyorCapability::LOAD_DETECTION);
        conveyor.set_loaded(true);
        let mut rt = AttachmentRuntime::conveyor("conveyor-1", conveyor);
        assert_eq!(rt.attachment_type(), AttachmentType::Conveyor);
        assert_eq!(rt.snapshot().loaded, Some(true));

        for action in [
            AttachmentAction::ConveyorForward,
            AttachmentAction::ConveyorReverse,
        ] {
            rt.handle(&AttachmentCommand::Action(action), &PermissiveInterlock)
                .unwrap();
            assert_eq!(rt.mode(), RuntimeMode::Active);
            rt.handle(&AttachmentCommand::Cancel, &PermissiveInterlock)
                .unwrap();
            assert_eq!(rt.mode(), RuntimeMode::Idle);
        }
        assert_eq!(
            rt.handle(
                &AttachmentCommand::Action(AttachmentAction::LiftUp),
                &PermissiveInterlock,
            )
            .unwrap_err(),
            AttachmentError::Unsupported
        );
    }

    #[test]
    fn shared_snapshot_carries_every_signal_on_its_own() {
        let shared = SharedSnapshot::default();
        assert_eq!(shared.get(), AttachmentSnapshot::default());
        let one_each = [
            AttachmentSnapshot {
                at_port_with_load: true,
                ..AttachmentSnapshot::default()
            },
            AttachmentSnapshot {
                loaded: Some(true),
                ..AttachmentSnapshot::default()
            },
            AttachmentSnapshot {
                loaded: Some(false),
                ..AttachmentSnapshot::default()
            },
            AttachmentSnapshot {
                lift_up_complete: true,
                ..AttachmentSnapshot::default()
            },
            AttachmentSnapshot {
                lift_down_complete: true,
                ..AttachmentSnapshot::default()
            },
            AttachmentSnapshot {
                gripped: true,
                ..AttachmentSnapshot::default()
            },
        ];
        for snapshot in one_each {
            shared.set(snapshot);
            assert_eq!(shared.get(), snapshot);
        }
    }

    /// A load sensor the test flips while the runtime task runs.
    struct LoadSensor(Arc<std::sync::atomic::AtomicBool>);

    impl DirectActuator for LoadSensor {
        fn attachment_type(&self) -> AttachmentType {
            AttachmentType::Conveyor
        }
        fn state(&self) -> AttachmentState {
            AttachmentState::Idle
        }
        fn apply(&mut self, _action: &AttachmentAction) -> Result<(), AttachmentError> {
            Ok(())
        }
        fn cancel(&mut self) -> Result<(), AttachmentError> {
            Ok(())
        }
        fn snapshot(&self) -> AttachmentSnapshot {
            AttachmentSnapshot {
                loaded: Some(self.0.load(Ordering::Acquire)),
                ..AttachmentSnapshot::default()
            }
        }
    }

    #[tokio::test]
    async fn the_handle_reads_the_snapshot_from_the_start_and_as_it_changes() {
        let shutdown = ShutdownSignal::new();
        let sensor = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let handle = spawn(
            AttachmentRuntime::new(
                AttachmentProfile::new("conveyor-1", AttachmentType::Conveyor),
                Box::new(LoadSensor(Arc::clone(&sensor))),
            ),
            Box::new(PermissiveInterlock),
            AttachmentRuntimeConfig {
                attachment_id: "conveyor-1".into(),
                cycle_interval_ms: 5,
            },
            shutdown.clone(),
            None,
        );
        assert_eq!(
            handle.snapshot().loaded,
            Some(true),
            "published before the first cycle"
        );

        sensor.store(false, Ordering::Release);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(
            handle.snapshot().loaded,
            Some(false),
            "published every cycle"
        );

        shutdown.trigger();
        handle.join().await.unwrap();
    }

    #[tokio::test]
    async fn spawned_task_processes_commands_and_shuts_down() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(
            lift_runtime(),
            Box::new(PermissiveInterlock),
            AttachmentRuntimeConfig {
                attachment_id: "fork-1".into(),
                cycle_interval_ms: 5,
            },
            shutdown.clone(),
            None,
        );

        handle
            .send(AttachmentCommand::Action(AttachmentAction::LiftUp))
            .unwrap();

        // Let the task process the command.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(handle.mode(), RuntimeMode::Active);
        assert!(handle.heartbeat().count() > 0);

        shutdown.trigger();
        handle.join().await.unwrap();
    }

    /// The attachment stops with the robot at once and is released with the robot's
    /// E-Stop, not before.
    #[tokio::test]
    async fn the_attachment_stops_and_is_released_with_the_robot() {
        let shutdown = ShutdownSignal::new();
        let (mut publisher, health) = crate::thread::health_channel();
        let (duty_tx, duty_rx) = tokio::sync::watch::channel(DutySample::START);
        let handle = spawn(
            lift_runtime(),
            Box::new(PermissiveInterlock),
            AttachmentRuntimeConfig {
                attachment_id: "fork-1".into(),
                cycle_interval_ms: 5,
            },
            shutdown.clone(),
            Some(RobotStop::new(health, duty_rx)),
        );
        handle
            .send(AttachmentCommand::Action(AttachmentAction::LiftUp))
            .unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(handle.mode(), RuntimeMode::Active);

        // The safety thread grades a stop and the robot latches its E-Stop.
        publisher.publish(crate::thread::RuntimeHealthSnapshot {
            grade: Some(probe_robot::AlarmGrade::Emergency),
            ..crate::thread::RuntimeHealthSnapshot::PERMISSIVE
        });
        duty_tx.send_replace(DutySample {
            fault: probe_robot::RobotFaultState::EmergencyStop,
            ..DutySample::START
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(handle.mode(), RuntimeMode::EStop);

        // The cause clears, but the robot is still latched: the attachment holds.
        publisher.publish(crate::thread::RuntimeHealthSnapshot::PERMISSIVE);
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(handle.mode(), RuntimeMode::EStop);

        // A person clears the robot: the attachment is released with it.
        duty_tx.send_replace(DutySample::START);
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_ne!(handle.mode(), RuntimeMode::EStop);

        shutdown.trigger();
        handle.join().await.unwrap();
    }

    /// A robot stop as the attachment reads it: the safety grade clear, the robot's
    /// E-Stop latched or not.
    fn robot_stop(latched: bool) -> RobotStop {
        let (_publisher, health) = crate::thread::health_channel();
        let fault = if latched {
            probe_robot::RobotFaultState::EmergencyStop
        } else {
            DutySample::START.fault
        };
        let (_tx, duty) = tokio::sync::watch::channel(DutySample {
            fault,
            ..DutySample::START
        });
        RobotStop::new(health, duty)
    }

    /// Runs one cycle over `commands`.
    fn run_cycle(
        rt: &mut AttachmentRuntime,
        robot: &RobotStop,
        held: &mut bool,
        commands: &[AttachmentCommand],
    ) {
        let mut queue = commands.iter().cloned();
        cycle(
            rt,
            &PermissiveInterlock,
            Some(robot),
            held,
            || queue.next(),
            "fork-1",
        );
    }

    #[test]
    fn a_clear_cannot_release_an_attachment_the_robot_holds() {
        let mut rt = lift_runtime();
        let mut held = false;
        let latched = robot_stop(true);
        run_cycle(&mut rt, &latched, &mut held, &[]);
        assert_eq!(rt.mode(), RuntimeMode::EStop);

        // The robot is still latched: the attachment's own Clear and the action after it
        // are refused in the same queue.
        run_cycle(
            &mut rt,
            &latched,
            &mut held,
            &[
                AttachmentCommand::Clear,
                AttachmentCommand::Action(AttachmentAction::LiftUp),
            ],
        );
        assert_eq!(rt.mode(), RuntimeMode::EStop);
        assert_eq!(
            rt.attachment_state(),
            AttachmentState::Idle,
            "the robot's E-Stop still vetoes the action"
        );

        // Released with the robot, the same action runs.
        let released = robot_stop(false);
        run_cycle(
            &mut rt,
            &released,
            &mut held,
            &[AttachmentCommand::Action(AttachmentAction::LiftUp)],
        );
        assert_eq!(rt.attachment_state(), AttachmentState::Working);
    }

    #[test]
    fn an_attachment_stop_of_its_own_clears_while_the_robot_runs() {
        let mut rt = lift_runtime();
        let mut held = false;
        let running = robot_stop(false);
        run_cycle(
            &mut rt,
            &running,
            &mut held,
            &[
                AttachmentCommand::EmergencyStop,
                AttachmentCommand::Clear,
                AttachmentCommand::Action(AttachmentAction::LiftUp),
            ],
        );
        assert_eq!(rt.attachment_state(), AttachmentState::Working);
    }
}

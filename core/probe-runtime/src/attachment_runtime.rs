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
//!   adapter per category; [`LiftActuator`] is the reference implementation.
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
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use crossbeam_channel as cbc;
use probe_attachment::{AttachmentError, AttachmentState, AttachmentType, LiftMotion, LiftPort};
use probe_profile::{ControlProfile, ProfileFamily};

use crate::control_runtime::{ControlRuntime, RuntimeMode};
use crate::control_thread::DutySample;
use crate::error::RuntimeError;
use crate::teleop::{AttachmentAction, TeleopInterlock};
use crate::teleop_interlock::AttachmentSnapshot;
use crate::thread::{Heartbeat, SharedHealth, ShutdownSignal, TickTimer};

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
    heartbeat: Heartbeat,
    command_tx: cbc::Sender<AttachmentCommand>,
    join: Option<tokio::task::JoinHandle<()>>,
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

    /// Heartbeat counter, advanced once per cycle.
    #[must_use]
    pub fn heartbeat(&self) -> &Heartbeat {
        &self.heartbeat
    }

    /// Sends a command to the runtime task (non-blocking).
    ///
    /// # Errors
    /// Returns [`RuntimeError::ChannelClosed`] if the task has stopped and the
    /// command channel is closed.
    pub fn send(&self, cmd: AttachmentCommand) -> Result<(), RuntimeError> {
        self.command_tx
            .try_send(cmd)
            .map_err(|_| RuntimeError::ChannelClosed("attachment-command".into()))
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
        self.health.snapshot().is_full_stop()
            || self.duty.borrow().fault == probe_robot::RobotFaultState::EmergencyStop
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
    let (command_tx, command_rx) = cbc::bounded::<AttachmentCommand>(64);
    let attachment_id = config.attachment_id.clone();

    let hb = heartbeat.clone();
    let ms = mode.clone();
    let join = tokio::spawn(attachment_loop(
        runtime, interlock, config, command_rx, shutdown, hb, ms, robot,
    ));

    AttachmentRuntimeHandle {
        attachment_id,
        mode,
        heartbeat,
        command_tx,
        join: Some(join),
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
    mode: SharedRuntimeMode,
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

    while !shutdown.is_triggered() {
        cycle(
            &mut runtime,
            interlock.as_ref(),
            robot.as_ref(),
            &mut held_by_robot,
            || command_rx.try_recv().ok(),
            &config.attachment_id,
        );
        mode.set(runtime.mode());
        heartbeat.beat();
        tokio::time::sleep(interval).await;
    }

    // Safe rest on shutdown.
    runtime.on_shutdown();
    mode.set(runtime.mode());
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
    use probe_attachment::{LiftCapability, StubLift};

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
    fn shared_runtime_mode_roundtrip() {
        let m = SharedRuntimeMode::new();
        assert_eq!(m.get(), RuntimeMode::Idle);
        m.set(RuntimeMode::Holding);
        assert_eq!(m.get(), RuntimeMode::Holding);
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

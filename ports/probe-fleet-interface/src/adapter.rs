use std::sync::mpsc;

use uuid::Uuid;

use crate::error::AdapterError;
use crate::handover::{InitRobot, RobotAnnounce, SyncRobot};
use crate::state::{RobotStateUpdated, RobotTaskEvent};
use crate::types::{AdapterAck, Capabilities, Interrupt, TaskSpec};

/// Port Trait for robot adapters (ADR-001, ADR-004 §1).
///
/// Core/Plugin code programs against this trait without knowing whether
/// the adapter is a simulator or a real robot (BR-003).
///
/// # Direction
///
/// - **Forward (Core → Robot):** [`dispatch`](Self::dispatch) assigns a task.
/// - **Reverse (Core → Robot):** [`interrupt`](Self::interrupt) intervenes mid-task.
/// - **Events (Robot → Core):** [`subscribe_state`](Self::subscribe_state) and
///   [`subscribe_events`](Self::subscribe_events) deliver state updates and task
///   progress through `std::sync::mpsc` channels.
///
/// # Acknowledgment vs. Result
///
/// `dispatch` and `interrupt` return [`AdapterAck`] — a receipt confirmation.
/// Actual execution outcomes arrive through the event channel (BR-002).
pub trait FleetInterfacePort: Send + Sync {
    /// Unique adapter instance identifier.
    fn adapter_id(&self) -> Uuid;

    /// Robot identifier managed by this adapter.
    fn robot_id(&self) -> Uuid;

    /// Declared capabilities of the robot.
    fn capabilities(&self) -> &Capabilities;

    /// Forward command: dispatch a task to the robot.
    ///
    /// Returns `AdapterAck::Accepted` if the adapter has received the task,
    /// or `AdapterAck::Rejected` if it cannot accept (e.g. busy, no capability).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError`] if the adapter is disconnected or the dispatch fails.
    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError>;

    /// Reverse command: intervene in an ongoing operation, including
    /// cancelling a task (`Interrupt::CancelTask`).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError`] if the adapter is disconnected or the interrupt fails.
    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError>;

    /// Take the robot state receiver (position, battery, mode).
    ///
    /// # Contract
    ///
    /// Normative, part of the semver-stable ports API (ADR-019).
    ///
    /// **Exactly-once**: the underlying `mpsc::Receiver` is created at
    /// construction and taken here. The host calls this once per adapter
    /// instance, during session registration, and holds the receiver for the
    /// adapter's lifetime.
    ///
    /// # Panics
    ///
    /// A second call is a host-side contract violation, not a recoverable
    /// condition: implementations **must panic** (with a message naming the
    /// method) rather than silently mint a fresh channel. A second receiver
    /// would split the event stream and lose updates undetectably.
    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated>;

    /// Take the task-event receiver (started, progress, completed, failed).
    ///
    /// # Panics
    ///
    /// Same exactly-once contract as
    /// [`subscribe_state`](Self::subscribe_state): a second call must panic.
    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent>;

    /// Advance any adapter-internal state by `dt_ms` milliseconds.
    ///
    /// This is an optional hook for adapters that hold an in-process model and
    /// must be stepped on a timer — e.g. an in-process simulator (the test/demo
    /// stub). Real I/O-driven adapters (MQTT, gRPC) are event-driven: the robot
    /// advances itself and pushes state/events through the channels, so they
    /// leave this as the default no-op.
    ///
    /// Keeping it on the trait lets the Fleet runtime drive every robot session
    /// uniformly without knowing whether the robot behind the port is real or
    /// simulated (BR-003 sim-agnostic).
    fn advance(&mut self, _dt_ms: u64) {}

    /// Take the receiver of the robot's announcements: one each time it connects
    /// and after each boot (ADR-088). `None` for a robot that does not announce
    /// itself.
    ///
    /// # Panics
    ///
    /// Same exactly-once contract as
    /// [`subscribe_state`](Self::subscribe_state): a second call that would hand
    /// out another receiver must panic.
    fn subscribe_announce(&self) -> Option<mpsc::Receiver<RobotAnnounce>> {
        None
    }

    /// Hand the robot the fleet's handover for one boot (ADR-088). A robot that
    /// takes no handover answers `Rejected`.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError`] if the adapter is disconnected or the send fails.
    fn init(&mut self, _init: &InitRobot) -> Result<AdapterAck, AdapterError> {
        Ok(AdapterAck::Rejected {
            reason: "this robot takes no handover".to_owned(),
        })
    }

    /// Send the robot one scope of what changes while it runs (ADR-088). A robot
    /// that takes no handover answers `Rejected`.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError`] if the adapter is disconnected or the send fails.
    fn sync(&mut self, _sync: &SyncRobot) -> Result<AdapterAck, AdapterError> {
        Ok(AdapterAck::Rejected {
            reason: "this robot takes no handover".to_owned(),
        })
    }
}

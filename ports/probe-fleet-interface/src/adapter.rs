use std::sync::mpsc;

use uuid::Uuid;

use crate::error::AdapterError;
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

    /// Reverse command: intervene in an ongoing operation.
    ///
    /// `Interrupt::CancelTask` replaces the former `cancel_task` method.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError`] if the adapter is disconnected or the interrupt fails.
    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError>;

    /// Take the robot state receiver (position, battery, mode).
    ///
    /// **One-shot**: the underlying `mpsc::Receiver` is created once at
    /// construction and handed out here. A second call will return the
    /// channel for a *new* internal sender, or may panic depending on the
    /// adapter implementation. Treat this as a `take` semantic — call once
    /// after construction and hold the receiver for the adapter's lifetime.
    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated>;

    /// Take the task-event receiver (started, progress, completed, failed).
    ///
    /// **One-shot**: same `take` semantic as [`subscribe_state`](Self::subscribe_state).
    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent>;
}

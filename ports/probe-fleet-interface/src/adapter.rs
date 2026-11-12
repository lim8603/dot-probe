use std::sync::mpsc;
use std::time::Instant;

use uuid::Uuid;

use crate::counters::RobotCounters;
use crate::error::AdapterError;
use crate::handover::{InitRobot, RobotAnnounce, SyncRobot};
use crate::state::{RobotStateUpdated, RobotTaskEvent};
use crate::types::{AdapterAck, Capabilities, Interrupt, TaskSpec};

/// A robot's answer to a dispatch, in already or still to come.
///
/// Returned by [`FleetInterfacePort::send_dispatch`]: an adapter that waits on
/// the network for the robot's answer sends and hands this back at once, so the
/// caller can serve other work, an emergency stop above all, while the answer is
/// on its way (ADR-015 §11).
#[derive(Debug)]
pub struct DispatchReceipt(Receipt);

#[derive(Debug)]
enum Receipt {
    /// The answer, until taken.
    In(Option<Result<AdapterAck, AdapterError>>),
    /// The answer comes on `answer`, or none comes by `deadline`.
    Due {
        answer: mpsc::Receiver<Result<AdapterAck, AdapterError>>,
        deadline: Instant,
    },
    /// Taken.
    Spent,
}

impl DispatchReceipt {
    /// A receipt holding the answer already.
    #[must_use]
    pub fn answered(answer: Result<AdapterAck, AdapterError>) -> Self {
        Self(Receipt::In(Some(answer)))
    }

    /// A receipt whose answer comes on `answer`. One that has not come by
    /// `deadline` is taken as the robot not answering.
    #[must_use]
    pub fn due(
        answer: mpsc::Receiver<Result<AdapterAck, AdapterError>>,
        deadline: Instant,
    ) -> Self {
        Self(Receipt::Due { answer, deadline })
    }

    /// Takes the answer once it is in, without waiting: `None` while it is
    /// still to come. Past the deadline, or once the adapter dropped the sender,
    /// the answer is [`AdapterError::NotConnected`]. A receipt yields one answer;
    /// later calls return `None`.
    pub fn try_take(&mut self) -> Option<Result<AdapterAck, AdapterError>> {
        let answer = match &mut self.0 {
            Receipt::In(answer) => answer.take(),
            Receipt::Due { answer, deadline } => match answer.try_recv() {
                Ok(answer) => Some(answer),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(no_reply())),
                Err(mpsc::TryRecvError::Empty) if Instant::now() >= *deadline => {
                    Some(Err(no_reply()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            },
            Receipt::Spent => None,
        };
        if answer.is_some() {
            self.0 = Receipt::Spent;
        }
        answer
    }

    /// Waits for the answer, up to the deadline.
    ///
    /// # Errors
    ///
    /// The answer's own error, or [`AdapterError::NotConnected`] when none came
    /// in time or the receipt was already taken.
    pub fn wait(self) -> Result<AdapterAck, AdapterError> {
        match self.0 {
            Receipt::In(Some(answer)) => answer,
            Receipt::Due { answer, deadline } => answer
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|_| Err(no_reply())),
            Receipt::In(None) | Receipt::Spent => Err(no_reply()),
        }
    }
}

fn no_reply() -> AdapterError {
    AdapterError::NotConnected("dispatch: no reply from the robot".into())
}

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

    /// Forward command without waiting for the answer: sends the task and
    /// returns where the robot's answer will come.
    ///
    /// The caller can then serve other work while the answer is on its way: an
    /// emergency stop must not queue behind a dispatch the robot is slow to
    /// answer (ADR-015 §11). The default sends through
    /// [`dispatch`](Self::dispatch) and returns its answer, which suits an
    /// adapter that answers at once; one that waits on the network overrides it.
    fn send_dispatch(&mut self, task: &TaskSpec) -> DispatchReceipt {
        DispatchReceipt::answered(self.dispatch(task))
    }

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

    /// Take the receiver of the robot's lifetime counters: the newest row of its
    /// report chain each time it reports one, and again whenever it connects
    /// (ADR-091). `None` for a robot that does not report them.
    ///
    /// # Panics
    ///
    /// Same exactly-once contract as
    /// [`subscribe_state`](Self::subscribe_state): a second call that would hand
    /// out another receiver must panic.
    fn subscribe_counters(&self) -> Option<mpsc::Receiver<RobotCounters>> {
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn an_answered_receipt_yields_its_answer_once() {
        let mut receipt = DispatchReceipt::answered(Ok(AdapterAck::Accepted));
        assert!(matches!(receipt.try_take(), Some(Ok(AdapterAck::Accepted))));
        assert!(receipt.try_take().is_none());
    }

    #[test]
    fn a_due_receipt_waits_for_its_answer_until_the_deadline() {
        let (tx, rx) = mpsc::channel();
        let mut receipt = DispatchReceipt::due(rx, Instant::now() + Duration::from_mins(1));
        assert!(receipt.try_take().is_none(), "not in yet");
        tx.send(Ok(AdapterAck::Accepted)).unwrap();
        assert!(matches!(receipt.try_take(), Some(Ok(AdapterAck::Accepted))));
        assert!(receipt.try_take().is_none());

        let (_tx, rx) = mpsc::channel();
        let mut late = DispatchReceipt::due(rx, Instant::now());
        assert!(matches!(
            late.try_take(),
            Some(Err(AdapterError::NotConnected(_)))
        ));

        let (tx, rx) = mpsc::channel::<Result<AdapterAck, AdapterError>>();
        drop(tx);
        let dropped = DispatchReceipt::due(rx, Instant::now() + Duration::from_mins(1));
        assert!(matches!(dropped.wait(), Err(AdapterError::NotConnected(_))));
    }
}

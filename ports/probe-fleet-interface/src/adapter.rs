use std::sync::mpsc;
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::counters::{CountersAnswer, CountersCommand, RobotCounters};
use crate::error::AdapterError;
use crate::handover::{InitRobot, RobotAnnounce, SyncRobot};
use crate::pose::{PoseAnswer, PoseGiven, PoseReceipt, PoseRefusal, PoseRefused};
use crate::robot_settings::RobotSettingsReport;
use crate::state::{RobotStateUpdated, RobotTaskEvent};
use crate::stop::{ReleaseAnswer, ReleaseReceipt};
use crate::types::{AdapterAck, Capabilities, Interrupt, TaskSpec};

/// A robot's answer to a dispatch, in already or still to come.
///
/// Returned by [`FleetInterfacePort::send_dispatch`]: an adapter that waits on
/// the network for the robot's answer sends and hands this back at once, so the
/// caller can serve other work, an emergency stop above all, while the answer is
/// on its way (ADR-015 §11).
#[derive(Debug)]
pub struct DispatchReceipt(Receipt<AdapterAck>);

/// A robot's answer to a counters command, in already or still to come.
///
/// Returned by [`FleetInterfacePort::send_counters`] for the same reason as a
/// [`DispatchReceipt`]: the caller does not wait on the robot.
#[derive(Debug)]
pub struct CountersReceipt(Receipt<CountersAnswer>);

#[derive(Debug)]
enum Receipt<T> {
    /// The answer, until taken.
    In(Option<Result<T, AdapterError>>),
    /// The answer comes on `answer`, or none comes by `deadline`.
    Due {
        answer: mpsc::Receiver<Result<T, AdapterError>>,
        deadline: Instant,
    },
    /// Taken.
    Spent,
}

impl<T> Receipt<T> {
    fn try_take(
        &mut self,
        now: Instant,
        no_reply: fn() -> AdapterError,
    ) -> Option<Result<T, AdapterError>> {
        let answer = match self {
            Self::In(answer) => answer.take(),
            Self::Due { answer, deadline } => match answer.try_recv() {
                Ok(answer) => Some(answer),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(no_reply())),
                Err(mpsc::TryRecvError::Empty) if now >= *deadline => Some(Err(no_reply())),
                Err(mpsc::TryRecvError::Empty) => None,
            },
            Self::Spent => None,
        };
        if answer.is_some() {
            *self = Self::Spent;
        }
        answer
    }

    fn wait(self, no_reply: fn() -> AdapterError) -> Result<T, AdapterError> {
        match self {
            Self::In(Some(answer)) => answer,
            Self::Due { answer, deadline } => answer
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|_| Err(no_reply())),
            Self::In(None) | Self::Spent => Err(no_reply()),
        }
    }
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
        self.try_take_at(Instant::now())
    }

    /// Takes the answer as [`try_take`](Self::try_take) does, holding the
    /// deadline against `now`: a caller on a clock of its own judges the wait by
    /// that clock.
    pub fn try_take_at(&mut self, now: Instant) -> Option<Result<AdapterAck, AdapterError>> {
        self.0.try_take(now, no_dispatch_reply)
    }

    /// Waits for the answer, up to the deadline.
    ///
    /// # Errors
    ///
    /// The answer's own error, or [`AdapterError::NotConnected`] when none came
    /// in time or the receipt was already taken.
    pub fn wait(self) -> Result<AdapterAck, AdapterError> {
        self.0.wait(no_dispatch_reply)
    }
}

impl CountersReceipt {
    /// A receipt holding the answer already.
    #[must_use]
    pub fn answered(answer: Result<CountersAnswer, AdapterError>) -> Self {
        Self(Receipt::In(Some(answer)))
    }

    /// A receipt whose answer comes on `answer`. One that has not come by
    /// `deadline` is taken as the robot not answering.
    #[must_use]
    pub fn due(
        answer: mpsc::Receiver<Result<CountersAnswer, AdapterError>>,
        deadline: Instant,
    ) -> Self {
        Self(Receipt::Due { answer, deadline })
    }

    /// Takes the answer once it is in, without waiting, as
    /// [`DispatchReceipt::try_take`] does.
    pub fn try_take(&mut self) -> Option<Result<CountersAnswer, AdapterError>> {
        self.0.try_take(Instant::now(), no_counters_reply)
    }

    /// Waits for the answer, up to the deadline.
    ///
    /// # Errors
    ///
    /// The answer's own error, or [`AdapterError::NotConnected`] when none came
    /// in time or the receipt was already taken.
    pub fn wait(self) -> Result<CountersAnswer, AdapterError> {
        self.0.wait(no_counters_reply)
    }
}

fn no_dispatch_reply() -> AdapterError {
    AdapterError::NotConnected("dispatch: no reply from the robot".into())
}

fn no_counters_reply() -> AdapterError {
    AdapterError::NotConnected("counters: no reply from the robot".into())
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

    /// Take the receiver of the robot's reports on the settings it was handed: one
    /// whenever it connects and each time it changes (ADR-088). `None` for a robot
    /// that does not report on them.
    ///
    /// # Panics
    ///
    /// Same exactly-once contract as
    /// [`subscribe_state`](Self::subscribe_state): a second call that would hand
    /// out another receiver must panic.
    fn subscribe_settings(&self) -> Option<mpsc::Receiver<RobotSettingsReport>> {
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

    /// Send the robot a command on its lifetime counters and return where its
    /// answer will come, without waiting for it (ADR-091). The caller checks
    /// first that the robot announces the command's
    /// [`feature`](CountersCommand::feature): a robot that does not carry it may
    /// not answer at all, which reads as not connected. The default answers
    /// [`CountersAnswer::Unsupported`] at once, for a robot that keeps no
    /// counters.
    fn send_counters(&mut self, _command: &CountersCommand) -> CountersReceipt {
        CountersReceipt::answered(Ok(CountersAnswer::Unsupported(
            "this robot carries no counters commands".to_owned(),
        )))
    }

    /// How long the fleet lets the robot stay silent before it takes it for lost, told
    /// before the robot is first judged and again whenever it changes. An adapter whose
    /// robot names how often it reports judges that by it; the default leaves it.
    fn set_offline_after(&mut self, _offline_after: Duration) {}

    /// The time within which the robot's next report is in while nothing is wrong, where the
    /// robot names how far apart its reports are; `None` for one that reports steadily, many
    /// times within any threshold. Read again with each report, as it may change with what
    /// the robot is at. A gap shorter than this is no word of a lost robot or a bad link.
    fn reports_within(&self) -> Option<Duration> {
        None
    }

    /// Whether the robot can be told where it stands ([`send_pose`](Self::send_pose));
    /// `None` where only asking it would show.
    fn takes_pose(&self) -> Option<bool> {
        Some(false)
    }

    /// Tell the robot where a person says it stands, without waiting for its answer, which
    /// comes on the receipt. A place given takes the place of the one before: the robot is
    /// not told that one again, and its answer is dropped. See ADR-011.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError`] if the adapter is disconnected or the send fails.
    fn send_pose(&mut self, _given: &PoseGiven) -> Result<PoseReceipt, AdapterError> {
        let refused = PoseRefused::because(PoseRefusal::NotSupported);
        Ok(PoseReceipt::answered(PoseAnswer::Refused(refused)))
    }

    /// Ask the robot to let go of the emergency stop the fleet raised and to stand on, held
    /// until a [`Resume`](Interrupt::Resume), without waiting for its answer, which comes on
    /// the receipt: an emergency stop must not queue behind it. A robot something else keeps
    /// stopped refuses and changes nothing; one with no such stop is held all the same. The
    /// default is that of a robot that does not know the request. See ADR-088.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError`] if the adapter is disconnected or the send fails.
    fn release_stop(&mut self) -> Result<ReleaseReceipt, AdapterError> {
        Ok(ReleaseReceipt::answered(ReleaseAnswer::Refused(None)))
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

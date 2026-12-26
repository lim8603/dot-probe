//! Letting go of an emergency stop the fleet raised, and what the robot answers.
//!
//! The robot stands on, held as by a [`Pause`](crate::Interrupt::Pause): nothing moves
//! until a [`Resume`](crate::Interrupt::Resume). See ADR-088.

use std::sync::mpsc;

/// What else keeps a robot stopped, which only a person at the robot clears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StopKeeps {
    /// A wired emergency stop.
    EstopInput,
    /// The hardware's protective stop.
    HwProtective,
    Fault,
}

impl StopKeeps {
    const ALL: [Self; 3] = [Self::EstopInput, Self::HwProtective, Self::Fault];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::EstopInput => "estop_input",
            Self::HwProtective => "hw_protective",
            Self::Fault => "fault",
        }
    }

    /// The cause `code` names, if it is one of these.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|keeps| keeps.code() == code)
    }
}

/// What a robot says as it is asked to let go of the fleet's emergency stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseAnswer {
    /// It has no such stop any more and stands held.
    Taken,
    /// It changed nothing. `None`: it names no cause of these, as one that does not know
    /// the request.
    Refused(Option<StopKeeps>),
}

/// Where a robot's answer to one release comes.
///
/// It has no deadline of its own: how long to wait is the caller's to say. Once it is
/// dropped, a late answer is not taken for that of a later release.
#[derive(Debug)]
pub struct ReleaseReceipt(mpsc::Receiver<ReleaseAnswer>);

impl ReleaseReceipt {
    /// A receipt with its answer in already.
    #[must_use]
    pub fn answered(answer: ReleaseAnswer) -> Self {
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(answer);
        Self(rx)
    }

    /// A receipt whose answer comes on `answer`.
    #[must_use]
    pub const fn due(answer: mpsc::Receiver<ReleaseAnswer>) -> Self {
        Self(answer)
    }

    /// The answer, without waiting; `None` where it is not in, or was taken.
    #[must_use]
    pub fn try_take(&self) -> Option<ReleaseAnswer> {
        self.0.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_keeps_a_robot_stopped_is_read_back_from_its_code() {
        for keeps in StopKeeps::ALL {
            assert_eq!(StopKeeps::from_code(keeps.code()), Some(keeps));
        }
        assert_eq!(StopKeeps::from_code("unknown interrupt kind"), None);
    }

    #[test]
    fn a_receipt_gives_its_answer_once() {
        let receipt = ReleaseReceipt::answered(ReleaseAnswer::Taken);
        assert_eq!(receipt.try_take(), Some(ReleaseAnswer::Taken));
        assert_eq!(receipt.try_take(), None);
    }
}

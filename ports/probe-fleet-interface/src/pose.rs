//! Where a person says a robot stands, and what the robot answers.
//!
//! Whether to take the place is the robot's to decide, and taking it is not having found
//! itself there: that is what
//! [`RobotStateUpdated::localized`](crate::RobotStateUpdated::localized) says afterwards.
//! See ADR-011.

use std::sync::mpsc;

/// Where a person says a robot stands.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseGiven {
    /// m.
    pub x: f64,
    /// m.
    pub y: f64,
    /// rad.
    pub theta: f64,
    /// The map the three are in ([`LayoutRef::map`](crate::LayoutRef::map)).
    pub map: String,
}

/// Why a robot refused a place, where it says so by a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PoseRefusal {
    /// It knows where it is, and the place is too far from there or turned too far, by its
    /// own measure.
    TooFar,
    /// It does not use that map.
    OtherMap,
    WhileDriving,
    /// Its localization takes no place from outside.
    NotSupported,
    /// A value is missing or is no number.
    Invalid,
}

impl PoseRefusal {
    const ALL: [Self; 5] = [
        Self::TooFar,
        Self::OtherMap,
        Self::WhileDriving,
        Self::NotSupported,
        Self::Invalid,
    ];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::TooFar => "pose_too_far",
            Self::OtherMap => "pose_other_map",
            Self::WhileDriving => "pose_while_driving",
            Self::NotSupported => "pose_not_supported",
            Self::Invalid => "pose_invalid",
        }
    }

    /// The refusal `code` names, if it is one of these.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|refusal| refusal.code() == code)
    }
}

/// How far a place is from where the robot measures itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoseOff {
    pub mm: u32,
    /// 0 to 3142: the turn between the two headings, whichever way.
    pub mrad: u32,
}

/// All a robot said of why it refused a place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PoseRefused {
    pub refusal: Option<PoseRefusal>,
    pub off: Option<PoseOff>,
    /// The robot's own words, where it gives those.
    pub text: Option<String>,
}

impl PoseRefused {
    /// A refusal with nothing to it but its code.
    #[must_use]
    pub const fn because(refusal: PoseRefusal) -> Self {
        Self {
            refusal: Some(refusal),
            off: None,
            text: None,
        }
    }
}

/// What a robot says to a place it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoseAnswer {
    /// It has the place and is at it; its answer is still to come.
    Working,
    Taken,
    Refused(PoseRefused),
}

/// What a robot says to one place it was given, as it comes.
///
/// It has no deadline of its own: how long to wait is the caller's to say, and one that is
/// dropped waits no longer.
#[derive(Debug)]
pub struct PoseReceipt(mpsc::Receiver<PoseAnswer>);

impl PoseReceipt {
    /// A receipt with its answer in already.
    #[must_use]
    pub fn answered(answer: PoseAnswer) -> Self {
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(answer);
        Self(rx)
    }

    /// A receipt whose answers come on `answers`.
    #[must_use]
    pub const fn due(answers: mpsc::Receiver<PoseAnswer>) -> Self {
        Self(answers)
    }

    /// The next the robot said, without waiting; `None` where nothing new is in.
    #[must_use]
    pub fn try_next(&self) -> Option<PoseAnswer> {
        self.0.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_read_back_from_its_code() {
        for refusal in PoseRefusal::ALL {
            assert_eq!(PoseRefusal::from_code(refusal.code()), Some(refusal));
        }
        assert_eq!(PoseRefusal::from_code("unknown interrupt kind"), None);
    }

    #[test]
    fn a_receipt_gives_each_answer_once_and_in_order() {
        let (tx, rx) = mpsc::channel();
        let receipt = PoseReceipt::due(rx);
        assert_eq!(receipt.try_next(), None, "not in yet");
        tx.send(PoseAnswer::Working).unwrap();
        tx.send(PoseAnswer::Taken).unwrap();
        drop(tx);
        assert_eq!(receipt.try_next(), Some(PoseAnswer::Working));
        assert_eq!(receipt.try_next(), Some(PoseAnswer::Taken));
        assert_eq!(receipt.try_next(), None);
    }
}

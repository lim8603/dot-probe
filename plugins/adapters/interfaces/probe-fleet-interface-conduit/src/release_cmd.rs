//! Asking a robot over conduit to let go of the fleet's emergency stop, and waiting for its
//! answer off to the side: a new emergency stop must not wait for it. See ADR-088.

use probe_fleet_interface::{AdapterError, ReleaseAnswer, ReleaseReceipt, StopKeeps};
use uuid::Uuid;

use crate::one_reply::OneReply;
use crate::pb;

/// The answer of a robot to the last release it was asked for.
#[derive(Clone, Default)]
pub struct ReleaseReplies(OneReply<ReleaseAnswer>);

impl std::fmt::Debug for ReleaseReplies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReleaseReplies").finish_non_exhaustive()
    }
}

impl ReleaseReplies {
    /// Asks by `publish` and returns where the answer will come.
    ///
    /// # Errors
    ///
    /// The error of `publish`: nothing was sent.
    pub fn send(
        &self,
        publish: impl FnOnce(&pb::InterruptRequest) -> Result<(), AdapterError>,
    ) -> Result<ReleaseReceipt, AdapterError> {
        let request = pb::InterruptRequest {
            request_id: Uuid::new_v4().to_string(),
            kind: pb::InterruptKind::ReleaseStop.into(),
            ..pb::InterruptRequest::default()
        };
        self.0.send(&request, publish).map(ReleaseReceipt::due)
    }

    /// Hands `ack` on if it answers the release asked for last, and says whether it does.
    pub(crate) fn deliver(&self, ack: &pb::InterruptAck) -> bool {
        self.0.deliver(ack, |ack| {
            if ack.accepted {
                ReleaseAnswer::Taken
            } else {
                ReleaseAnswer::Refused(StopKeeps::from_code(&ack.reason))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(replies: &ReleaseReplies) -> (String, ReleaseReceipt) {
        let mut id = String::new();
        let receipt = replies.send(|request| {
            assert_eq!(request.kind(), pb::InterruptKind::ReleaseStop);
            id.clone_from(&request.request_id);
            Ok(())
        });
        (id, receipt.unwrap())
    }

    fn ack(request_id: &str, reason: &str) -> pb::InterruptAck {
        pb::InterruptAck {
            request_id: request_id.to_owned(),
            accepted: reason.is_empty(),
            reason: reason.to_owned(),
            ..pb::InterruptAck::default()
        }
    }

    /// A robot that does not know the request refuses it in words of its own: it is told
    /// apart from one that something else keeps stopped.
    #[test]
    fn each_answer_reaches_the_fleet_as_the_robot_means_it() {
        for (reason, answer) in [
            ("", ReleaseAnswer::Taken),
            (
                "estop_input",
                ReleaseAnswer::Refused(Some(StopKeeps::EstopInput)),
            ),
            (
                "hw_protective",
                ReleaseAnswer::Refused(Some(StopKeeps::HwProtective)),
            ),
            ("fault", ReleaseAnswer::Refused(Some(StopKeeps::Fault))),
            ("unknown interrupt kind", ReleaseAnswer::Refused(None)),
        ] {
            let replies = ReleaseReplies::default();
            let (id, receipt) = asked(&replies);
            assert_eq!(receipt.try_take(), None);
            assert!(replies.deliver(&ack(&id, reason)));
            assert_eq!(receipt.try_take(), Some(answer), "{reason}");
        }
    }

    /// The robot may have been stopped again since it answered the release before.
    #[test]
    fn a_late_answer_is_not_taken_for_that_of_a_later_release() {
        let replies = ReleaseReplies::default();
        let (first, _) = asked(&replies);
        let (_, second) = asked(&replies);
        assert!(!replies.deliver(&ack(&first, "")));
        assert_eq!(second.try_take(), None);
    }
}

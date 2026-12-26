//! Telling a robot where it stands over conduit, and waiting for its answer off to the side:
//! the adapter goes on with the robot's other interrupts meanwhile. See ADR-011.

use std::sync::{Arc, Mutex, PoisonError, mpsc};

use probe_fleet_interface::{
    AdapterError, PoseAnswer, PoseGiven, PoseOff, PoseReceipt, PoseRefusal, PoseRefused,
};
use uuid::Uuid;

use crate::pb;

/// The answer of a robot to the last place it was given.
///
/// One at a time: a place given takes the place of the one before, whose answer is dropped
/// should it still come.
#[derive(Clone, Default)]
pub struct PoseReplies(Arc<Mutex<Option<Awaited>>>);

struct Awaited {
    request_id: String,
    answer: mpsc::Sender<PoseAnswer>,
}

impl std::fmt::Debug for PoseReplies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoseReplies").finish_non_exhaustive()
    }
}

impl PoseReplies {
    /// Sends `given` by `publish` and returns where the answer will come.
    ///
    /// # Errors
    ///
    /// The error of `publish`: nothing was sent.
    pub fn send(
        &self,
        given: &PoseGiven,
        publish: impl FnOnce(&pb::InterruptRequest) -> Result<(), AdapterError>,
    ) -> Result<PoseReceipt, AdapterError> {
        let request = pb::InterruptRequest {
            request_id: Uuid::new_v4().to_string(),
            kind: pb::InterruptKind::SetPose.into(),
            pose_x_m: Some(given.x),
            pose_y_m: Some(given.y),
            pose_theta_rad: Some(given.theta),
            pose_map: Some(given.map.clone()),
            ..pb::InterruptRequest::default()
        };
        let (answer, answers) = mpsc::channel();
        // Before it is sent, so that a fast answer finds its place.
        *self.awaited() = Some(Awaited {
            request_id: request.request_id.clone(),
            answer,
        });
        publish(&request).inspect_err(|_| *self.awaited() = None)?;
        Ok(PoseReceipt::due(answers))
    }

    /// Hands `ack` on if it answers the place given last, and says whether it does.
    pub(crate) fn deliver(&self, ack: &pb::InterruptAck) -> bool {
        let answers = |awaited: &mut Awaited| awaited.request_id == ack.request_id;
        let awaited = self.awaited().take_if(answers);
        let Some(awaited) = awaited else {
            return false;
        };
        let _ = awaited.answer.send(answer_of(ack));
        true
    }

    fn awaited(&self) -> std::sync::MutexGuard<'_, Option<Awaited>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A robot that does not know the order refuses it in words of its own: it cannot be given
/// a place.
fn answer_of(ack: &pb::InterruptAck) -> PoseAnswer {
    if ack.accepted {
        return PoseAnswer::Taken;
    }
    let refusal = PoseRefusal::from_code(&ack.reason);
    PoseAnswer::Refused(PoseRefused {
        refusal: Some(refusal.unwrap_or(PoseRefusal::NotSupported)),
        off: ack
            .pose_off_mm
            .zip(ack.pose_off_mrad)
            .map(|(mm, mrad)| PoseOff { mm, mrad }),
        text: Some(ack.reason.clone()).filter(|text| refusal.is_none() && !text.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(x: f64) -> PoseGiven {
        PoseGiven {
            x,
            y: 2.0,
            theta: 0.5,
            map: "floor".to_owned(),
        }
    }

    /// Sends `given(x)` and returns the id it went out under with its receipt.
    fn sent(replies: &PoseReplies, x: f64) -> (String, PoseReceipt) {
        let mut id = String::new();
        let receipt = replies.send(&given(x), |request| {
            assert_eq!(request.kind(), pb::InterruptKind::SetPose);
            let place = (request.pose_x_m, request.pose_y_m, request.pose_theta_rad);
            assert_eq!(place, (Some(x), Some(2.0), Some(0.5)));
            assert_eq!(request.pose_map.as_deref(), Some("floor"));
            id.clone_from(&request.request_id);
            Ok(())
        });
        (id, receipt.unwrap())
    }

    fn refused(request_id: &str, reason: &str) -> pb::InterruptAck {
        pb::InterruptAck {
            request_id: request_id.to_owned(),
            reason: reason.to_owned(),
            ..pb::InterruptAck::default()
        }
    }

    #[test]
    fn each_refusal_reaches_the_fleet_with_what_came_with_it() {
        for code in [
            "pose_too_far",
            "pose_other_map",
            "pose_while_driving",
            "pose_not_supported",
            "pose_invalid",
        ] {
            let replies = PoseReplies::default();
            let (id, receipt) = sent(&replies, 1.0);
            assert_eq!(receipt.try_next(), None);
            let off = (code == "pose_too_far").then_some((2_400, 100));
            assert!(replies.deliver(&pb::InterruptAck {
                pose_off_mm: off.map(|(mm, _)| mm),
                pose_off_mrad: off.map(|(_, mrad)| mrad),
                ..refused(&id, code)
            }));
            let expected = PoseRefused {
                refusal: PoseRefusal::from_code(code),
                off: off.map(|(mm, mrad)| PoseOff { mm, mrad }),
                text: None,
            };
            assert_eq!(receipt.try_next(), Some(PoseAnswer::Refused(expected)));
        }
    }

    #[test]
    fn a_robot_that_does_not_know_the_order_cannot_be_given_a_place() {
        let replies = PoseReplies::default();
        let (id, receipt) = sent(&replies, 1.0);
        assert!(replies.deliver(&refused(&id, "unknown interrupt kind")));
        let expected = PoseRefused {
            text: Some("unknown interrupt kind".to_owned()),
            ..PoseRefused::because(PoseRefusal::NotSupported)
        };
        assert_eq!(receipt.try_next(), Some(PoseAnswer::Refused(expected)));
    }

    #[test]
    fn a_place_given_takes_the_place_of_the_one_before() {
        let replies = PoseReplies::default();
        let (first, old) = sent(&replies, 1.0);
        let (second, new) = sent(&replies, 3.0);
        assert!(!replies.deliver(&refused(&first, "pose_too_far")));
        assert!(!replies.deliver(&refused("another interrupt's", "")));
        assert!(replies.deliver(&pb::InterruptAck {
            request_id: second.clone(),
            accepted: true,
            ..pb::InterruptAck::default()
        }));
        assert_eq!(old.try_next(), None);
        assert_eq!(new.try_next(), Some(PoseAnswer::Taken));
        assert!(!replies.deliver(&refused(&second, "")), "answered once");
    }
}

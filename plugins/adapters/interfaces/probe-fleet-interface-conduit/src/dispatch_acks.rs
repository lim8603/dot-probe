//! The robot's answers to dispatches, each handed to the dispatch it answers.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use probe_fleet_interface::{AdapterAck, AdapterError};
use uuid::Uuid;

use super::{DISPATCH_ACK_TIMEOUT, RECEIPT_SLACK, ack_of, pb};

/// How long after a dispatch was given up on its answer may still come: the broker keeps it
/// for a robot or a fleet that is away.
const LATE_ANSWER_WITHIN: Duration = Duration::from_hours(1);

/// Where one dispatch's ack goes, and when the place is let go if none came.
type AckPlace = (mpsc::Sender<Result<AdapterAck, AdapterError>>, Instant);

/// The robot's dispatch acks, handed to the dispatch each answers by task id.
///
/// Over pub/sub the ack comes back on a topic of its own. Several dispatches may
/// await their acks at once (`send_dispatch` returns before the ack), so each
/// waits on a channel of its own instead of all reading one stream and taking
/// one another's. An ack no dispatch awaits, one given up on, is dropped.
///
/// An ack names its task and not the try. Of a task sent again, as many refusals as tries
/// were given up on may be to those, and the robot may take the later: each is handed on as
/// no answer, which leaves the task with the robot until that is known. The robot takes the
/// task whichever try it says so of.
#[derive(Clone, Default)]
pub struct DispatchAcks(Arc<Mutex<Awaited>>);

#[derive(Default)]
struct Awaited {
    places: HashMap<String, AckPlace>,
    /// The tasks dispatches of which were given up on with no ack in since: how many, and
    /// when the last was.
    given_up: HashMap<String, (u32, Instant)>,
}

impl Awaited {
    /// Whether `ack` may answer a try given up on, which is then one fewer to come. The
    /// robot answers in turn, so once it took the task none of an earlier try follows.
    fn answers_earlier(&mut self, ack: &pb::DispatchAck) -> bool {
        let Some((tries, _)) = self.given_up.get_mut(&ack.task_id) else {
            return false;
        };
        *tries -= 1;
        if *tries == 0 || ack.accepted {
            self.given_up.remove(&ack.task_id);
        }
        true
    }
}

impl std::fmt::Debug for DispatchAcks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DispatchAcks").finish_non_exhaustive()
    }
}

impl DispatchAcks {
    /// Where the ack to the dispatch of `task_id` will come. Called before the
    /// dispatch is sent, so a fast ack finds its place.
    #[must_use]
    pub fn expect(&self, task_id: Uuid) -> mpsc::Receiver<Result<AdapterAck, AdapterError>> {
        let (tx, rx) = mpsc::channel();
        let now = Instant::now();
        let task = task_id.to_string();
        let mut awaited = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Awaited { places, given_up } = &mut *awaited;
        // Places given up on are let go here rather than kept forever.
        let over = places.extract_if(|id, (_, until)| *until <= now || *id == task);
        for (id, _) in over {
            let (tries, at) = given_up.entry(id).or_insert((0, now));
            (*tries, *at) = (tries.saturating_add(1), now);
        }
        given_up.retain(|_, (_, at)| now.duration_since(*at) < LATE_ANSWER_WITHIN);
        places.insert(task, (tx, now + DISPATCH_ACK_TIMEOUT + RECEIPT_SLACK));
        rx
    }

    /// Hands `ack` to the dispatch awaiting it.
    pub(crate) fn deliver(&self, ack: pb::DispatchAck) {
        let mut awaited = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let earlier = awaited.answers_earlier(&ack);
        let place = awaited.places.remove(&ack.task_id);
        drop(awaited);
        let Some((tx, _)) = place else {
            return;
        };
        let answer = if earlier && !ack.accepted {
            Err(AdapterError::NotConnected(format!(
                "dispatch: a refusal that may be of an earlier try: {}",
                ack.reason
            )))
        } else {
            Ok(ack_of(ack.accepted, ack.reason))
        };
        let _ = tx.send(answer);
    }

    /// Lets go of the place for `task_id`: its dispatch was never sent.
    pub fn forget(&self, task_id: Uuid) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .places
            .remove(&task_id.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ack(task: Uuid, accepted: bool) -> pb::DispatchAck {
        pb::DispatchAck {
            task_id: task.to_string(),
            accepted,
            reason: String::new(),
        }
    }

    fn is_no_answer(rx: &mpsc::Receiver<Result<AdapterAck, AdapterError>>) -> bool {
        matches!(rx.try_recv(), Ok(Err(AdapterError::NotConnected(_))))
    }

    fn is_refusal(rx: &mpsc::Receiver<Result<AdapterAck, AdapterError>>) -> bool {
        matches!(rx.try_recv(), Ok(Ok(AdapterAck::Rejected { .. })))
    }

    /// The first refusal of a task sent again may be of the try given up on: it is no answer.
    /// The one after that is a refusal, as is any of a task sent once.
    #[test]
    fn a_refusal_that_may_be_of_an_earlier_try_is_no_answer_once() {
        let acks = DispatchAcks::default();
        let (task, other) = (Uuid::new_v4(), Uuid::new_v4());
        drop(acks.expect(task));
        let again = acks.expect(task);
        let once = acks.expect(other);
        acks.deliver(ack(task, false));
        acks.deliver(ack(other, false));
        assert!(is_no_answer(&again));
        assert!(is_refusal(&once));

        let third = acks.expect(task);
        acks.deliver(ack(task, false));
        assert!(is_refusal(&third));
    }

    /// Two tries given up on may each still be refused: neither answers the third, and the
    /// refusal after them does.
    #[test]
    fn as_many_refusals_are_no_answer_as_tries_were_given_up_on() {
        let acks = DispatchAcks::default();
        let task = Uuid::new_v4();
        drop(acks.expect(task));
        drop(acks.expect(task));
        for nth in 0..2 {
            let again = acks.expect(task);
            acks.deliver(ack(task, false));
            assert!(is_no_answer(&again), "refusal {nth}");
        }
        let last = acks.expect(task);
        acks.deliver(ack(task, false));
        assert!(is_refusal(&last));
    }

    /// The robot has the task whichever try it took, and the ack to a try given up on that
    /// came while none was awaited leaves nothing to mistake.
    #[test]
    fn an_answer_that_is_in_leaves_the_next_try_its_own() {
        for late in [false, true] {
            let acks = DispatchAcks::default();
            let task = Uuid::new_v4();
            drop(acks.expect(task));
            if late {
                acks.deliver(ack(task, false));
            } else {
                let again = acks.expect(task);
                acks.deliver(ack(task, true));
                assert!(matches!(again.try_recv(), Ok(Ok(AdapterAck::Accepted))));
            }
            let next = acks.expect(task);
            acks.deliver(ack(task, false));
            assert!(is_refusal(&next), "late: {late}");
        }
    }

    /// A dispatch that never went out has no answer to come.
    #[test]
    fn a_dispatch_that_was_never_sent_leaves_no_answer_to_come() {
        let acks = DispatchAcks::default();
        let task = Uuid::new_v4();
        drop(acks.expect(task));
        acks.forget(task);
        let next = acks.expect(task);
        acks.deliver(ack(task, false));
        assert!(is_refusal(&next));
    }
}

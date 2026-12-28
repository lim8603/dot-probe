//! The answer to the last of a robot's interrupts of one kind, waited for off to the side:
//! the adapter goes on with the robot's other interrupts meanwhile.

use std::sync::{Arc, Mutex, PoisonError, mpsc};

use probe_fleet_interface::AdapterError;

use crate::pb;

/// One interrupt at a time: the next takes the place of the one before, whose answer is
/// dropped should it still come.
pub(crate) struct OneReply<A>(Arc<Mutex<Option<Awaited<A>>>>);

struct Awaited<A> {
    request_id: String,
    answer: mpsc::Sender<A>,
}

impl<A> Default for OneReply<A> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<A> Clone for OneReply<A> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<A> OneReply<A> {
    /// Sends `request` by `publish` and returns where the answer will come.
    ///
    /// # Errors
    ///
    /// The error of `publish`: nothing was sent.
    pub(crate) fn send(
        &self,
        request: &pb::InterruptRequest,
        publish: impl FnOnce(&pb::InterruptRequest) -> Result<(), AdapterError>,
    ) -> Result<mpsc::Receiver<A>, AdapterError> {
        let (answer, answers) = mpsc::channel();
        // Before it is sent, so that a fast answer finds its place.
        *self.awaited() = Some(Awaited {
            request_id: request.request_id.clone(),
            answer,
        });
        publish(request).inspect_err(|_| {
            // Its own place alone: another may have been sent since.
            let _ = (self.awaited()).take_if(|a| a.request_id == request.request_id);
        })?;
        Ok(answers)
    }

    /// Hands `ack` on as `read` has it if it answers the interrupt sent last, and says
    /// whether it does.
    pub(crate) fn deliver(
        &self,
        ack: &pb::InterruptAck,
        read: impl FnOnce(&pb::InterruptAck) -> A,
    ) -> bool {
        let answers = |awaited: &mut Awaited<A>| awaited.request_id == ack.request_id;
        let awaited = self.awaited().take_if(answers);
        let Some(awaited) = awaited else {
            return false;
        };
        let _ = awaited.answer.send(read(ack));
        true
    }

    fn awaited(&self) -> std::sync::MutexGuard<'_, Option<Awaited<A>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

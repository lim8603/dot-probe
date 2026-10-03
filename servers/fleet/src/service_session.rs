//! The service session Solution opens before it works with the fleet (ADR-084).
//!
//! Solution's `InitFleet`, `SyncFleet` and `ShutdownFleet` are independent calls,
//! and one sent in an earlier session can arrive after a later one has begun: a
//! slow start of the same solution, or a send from the solution the fleet served
//! before. The session id names the round a request belongs to, and the fleet
//! takes only its current one. Sessions live in memory: a restarted fleet knows
//! none and refuses every id until Solution opens a new one.

use uuid::Uuid;

/// The refusal token for a request outside the fleet's current session.
pub const STALE_SESSION: &str = "stale_session";

/// The refusal token for a `SyncFleet` that came before its session's
/// `InitFleet` finished.
pub const SESSION_NOT_READY: &str = "session_not_ready";

/// What a request needs of the session it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// A part of `InitFleet`: the current session, not yet stopped.
    Start,
    /// `SyncFleet`: the current session, not stopped, its `InitFleet` done.
    Ready,
    /// `ShutdownFleet`: the current session, asked again while it drains.
    Stop,
}

#[derive(Debug)]
struct Current {
    id: Uuid,
    owner: String,
    /// Its `InitFleet` has finished.
    ready: bool,
    /// Its first `InitFleet` has installed the live layer.
    layer_set: bool,
    /// A stop began: the session changes no more state.
    stopped: bool,
}

/// The fleet's current session, if any.
#[derive(Debug, Default)]
pub struct Sessions {
    current: Option<Current>,
}

impl Sessions {
    /// Open a new session for `owner`, closing the one before; its id.
    pub fn open(&mut self, owner: &str) -> Uuid {
        let id = Uuid::new_v4();
        self.current = Some(Current {
            id,
            owner: owner.to_owned(),
            ready: false,
            layer_set: false,
            stopped: false,
        });
        id
    }

    /// Whether a request of `owner` in session `id` may act under `gate`.
    ///
    /// # Errors
    /// The refusal, led by [`STALE_SESSION`] or [`SESSION_NOT_READY`].
    pub fn admit(&self, id: Uuid, owner: &str, gate: Gate) -> Result<(), String> {
        let stale = |why: &str| Err(format!("{STALE_SESSION}: session {id} {why}"));
        let Some(current) = &self.current else {
            return stale("is unknown: the fleet has no session open");
        };
        if current.id != id {
            return stale("is not the fleet's current session");
        }
        if current.owner != owner {
            return stale(&format!("belongs to solution {}", current.owner));
        }
        match gate {
            Gate::Stop => Ok(()),
            _ if current.stopped => stale("has stopped"),
            Gate::Ready if !current.ready => Err(format!(
                "{SESSION_NOT_READY}: session {id} has not finished its InitFleet"
            )),
            Gate::Start | Gate::Ready => Ok(()),
        }
    }

    /// The solution the current session serves.
    #[must_use]
    pub fn owner(&self) -> Option<&str> {
        self.current.as_ref().map(|c| c.owner.as_str())
    }

    /// Session `id`'s `InitFleet` has finished.
    pub fn mark_ready(&mut self, id: Uuid) {
        if let Some(current) = self.current.as_mut().filter(|c| c.id == id) {
            current.ready = true;
        }
    }

    /// Whether this is session `id`'s first live layer, which is installed
    /// whatever came before; marks it taken.
    pub fn claim_first_layer(&mut self, id: Uuid) -> bool {
        match self.current.as_mut().filter(|c| c.id == id) {
            Some(current) => !std::mem::replace(&mut current.layer_set, true),
            None => false,
        }
    }

    /// A stop for `owner` began: its session changes no more state.
    pub fn stop(&mut self, owner: &str) {
        if let Some(current) = self.current.as_mut().filter(|c| c.owner == owner) {
            current.stopped = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused_with(result: Result<(), String>, token: &str) -> bool {
        result.is_err_and(|e| e.starts_with(token))
    }

    #[test]
    fn only_the_current_session_of_its_owner_is_admitted() {
        let mut sessions = Sessions::default();
        let unknown = Uuid::new_v4();
        assert!(refused_with(
            sessions.admit(unknown, "S1", Gate::Start),
            STALE_SESSION
        ));
        let first = sessions.open("S1");
        assert!(sessions.admit(first, "S1", Gate::Start).is_ok());
        assert!(refused_with(
            sessions.admit(first, "S2", Gate::Start),
            STALE_SESSION
        ));
        let second = sessions.open("S2");
        assert!(refused_with(
            sessions.admit(first, "S1", Gate::Stop),
            STALE_SESSION
        ));
        assert!(sessions.admit(second, "S2", Gate::Start).is_ok());
    }

    #[test]
    fn a_sync_waits_for_the_sessions_start() {
        let mut sessions = Sessions::default();
        let id = sessions.open("S1");
        assert!(refused_with(
            sessions.admit(id, "S1", Gate::Ready),
            SESSION_NOT_READY
        ));
        sessions.mark_ready(id);
        assert!(sessions.admit(id, "S1", Gate::Ready).is_ok());
    }

    #[test]
    fn a_stopped_session_only_asks_about_its_stop() {
        let mut sessions = Sessions::default();
        let id = sessions.open("S1");
        sessions.mark_ready(id);
        sessions.stop("S1");
        assert!(sessions.admit(id, "S1", Gate::Stop).is_ok());
        assert!(refused_with(
            sessions.admit(id, "S1", Gate::Ready),
            STALE_SESSION
        ));
        assert!(refused_with(
            sessions.admit(id, "S1", Gate::Start),
            STALE_SESSION
        ));
    }

    #[test]
    fn only_the_first_layer_of_a_session_is_installed_regardless() {
        let mut sessions = Sessions::default();
        let id = sessions.open("S1");
        assert!(sessions.claim_first_layer(id));
        assert!(!sessions.claim_first_layer(id));
        assert!(!sessions.claim_first_layer(Uuid::new_v4()));
        let next = sessions.open("S1");
        assert!(sessions.claim_first_layer(next));
    }
}

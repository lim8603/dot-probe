//! Robot Supervisor: session registry and circuit breaker. See ADR-015.

use uuid::Uuid;

use crate::session::RobotSession;

/// Default number of consecutive task failures at which a robot trips the circuit breaker.
pub const DEFAULT_CIRCUIT_BREAKER_THRESHOLD: u32 = 3;

/// Manages the lifecycle of [`RobotSession`]s and trips robots that fail
/// repeatedly (circuit breaker).
#[derive(Debug)]
pub struct RobotSupervisor {
    sessions: Vec<RobotSession>,
    circuit_breaker_threshold: u32,
}

impl RobotSupervisor {
    /// Create a supervisor with the given circuit-breaker threshold.
    #[must_use]
    pub fn new(circuit_breaker_threshold: u32) -> Self {
        Self {
            sessions: Vec::new(),
            circuit_breaker_threshold,
        }
    }

    /// Register a robot session.
    pub fn register(&mut self, session: RobotSession) {
        self.sessions.push(session);
    }

    /// Remove a robot session, returning it if present.
    pub fn remove(&mut self, robot_id: Uuid) -> Option<RobotSession> {
        let idx = self
            .sessions
            .iter()
            .position(|s| s.robot_id() == robot_id)?;
        Some(self.sessions.remove(idx))
    }

    /// Number of registered robots.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    /// Whether no robots are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    /// All sessions.
    #[must_use]
    pub fn sessions(&self) -> &[RobotSession] {
        &self.sessions
    }

    /// All sessions, mutably.
    pub fn sessions_mut(&mut self) -> &mut [RobotSession] {
        &mut self.sessions
    }

    /// A session by robot id.
    #[must_use]
    pub fn session(&self, robot_id: Uuid) -> Option<&RobotSession> {
        self.sessions.iter().find(|s| s.robot_id() == robot_id)
    }

    /// A session by robot id, mutably.
    pub fn session_mut(&mut self, robot_id: Uuid) -> Option<&mut RobotSession> {
        self.sessions.iter_mut().find(|s| s.robot_id() == robot_id)
    }

    /// Whether a robot has tripped the circuit breaker (too many consecutive
    /// failures) and should be excluded from dispatch.
    #[must_use]
    pub fn is_tripped(&self, session: &RobotSession) -> bool {
        session.consecutive_failures() >= self.circuit_breaker_threshold
    }

    /// The consecutive-failure count at which a robot trips the circuit breaker.
    #[must_use]
    pub fn circuit_breaker_threshold(&self) -> u32 {
        self.circuit_breaker_threshold
    }
}

impl Default for RobotSupervisor {
    fn default() -> Self {
        Self::new(DEFAULT_CIRCUIT_BREAKER_THRESHOLD)
    }
}

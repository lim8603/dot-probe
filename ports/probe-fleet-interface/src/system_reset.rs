//! What a robot reports of the system resets a person asks for at its panel: the
//! ones it refused, and the one it took. Neither is an alarm, since nothing the
//! robot reads would show either over: the fleet notes each on its timeline once.
//! See ADR-079 Amendment 10 and ADR-090.

use serde::{Deserialize, Serialize};

/// Why a robot refused a system reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemResetRefusalReason {
    /// It is moving: ending its process would stop it abruptly.
    Moving,
    /// It is in automatic, past start-up, with nothing to recover from: a person
    /// turns the key out of automatic first, which hands its work back on purpose.
    AutomaticWithNothingToRecover,
    /// No agent would start its process again: it would stay off.
    NoAgent,
    /// A reason this side does not know: a robot newer than its fleet. Still a
    /// refusal.
    Unknown,
}

impl SystemResetRefusalReason {
    /// The stable name the fleet notes the refusal with, the same the robot logs
    /// it with.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Moving => "moving",
            Self::AutomaticWithNothingToRecover => "automatic_with_nothing_to_recover",
            Self::NoAgent => "no_agent",
            Self::Unknown => "unknown",
        }
    }
}

/// A system reset the robot refused. A robot carries one on its next state frame,
/// and again after a frame that was dropped, so the fleet may see it more than
/// once: `seq`, with the frame's boot, tells a repeat from a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SystemResetRefusal {
    /// Counts the refusals of the robot's boot, from 1.
    pub seq: u32,
    pub reason: SystemResetRefusalReason,
}

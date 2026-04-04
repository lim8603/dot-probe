use serde::{Deserialize, Serialize};

use crate::types::EventEnvelope;

/// A recorded event in the Probe system.
///
/// Every variant carries an `EventEnvelope` for tracing and ordering.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ProbeEvent {
    // ── Clock ───────────────────────────────────────────────────────
    SimulationStarted {
        envelope: EventEnvelope,
        solution_id: String,
        seed: u64,
        determinism_level: u8,
        fidelity: u8,
    },
    SimulationStopped {
        envelope: EventEnvelope,
        solution_id: String,
        reason: String,
    },

    // ── Orchestration: Mission ───────────────────────────────────────
    MissionStarted {
        envelope: EventEnvelope,
        mission_id: String,
    },
    MissionCompleted {
        envelope: EventEnvelope,
        mission_id: String,
    },
    MissionFailed {
        envelope: EventEnvelope,
        mission_id: String,
        error: String,
    },

    // ── Orchestration: Task ─────────────────────────────────────────
    TaskStarted {
        envelope: EventEnvelope,
        task_id: String,
        robot_id: String,
    },
    TaskCompleted {
        envelope: EventEnvelope,
        task_id: String,
        robot_id: String,
    },
    TaskFailed {
        envelope: EventEnvelope,
        task_id: String,
        robot_id: String,
        error: String,
    },

    // ── Robot ────────────────────────────────────────────────────────
    RobotStateUpdated {
        envelope: EventEnvelope,
        robot_id: String,
        /// Serialized robot state snapshot.
        state: serde_json::Value,
    },
    InstructionDownloaded {
        envelope: EventEnvelope,
        robot_id: String,
        pack_id: String,
    },
    InstructionStepReported {
        envelope: EventEnvelope,
        robot_id: String,
        step_id: String,
        status: String,
    },

    // ── Traffic ──────────────────────────────────────────────────────
    ZoneEntryGranted {
        envelope: EventEnvelope,
        robot_id: String,
        zone_id: String,
    },
    ZoneEntryDenied {
        envelope: EventEnvelope,
        robot_id: String,
        zone_id: String,
        reason: String,
    },

    // ── Safety ───────────────────────────────────────────────────────
    EmergencyTriggered {
        envelope: EventEnvelope,
        robot_id: String,
        trigger: String,
    },

    // ── World ────────────────────────────────────────────────────────
    WorldStateChanged {
        envelope: EventEnvelope,
        /// Changed state key-value pairs.
        changes: serde_json::Value,
    },

    // ── Order ────────────────────────────────────────────────────────
    OrderReceived {
        envelope: EventEnvelope,
        order_id: String,
        source: String,
    },
    OrderCompleted {
        envelope: EventEnvelope,
        order_id: String,
    },
    OrderFailed {
        envelope: EventEnvelope,
        order_id: String,
        error: String,
    },
}

impl ProbeEvent {
    /// Extract the envelope from any event variant.
    #[must_use]
    pub fn envelope(&self) -> &EventEnvelope {
        match self {
            Self::SimulationStarted { envelope, .. }
            | Self::SimulationStopped { envelope, .. }
            | Self::MissionStarted { envelope, .. }
            | Self::MissionCompleted { envelope, .. }
            | Self::MissionFailed { envelope, .. }
            | Self::TaskStarted { envelope, .. }
            | Self::TaskCompleted { envelope, .. }
            | Self::TaskFailed { envelope, .. }
            | Self::RobotStateUpdated { envelope, .. }
            | Self::InstructionDownloaded { envelope, .. }
            | Self::InstructionStepReported { envelope, .. }
            | Self::ZoneEntryGranted { envelope, .. }
            | Self::ZoneEntryDenied { envelope, .. }
            | Self::EmergencyTriggered { envelope, .. }
            | Self::WorldStateChanged { envelope, .. }
            | Self::OrderReceived { envelope, .. }
            | Self::OrderCompleted { envelope, .. }
            | Self::OrderFailed { envelope, .. } => envelope,
        }
    }

    /// Get the sim time of this event.
    #[must_use]
    pub fn sim_time(&self) -> crate::types::SimTime {
        self.envelope().sim_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{EventEnvelope, SimTime};

    #[test]
    fn serde_roundtrip() {
        let event = ProbeEvent::MissionStarted {
            envelope: EventEnvelope::new(SimTime::from_ms(500), "orchestrator"),
            mission_id: "M-001".into(),
        };
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("\"type\":\"MissionStarted\""));
        let parsed: ProbeEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.sim_time().as_ms(), 500);
    }

    #[test]
    fn envelope_accessor() {
        let event = ProbeEvent::EmergencyTriggered {
            envelope: EventEnvelope::new(SimTime::from_ms(999), "adapter"),
            robot_id: "R-01".into(),
            trigger: "e-stop".into(),
        };
        assert_eq!(event.envelope().producer, "adapter");
    }
}

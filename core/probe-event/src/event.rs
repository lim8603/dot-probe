use serde::{Deserialize, Serialize};

use crate::types::EventEnvelope;

/// serde default for [`ProbeEvent::AlarmRaised`]'s `origin`: events written
/// before the field existed were all robot-reported.
fn default_alarm_origin() -> String {
    "Robot".to_string()
}

const fn standing_by_default() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)] // RATIONALE: serde's skip_serializing_if passes a reference.
const fn is_standing(standing: &bool) -> bool {
    *standing
}

/// A recorded event in the Probe system.
///
/// Every variant carries an `EventEnvelope` for tracing and ordering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ProbeEvent {
    // ── Clock ───────────────────────────────────────────────────────
    SimulationStarted {
        envelope: EventEnvelope,
        solution_id: String,
        seed: u64,
        /// Determinism level (0 = `FullyDeterministic`, 1 = `SemiDeterministic`, 2 = `NonDeterministic`).
        determinism_level: u8,
        /// Simulation fidelity (0 = Low/Logic, 1 = Medium/Kinematics, 2 = High/Dynamics).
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
        /// Why it ended, where a person ended it: see [`OrderFailed`](Self::OrderFailed).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_reason: Option<String>,
    },
    MissionFailed {
        envelope: EventEnvelope,
        mission_id: String,
        error: String,
        /// Why it failed: see [`OrderFailed`](Self::OrderFailed).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_reason: Option<String>,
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

    /// A person sent the robot where it stands on the map. Whether it takes the place is
    /// the robot's to decide. See ADR-011.
    RobotPoseSent {
        envelope: EventEnvelope,
        robot_id: String,
        request_id: String,
        /// User id of who sent it.
        by: String,
        role: String,
        /// m.
        x: f64,
        /// m.
        y: f64,
        /// rad.
        theta: f64,
    },
    /// What became of a [`RobotPoseSent`](Self::RobotPoseSent).
    RobotPoseAnswered {
        envelope: EventEnvelope,
        robot_id: String,
        request_id: String,
        /// `taken`, `refused` or `no_answer`.
        state: String,
        /// Why the robot refused, by its code, where it gives one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refusal: Option<String>,
        /// How far the place was from where the robot measures itself, mm.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        off_mm: Option<u32>,
        /// How far its heading was from the robot's, mrad.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        off_mrad: Option<u32>,
        /// The robot's own words.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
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

    // ── Safety / Alarm ────────────────────────────────────────────────
    AlarmRaised {
        envelope: EventEnvelope,
        source: String,
        alarm_code: String,
        /// Alarm severity grade (e.g. "Emergency", "Critical", "Warning", "Info").
        grade: String,
        message: String,
        /// Which layer authored the alarm (ADR-055) — "Robot" or "Control".
        /// Stringly-typed like `grade`: the event lane stays decoupled from the
        /// `AlarmOrigin` enum. Distinct from `source` (who it is *about*).
        /// `#[serde(default)]` = "Robot" keeps events written before this field
        /// valid (all were robot-reported).
        #[serde(default = "default_alarm_origin")]
        origin: String,
        /// Values the alarm's sentence is filled with, by name. The console words
        /// the sentence from `alarm_code` in the viewer's language and falls back
        /// to `message`; empty for alarms whose text is not ours (a robot's).
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        params: std::collections::BTreeMap<String, String>,
        /// Whether the alarm stands until its condition clears, closed later by an
        /// `AlarmCleared`. `false` = a one-off fact with nothing that would clear
        /// it, kept on the timeline but not counted as an alarm. Absent = `true`:
        /// every alarm written before it stood. See ADR-079.
        #[serde(default = "standing_by_default", skip_serializing_if = "is_standing")]
        standing: bool,
    },
    AlarmCleared {
        envelope: EventEnvelope,
        source: String,
        alarm_code: String,
        /// What the alarm said and its values, as it last stood: a reader of the clear
        /// alone is told what cleared. Absent in events written before they were kept.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        message: String,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        params: std::collections::BTreeMap<String, String>,
        /// The grade it last stood at, by which some alarms are worded; absent likewise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        grade: Option<String>,
    },
    /// An emergency stop was set from the fleet, on all its robots or on one. See ADR-088.
    EstopEngaged {
        envelope: EventEnvelope,
        stop_id: String,
        /// `fleet` or `robot`.
        scope: String,
        /// The one robot it stops.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        robot_id: Option<String>,
        /// `immediate_stop`, `robot_stopped_by_person`, `robot_emergency_stop` or `unknown`.
        cause: String,
        /// What set it: `person`, `robot`, `equipment` or `unknown`.
        actor: String,
        /// User id of the person.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
    },
    /// A person released one emergency stop. Its robots stand on until the resume.
    EstopReleased {
        envelope: EventEnvelope,
        stop_id: String,
        scope: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        robot_id: Option<String>,
        /// User id of the person.
        by: String,
        role: String,
    },
    /// A person let the robots of every released stop go on.
    EstopResumed {
        envelope: EventEnvelope,
        /// User id of the person.
        by: String,
        role: String,
    },

    // ── Energy / Charging (ADR-015) ──────────────────────────────
    /// A robot began drawing power at a charge station (fleet energy policy
    /// docked it and commanded the charger to deliver).
    ChargingStarted {
        envelope: EventEnvelope,
        robot_id: String,
        charger_id: String,
    },
    /// A robot's fleet-managed charge cycle ended (target `SoC` reached); the
    /// charger was released back to `Available`.
    ChargingCompleted {
        envelope: EventEnvelope,
        robot_id: String,
        charger_id: String,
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
        /// Why it ended, where a person ended it: see [`OrderFailed`](Self::OrderFailed).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_reason: Option<String>,
    },
    OrderFailed {
        envelope: EventEnvelope,
        order_id: String,
        error: String,
        /// Why it ended, by the code the fleet keeps an order's end under (`task_failed`,
        /// `restored_unclaimed`, …), which a console words in its viewer's language. `None`
        /// where the fleet has no code for it, and in an event recorded before events had one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_reason: Option<String>,
    },
    /// The fleet refused an order at intake — it never started (ADR-034).
    ///
    /// Distinct from [`OrderFailed`](Self::OrderFailed): nothing moved, so the
    /// payload is still where the upstream left it and re-issuing is a valid
    /// next move.
    OrderRejected {
        envelope: EventEnvelope,
        order_id: String,
        /// `RejectionReason` discriminant name — one of a fixed vocabulary of
        /// seven, never free text.
        reason: String,
    },
    /// The upstream withdrew an order the fleet had taken (ADR-034).
    OrderCancelled {
        envelope: EventEnvelope,
        order_id: String,
        /// `CancelKind` discriminant name — whether a robot had taken the work.
        kind: String,
        /// The robot the work was dispatched to, when one was.
        ///
        /// In a transport, where the goods physically are is what the
        /// operator's next move turns on — but this field only says a robot
        /// took the *work*, which is not the same as holding the *payload*
        /// (ADR-035: that needs the evidence ladder).
        robot_id: Option<String>,
        /// Why it was cancelled: see [`OrderFailed`](Self::OrderFailed).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_reason: Option<String>,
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
            | Self::RobotPoseSent { envelope, .. }
            | Self::RobotPoseAnswered { envelope, .. }
            | Self::ZoneEntryGranted { envelope, .. }
            | Self::ZoneEntryDenied { envelope, .. }
            | Self::AlarmRaised { envelope, .. }
            | Self::AlarmCleared { envelope, .. }
            | Self::EstopEngaged { envelope, .. }
            | Self::EstopReleased { envelope, .. }
            | Self::EstopResumed { envelope, .. }
            | Self::ChargingStarted { envelope, .. }
            | Self::ChargingCompleted { envelope, .. }
            | Self::WorldStateChanged { envelope, .. }
            | Self::OrderReceived { envelope, .. }
            | Self::OrderCompleted { envelope, .. }
            | Self::OrderFailed { envelope, .. }
            | Self::OrderRejected { envelope, .. }
            | Self::OrderCancelled { envelope, .. } => envelope,
        }
    }

    /// Get the sim time of this event.
    #[must_use]
    pub fn sim_time(&self) -> crate::types::SimTime {
        self.envelope().sim_time
    }

    /// Whether this is an order event, one the order ledger owns (ADR-077).
    ///
    /// Such events leave the fleet only as copies of committed ledger rows, so
    /// a live stream can never run ahead of the ledger. The match is exhaustive
    /// on purpose: a new variant must say which side it is on.
    #[must_use]
    pub fn is_order(&self) -> bool {
        match self {
            Self::OrderReceived { .. }
            | Self::OrderCompleted { .. }
            | Self::OrderFailed { .. }
            | Self::OrderRejected { .. }
            | Self::OrderCancelled { .. } => true,
            Self::SimulationStarted { .. }
            | Self::SimulationStopped { .. }
            | Self::MissionStarted { .. }
            | Self::MissionCompleted { .. }
            | Self::MissionFailed { .. }
            | Self::TaskStarted { .. }
            | Self::TaskCompleted { .. }
            | Self::TaskFailed { .. }
            | Self::RobotStateUpdated { .. }
            | Self::RobotPoseSent { .. }
            | Self::RobotPoseAnswered { .. }
            | Self::ZoneEntryGranted { .. }
            | Self::ZoneEntryDenied { .. }
            | Self::AlarmRaised { .. }
            | Self::AlarmCleared { .. }
            | Self::EstopEngaged { .. }
            | Self::EstopReleased { .. }
            | Self::EstopResumed { .. }
            | Self::ChargingStarted { .. }
            | Self::ChargingCompleted { .. }
            | Self::WorldStateChanged { .. } => false,
        }
    }

    /// Discriminant name matching the serde `type` tag.
    ///
    /// # Invariant — keep in lock-step with `#[serde(tag = "type")]`
    ///
    /// The returned string MUST equal the serde discriminant emitted for
    /// the same variant. `events_by_type` and JSON deserialization on the
    /// client rely on this equality. **When adding a new `ProbeEvent`
    /// variant, update this match arm in the same commit as the variant
    /// itself**: Rust's exhaustiveness check catches the missing arm at
    /// compile time, but a mismatched string (e.g., typo, wrong casing)
    /// is a runtime divergence that the compiler cannot detect.
    ///
    /// The test `type_name_matches_serde_tag_for_all_variants` walks every
    /// variant and asserts that `type_name()` equals the serde tag.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::SimulationStarted { .. } => "SimulationStarted",
            Self::SimulationStopped { .. } => "SimulationStopped",
            Self::MissionStarted { .. } => "MissionStarted",
            Self::MissionCompleted { .. } => "MissionCompleted",
            Self::MissionFailed { .. } => "MissionFailed",
            Self::TaskStarted { .. } => "TaskStarted",
            Self::TaskCompleted { .. } => "TaskCompleted",
            Self::TaskFailed { .. } => "TaskFailed",
            Self::RobotStateUpdated { .. } => "RobotStateUpdated",
            Self::RobotPoseSent { .. } => "RobotPoseSent",
            Self::RobotPoseAnswered { .. } => "RobotPoseAnswered",
            Self::ZoneEntryGranted { .. } => "ZoneEntryGranted",
            Self::ZoneEntryDenied { .. } => "ZoneEntryDenied",
            Self::AlarmRaised { .. } => "AlarmRaised",
            Self::AlarmCleared { .. } => "AlarmCleared",
            Self::EstopEngaged { .. } => "EstopEngaged",
            Self::EstopReleased { .. } => "EstopReleased",
            Self::EstopResumed { .. } => "EstopResumed",
            Self::ChargingStarted { .. } => "ChargingStarted",
            Self::ChargingCompleted { .. } => "ChargingCompleted",
            Self::WorldStateChanged { .. } => "WorldStateChanged",
            Self::OrderReceived { .. } => "OrderReceived",
            Self::OrderCompleted { .. } => "OrderCompleted",
            Self::OrderFailed { .. } => "OrderFailed",
            Self::OrderRejected { .. } => "OrderRejected",
            Self::OrderCancelled { .. } => "OrderCancelled",
        }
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

    // RATIONALE: exhaustive coverage of every `ProbeEvent` variant for
    // serde roundtrip + type tag assertions. The length is dominated by a
    // flat `Vec<ProbeEvent>` literal that enumerates all variants; helper
    // builders would spread the list across functions and obscure the
    // "every variant is covered here" contract the test name promises.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn all_variants_serde_roundtrip() {
        let env = || EventEnvelope::new(SimTime::from_ms(100), "test");
        let events: Vec<ProbeEvent> = vec![
            ProbeEvent::SimulationStarted {
                envelope: env(),
                solution_id: "s1".into(),
                seed: 42,
                determinism_level: 0,
                fidelity: 1,
            },
            ProbeEvent::SimulationStopped {
                envelope: env(),
                solution_id: "s1".into(),
                reason: "done".into(),
            },
            ProbeEvent::MissionStarted {
                envelope: env(),
                mission_id: "M1".into(),
            },
            ProbeEvent::MissionCompleted {
                envelope: env(),
                mission_id: "M1".into(),
                end_reason: None,
            },
            ProbeEvent::MissionFailed {
                envelope: env(),
                mission_id: "M1".into(),
                error: "timeout".into(),
                end_reason: None,
            },
            ProbeEvent::TaskStarted {
                envelope: env(),
                task_id: "T1".into(),
                robot_id: "R1".into(),
            },
            ProbeEvent::TaskCompleted {
                envelope: env(),
                task_id: "T1".into(),
                robot_id: "R1".into(),
            },
            ProbeEvent::TaskFailed {
                envelope: env(),
                task_id: "T1".into(),
                robot_id: "R1".into(),
                error: "e".into(),
            },
            ProbeEvent::RobotStateUpdated {
                envelope: env(),
                robot_id: "R1".into(),
                state: serde_json::json!({"battery": 85}),
            },
            ProbeEvent::RobotPoseSent {
                envelope: env(),
                robot_id: "R1".into(),
                request_id: "q".into(),
                by: "u".into(),
                role: "Operator".into(),
                x: 1.5,
                y: -2.0,
                theta: 0.25,
            },
            ProbeEvent::RobotPoseAnswered {
                envelope: env(),
                robot_id: "R1".into(),
                request_id: "q".into(),
                state: "refused".into(),
                refusal: Some("pose_too_far".into()),
                off_mm: Some(2_400),
                off_mrad: Some(100),
                text: None,
            },
            ProbeEvent::ZoneEntryGranted {
                envelope: env(),
                robot_id: "R1".into(),
                zone_id: "Z1".into(),
            },
            ProbeEvent::ZoneEntryDenied {
                envelope: env(),
                robot_id: "R1".into(),
                zone_id: "Z1".into(),
                reason: "occupied".into(),
            },
            ProbeEvent::AlarmRaised {
                envelope: env(),
                source: "R1".into(),
                alarm_code: "battery_low".into(),
                grade: "Warning".into(),
                message: "Battery 12%".into(),
                origin: "Robot".into(),
                params: [("level".to_owned(), "12".to_owned())]
                    .into_iter()
                    .collect(),
                standing: true,
            },
            ProbeEvent::AlarmCleared {
                envelope: env(),
                source: "R1".into(),
                alarm_code: "battery_low".into(),
                message: "Battery 12%".into(),
                params: [("level".to_owned(), "12".to_owned())]
                    .into_iter()
                    .collect(),
                grade: Some("Warning".into()),
            },
            ProbeEvent::EstopEngaged {
                envelope: env(),
                stop_id: "s".into(),
                scope: "robot".into(),
                robot_id: Some("R1".into()),
                cause: "robot_stopped_by_person".into(),
                actor: "person".into(),
                by: Some("u".into()),
                role: Some("Operator".into()),
            },
            ProbeEvent::EstopReleased {
                envelope: env(),
                stop_id: "s".into(),
                scope: "fleet".into(),
                robot_id: None,
                by: "u".into(),
                role: "Administrator".into(),
            },
            ProbeEvent::EstopResumed {
                envelope: env(),
                by: "u".into(),
                role: "Administrator".into(),
            },
            ProbeEvent::ChargingStarted {
                envelope: env(),
                robot_id: "R1".into(),
                charger_id: "dock-1".into(),
            },
            ProbeEvent::ChargingCompleted {
                envelope: env(),
                robot_id: "R1".into(),
                charger_id: "dock-1".into(),
            },
            ProbeEvent::WorldStateChanged {
                envelope: env(),
                changes: serde_json::json!({"door": "open"}),
            },
            ProbeEvent::OrderReceived {
                envelope: env(),
                order_id: "O1".into(),
                source: "MES".into(),
            },
            ProbeEvent::OrderCompleted {
                envelope: env(),
                order_id: "O1".into(),
                end_reason: None,
            },
            ProbeEvent::OrderFailed {
                envelope: env(),
                order_id: "O1".into(),
                error: "cancelled".into(),
                end_reason: None,
            },
            ProbeEvent::OrderRejected {
                envelope: env(),
                order_id: "O1".into(),
                reason: "NoRoute".into(),
            },
            ProbeEvent::OrderCancelled {
                envelope: env(),
                order_id: "O1".into(),
                kind: "InFlight".into(),
                robot_id: Some("R1".into()),
                end_reason: None,
            },
        ];
        assert_eq!(events.len(), 26, "should cover all 26 variants");
        for event in &events {
            let json = serde_json::to_string(event).unwrap();
            let parsed: ProbeEvent = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed.sim_time().as_ms(), 100);
        }
    }

    /// Guards against silent drift between `type_name()` and the
    /// `#[serde(tag = "type")]` discriminant string. A new variant must be
    /// added to this test's own list; a typo in `type_name()` then fails here.
    // RATIONALE: same exhaustive-variant list as
    // `all_variants_serde_roundtrip`; the flat `Vec<ProbeEvent>` literal
    // keeps every variant visible in one place.
    #[allow(clippy::too_many_lines)]
    #[test]
    fn type_name_matches_serde_tag_for_all_variants() {
        let env = || EventEnvelope::new(SimTime::from_ms(1), "t");
        let events: Vec<ProbeEvent> = vec![
            ProbeEvent::SimulationStarted {
                envelope: env(),
                solution_id: "s".into(),
                seed: 0,
                determinism_level: 0,
                fidelity: 0,
            },
            ProbeEvent::SimulationStopped {
                envelope: env(),
                solution_id: "s".into(),
                reason: "r".into(),
            },
            ProbeEvent::MissionStarted {
                envelope: env(),
                mission_id: "m".into(),
            },
            ProbeEvent::MissionCompleted {
                envelope: env(),
                mission_id: "m".into(),
                end_reason: None,
            },
            ProbeEvent::MissionFailed {
                envelope: env(),
                mission_id: "m".into(),
                error: "e".into(),
                end_reason: None,
            },
            ProbeEvent::TaskStarted {
                envelope: env(),
                task_id: "t".into(),
                robot_id: "r".into(),
            },
            ProbeEvent::TaskCompleted {
                envelope: env(),
                task_id: "t".into(),
                robot_id: "r".into(),
            },
            ProbeEvent::TaskFailed {
                envelope: env(),
                task_id: "t".into(),
                robot_id: "r".into(),
                error: "e".into(),
            },
            ProbeEvent::RobotStateUpdated {
                envelope: env(),
                robot_id: "r".into(),
                state: serde_json::json!({}),
            },
            ProbeEvent::RobotPoseSent {
                envelope: env(),
                robot_id: "r".into(),
                request_id: "q".into(),
                by: "u".into(),
                role: "Operator".into(),
                x: 1.5,
                y: -2.0,
                theta: 0.25,
            },
            ProbeEvent::RobotPoseAnswered {
                envelope: env(),
                robot_id: "r".into(),
                request_id: "q".into(),
                state: "refused".into(),
                refusal: Some("pose_too_far".into()),
                off_mm: Some(2_400),
                off_mrad: Some(100),
                text: None,
            },
            ProbeEvent::ZoneEntryGranted {
                envelope: env(),
                robot_id: "r".into(),
                zone_id: "z".into(),
            },
            ProbeEvent::ZoneEntryDenied {
                envelope: env(),
                robot_id: "r".into(),
                zone_id: "z".into(),
                reason: "r".into(),
            },
            ProbeEvent::AlarmRaised {
                envelope: env(),
                source: "r".into(),
                alarm_code: "a".into(),
                grade: "g".into(),
                message: "m".into(),
                origin: "Control".into(),
                params: std::collections::BTreeMap::new(),
                standing: false,
            },
            ProbeEvent::AlarmCleared {
                envelope: env(),
                source: "r".into(),
                alarm_code: "a".into(),
                message: String::new(),
                params: std::collections::BTreeMap::new(),
                grade: None,
            },
            ProbeEvent::EstopEngaged {
                envelope: env(),
                stop_id: "s".into(),
                scope: "robot".into(),
                robot_id: Some("r".into()),
                cause: "robot_stopped_by_person".into(),
                actor: "person".into(),
                by: Some("u".into()),
                role: Some("Operator".into()),
            },
            ProbeEvent::EstopReleased {
                envelope: env(),
                stop_id: "s".into(),
                scope: "fleet".into(),
                robot_id: None,
                by: "u".into(),
                role: "Administrator".into(),
            },
            ProbeEvent::EstopResumed {
                envelope: env(),
                by: "u".into(),
                role: "Administrator".into(),
            },
            ProbeEvent::ChargingStarted {
                envelope: env(),
                robot_id: "r".into(),
                charger_id: "c".into(),
            },
            ProbeEvent::ChargingCompleted {
                envelope: env(),
                robot_id: "r".into(),
                charger_id: "c".into(),
            },
            ProbeEvent::WorldStateChanged {
                envelope: env(),
                changes: serde_json::json!({}),
            },
            ProbeEvent::OrderReceived {
                envelope: env(),
                order_id: "o".into(),
                source: "s".into(),
            },
            ProbeEvent::OrderCompleted {
                envelope: env(),
                order_id: "o".into(),
                end_reason: None,
            },
            ProbeEvent::OrderFailed {
                envelope: env(),
                order_id: "o".into(),
                error: "e".into(),
                end_reason: None,
            },
            ProbeEvent::OrderRejected {
                envelope: env(),
                order_id: "o".into(),
                reason: "FleetNotReady".into(),
            },
            ProbeEvent::OrderCancelled {
                envelope: env(),
                order_id: "o".into(),
                kind: "BeforeStart".into(),
                robot_id: None,
                end_reason: None,
            },
        ];
        for event in &events {
            let json = serde_json::to_string(event).unwrap();
            let value: serde_json::Value = serde_json::from_str(&json).unwrap();
            let tag = value
                .get("type")
                .and_then(serde_json::Value::as_str)
                .expect("every ProbeEvent must emit a `type` tag");
            assert_eq!(
                tag,
                event.type_name(),
                "serde tag / type_name drift on {event:?}",
            );
            assert_eq!(
                event.is_order(),
                tag.starts_with("Order"),
                "order classification of {tag}"
            );
        }
    }

    /// An alarm with no values leaves the field out, and an event written before
    /// the field existed reads back with none.
    #[test]
    fn an_alarm_without_params_leaves_the_field_out_and_reads_back() {
        let event = ProbeEvent::AlarmRaised {
            envelope: EventEnvelope::new(SimTime::from_ms(1), "p"),
            source: "R1".into(),
            alarm_code: "a".into(),
            grade: "g".into(),
            message: "m".into(),
            origin: "Robot".into(),
            params: std::collections::BTreeMap::new(),
            standing: true,
        };
        let json = serde_json::to_string(&event).unwrap();
        assert!(!json.contains("params"), "{json}");
        assert_eq!(serde_json::from_str::<ProbeEvent>(&json).unwrap(), event);
    }

    /// A standing alarm leaves the field out, so an event written before it
    /// existed reads back as standing; a one-off fact writes it and keeps it.
    #[test]
    fn only_a_one_off_alarm_writes_that_it_does_not_stand() {
        let standing = ProbeEvent::AlarmRaised {
            envelope: EventEnvelope::new(SimTime::from_ms(1), "p"),
            source: "fleet".into(),
            alarm_code: "a".into(),
            grade: "Warning".into(),
            message: "m".into(),
            origin: "Control".into(),
            params: std::collections::BTreeMap::new(),
            standing: true,
        };
        let json = serde_json::to_string(&standing).unwrap();
        assert!(!json.contains("standing"), "{json}");
        assert_eq!(serde_json::from_str::<ProbeEvent>(&json).unwrap(), standing);

        let ProbeEvent::AlarmRaised {
            envelope,
            source,
            alarm_code,
            grade,
            message,
            origin,
            params,
            ..
        } = standing
        else {
            unreachable!()
        };
        let one_off = ProbeEvent::AlarmRaised {
            envelope,
            source,
            alarm_code,
            grade,
            message,
            origin,
            params,
            standing: false,
        };
        let json = serde_json::to_string(&one_off).unwrap();
        assert!(json.contains("\"standing\":false"), "{json}");
        assert_eq!(serde_json::from_str::<ProbeEvent>(&json).unwrap(), one_off);
    }

    #[test]
    fn sim_time_accessor_all_variants() {
        let env = EventEnvelope::new(SimTime::from_ms(999), "producer");
        let event = ProbeEvent::OrderReceived {
            envelope: env,
            order_id: "O1".into(),
            source: "WMS".into(),
        };
        assert_eq!(event.sim_time(), SimTime::from_ms(999));
    }

    #[test]
    fn envelope_accessor() {
        let event = ProbeEvent::OrderReceived {
            envelope: EventEnvelope::new(SimTime::from_ms(999), "adapter"),
            order_id: "O1".into(),
            source: "WMS".into(),
        };
        assert_eq!(event.envelope().producer, "adapter");
    }
}

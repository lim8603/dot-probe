use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Input set that fully determines a simulation run (Level 0).
///
/// Same `DeterminismInputSet` → same `EventLog` + same `KpiReport`. Always.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeterminismInputSet {
    pub seed: u64,
    pub world_pack_hash: String,
    pub mission_spec: String,
    pub plugin_set: Vec<String>,
    pub instruction_pack_set: Vec<String>,
    pub determinism_level: u8,
    pub fidelity_level: u8,
    /// External inputs recorded during Level 1 runs.
    #[serde(default)]
    pub external_inputs: Vec<ExternalInput>,
}

/// A recorded external input event (Level 1 only).
///
/// # Why `u64` millis and not [`SimTime`]?
///
/// `sim_time_ms` is intentionally the raw `u64` rather than the typed
/// [`SimTime`] used by `EventLog`. This type is part of the on-disk
/// `RunBundle` JSON schema and is shared with non-Rust tools
/// (analytics, replay viewers, CLI utilities) that parse the bundle
/// directly. Keeping the field a plain number avoids committing those
/// tools to the Rust-side `SimTime` serde tag representation.
///
/// In-process Rust callers wrap the field through the
/// [`sim_time`](Self::sim_time) accessor which returns a `SimTime`.
/// Always use milliseconds here — consistent with every other sim-time
/// field in the crate.
///
/// [`SimTime`]: crate::types::SimTime
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalInput {
    /// Sim-time of the input in milliseconds. Must align with the
    /// producing `EventLog`'s monotonic clock.
    pub sim_time_ms: u64,
    pub source: String,
    pub payload: serde_json::Value,
}

impl ExternalInput {
    /// Typed view of [`sim_time_ms`](Self::sim_time_ms) as a [`SimTime`].
    ///
    /// [`SimTime`]: crate::types::SimTime
    #[must_use]
    pub fn sim_time(&self) -> crate::types::SimTime {
        crate::types::SimTime::from_ms(self.sim_time_ms)
    }
}

/// KPI report — the three measurement axes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KpiReport {
    /// Total elapsed sim time (seconds) from mission start to completion.
    pub makespan_seconds: f64,
    /// Robot working time / total available time (0.0 – 100.0 %).
    pub utilization_percent: f64,
    /// Autonomous operation time / total time (0.0 – 100.0 %).
    pub autonomy_percent: f64,
}

/// A reproducible experiment unit — one complete run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunBundle {
    pub id: String,
    pub solution_id: String,
    pub inputs: DeterminismInputSet,
    pub kpi: KpiReport,
    /// Number of events recorded in the run.
    pub event_count: u64,
    /// Total duration in sim milliseconds.
    pub duration_ms: u64,
    /// ISO 8601 creation timestamp. Set by caller or server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
}

impl RunBundle {
    /// Create a new `RunBundle` with a generated UUID.
    #[must_use]
    pub fn new(
        solution_id: impl Into<String>,
        inputs: DeterminismInputSet,
        kpi: KpiReport,
        event_count: u64,
        duration_ms: u64,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            solution_id: solution_id.into(),
            inputs,
            kpi,
            event_count,
            duration_ms,
            created_at: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_bundle_unique_ids() {
        let make = || {
            RunBundle::new(
                "sol-1",
                DeterminismInputSet {
                    seed: 42,
                    world_pack_hash: "abc".into(),
                    mission_spec: "{}".into(),
                    plugin_set: vec![],
                    instruction_pack_set: vec![],
                    determinism_level: 0,
                    fidelity_level: 0,
                    external_inputs: vec![],
                },
                KpiReport::default(),
                0,
                0,
            )
        };
        let a = make();
        let b = make();
        assert_ne!(a.id, b.id, "each RunBundle should have a unique UUID");
    }

    #[test]
    fn external_input_serde() {
        let input = ExternalInput {
            sim_time_ms: 5000,
            source: "joystick".into(),
            payload: serde_json::json!({"axis": [0.5, -0.3]}),
        };
        let json = serde_json::to_string(&input).unwrap();
        let parsed: ExternalInput = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.sim_time_ms, 5000);
        // The typed accessor should return a SimTime that round-trips to
        // the same millisecond value.
        assert_eq!(parsed.sim_time().as_ms(), 5000);
        assert_eq!(parsed.source, "joystick");
    }

    #[test]
    fn determinism_input_set_with_externals() {
        let dis = DeterminismInputSet {
            seed: 1,
            world_pack_hash: "h".into(),
            mission_spec: "{}".into(),
            plugin_set: vec!["greedy".into()],
            instruction_pack_set: vec!["ip1".into()],
            determinism_level: 1,
            fidelity_level: 1,
            external_inputs: vec![ExternalInput {
                sim_time_ms: 100,
                source: "operator".into(),
                payload: serde_json::json!("pause"),
            }],
        };
        let json = serde_json::to_string(&dis).unwrap();
        let parsed: DeterminismInputSet = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.external_inputs.len(), 1);
    }

    #[test]
    fn kpi_report_default() {
        let kpi = KpiReport::default();
        assert!((kpi.makespan_seconds).abs() < f64::EPSILON);
        assert!((kpi.utilization_percent).abs() < f64::EPSILON);
        assert!((kpi.autonomy_percent).abs() < f64::EPSILON);
    }

    #[test]
    fn run_bundle_serde_roundtrip() {
        let bundle = RunBundle::new(
            "sol-1",
            DeterminismInputSet {
                seed: 42,
                world_pack_hash: "abc123".into(),
                mission_spec: "{}".into(),
                plugin_set: vec!["greedy".into()],
                instruction_pack_set: vec![],
                determinism_level: 0,
                fidelity_level: 1,
                external_inputs: vec![],
            },
            KpiReport {
                makespan_seconds: 120.5,
                utilization_percent: 78.3,
                autonomy_percent: 95.0,
            },
            500,
            120_500,
        );
        let json = serde_json::to_string(&bundle).unwrap();
        let parsed: RunBundle = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.solution_id, "sol-1");
        assert_eq!(parsed.inputs.seed, 42);
        assert!((parsed.kpi.makespan_seconds - 120.5).abs() < f64::EPSILON);
    }
}

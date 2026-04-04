use serde::{Deserialize, Serialize};

/// Determinism level for simulation runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeterminismLevel {
    /// Level 0: Fully deterministic. No wall-time reference allowed.
    /// Same seed → identical event log. Used for replay and benchmark.
    FullyDeterministic = 0,
    /// Level 1: Semi-deterministic. External events allowed and recorded.
    /// Used for interactive simulation.
    SemiDeterministic = 1,
    /// Level 2: Non-deterministic. Real-time only. Used for live operation.
    NonDeterministic = 2,
}

/// Simulation fidelity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SimulationFidelity {
    /// Pure logic simulation (fast, for benchmarks).
    Low = 0,
    /// Kinematics considered (default).
    Medium = 1,
    /// Full dynamics simulation (slow, accurate).
    High = 2,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn determinism_level_serde() {
        let level = DeterminismLevel::FullyDeterministic;
        let json = serde_json::to_string(&level).unwrap();
        let parsed: DeterminismLevel = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, level);
    }

    #[test]
    fn fidelity_serde() {
        let fid = SimulationFidelity::Medium;
        let json = serde_json::to_string(&fid).unwrap();
        let parsed: SimulationFidelity = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, fid);
    }
}

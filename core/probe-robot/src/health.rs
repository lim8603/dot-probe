//! High-level health / demand signals published from the robot to fleet.
//!
//! [`HealthDemand`] is the periodic structure safety publishes alongside
//! its [`AlarmGrade`](crate::types::AlarmGrade). It carries three orthogonal
//! concerns the fleet can act on independently:
//!
//! - [`ChargeDemand`] — "I need charging" requests; fleet orchestrates the
//!   actual recall and dispatch via TASK-104 (MS-005).
//! - [`ThermalDemand`] — battery thermal situation; fleet may dispatch the
//!   robot to an isolation zone on `Isolate`, alert operators on
//!   `Evacuate`.
//! - [`ServiceDemand`] — non-thermal service needs: protection trip,
//!   calibration loss, charger not progressing.
//!
//! The enums are ordered by severity (lowest variant = no demand, highest
//! variant = most urgent) so consumers may compare or take `max` to
//! aggregate across monitors.

use serde::{Deserialize, Serialize};

/// Charging-related demand signal.
///
/// Ordered by urgency; `None` is the operational baseline, higher
/// variants request progressively faster fleet response.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
pub enum ChargeDemand {
    /// SoC healthy, no request.
    #[default]
    None,
    /// SoC entered the caution band — fleet may schedule a top-up when
    /// convenient.
    Caution,
    /// SoC entered the warning band — fleet should prefer a top-up over
    /// new missions.
    Warning,
    /// SoC entered the danger band — fleet must prioritise recall.
    Danger,
}

/// Thermal demand signal.
///
/// Ordered by urgency. `Isolate` / `Evacuate` are the critical cases
/// that warrant fleet-side dispatch to an isolation area (`Isolate`) or
/// human intervention (`Evacuate`). Both are paired with a robot-local
/// [`AlarmGrade`](crate::types::AlarmGrade) — the robot itself degrades
/// or stops even without fleet response.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
pub enum ThermalDemand {
    /// Cell temperature within the nominal operating band.
    #[default]
    None,
    /// Cell temperature entered the warm band (45–50 °C) — fleet should
    /// monitor but motion continues at reduced envelope.
    Monitor,
    /// Cell temperature crossed the hot or cold safety threshold — fleet
    /// should dispatch the robot to a designated isolation zone.
    Isolate,
    /// Thermal runaway suspected — operators must be alerted. The robot
    /// self-stops (Critical) regardless of fleet action.
    Evacuate,
}

/// Non-thermal service demand signal.
///
/// Ordered by urgency; the robot raises at most one concern per
/// category at a time (consumers that need to see multiple should
/// inspect the underlying protection flags).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
pub enum ServiceDemand {
    /// No service request.
    #[default]
    None,
    /// SoC counter, cell reference, or similar calibration data went
    /// stale — robot continues on degraded estimates until serviced.
    CalibrationInvalid,
    /// Charge session is not progressing (SoC stagnant or no current
    /// flow while Charging). Fleet should release this charger and
    /// re-dispatch.
    ChargerNotProgressing,
    /// A BMS or contactor protection trip was latched — the robot is
    /// operating on the fail-safe envelope (or stopped). Serviceability
    /// check required before returning to normal duty.
    ProtectionTripped,
}

/// Aggregate robot-to-fleet health demand.
///
/// Published periodically (1–5 Hz) alongside the raw telemetry stream.
/// Fleet consumers read the three orthogonal fields independently — a
/// robot may simultaneously request charging (`ChargeDemand::Warning`),
/// flag a thermal concern (`ThermalDemand::Monitor`), and surface no
/// service issue (`ServiceDemand::None`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct HealthDemand {
    /// Charging-related demand.
    pub charge: ChargeDemand,
    /// Thermal demand.
    pub thermal: ThermalDemand,
    /// Non-thermal service demand.
    pub service: ServiceDemand,
}

impl HealthDemand {
    /// Operational baseline — no demands on any axis.
    pub const NONE: Self = Self {
        charge: ChargeDemand::None,
        thermal: ThermalDemand::None,
        service: ServiceDemand::None,
    };

    /// `true` when any demand axis is non-`None`.
    #[must_use]
    pub const fn has_any_demand(&self) -> bool {
        !matches!(self.charge, ChargeDemand::None)
            || !matches!(self.thermal, ThermalDemand::None)
            || !matches!(self.service, ServiceDemand::None)
    }

    /// Pointwise max across two demand records — useful when merging
    /// outputs from multiple monitors.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            charge: self.charge.max(other.charge),
            thermal: self.thermal.max(other.thermal),
            service: self.service.max(other.service),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demand_default_is_all_none() {
        let d = HealthDemand::default();
        assert_eq!(d, HealthDemand::NONE);
        assert!(!d.has_any_demand());
    }

    #[test]
    fn has_any_demand_detects_each_axis() {
        let charge = HealthDemand {
            charge: ChargeDemand::Caution,
            ..HealthDemand::NONE
        };
        let thermal = HealthDemand {
            thermal: ThermalDemand::Monitor,
            ..HealthDemand::NONE
        };
        let service = HealthDemand {
            service: ServiceDemand::ProtectionTripped,
            ..HealthDemand::NONE
        };
        assert!(charge.has_any_demand());
        assert!(thermal.has_any_demand());
        assert!(service.has_any_demand());
    }

    #[test]
    fn severity_ordering_is_monotonic() {
        assert!(ChargeDemand::None < ChargeDemand::Caution);
        assert!(ChargeDemand::Caution < ChargeDemand::Warning);
        assert!(ChargeDemand::Warning < ChargeDemand::Danger);
        assert!(ThermalDemand::None < ThermalDemand::Monitor);
        assert!(ThermalDemand::Monitor < ThermalDemand::Isolate);
        assert!(ThermalDemand::Isolate < ThermalDemand::Evacuate);
        assert!(ServiceDemand::None < ServiceDemand::CalibrationInvalid);
        assert!(ServiceDemand::CalibrationInvalid < ServiceDemand::ChargerNotProgressing);
        assert!(ServiceDemand::ChargerNotProgressing < ServiceDemand::ProtectionTripped);
    }

    #[test]
    fn union_takes_pointwise_max() {
        let a = HealthDemand {
            charge: ChargeDemand::Caution,
            thermal: ThermalDemand::Monitor,
            service: ServiceDemand::None,
        };
        let b = HealthDemand {
            charge: ChargeDemand::Warning,
            thermal: ThermalDemand::None,
            service: ServiceDemand::ChargerNotProgressing,
        };
        let u = a.union(b);
        assert_eq!(u.charge, ChargeDemand::Warning);
        assert_eq!(u.thermal, ThermalDemand::Monitor);
        assert_eq!(u.service, ServiceDemand::ChargerNotProgressing);
    }

    #[test]
    fn serde_round_trips() {
        let d = HealthDemand {
            charge: ChargeDemand::Danger,
            thermal: ThermalDemand::Isolate,
            service: ServiceDemand::ProtectionTripped,
        };
        let json = serde_json::to_string(&d).unwrap();
        let parsed: HealthDemand = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, d);
    }
}

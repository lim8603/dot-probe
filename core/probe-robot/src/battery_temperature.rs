//! The cell temperatures a battery is judged by.
//!
//! The alarms, the derate of the drive and what the fleet is told of the battery all
//! read the one set, so that no robot comes to a stop for its temperature with no alarm
//! to say so, and one whose limits were raised is not slowed at the old ones.

use std::ops::RangeInclusive;

use crate::snapshot::ROOM_TEMPERATURE_C;

/// How far below its entry (°C) the temperature must fall for the danger band to be left.
///
/// A fixed margin rather than a part of the limit: the noise of a temperature sensor is
/// additive, about ±1 °C.
pub(crate) const DANGER_HYSTERESIS_C: f64 = 2.0;

/// How far below the warning (°C) the robot is slowed a little and the fleet told to
/// watch the battery.
const WATCH_BELOW_WARNING_C: f64 = 5.0;

/// The limits a battery can have at all, °C. One outside is a slip of the hand, or a
/// figure in another unit.
const POSSIBLE_C: RangeInclusive<f64> = -50.0..=100.0;

/// See the module. A set that exists is in order.
///
/// The defaults are common practice for NMC lithium-ion cells: a warning at 50 °C, danger
/// at 55, an emergency at 60 and at −10 on the cold side. Other cells bear other
/// temperatures, so a robot model names its own.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(clippy::struct_field_names, reason = "the suffix is the unit")]
pub struct BatteryTemperatureLimits {
    warning_c: f64,
    danger_c: f64,
    emergency_c: f64,
    low_c: f64,
}

impl BatteryTemperatureLimits {
    /// The limits of a model that names none.
    pub const DEFAULT: Self = Self {
        warning_c: 50.0,
        danger_c: 55.0,
        emergency_c: 60.0,
        low_c: -10.0,
    };

    /// The limits given, °C: `low` is the emergency on the cold side.
    ///
    /// # Errors
    /// The first rule they break: each lies from −50 to 100; `low` < `warning` < `danger`
    /// < `emergency`; `danger` is at least 2 above `warning`, or the danger band would be
    /// left only below where the warning begins; and room temperature, which a battery
    /// that measures none reads as, is above `low` and no higher than the battery is
    /// watched from.
    pub fn new(warning: f64, danger: f64, emergency: f64, low: f64) -> Result<Self, &'static str> {
        let all = [warning, danger, emergency, low];
        if !all.iter().all(|c| POSSIBLE_C.contains(c)) {
            return Err("each must be from -50 to 100 °C");
        }
        if !(low < warning && warning < danger && danger < emergency) {
            return Err("must satisfy: low < warning < danger < emergency");
        }
        if danger - warning < DANGER_HYSTERESIS_C {
            return Err("danger must be at least 2 °C above warning");
        }
        let limits = Self {
            warning_c: warning,
            danger_c: danger,
            emergency_c: emergency,
            low_c: low,
        };
        let room = f64::from(ROOM_TEMPERATURE_C);
        if low >= room || limits.watch_c() < room {
            return Err("low must be below 25 °C, and warning at least 30 °C");
        }
        Ok(limits)
    }

    /// At or above this the warning is raised, °C.
    #[must_use]
    pub const fn warning_c(&self) -> f64 {
        self.warning_c
    }

    /// At or above this the danger is raised, °C.
    #[must_use]
    pub const fn danger_c(&self) -> f64 {
        self.danger_c
    }

    /// At or above this the emergency is raised, °C.
    #[must_use]
    pub const fn emergency_c(&self) -> f64 {
        self.emergency_c
    }

    /// At or below this the emergency is raised, °C.
    #[must_use]
    pub const fn low_c(&self) -> f64 {
        self.low_c
    }

    /// Above this the battery is one to watch, short of any alarm, °C.
    #[must_use]
    pub const fn watch_c(&self) -> f64 {
        self.warning_c - WATCH_BELOW_WARNING_C
    }
}

impl Default for BatteryTemperatureLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::BatteryStatus;
    use crate::{AlarmGrade, ContactorBankStatus, HealthDemand, PowerEnvelope, SafetyMonitor};
    use crate::{SocThresholds, ThermalDemand};

    /// Whatever passes the check a server saves by is a set the robot takes.
    #[test]
    fn every_set_a_fleet_may_send_is_in_order() {
        use probe_fleet_interface::robot_settings::{BatteryTemperature, ModelSettings};

        let mut sent = 0;
        for warning_c in 29..=66 {
            for danger_c in 29..=66 {
                for emergency_c in 29..=66 {
                    for low_c in [-21, -20, 0, 1] {
                        let mut settings = ModelSettings {
                            battery_temperature: Some(BatteryTemperature {
                                warning_c,
                                danger_c,
                                emergency_c,
                                low_c,
                            }),
                            ..ModelSettings::default()
                        };
                        if !settings.take_refused(None).is_empty() {
                            continue;
                        }
                        sent += 1;
                        let [warning, danger, emergency, low] =
                            [warning_c, danger_c, emergency_c, low_c].map(f64::from);
                        let taken = BatteryTemperatureLimits::new(warning, danger, emergency, low);
                        assert!(taken.is_ok(), "{settings:?}: {taken:?}");
                    }
                }
            }
        }
        assert!(sent > 10_000, "{sent} sets");
    }

    fn lifepo4() -> BatteryTemperatureLimits {
        BatteryTemperatureLimits::new(55.0, 60.0, 65.0, -20.0).expect("in order")
    }

    /// What the robot does at `temp` °C: the alarm's grade, the share of its speed left,
    /// and what the fleet is told.
    fn at(limits: BatteryTemperatureLimits, temp: f32) -> (Option<AlarmGrade>, f64, ThermalDemand) {
        let battery = BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: temp,
            ..BatteryStatus::UNKNOWN
        };
        let mut monitor = SafetyMonitor::new();
        monitor.set_battery_temperature(limits);
        let grade = monitor.check(&battery, &ContactorBankStatus::UNKNOWN, false);
        let envelope = PowerEnvelope::default()
            .with_battery_temperature(limits)
            .compute(&battery);
        let demand = HealthDemand::from_signals(&battery, None, SocThresholds::default(), limits);
        (grade, envelope.velocity_factor, demand.thermal)
    }

    /// The figures each of the three had of its own before they shared one set.
    #[test]
    fn the_defaults_judge_as_ever() {
        use AlarmGrade::{Danger, Emergency, Warning};
        use ThermalDemand::{Isolate, Monitor, None as Nothing};
        for (temp, grade, factor, demand) in [
            (-10.1, Some(Emergency), 0.0, Isolate),
            (-10.0, Some(Emergency), 0.2, Nothing),
            (-9.9, None, 0.2, Nothing),
            (-0.1, None, 0.2, Nothing),
            (0.0, None, 1.0, Nothing),
            (45.0, None, 1.0, Nothing),
            (45.1, None, 0.8, Monitor),
            (50.0, Some(Warning), 0.8, Monitor),
            (50.1, Some(Warning), 0.5, Isolate),
            (55.0, Some(Danger), 0.5, Isolate),
            (55.1, Some(Danger), 0.2, Isolate),
            (60.0, Some(Emergency), 0.2, Isolate),
            (60.1, Some(Emergency), 0.0, Isolate),
        ] {
            let (got_grade, got_factor, got_demand) = at(BatteryTemperatureLimits::DEFAULT, temp);
            assert_eq!((got_grade, got_demand), (grade, demand), "{temp} °C");
            assert!(
                (got_factor - factor).abs() < 1e-6,
                "{temp} °C: {got_factor}"
            );
        }
    }

    /// The whole range, a tenth of a degree at a time, for limits a site may set.
    #[test]
    fn no_robot_stands_for_its_temperature_without_an_alarm() {
        for limits in [
            BatteryTemperatureLimits::DEFAULT,
            lifepo4(),
            BatteryTemperatureLimits::new(30.0, 32.0, 32.5, 5.0).expect("in order"),
        ] {
            for tenths in -500_i16..=1000 {
                let temp = f32::from(tenths) / 10.0;
                let (grade, factor, demand) = at(limits, temp);
                let stands = factor <= 0.0;
                assert!(
                    !stands || grade == Some(AlarmGrade::Emergency),
                    "{limits:?} at {temp} °C: {grade:?}"
                );
                assert!(
                    !stands || demand == ThermalDemand::Isolate,
                    "{limits:?} at {temp} °C: {demand:?}"
                );
            }
        }
    }

    #[test]
    fn raised_limits_are_raised_for_all_three() {
        use ThermalDemand::{Isolate, Monitor, None as Nothing};
        for (temp, grade, factor, demand) in [
            (-21.0, Some(AlarmGrade::Emergency), 0.0, Isolate),
            (-15.0, None, 0.2, Nothing),
            (48.0, None, 1.0, Nothing),
            (52.0, None, 0.8, Monitor),
            (57.0, Some(AlarmGrade::Warning), 0.5, Isolate),
            (62.0, Some(AlarmGrade::Danger), 0.2, Isolate),
            (66.0, Some(AlarmGrade::Emergency), 0.0, Isolate),
        ] {
            let (got_grade, got_factor, got_demand) = at(lifepo4(), temp);
            assert_eq!((got_grade, got_demand), (grade, demand), "{temp} °C");
            assert!(
                (got_factor - factor).abs() < 1e-6,
                "{temp} °C: {got_factor}"
            );
        }
    }

    #[test]
    fn limits_out_of_order_are_refused() {
        for (warning, danger, emergency, low) in [
            (55.0, 55.0, 60.0, -10.0),
            (50.0, 60.0, 60.0, -10.0),
            (50.0, 55.0, 60.0, 50.0),
            // The danger band would not be left above the warning.
            (54.0, 55.0, 60.0, -10.0),
            (f64::NAN, 55.0, 60.0, -10.0),
            (50.0, 55.0, f64::INFINITY, -10.0),
            // In Fahrenheit.
            (122.0, 131.0, 140.0, 14.0),
            (50.0, 55.0, 60.0, -60.0),
            // A battery that measures no temperature would be judged by one.
            (29.0, 55.0, 60.0, -10.0),
            (50.0, 55.0, 60.0, 25.0),
        ] {
            let limits = BatteryTemperatureLimits::new(warning, danger, emergency, low);
            assert!(limits.is_err(), "{limits:?}");
        }
    }
}

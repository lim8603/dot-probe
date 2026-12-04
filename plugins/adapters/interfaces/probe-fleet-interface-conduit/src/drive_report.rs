//! The drive limits a state frame carries. See ADR-099.

use probe_fleet_interface::drive_report::{DriveLimitsReport, LimitSource, ReportedLimit};
use probe_motion::drive_limits::{Axes, Axis, LoadMass, Rule};

use crate::pb;

#[must_use]
pub fn drive_limits_to_pb(report: &DriveLimitsReport) -> pb::DriveLimitsReport {
    let axis = |axis: Axis| report.axes.get(axis).as_ref().map(limit_to_pb);
    pb::DriveLimitsReport {
        speed_mps: axis(Axis::Speed),
        accel_mps2: axis(Axis::Accel),
        decel_mps2: axis(Axis::Decel),
        angular_accel_radps2: axis(Axis::AngularAccel),
        lateral_accel_mps2: axis(Axis::LateralAccel),
        jerk_mps3: axis(Axis::Jerk),
        lateral_jerk_mps3: axis(Axis::LateralJerk),
        load_mass: report.load_mass.map(|mass| {
            let (kind, kg) = match mass {
                LoadMass::Known(kg) => (pb::LoadMassKind::Known, kg),
                LoadMass::AssumedRated(kg) => (pb::LoadMassKind::AssumedRated, kg),
                LoadMass::Unknown => (pb::LoadMassKind::Unknown, 0.0),
            };
            pb::LoadMass {
                kind: kind.into(),
                kg,
            }
        }),
        without_settings: report.without_settings,
    }
}

/// A value this build does not know reads as unknown, so a newer robot's
/// limit still shows with its number rather than vanish. A value that is not a
/// finite number is dropped: it cannot be a limit.
#[must_use]
pub fn drive_limits_from_pb(msg: &pb::DriveLimitsReport) -> DriveLimitsReport {
    let axes = Axes {
        speed_mps: msg.speed_mps.as_ref(),
        accel_mps2: msg.accel_mps2.as_ref(),
        decel_mps2: msg.decel_mps2.as_ref(),
        angular_accel_radps2: msg.angular_accel_radps2.as_ref(),
        lateral_accel_mps2: msg.lateral_accel_mps2.as_ref(),
        jerk_mps3: msg.jerk_mps3.as_ref(),
        lateral_jerk_mps3: msg.lateral_jerk_mps3.as_ref(),
    };
    DriveLimitsReport {
        axes: Axes::from_fn(|axis| axes.get(axis).and_then(limit_from_pb)),
        load_mass: msg.load_mass.as_ref().and_then(|mass| {
            match pb::LoadMassKind::try_from(mass.kind) {
                Ok(pb::LoadMassKind::Known) => Some(LoadMass::Known(mass.kg)),
                Ok(pb::LoadMassKind::AssumedRated) => Some(LoadMass::AssumedRated(mass.kg)),
                Ok(pb::LoadMassKind::Unknown) => Some(LoadMass::Unknown),
                Ok(pb::LoadMassKind::Unspecified) | Err(_) => None,
            }
        }),
        without_settings: msg.without_settings,
    }
}

fn limit_to_pb(limit: &ReportedLimit) -> pb::AxisLimit {
    use pb::LimitSourceKind as Kind;
    let mut source = pb::LimitSource::default();
    let kind = match &limit.source {
        LimitSource::Hardware => Kind::Hardware,
        LimitSource::SiteTuning => Kind::SiteTuning,
        LimitSource::GrossMass => Kind::GrossMass,
        LimitSource::Pair { payload } => {
            source.payload.clone_from(payload);
            Kind::Pair
        }
        LimitSource::Pinned { payload } => {
            source.payload.clone_from(payload);
            Kind::Pinned
        }
        LimitSource::Tag { payload, tag } => {
            source.payload.clone_from(payload);
            source.tag.clone_from(tag);
            Kind::Tag
        }
        LimitSource::Calculated { payload, rule } => {
            source.payload.clone_from(payload);
            source.rule = match rule {
                Rule::VehicleTipping => pb::CalculatedRule::VehicleTipping,
                Rule::LoadTipping => pb::CalculatedRule::LoadTipping,
                Rule::Sliding => pb::CalculatedRule::Sliding,
            }
            .into();
            Kind::Calculated
        }
        LimitSource::Battery => Kind::Battery,
        LimitSource::SlowingHeld => Kind::SlowingHeld,
        LimitSource::AlarmGrade => Kind::AlarmGrade,
        LimitSource::FleetTraffic => Kind::FleetTraffic,
        LimitSource::Unknown => Kind::Unspecified,
    };
    source.kind = kind.into();
    pb::AxisLimit {
        value: limit.value,
        source: Some(source),
    }
}

fn limit_from_pb(msg: &pb::AxisLimit) -> Option<ReportedLimit> {
    use pb::LimitSourceKind as Kind;
    if !msg.value.is_finite() {
        return None;
    }
    let source = msg.source.clone().unwrap_or_default();
    let payload = source.payload;
    let rule = match pb::CalculatedRule::try_from(source.rule) {
        Ok(pb::CalculatedRule::VehicleTipping) => Some(Rule::VehicleTipping),
        Ok(pb::CalculatedRule::LoadTipping) => Some(Rule::LoadTipping),
        Ok(pb::CalculatedRule::Sliding) => Some(Rule::Sliding),
        Ok(pb::CalculatedRule::Unspecified) | Err(_) => None,
    };
    let source = match Kind::try_from(source.kind) {
        Ok(Kind::Hardware) => LimitSource::Hardware,
        Ok(Kind::SiteTuning) => LimitSource::SiteTuning,
        Ok(Kind::GrossMass) => LimitSource::GrossMass,
        Ok(Kind::Pair) => LimitSource::Pair { payload },
        Ok(Kind::Pinned) => LimitSource::Pinned { payload },
        Ok(Kind::Tag) => LimitSource::Tag {
            payload,
            tag: source.tag,
        },
        Ok(Kind::Calculated) => rule.map_or(LimitSource::Unknown, |rule| LimitSource::Calculated {
            payload,
            rule,
        }),
        Ok(Kind::Battery) => LimitSource::Battery,
        Ok(Kind::SlowingHeld) => LimitSource::SlowingHeld,
        Ok(Kind::AlarmGrade) => LimitSource::AlarmGrade,
        Ok(Kind::FleetTraffic) => LimitSource::FleetTraffic,
        Ok(Kind::Unspecified) | Err(_) => LimitSource::Unknown,
    };
    Some(ReportedLimit {
        value: msg.value,
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(value: f64, source: LimitSource) -> ReportedLimit {
        ReportedLimit { value, source }
    }

    /// Every source and load mass, and a robot driving without settings, go out
    /// and read back as they were.
    #[test]
    fn a_report_reads_back_as_it_went_out() {
        let report = DriveLimitsReport {
            axes: Axes {
                speed_mps: Some(limit(0.4, LimitSource::SlowingHeld)),
                accel_mps2: Some(limit(
                    0.3,
                    LimitSource::Tag {
                        payload: "glass".into(),
                        tag: "fragile".into(),
                    },
                )),
                decel_mps2: Some(limit(0.5, LimitSource::Battery)),
                angular_accel_radps2: Some(limit(
                    0.8,
                    LimitSource::Pair {
                        payload: "glass".into(),
                    },
                )),
                lateral_accel_mps2: Some(limit(
                    0.6,
                    LimitSource::Calculated {
                        payload: "glass".into(),
                        rule: Rule::VehicleTipping,
                    },
                )),
                jerk_mps3: Some(limit(
                    2.0,
                    LimitSource::Pinned {
                        payload: "glass".into(),
                    },
                )),
                lateral_jerk_mps3: None,
            },
            load_mass: Some(LoadMass::AssumedRated(120.0)),
            without_settings: false,
        };
        assert_eq!(drive_limits_from_pb(&drive_limits_to_pb(&report)), report);
        for mass in [LoadMass::Known(0.0), LoadMass::Unknown] {
            let report = DriveLimitsReport {
                axes: Axes {
                    speed_mps: Some(limit(1.5, LimitSource::Hardware)),
                    accel_mps2: Some(limit(0.8, LimitSource::SiteTuning)),
                    decel_mps2: Some(limit(1.0, LimitSource::GrossMass)),
                    ..Axes::default()
                },
                load_mass: Some(mass),
                without_settings: true,
            };
            assert_eq!(drive_limits_from_pb(&drive_limits_to_pb(&report)), report);
        }
        let alarmed = DriveLimitsReport {
            axes: Axes {
                speed_mps: Some(limit(0.6, LimitSource::AlarmGrade)),
                ..Axes::default()
            },
            load_mass: None,
            without_settings: false,
        };
        assert_eq!(drive_limits_from_pb(&drive_limits_to_pb(&alarmed)), alarmed);
        let capped = DriveLimitsReport {
            axes: Axes {
                speed_mps: Some(limit(0.6, LimitSource::FleetTraffic)),
                ..Axes::default()
            },
            load_mass: None,
            without_settings: false,
        };
        assert_eq!(drive_limits_from_pb(&drive_limits_to_pb(&capped)), capped);
    }

    /// A source this build does not know keeps its number, unnamed; a number
    /// that is not finite is no limit.
    #[test]
    fn what_cannot_be_read_stays_shown_or_drops() {
        let msg = pb::DriveLimitsReport {
            speed_mps: Some(pb::AxisLimit {
                value: 1.0,
                source: Some(pb::LimitSource {
                    kind: 42,
                    ..pb::LimitSource::default()
                }),
            }),
            accel_mps2: Some(pb::AxisLimit {
                value: f64::NAN,
                source: None,
            }),
            ..pb::DriveLimitsReport::default()
        };
        let report = drive_limits_from_pb(&msg);
        assert_eq!(
            report.axes.speed_mps,
            Some(limit(1.0, LimitSource::Unknown))
        );
        assert_eq!(report.axes.accel_mps2, None);
        assert_eq!(report.load_mass, None);
        assert!(!report.without_settings);
    }
}

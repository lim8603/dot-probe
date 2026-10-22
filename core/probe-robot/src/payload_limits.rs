//! How what the robot carries limits the way it drives.
//!
//! The motion kernel ([`probe_motion::drive_limits`]) turns the robot model's limits
//! and the payloads aboard into one limit per axis, each naming its source. This
//! module tells the kernel what is aboard, holds the limits the robot drives by now
//! and turns them into a [`MotionEnvelope`]. Limits narrow at once and widen only
//! while the robot stands: a load that seems to vanish on the way has fallen off or
//! a sensor has failed, and is no reason to speed up. See ADR-099.

use probe_motion::drive_limits::{
    Axes, Axis, Carried, DriveLimits, Limit, LoadLimits, VibrationBand,
};

use crate::envelope::MotionEnvelope;
use crate::types::Load;

/// What the robot carries, as the kernel takes it, from its `load` judgement and
/// `work`, the payloads its work says are aboard (`None` when it says nothing).
/// `candidates` are every payload the robot may carry.
///
/// Where the evidence parts, the robot takes it that it carries: payloads its work
/// names are carried whatever the sensor reads, since a sensor stuck at empty
/// would otherwise let a laden robot drive as an empty one. A load the sensor
/// reads or cannot tell, with no payload named, is the strictest of any the robot
/// may carry. Only an empty reading with no payload named is empty.
#[must_use]
pub fn carried(load: Load, work: Option<&[LoadLimits]>, candidates: &[LoadLimits]) -> Carried {
    match (load, work) {
        (_, Some(aboard)) if !aboard.is_empty() => Carried::Loads(aboard.to_vec()),
        (Load::Absent, _) => Carried::Empty,
        (Load::Present | Load::Unknown, _) => Carried::Unidentified(candidates.to_vec()),
    }
}

/// The envelope `limits` make: each axis's value, an open axis infinite; a
/// payload's angular limit holds the turn both ways. Lateral jerk has no field
/// of its own: [`turn_cap`] turns it into one at the speed driven.
#[must_use]
pub fn envelope(limits: &DriveLimits) -> MotionEnvelope {
    let value = |axis: Axis| {
        limits
            .axes
            .get(axis)
            .as_ref()
            .map_or(f64::INFINITY, |limit| limit.value)
    };
    MotionEnvelope {
        max_linear_accel: value(Axis::Accel),
        max_angular_accel: value(Axis::AngularAccel),
        max_angular_decel: value(Axis::AngularAccel),
        max_lateral_accel: value(Axis::LateralAccel),
        max_speed: value(Axis::Speed),
        max_decel: value(Axis::Decel),
        max_jerk: value(Axis::Jerk),
        ..MotionEnvelope::UNRESTRICTED
    }
}

/// The cap on the turn's change, rad/s², that keeps a bend's lateral jerk within
/// `lateral_jerk` (m/s³) at `speed` (m/s). The lateral acceleration `v·ω` changes
/// by `v·α` where the curvature steps at a steady speed, and by `2·v·α` along a
/// bend the robot speeds up or slows down on, its turn `α = k·v̇` changing with
/// the speed: `α ≤ j / 2v` holds both. Standing, none. See ADR-099.
#[must_use]
pub fn turn_cap(lateral_jerk: f64, speed: f64) -> f64 {
    if speed > 0.0 {
        lateral_jerk / (2.0 * speed)
    } else {
        f64::INFINITY
    }
}

/// The payload limits the robot drives by, and those waiting for it to stand.
#[derive(Debug, Clone, Default)]
pub struct PayloadLimits {
    applied: Option<DriveLimits>,
    waiting: Option<DriveLimits>,
}

impl PayloadLimits {
    /// Takes `limits`, the kernel's for what the robot carries now. Standing, the
    /// robot takes them whole. Moving, it takes each axis that narrows and each
    /// band it has not got, and keeps the rest until it stands.
    pub fn set(&mut self, limits: DriveLimits, standing: bool) {
        match &self.applied {
            Some(applied) if !standing => {
                let narrowed = narrowed(applied, &limits);
                self.waiting = (narrowed != limits).then_some(limits);
                self.applied = Some(narrowed);
            }
            _ => {
                self.applied = Some(limits);
                self.waiting = None;
            }
        }
    }

    /// The robot stands: limits that waited for it apply.
    pub fn stand(&mut self) {
        if let Some(waiting) = self.waiting.take() {
            self.applied = Some(waiting);
        }
    }

    /// The limits the robot drives by now, each axis with its source; `None` before
    /// any were set.
    #[must_use]
    pub const fn applied(&self) -> Option<&DriveLimits> {
        self.applied.as_ref()
    }

    /// The envelope the limits applied make at `speed` (m/s), the lateral jerk
    /// turned into a cap on the turn's change there; open before any were set.
    #[must_use]
    pub fn envelope(&self, speed: f64) -> MotionEnvelope {
        let Some(applied) = &self.applied else {
            return MotionEnvelope::UNRESTRICTED;
        };
        let mut envelope = envelope(applied);
        if let Some(limit) = &applied.axes.lateral_jerk_mps3 {
            let turn = turn_cap(limit.value, speed);
            envelope.max_angular_accel = envelope.max_angular_accel.min(turn);
            envelope.max_angular_decel = envelope.max_angular_decel.min(turn);
        }
        envelope
    }
}

/// `applied` narrowed by `new` axis by axis, its bands joined with `new`'s. The
/// load mass stays the one last taken whole, until the robot stands.
fn narrowed(applied: &DriveLimits, new: &DriveLimits) -> DriveLimits {
    let axes = Axes::from_fn(|axis| {
        let lower = |a: &Limit, b: &Limit| {
            if b.value < a.value {
                b.clone()
            } else {
                a.clone()
            }
        };
        match (applied.axes.get(axis), new.axes.get(axis)) {
            (Some(a), Some(b)) => Some(lower(a, b)),
            (Some(a), None) => Some(a.clone()),
            (None, b) => b.clone(),
        }
    });
    let mut bands: Vec<VibrationBand> = applied.bands.clone();
    for band in &new.bands {
        if !bands.contains(band) {
            bands.push(*band);
        }
    }
    bands.sort_by(|a, b| a.low_mps.total_cmp(&b.low_mps));
    DriveLimits {
        axes,
        bands,
        load_mass: applied.load_mass,
    }
}

#[cfg(test)]
mod tests {
    use probe_motion::drive_limits::{RobotModelLimits, Source, drive_limits};

    use super::*;

    fn robot() -> RobotModelLimits {
        RobotModelLimits {
            hardware: Axes::from_fn(|axis| match axis {
                Axis::Speed => Some(1.5),
                Axis::Accel => Some(0.8),
                Axis::Decel => Some(1.2),
                _ => None,
            }),
            ..RobotModelLimits::default()
        }
    }

    fn payload(name: &str, speed: f64) -> LoadLimits {
        let mut load = LoadLimits {
            payload: name.into(),
            weight_kg: Some(0.0),
            ..LoadLimits::default()
        };
        load.pinned.limits.speed_mps = Some(speed);
        load
    }

    fn speed(limits: &PayloadLimits) -> (f64, Source) {
        let limit = limits.applied().unwrap().axes.speed_mps.clone().unwrap();
        (limit.value, limit.source)
    }

    /// Not knowing whether it carries anything, or told so by one source and not the
    /// other, the robot takes it that it does: what its work names, or else the
    /// strictest it may carry.
    #[test]
    fn a_load_the_robot_cannot_tell_is_carried() {
        let named = [payload("tote", 1.0)];
        let candidates = [payload("tote", 1.0), payload("glass", 0.4)];
        let cases = [
            (
                Load::Absent,
                Some(&named[..]),
                Carried::Loads(named.to_vec()),
            ),
            (Load::Absent, Some(&[][..]), Carried::Empty),
            (Load::Absent, None, Carried::Empty),
            (
                Load::Present,
                Some(&named[..]),
                Carried::Loads(named.to_vec()),
            ),
            (
                Load::Unknown,
                Some(&named[..]),
                Carried::Loads(named.to_vec()),
            ),
            (
                Load::Present,
                None,
                Carried::Unidentified(candidates.to_vec()),
            ),
            (
                Load::Unknown,
                None,
                Carried::Unidentified(candidates.to_vec()),
            ),
            (
                Load::Unknown,
                Some(&[][..]),
                Carried::Unidentified(candidates.to_vec()),
            ),
        ];
        for (load, work, expected) in cases {
            assert_eq!(
                carried(load, work, &candidates),
                expected,
                "{load:?} {work:?}"
            );
        }
    }

    #[test]
    fn the_envelope_carries_each_axis_and_leaves_the_rest_open() {
        let mut load = payload("glass", 0.4);
        load.pinned.limits.decel_mps2 = Some(0.3);
        load.pinned.limits.jerk_mps3 = Some(2.0);
        let limits = drive_limits(&robot(), &Carried::Loads(vec![load])).unwrap();
        let e = envelope(&limits);
        assert!((e.max_speed - 0.4).abs() < 1e-12);
        assert!((e.max_decel - 0.3).abs() < 1e-12);
        assert!((e.max_jerk - 2.0).abs() < 1e-12);
        assert!((e.max_linear_accel - 0.8).abs() < 1e-12);
        assert!(e.max_regen_accel.is_infinite() && e.max_lateral_accel.is_infinite());
        assert!((e.velocity_factor - 1.0).abs() < 1e-12);
    }

    /// Picking up glass on the way narrows at once; setting it down on the way does
    /// not widen until the robot stands.
    #[test]
    fn limits_narrow_at_once_and_widen_only_standing() {
        let empty = drive_limits(&robot(), &Carried::Empty).unwrap();
        let glass = drive_limits(&robot(), &Carried::Loads(vec![payload("glass", 0.4)])).unwrap();
        let mut limits = PayloadLimits::default();
        limits.set(empty.clone(), true);
        assert_eq!(speed(&limits), (1.5, Source::Hardware));

        limits.set(glass, false);
        assert_eq!(
            speed(&limits),
            (
                0.4,
                Source::Pinned {
                    payload: "glass".into()
                }
            )
        );

        limits.set(empty.clone(), false);
        assert!((speed(&limits).0 - 0.4).abs() < 1e-12, "held while moving");
        limits.stand();
        assert_eq!(speed(&limits), (1.5, Source::Hardware));
        assert_eq!(limits.applied(), Some(&empty));
    }

    #[test]
    fn bands_join_while_moving() {
        let band = |low_mps, high_mps| VibrationBand {
            low_mps,
            high_mps,
            min_accel_mps2: 0.3,
        };
        let banded = |b: VibrationBand| {
            let mut load = payload("panel", 1.5);
            load.pinned.bands = vec![b];
            drive_limits(&robot(), &Carried::Loads(vec![load])).unwrap()
        };
        let mut limits = PayloadLimits::default();
        limits.set(banded(band(0.6, 0.8)), true);
        limits.set(banded(band(0.2, 0.3)), false);
        assert_eq!(
            limits.applied().unwrap().bands,
            vec![band(0.2, 0.3), band(0.6, 0.8)]
        );
        limits.stand();
        assert_eq!(limits.applied().unwrap().bands, vec![band(0.2, 0.3)]);
    }
}

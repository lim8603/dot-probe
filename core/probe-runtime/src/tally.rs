//! What the real-time threads count for the robot's lifetime counters.
//!
//! A real-time thread cannot take the lock the counter book sits behind, so it adds
//! to these atomics instead, and a sampler off the real-time path reads the totals
//! and adds what changed since its last read. The totals start from zero every run:
//! what came before lives in the book. See ADR-091.

use std::sync::atomic::{AtomicU64, Ordering};

/// Lock-free totals of one run, written by the control loop and the BMS's device
/// thread.
#[derive(Debug, Default)]
pub struct Tally {
    /// Distance driven, in micrometres: whole units keep the sum exact over years.
    odometer_um: AtomicU64,
    /// Times the fault axis went into the E-Stop.
    estop_entries: AtomicU64,
    /// Time charge current flowed into the pack, in ms.
    charge_ms: AtomicU64,
    /// Charge that flowed into the pack, in mA·ms: the current is rounded to whole
    /// milliamps and multiplied by whole milliseconds, so no rounding builds up.
    charge_mams: AtomicU64,
    /// Charges begun. See [`ChargeMeter`].
    charges: AtomicU64,
}

impl Tally {
    /// Adds the distance a tick drove, in metres. Wait-free.
    pub(crate) fn add_distance(&self, metres: f64) {
        if metres.is_nan() || metres <= 0.0 {
            return;
        }
        // A float cast saturates, and no tick drives anywhere near `u64::MAX` µm.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let um = (metres * 1e6).round() as u64;
        self.odometer_um.fetch_add(um, Ordering::Relaxed);
    }

    /// Counts the fault axis going into the E-Stop. Wait-free.
    pub(crate) fn count_estop_entry(&self) {
        self.estop_entries.fetch_add(1, Ordering::Relaxed);
    }

    /// The distance driven this run, in metres.
    #[must_use]
    pub fn odometer_m(&self) -> f64 {
        // Exact below 2^53 µm, some 9,000 km in one run.
        #[allow(clippy::cast_precision_loss)]
        let um = self.odometer_um.load(Ordering::Relaxed) as f64;
        um / 1e6
    }

    /// The times the fault axis went into the E-Stop this run.
    #[must_use]
    pub fn estop_entries(&self) -> u64 {
        self.estop_entries.load(Ordering::Relaxed)
    }

    /// The time charge current flowed this run, in seconds.
    #[must_use]
    pub fn charge_s(&self) -> f64 {
        // Exact below 2^53 ms.
        #[allow(clippy::cast_precision_loss)]
        let ms = self.charge_ms.load(Ordering::Relaxed) as f64;
        ms / 1e3
    }

    /// The charge that flowed into the pack this run, in Ah.
    #[must_use]
    pub fn charge_ah(&self) -> f64 {
        // Exact below 2^53 mA·ms, some 2.5 million Ah in one run.
        #[allow(clippy::cast_precision_loss)]
        let mams = self.charge_mams.load(Ordering::Relaxed) as f64;
        mams / 3.6e9
    }

    /// The charges begun this run.
    #[must_use]
    pub fn charges(&self) -> u64 {
        self.charges.load(Ordering::Relaxed)
    }
}

/// A frame further apart from the one before than this, in ms, leaves the span
/// between them uncounted: the BMS was silent, and what flowed meanwhile is unknown.
pub const MAX_FRAME_GAP_MS: u64 = 5_000;

/// A charge current that stops for longer than this, in ms, ends the charge: the next
/// one that flows begins another. Shorter stops, such as a pause between a charger's
/// stages or a contact that bounced, belong to the same charge.
pub const CHARGE_GAP_MS: u64 = 60_000;

/// Integrates the BMS's frames into the [`Tally`]'s charge totals, on the BMS's device
/// thread. A frame charges when the BMS reports it charging and the current into the
/// pack is above `flow_a`: a brief negative current while braking is not a charge, nor
/// a near-zero one while balancing. The span from the previous frame counts toward
/// what the later frame shows, on the frames' own monotonic stamps.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChargeMeter {
    flow_a: f32,
    last_frame_ms: Option<u64>,
    last_flow_ms: Option<u64>,
}

impl ChargeMeter {
    pub(crate) fn new(flow_a: f32) -> Self {
        Self {
            flow_a,
            last_frame_ms: None,
            last_flow_ms: None,
        }
    }

    /// Takes one frame: its stamp, whether the BMS reports charging, and the pack
    /// current, negative into the pack. A frame stamped no later than the last is
    /// skipped. Wait-free.
    pub(crate) fn frame(&mut self, tally: &Tally, stamp_ms: u64, charging: bool, current_a: f32) {
        let span_ms = match self.last_frame_ms {
            Some(last) if stamp_ms <= last => return,
            Some(last) if stamp_ms - last <= MAX_FRAME_GAP_MS => stamp_ms - last,
            _ => 0,
        };
        self.last_frame_ms = Some(stamp_ms);
        if !(charging && -current_a > self.flow_a) {
            return;
        }
        if self
            .last_flow_ms
            .is_none_or(|last| stamp_ms - last > CHARGE_GAP_MS)
        {
            tally.charges.fetch_add(1, Ordering::Relaxed);
        }
        self.last_flow_ms = Some(stamp_ms);
        tally.charge_ms.fetch_add(span_ms, Ordering::Relaxed);
        // A float cast saturates, and no pack takes `u64::MAX` mA.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ma = (f64::from(-current_a) * 1e3).round() as u64;
        tally
            .charge_mams
            .fetch_add(ma.saturating_mul(span_ms), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_adds_up_in_whole_micrometres_and_never_goes_back() {
        let tally = Tally::default();
        for _ in 0..1_000 {
            tally.add_distance(0.012_345_6);
        }
        tally.add_distance(-1.0);
        tally.add_distance(f64::NAN);
        assert!((tally.odometer_m() - 12.346).abs() < 1e-9);
    }

    #[test]
    fn estop_entries_count_one_each() {
        let tally = Tally::default();
        tally.count_estop_entry();
        tally.count_estop_entry();
        assert_eq!(tally.estop_entries(), 2);
    }

    #[test]
    fn an_hour_at_ten_amps_is_ten_ampere_hours_in_one_charge() {
        let tally = Tally::default();
        let mut meter = ChargeMeter::new(0.5);
        for i in 0..=3_600 {
            meter.frame(&tally, 1_000 + i * 1_000, true, -10.0);
        }
        assert!((tally.charge_s() - 3_600.0).abs() < 1e-9);
        assert!((tally.charge_ah() - 10.0).abs() < 1e-6);
        assert_eq!(tally.charges(), 1);
    }

    #[test]
    fn braking_balancing_and_a_trickle_are_no_charge() {
        let tally = Tally::default();
        let mut meter = ChargeMeter::new(0.5);
        // Regenerative braking: current into the pack while the BMS reports discharge.
        meter.frame(&tally, 0, false, -20.0);
        meter.frame(&tally, 100, false, -20.0);
        // Charging reported, current within the no-flow threshold.
        meter.frame(&tally, 200, true, -0.3);
        meter.frame(&tally, 300, true, -0.3);
        assert_eq!(tally.charges(), 0);
        assert!(tally.charge_s().abs() < f64::EPSILON);
    }

    #[test]
    fn a_short_stop_stays_one_charge_and_a_long_one_begins_another() {
        let tally = Tally::default();
        let mut meter = ChargeMeter::new(0.5);
        meter.frame(&tally, 0, true, -5.0);
        meter.frame(&tally, 1_000, true, -5.0);
        meter.frame(&tally, 2_000, false, 0.0);
        meter.frame(&tally, 30_000, true, -5.0);
        assert_eq!(tally.charges(), 1, "a 29 s stop");
        meter.frame(&tally, 95_000, true, -5.0);
        assert_eq!(tally.charges(), 2, "a 65 s stop");
    }

    #[test]
    fn a_silent_bms_leaves_its_gap_uncounted_and_a_stale_frame_is_skipped() {
        let tally = Tally::default();
        let mut meter = ChargeMeter::new(0.5);
        meter.frame(&tally, 0, true, -5.0);
        meter.frame(&tally, 1_000, true, -5.0);
        meter.frame(&tally, 1_000, true, -5.0);
        meter.frame(&tally, 500, true, -5.0);
        meter.frame(&tally, 20_000, true, -5.0);
        meter.frame(&tally, 21_000, true, -5.0);
        assert!((tally.charge_s() - 2.0).abs() < 1e-9);
    }
}

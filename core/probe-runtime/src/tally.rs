//! What the real-time threads count for the robot's lifetime counters.
//!
//! A real-time thread cannot take the lock the counter book sits behind, so it adds
//! to these atomics instead, and a sampler off the real-time path reads the totals
//! and adds what changed since its last read. The totals start from zero every run:
//! what came before lives in the book. The charge under way is published the same
//! way, for the sampler to record each charge once it ends. See ADR-091.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, OnceLock};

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
    /// The latest charge, under way or ended. See [`ChargeCell`].
    charge: ChargeCell,
    /// The stamp of the BMS's latest frame, plus one: zero before the first.
    last_frame_ms: AtomicU64,
    /// Times the brakes went from all released to holding. See [`BrakeCycles`].
    brake_engagements: AtomicU64,
    /// Times the main and the charge contactor closed. See [`ContactorCycles`].
    main_contactor_closes: AtomicU64,
    charge_contactor_closes: AtomicU64,
    /// The names the brake and the contactor bank were attached under, which their
    /// counts are kept under as parts. Set once, before their threads start.
    brake_name: OnceLock<String>,
    contactor_name: OnceLock<String>,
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

    /// The latest charge of this run as its last flowing frame left it, `None` before
    /// the first. Whether it has ended is told against [`Self::last_frame_ms`].
    #[must_use]
    pub fn charge(&self) -> Option<Charge> {
        self.charge.read()
    }

    /// The stamp of the BMS's latest frame, on the BMS's clock; `None` before the
    /// first.
    #[must_use]
    pub fn last_frame_ms(&self) -> Option<u64> {
        self.last_frame_ms.load(Ordering::Relaxed).checked_sub(1)
    }

    /// The times the brakes engaged this run, and the name of the brake they count
    /// for; `None` without a brake.
    #[must_use]
    pub fn brake_engagements(&self) -> Option<(&str, u64)> {
        self.brake_name.get().map(|name| {
            (
                name.as_str(),
                self.brake_engagements.load(Ordering::Relaxed),
            )
        })
    }

    /// The times the main and the charge contactor closed this run, and the name of
    /// the bank they count for; `None` without a contactor bank.
    #[must_use]
    pub fn contactor_closes(&self) -> Option<(&str, u64, u64)> {
        self.contactor_name.get().map(|name| {
            (
                name.as_str(),
                self.main_contactor_closes.load(Ordering::Relaxed),
                self.charge_contactor_closes.load(Ordering::Relaxed),
            )
        })
    }

    /// Names the brake its engagements count for. The first name stands.
    pub(crate) fn name_brake(&self, name: &str) {
        let _ = self.brake_name.set(name.to_owned());
    }

    /// Names the contactor bank its closes count for. The first name stands.
    pub(crate) fn name_contactor(&self, name: &str) {
        let _ = self.contactor_name.set(name.to_owned());
    }
}

/// A device lost, told to a cycle counter by another closure on the same device
/// thread: the next frame the counter takes then starts a new run. Wait-free.
#[derive(Debug, Clone, Default)]
pub(crate) struct Lost(Arc<AtomicBool>);

impl Lost {
    /// The device was lost: the frames before it and after it are not one run.
    pub(crate) fn mark(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn take(&self) -> bool {
        self.0.swap(false, Ordering::Relaxed)
    }
}

/// Counts the brakes engaging, on the brake's device thread: each time the frames go
/// from every brake released to not, one engagement. Only a change two frames read
/// counts: a frame with no reading, or the device lost in between, breaks the run, so
/// a hold across a silence, or one in place before the first frame, is not guessed.
#[derive(Debug, Clone, Default)]
pub(crate) struct BrakeCycles {
    released: Option<bool>,
    lost: Lost,
}

impl BrakeCycles {
    /// What tells this counter its device was lost.
    pub(crate) fn lost(&self) -> Lost {
        self.lost.clone()
    }

    /// Takes a frame: whether every brake reads released, `None` without a reading.
    /// Wait-free.
    pub(crate) fn see(&mut self, tally: &Tally, released: Option<bool>) {
        if self.lost.take() {
            self.released = None;
        }
        if self.released == Some(true) && released == Some(false) {
            tally.brake_engagements.fetch_add(1, Ordering::Relaxed);
        }
        self.released = released;
    }
}

/// Counts the main and the charge contactor closing, on the contactor bank's device
/// thread, each from a frame that read it open or moving to one that reads it closed.
/// As with [`BrakeCycles`], only a change two frames read counts.
#[derive(Debug, Clone, Default)]
pub(crate) struct ContactorCycles {
    main_closed: Option<bool>,
    charge_closed: Option<bool>,
    lost: Lost,
}

impl ContactorCycles {
    /// What tells this counter its device was lost.
    pub(crate) fn lost(&self) -> Lost {
        self.lost.clone()
    }

    /// Takes a frame: whether each contactor reads closed, `None` without a reading.
    /// Wait-free.
    pub(crate) fn see(
        &mut self,
        tally: &Tally,
        main_closed: Option<bool>,
        charge_closed: Option<bool>,
    ) {
        if self.lost.take() {
            self.main_closed = None;
            self.charge_closed = None;
        }
        if self.main_closed == Some(false) && main_closed == Some(true) {
            tally.main_contactor_closes.fetch_add(1, Ordering::Relaxed);
        }
        if self.charge_closed == Some(false) && charge_closed == Some(true) {
            tally
                .charge_contactor_closes
                .fetch_add(1, Ordering::Relaxed);
        }
        self.main_closed = main_closed;
        self.charge_closed = charge_closed;
    }
}

/// One charge as the BMS's frames saw it: stamps on the BMS's monotonic clock, the
/// current's time and amount as the [`Tally`] counts them, and the pack as the first
/// and last flowing frames read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Charge {
    /// The charge's number in this run, from 1: the [`Tally::charges`] count it began.
    pub number: u64,
    /// The first and the last frame the current flowed in, in ms.
    pub start_ms: u64,
    pub last_flow_ms: u64,
    /// The time the current flowed, in ms, as [`Tally::charge_s`] counts it.
    pub flow_ms: u64,
    /// The charge that flowed, in mA·ms, as [`Tally::charge_ah`] counts it.
    pub charge_mams: u64,
    /// The state of charge at the first and the last flowing frame, 0.0 to 1.0.
    pub start_soc: f32,
    pub end_soc: f32,
    /// The highest cell temperature any flowing frame read, in °C; `None` when no
    /// frame read one.
    pub max_cell_temp_c: Option<f32>,
}

impl Charge {
    /// Whether the charge has ended by the frame stamped `frame_ms`: the current has
    /// not flowed for longer than [`CHARGE_GAP_MS`], so the next that flows begins
    /// another.
    #[must_use]
    pub fn ended_by(&self, frame_ms: u64) -> bool {
        frame_ms.saturating_sub(self.last_flow_ms) > CHARGE_GAP_MS
    }
}

/// A [`Charge`] behind a sequence lock: the BMS's device thread writes it without
/// waiting, and a reader off the real-time path retries a read the writer crossed.
/// One writer only.
#[derive(Debug, Default)]
struct ChargeCell {
    /// Odd while a write is under way; zero before the first.
    seq: AtomicU64,
    number: AtomicU64,
    start_ms: AtomicU64,
    last_flow_ms: AtomicU64,
    flow_ms: AtomicU64,
    charge_mams: AtomicU64,
    /// `f32` bits.
    start_soc: AtomicU32,
    end_soc: AtomicU32,
    /// `f32` bits; NaN for none.
    max_cell_temp_c: AtomicU32,
}

impl ChargeCell {
    fn write(&self, charge: &Charge) {
        let seq = self.seq.load(Ordering::Relaxed);
        self.seq.store(seq.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        self.number.store(charge.number, Ordering::Relaxed);
        self.start_ms.store(charge.start_ms, Ordering::Relaxed);
        self.last_flow_ms
            .store(charge.last_flow_ms, Ordering::Relaxed);
        self.flow_ms.store(charge.flow_ms, Ordering::Relaxed);
        self.charge_mams
            .store(charge.charge_mams, Ordering::Relaxed);
        self.start_soc
            .store(charge.start_soc.to_bits(), Ordering::Relaxed);
        self.end_soc
            .store(charge.end_soc.to_bits(), Ordering::Relaxed);
        self.max_cell_temp_c.store(
            charge.max_cell_temp_c.unwrap_or(f32::NAN).to_bits(),
            Ordering::Relaxed,
        );
        self.seq.store(seq.wrapping_add(2), Ordering::Release);
    }

    fn read(&self) -> Option<Charge> {
        loop {
            let before = self.seq.load(Ordering::Acquire);
            if before == 0 {
                return None;
            }
            if before % 2 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let temp = f32::from_bits(self.max_cell_temp_c.load(Ordering::Relaxed));
            let charge = Charge {
                number: self.number.load(Ordering::Relaxed),
                start_ms: self.start_ms.load(Ordering::Relaxed),
                last_flow_ms: self.last_flow_ms.load(Ordering::Relaxed),
                flow_ms: self.flow_ms.load(Ordering::Relaxed),
                charge_mams: self.charge_mams.load(Ordering::Relaxed),
                start_soc: f32::from_bits(self.start_soc.load(Ordering::Relaxed)),
                end_soc: f32::from_bits(self.end_soc.load(Ordering::Relaxed)),
                max_cell_temp_c: (!temp.is_nan()).then_some(temp),
            };
            fence(Ordering::Acquire);
            if self.seq.load(Ordering::Relaxed) == before {
                return Some(charge);
            }
        }
    }
}

/// A frame further apart from the one before than this, in ms, leaves the span
/// between them uncounted: the BMS was silent, and what flowed meanwhile is unknown.
pub const MAX_FRAME_GAP_MS: u64 = 5_000;

/// A charge current that stops for longer than this, in ms, ends the charge: the next
/// one that flows begins another. Shorter stops, such as a pause between a charger's
/// stages or a contact that bounced, belong to the same charge.
pub const CHARGE_GAP_MS: u64 = 60_000;

/// What [`ChargeMeter`] reads of one BMS frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ChargeFrame {
    /// The frame's stamp on the BMS's monotonic clock, in ms.
    pub stamp_ms: u64,
    /// The BMS reports the pack charging.
    pub charging: bool,
    /// The pack current, negative into the pack, in A.
    pub current_a: f32,
    /// The state of charge, 0.0 to 1.0.
    pub soc: f32,
    /// The highest cell temperature the frame read, in °C.
    pub max_cell_temp_c: Option<f32>,
}

/// Integrates the BMS's frames into the [`Tally`]'s charge totals, on the BMS's device
/// thread. A frame charges when the BMS reports it charging and the current into the
/// pack is above `flow_a`: a brief negative current while braking is not a charge, nor
/// a near-zero one while balancing. The span from the previous frame counts toward
/// what the later frame shows, on the frames' own monotonic stamps. Each flowing frame
/// also updates the [`Charge`] it belongs to, so a charge's record and the charge
/// count share one boundary.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChargeMeter {
    flow_a: f32,
    last_frame_ms: Option<u64>,
    charge: Option<Charge>,
}

impl ChargeMeter {
    pub(crate) fn new(flow_a: f32) -> Self {
        Self {
            flow_a,
            last_frame_ms: None,
            charge: None,
        }
    }

    /// Takes one frame. A frame stamped no later than the last is skipped. Wait-free.
    pub(crate) fn frame(&mut self, tally: &Tally, frame: ChargeFrame) {
        let stamp_ms = frame.stamp_ms;
        let span_ms = match self.last_frame_ms {
            Some(last) if stamp_ms <= last => return,
            Some(last) if stamp_ms - last <= MAX_FRAME_GAP_MS => stamp_ms - last,
            _ => 0,
        };
        self.last_frame_ms = Some(stamp_ms);
        tally
            .last_frame_ms
            .store(stamp_ms.saturating_add(1), Ordering::Relaxed);
        if !(frame.charging && -frame.current_a > self.flow_a) {
            return;
        }
        // A float cast saturates, and no pack takes `u64::MAX` mA.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ma = (f64::from(-frame.current_a) * 1e3).round() as u64;
        let mams = ma.saturating_mul(span_ms);
        let charge = match self.charge {
            Some(mut charge) if !charge.ended_by(stamp_ms) => {
                charge.max_cell_temp_c = hotter(charge.max_cell_temp_c, frame.max_cell_temp_c);
                charge
            }
            ended => {
                tally.charges.fetch_add(1, Ordering::Relaxed);
                Charge {
                    number: ended.map_or(1, |c| c.number + 1),
                    start_ms: stamp_ms,
                    last_flow_ms: stamp_ms,
                    flow_ms: 0,
                    charge_mams: 0,
                    start_soc: frame.soc,
                    end_soc: frame.soc,
                    max_cell_temp_c: frame.max_cell_temp_c,
                }
            }
        };
        let charge = Charge {
            last_flow_ms: stamp_ms,
            flow_ms: charge.flow_ms + span_ms,
            charge_mams: charge.charge_mams.saturating_add(mams),
            end_soc: frame.soc,
            ..charge
        };
        self.charge = Some(charge);
        tally.charge_ms.fetch_add(span_ms, Ordering::Relaxed);
        tally.charge_mams.fetch_add(mams, Ordering::Relaxed);
        tally.charge.write(&charge);
    }
}

/// The higher of two temperatures, either of which may be missing.
fn hotter(a: Option<f32>, b: Option<f32>) -> Option<f32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(stamp_ms: u64, charging: bool, current_a: f32) -> ChargeFrame {
        ChargeFrame {
            stamp_ms,
            charging,
            current_a,
            soc: 0.5,
            max_cell_temp_c: None,
        }
    }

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
            meter.frame(&tally, at(1_000 + i * 1_000, true, -10.0));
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
        meter.frame(&tally, at(0, false, -20.0));
        meter.frame(&tally, at(100, false, -20.0));
        // Charging reported, current within the no-flow threshold.
        meter.frame(&tally, at(200, true, -0.3));
        meter.frame(&tally, at(300, true, -0.3));
        assert_eq!(tally.charges(), 0);
        assert!(tally.charge_s().abs() < f64::EPSILON);
    }

    #[test]
    fn a_short_stop_stays_one_charge_and_a_long_one_begins_another() {
        let tally = Tally::default();
        let mut meter = ChargeMeter::new(0.5);
        meter.frame(&tally, at(0, true, -5.0));
        meter.frame(&tally, at(1_000, true, -5.0));
        meter.frame(&tally, at(2_000, false, 0.0));
        meter.frame(&tally, at(30_000, true, -5.0));
        assert_eq!(tally.charges(), 1, "a 29 s stop");
        meter.frame(&tally, at(95_000, true, -5.0));
        assert_eq!(tally.charges(), 2, "a 65 s stop");
    }

    #[test]
    fn a_silent_bms_leaves_its_gap_uncounted_and_a_stale_frame_is_skipped() {
        let tally = Tally::default();
        let mut meter = ChargeMeter::new(0.5);
        meter.frame(&tally, at(0, true, -5.0));
        meter.frame(&tally, at(1_000, true, -5.0));
        meter.frame(&tally, at(1_000, true, -5.0));
        meter.frame(&tally, at(500, true, -5.0));
        meter.frame(&tally, at(20_000, true, -5.0));
        meter.frame(&tally, at(21_000, true, -5.0));
        assert!((tally.charge_s() - 2.0).abs() < 1e-9);
    }

    /// A charge's record shares the count's boundary: a short stop stays in it, a long
    /// one ends it, and the next that flows begins the next.
    #[test]
    fn a_charge_keeps_what_its_flowing_frames_read_until_a_long_stop_ends_it() {
        let tally = Tally::default();
        let mut meter = ChargeMeter::new(0.5);
        assert_eq!(tally.charge(), None);
        let frame = |stamp_ms, current_a: f32, soc, temp| ChargeFrame {
            stamp_ms,
            charging: true,
            current_a,
            soc,
            max_cell_temp_c: temp,
        };
        meter.frame(&tally, frame(10_000, -5.0, 0.20, Some(30.0)));
        meter.frame(&tally, frame(11_000, -5.0, 0.21, Some(34.0)));
        meter.frame(&tally, frame(12_000, -5.0, 0.22, None));
        meter.frame(&tally, at(13_000, false, 0.0));
        meter.frame(&tally, frame(40_000, -5.0, 0.30, Some(31.0)));
        let one = tally.charge().unwrap();
        assert_eq!(
            (one.number, one.start_ms, one.last_flow_ms, one.flow_ms),
            (1, 10_000, 40_000, 2_000)
        );
        assert_eq!(one.charge_mams, 10_000_000);
        assert_eq!((one.start_soc, one.end_soc), (0.20, 0.30));
        assert_eq!(one.max_cell_temp_c, Some(34.0));
        assert_eq!(tally.last_frame_ms(), Some(40_000));
        assert!(!one.ended_by(100_000));
        assert!(one.ended_by(100_001));

        meter.frame(&tally, at(100_001, false, 0.0));
        meter.frame(&tally, frame(100_500, -5.0, 0.31, None));
        let two = tally.charge().unwrap();
        assert_eq!((two.number, two.start_ms, two.flow_ms), (2, 100_500, 499));
        assert_eq!(two.max_cell_temp_c, None);
        assert_eq!(tally.charges(), 2);
        assert!(
            (tally.charge_s() - 2.499).abs() < 1e-9,
            "the two charges, no more"
        );
    }

    /// A reader never sees half of one write and half of another.
    #[test]
    fn a_charge_read_while_it_is_written_is_one_write_whole() {
        let cell = std::sync::Arc::new(ChargeCell::default());
        let writer = {
            let cell = std::sync::Arc::clone(&cell);
            std::thread::spawn(move || {
                for n in 1..=200_000_u64 {
                    cell.write(&Charge {
                        number: n,
                        start_ms: n,
                        last_flow_ms: n,
                        flow_ms: n,
                        charge_mams: n,
                        start_soc: 0.0,
                        end_soc: 0.0,
                        max_cell_temp_c: None,
                    });
                }
            })
        };
        while !writer.is_finished() {
            if let Some(c) = cell.read() {
                assert!(
                    [c.start_ms, c.last_flow_ms, c.flow_ms, c.charge_mams]
                        .iter()
                        .all(|&v| v == c.number),
                    "{c:?}"
                );
            }
        }
        writer.join().unwrap();
        assert_eq!(cell.read().unwrap().number, 200_000);
    }

    #[test]
    fn a_brake_engagement_is_a_release_then_a_hold_two_frames_read() {
        let tally = Tally::default();
        assert_eq!(tally.brake_engagements(), None, "no brake");
        tally.name_brake("brakes");
        tally.name_brake("other");
        let mut brake = BrakeCycles::default();
        // Held from before the first frame, then released and held again.
        for released in [Some(false), Some(true), Some(false), Some(false)] {
            brake.see(&tally, released);
        }
        // A hold across a silence is not guessed.
        for released in [Some(true), None, Some(false), Some(true), Some(false)] {
            brake.see(&tally, released);
        }
        assert_eq!(tally.brake_engagements(), Some(("brakes", 2)));
    }

    #[test]
    fn each_contactor_counts_its_own_closing() {
        let tally = Tally::default();
        tally.name_contactor("bank");
        let mut bank = ContactorCycles::default();
        bank.see(&tally, Some(true), Some(false));
        bank.see(&tally, Some(true), Some(true));
        bank.see(&tally, Some(false), Some(false));
        bank.see(&tally, Some(true), None);
        bank.see(&tally, Some(true), Some(true));
        assert_eq!(tally.contactor_closes(), Some(("bank", 1, 1)));
    }

    /// A device lost between two frames breaks the run as a frame with no reading does.
    #[test]
    fn a_device_lost_between_two_frames_breaks_the_run() {
        let tally = Tally::default();
        tally.name_brake("brakes");
        tally.name_contactor("bank");
        let mut brake = BrakeCycles::default();
        let mut bank = ContactorCycles::default();
        brake.see(&tally, Some(true));
        bank.see(&tally, Some(false), Some(false));
        brake.lost().mark();
        bank.lost().mark();
        brake.see(&tally, Some(false));
        bank.see(&tally, Some(true), Some(true));
        assert_eq!(tally.brake_engagements(), Some(("brakes", 0)));
        assert_eq!(tally.contactor_closes(), Some(("bank", 0, 0)));
        // Counted again from the first frame after the loss.
        brake.see(&tally, Some(true));
        brake.see(&tally, Some(false));
        bank.see(&tally, Some(false), Some(false));
        bank.see(&tally, Some(true), Some(true));
        assert_eq!(tally.brake_engagements(), Some(("brakes", 1)));
        assert_eq!(tally.contactor_closes(), Some(("bank", 1, 1)));
    }
}

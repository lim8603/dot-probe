//! The sampler that turns what the run counted into lifetime counters.
//!
//! Every sample reads the host's clock since boot, what the robot is doing and what
//! the control loop tallied, and adds to the book what changed since the sample
//! before; the first adds what the run tallied before it. Time is measured on
//! monotonic clocks only, the process's and the host's, so setting the wall clock
//! neither adds nor takes away time. A span between two samples counts toward the
//! mode and the task the second one sees.
//!
//! It also records each charge: the BMS's device thread publishes the latest one,
//! and the sampler hands it to the book under way, then ended once a longer stop
//! than the charge count allows has passed or the next has begun — the next begins
//! a minute after the last flow at the earliest, so a sample a second apart always
//! sees a charge's last reading. See ADR-091.

use std::sync::Arc;
use std::time::{Duration, Instant};

use probe_recording::{ChargeEnd, ChargeRecord, PartKey};
use probe_robot::RobotModeState;
use probe_runtime::control_thread::DutySample;
use probe_runtime::tally::{Charge, Tally};
use tokio::sync::watch;

use crate::counters::{CounterBook, items, part_items};

/// What one sample reads.
#[derive(Debug, Clone, Copy)]
pub struct Reading {
    /// When it was read, on the process's clock.
    pub at: Instant,
    /// The host's time since boot, suspend not counted, if it can be read.
    pub host_up: Option<Duration>,
    pub duty: DutySample,
    /// The run's distance driven so far, in metres.
    pub odometer_m: f64,
    /// The run's E-Stop entries so far.
    pub estop_entries: u64,
    /// The run's charge so far: seconds the current flowed, Ah and charges begun.
    pub charge_s: f64,
    pub charge_ah: f64,
    pub charges: u64,
    /// The wall clock, in ms since the Unix epoch: a charge's record dates by it.
    pub wall_ms: u64,
    /// The run's latest charge, and the BMS's latest frame stamp on the same clock.
    pub charge: Option<Charge>,
    pub last_frame_ms: Option<u64>,
    /// The run's brake engagements and main and charge contactor closes so far.
    pub brake_engagements: u64,
    pub main_contactor_closes: u64,
    pub charge_contactor_closes: u64,
}

/// The parts whose cycles a run counts, by the names they were attached under; `None`
/// for one not fitted.
#[derive(Debug, Clone, Default)]
pub struct Parts {
    pub brake: Option<PartKey>,
    pub contactor: Option<PartKey>,
}

/// How the computer's time on is counted in a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcTime {
    /// Whether the host booted since the last start was told: the time on is this
    /// boot's base plus the host's time since boot, which fills a span the drive server
    /// was down in this boot once.
    FromBase,
    /// It could not be told, so the base may belong to another boot: only what the
    /// host clock advanced while this run watched is added, and the base is raised so
    /// that a later run told it is the same boot goes on from there. Time before the
    /// first sample of this boot is not counted.
    Watched,
}

/// Adds the run's counts to a [`CounterBook`]. See the module documentation.
pub struct Sampler {
    book: Arc<CounterBook>,
    last: Reading,
    pc: PcTime,
    /// The host's time since boot last read, through samples that could not read it.
    host_up: Option<Duration>,
    /// The charge last handed to the book under way, by its number.
    under_way: Option<(u64, ChargeRecord)>,
    /// The number of the last charge handed to the book ended.
    charges_ended: u64,
    /// The BMS's latest frame stamp and the wall clock of the sample that first saw
    /// it: a frame is dated once, so a BMS gone silent does not move a charge's end.
    frame_seen: Option<(u64, u64)>,
    parts: Parts,
}

impl Sampler {
    /// A sampler going on from `first`: the drive server's time runs from there, and
    /// what the run tallied before it is added now, as the tally starts from nothing
    /// with the process.
    #[must_use]
    pub fn new(book: Arc<CounterBook>, first: Reading, pc: PcTime) -> Self {
        let mut sampler = Self {
            book,
            last: first,
            pc,
            host_up: first.host_up,
            under_way: None,
            charges_ended: 0,
            frame_seen: None,
            parts: Parts::default(),
        };
        let start = Reading {
            odometer_m: 0.0,
            estop_entries: 0,
            charge_s: 0.0,
            charge_ah: 0.0,
            charges: 0,
            ..first
        };
        sampler.add_tally(&start, &first);
        sampler.note_charge(&first);
        sampler
    }

    /// Counts the cycles of `parts` under their keys from now on, and tells the book
    /// they are the parts a replacement may name. Called before the first sample,
    /// as it is the first reading whose cycles were already added.
    #[must_use]
    pub fn with_parts(mut self, parts: Parts) -> Self {
        self.book.count_parts(
            [&parts.brake, &parts.contactor]
                .into_iter()
                .flatten()
                .map(|part| part.name.clone()),
        );
        self.parts = parts;
        let start = Reading {
            brake_engagements: 0,
            main_contactor_closes: 0,
            charge_contactor_closes: 0,
            ..self.last
        };
        let first = self.last;
        self.add_cycles(&start, &first);
        self
    }

    /// Adds what changed between the last reading and `now`.
    pub fn sample(&mut self, now: Reading) {
        let book = &self.book;
        let span = now.at.saturating_duration_since(self.last.at).as_secs_f64();
        book.add(items::SERVER_RUN_S, span);
        if now.duty.mode == RobotModeState::Automatic {
            book.add(items::AUTOMATIC_S, span);
        }
        if now.duty.task.is_some() {
            book.add(items::TASK_S, span);
        }
        if let Some(up) = now.host_up {
            self.add_pc(up);
        }
        let last = self.last;
        self.add_tally(&last, &now);
        self.note_charge(&now);
        self.last = now;
    }

    /// Hands the run's latest charge to the book: ended when the current has not
    /// flowed for longer than one charge allows, else under way; a newer charge ends
    /// the one before it as last handed over.
    fn note_charge(&mut self, now: &Reading) {
        let (Some(charge), Some(frame_ms)) = (now.charge, now.last_frame_ms) else {
            return;
        };
        if charge.number <= self.charges_ended {
            return;
        }
        if let Some((number, record)) = self.under_way.take_if(|(n, _)| *n != charge.number) {
            self.end_charge(number, record);
        }
        let missed = charge.number - self.charges_ended - 1;
        if missed > 0 {
            tracing::warn!(
                missed,
                "lifetime counters: charges ended unrecorded, the sampler stalled past them"
            );
        }
        let wall_ms = match self.frame_seen {
            Some((seen, wall_ms)) if seen == frame_ms => wall_ms,
            _ => {
                self.frame_seen = Some((frame_ms, now.wall_ms));
                now.wall_ms
            }
        };
        let mut record = record_of(&charge, wall_ms, frame_ms);
        if let Some((_, before)) = &self.under_way {
            // Dated once: the wall clock reading later would move it.
            record.started_ms = before.started_ms;
        }
        if charge.ended_by(frame_ms) {
            self.under_way = None;
            self.end_charge(charge.number, record);
        } else {
            self.book.charge_under_way(charge.number, record.clone());
            self.under_way = Some((charge.number, record));
        }
    }

    fn end_charge(&mut self, number: u64, mut record: ChargeRecord) {
        record.end = ChargeEnd::Stopped;
        self.book.charge_ended(number, record);
        self.charges_ended = number;
    }

    fn add_pc(&mut self, up: Duration) {
        let book = &self.book;
        match self.pc {
            PcTime::FromBase => {
                let on = book.value(items::PC_ON_BOOT_BASE_S) + up.as_secs_f64();
                book.add(items::PC_ON_S, on - book.value(items::PC_ON_S));
            }
            PcTime::Watched => {
                if let Some(seen) = self.host_up {
                    book.add(items::PC_ON_S, up.saturating_sub(seen).as_secs_f64());
                }
                // The host was on before this run watched it, so this boot's base
                // may lie below the stored one, which as a counter cannot go down.
                // Only a base the store can hold is this boot's: below it the boot
                // stays untold, and the next start in it watches again rather than
                // going on from another boot's base.
                let base = book.value(items::PC_ON_S) - up.as_secs_f64();
                let stored = book.value(items::PC_ON_BOOT_BASE_S);
                if base >= stored {
                    book.add(items::PC_ON_BOOT_BASE_S, base - stored);
                    book.base_moved();
                }
            }
        }
        self.host_up = Some(up);
    }

    /// Adds what the run tallied between `before` and `now`.
    fn add_tally(&self, before: &Reading, now: &Reading) {
        let book = &self.book;
        book.add(items::ODOMETER_M, now.odometer_m - before.odometer_m);
        book.add(items::CHARGE_S, now.charge_s - before.charge_s);
        book.add(items::CHARGE_AH, now.charge_ah - before.charge_ah);
        let estops = now.estop_entries.saturating_sub(before.estop_entries);
        let charges = now.charges.saturating_sub(before.charges);
        // Lossless: a run sees far fewer than 2^53 of either.
        #[allow(clippy::cast_precision_loss)]
        {
            book.add(items::ESTOP_ENTRIES, estops as f64);
            book.add(items::CHARGES, charges as f64);
        }
        self.add_cycles(before, now);
    }

    /// Adds the part cycles between `before` and `now` under their parts' keys.
    fn add_cycles(&self, before: &Reading, now: &Reading) {
        let book = &self.book;
        let count = |part: &Option<PartKey>, item, before: u64, now: u64| {
            if let Some(part) = part {
                // Lossless: a run sees far fewer than 2^53.
                #[allow(clippy::cast_precision_loss)]
                book.add_part(part, item, now.saturating_sub(before) as f64);
            }
        };
        count(
            &self.parts.brake,
            part_items::BRAKE_ENGAGEMENTS,
            before.brake_engagements,
            now.brake_engagements,
        );
        count(
            &self.parts.contactor,
            part_items::MAIN_CONTACTOR_CLOSES,
            before.main_contactor_closes,
            now.main_contactor_closes,
        );
        count(
            &self.parts.contactor,
            part_items::CHARGE_CONTACTOR_CLOSES,
            before.charge_contactor_closes,
            now.charge_contactor_closes,
        );
    }
}

/// The record of `charge` under way, dated on the wall clock at `wall_ms` when the BMS's
/// latest frame was stamped `frame_ms`.
fn record_of(charge: &Charge, wall_ms: u64, frame_ms: u64) -> ChargeRecord {
    let wall = |stamp_ms: u64| wall_ms.saturating_sub(frame_ms.saturating_sub(stamp_ms));
    let mut record = ChargeRecord::new(
        wall(charge.start_ms),
        wall(charge.last_flow_ms),
        ChargeEnd::UnderWay,
    );
    // Exact below 2^53: no charge lasts near that many ms, nor takes that many mA·ms.
    #[allow(clippy::cast_precision_loss)]
    {
        record.flow_s = charge.flow_ms as f64 / 1e3;
        record.span_s = charge.last_flow_ms.saturating_sub(charge.start_ms) as f64 / 1e3;
        record.charge_ah = charge.charge_mams as f64 / 3.6e9;
    }
    record.start_soc = f64::from(charge.start_soc);
    record.end_soc = f64::from(charge.end_soc);
    record.max_cell_temp_c = charge.max_cell_temp_c.map(f64::from);
    record
}

/// Reads the live sources a robot process gives.
#[derive(Clone)]
pub struct Sources {
    pub duty: watch::Receiver<DutySample>,
    pub tally: Arc<Tally>,
}

impl Sources {
    /// What they say now.
    #[must_use]
    pub fn read(&self) -> Reading {
        Reading {
            at: Instant::now(),
            host_up: probe_runtime::host_clock::since_boot(),
            duty: *self.duty.borrow(),
            odometer_m: self.tally.odometer_m(),
            estop_entries: self.tally.estop_entries(),
            charge_s: self.tally.charge_s(),
            charge_ah: self.tally.charge_ah(),
            charges: self.tally.charges(),
            wall_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
            charge: self.tally.charge(),
            last_frame_ms: self.tally.last_frame_ms(),
            brake_engagements: self.tally.brake_engagements().map_or(0, |(_, n)| n),
            main_contactor_closes: self.tally.contactor_closes().map_or(0, |(_, n, _)| n),
            charge_contactor_closes: self.tally.contactor_closes().map_or(0, |(_, _, n)| n),
        }
    }

    /// The parts the process fitted, by the names it attached them under.
    #[must_use]
    pub fn parts(&self) -> Parts {
        Parts {
            brake: self
                .tally
                .brake_engagements()
                .map(|(name, _)| PartKey::new(name, None)),
            contactor: self
                .tally
                .contactor_closes()
                .map(|(name, _, _)| PartKey::new(name, None)),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// A reading at `at` with the host up `host_up_s` and nothing else counted.
    pub(crate) fn reading(at: Instant, host_up_s: u64) -> Reading {
        Reading {
            at,
            host_up: Some(Duration::from_secs(host_up_s)),
            duty: DutySample::START,
            odometer_m: 0.0,
            estop_entries: 0,
            charge_s: 0.0,
            charge_ah: 0.0,
            charges: 0,
            wall_ms: 1_000_000,
            charge: None,
            last_frame_ms: None,
            brake_engagements: 0,
            main_contactor_closes: 0,
            charge_contactor_closes: 0,
        }
    }

    #[test]
    fn spans_count_toward_the_mode_and_the_task_the_sample_sees() {
        let book = Arc::new(CounterBook::default());
        let t0 = Instant::now();
        let mut sampler = Sampler::new(Arc::clone(&book), reading(t0, 100), PcTime::FromBase);
        let mut now = reading(t0 + Duration::from_secs(2), 102);
        now.duty.mode = RobotModeState::Automatic;
        sampler.sample(now);
        now.at += Duration::from_secs(3);
        now.duty.task = Some(uuid::Uuid::nil());
        sampler.sample(now);
        now.at += Duration::from_secs(4);
        now.duty.mode = RobotModeState::Manual;
        sampler.sample(now);
        assert!(close(book.value(items::SERVER_RUN_S), 9.0));
        assert!(close(book.value(items::AUTOMATIC_S), 5.0));
        assert!(close(book.value(items::TASK_S), 7.0));
    }

    #[test]
    fn the_pc_counts_the_host_clock_from_the_boot_base_filling_a_gap_once() {
        let book = Arc::new(CounterBook::default());
        let t0 = Instant::now();
        // The previous boot left 1,000 s; this boot's base is there.
        book.add(items::PC_ON_S, 1_000.0);
        book.add(items::PC_ON_BOOT_BASE_S, 1_000.0);
        let mut sampler = Sampler::new(Arc::clone(&book), reading(t0, 30), PcTime::FromBase);
        sampler.sample(reading(t0 + Duration::from_secs(1), 31));
        assert!(close(book.value(items::PC_ON_S), 1_031.0), "up since boot");

        // The server was down from 31 s to 500 s of this boot; the next run fills it.
        let t1 = t0 + Duration::from_secs(1);
        let mut next = Sampler::new(Arc::clone(&book), reading(t1, 500), PcTime::FromBase);
        next.sample(reading(t1 + Duration::from_secs(1), 501));
        assert!(close(book.value(items::PC_ON_S), 1_501.0));
        next.sample(reading(t1 + Duration::from_secs(2), 502));
        assert!(close(book.value(items::PC_ON_S), 1_502.0), "once");
    }

    #[test]
    fn an_unreadable_host_clock_adds_nothing_to_the_pc() {
        let book = Arc::new(CounterBook::default());
        let t0 = Instant::now();
        let mut sampler = Sampler::new(Arc::clone(&book), reading(t0, 10), PcTime::FromBase);
        let mut now = reading(t0 + Duration::from_secs(1), 0);
        now.host_up = None;
        sampler.sample(now);
        assert!(close(book.value(items::PC_ON_S), 0.0));
        assert!(close(book.value(items::SERVER_RUN_S), 1.0));
    }

    #[test]
    fn the_tally_is_added_as_it_grows() {
        let book = Arc::new(CounterBook::default());
        let t0 = Instant::now();
        let mut sampler = Sampler::new(Arc::clone(&book), reading(t0, 1), PcTime::FromBase);
        let mut now = reading(t0, 1);
        now.odometer_m = 2.5;
        now.estop_entries = 1;
        sampler.sample(now);
        now.odometer_m = 4.0;
        now.estop_entries = 3;
        now.charge_s = 90.0;
        now.charge_ah = 0.25;
        now.charges = 1;
        sampler.sample(now);
        assert!(close(book.value(items::ODOMETER_M), 4.0));
        assert!(close(book.value(items::ESTOP_ENTRIES), 3.0));
        assert!(close(book.value(items::CHARGE_S), 90.0));
        assert!(close(book.value(items::CHARGE_AH), 0.25));
        assert!(close(book.value(items::CHARGES), 1.0));
    }

    /// The tally starts from nothing with the process, so what it holds at the first
    /// sample happened in this run: a robot started on its E-Stop or on the dock.
    #[test]
    fn what_the_run_tallied_before_the_first_sample_is_added_once() {
        let book = Arc::new(CounterBook::default());
        let t0 = Instant::now();
        let mut first = reading(t0, 10);
        first.estop_entries = 1;
        first.charges = 1;
        first.charge_s = 2.0;
        first.charge_ah = 0.01;
        first.odometer_m = 0.5;
        let mut sampler = Sampler::new(Arc::clone(&book), first, PcTime::FromBase);
        let mut next = first;
        next.at += Duration::from_secs(1);
        sampler.sample(next);
        assert!(close(book.value(items::ESTOP_ENTRIES), 1.0));
        assert!(close(book.value(items::CHARGES), 1.0));
        sampler.sample(next);
        assert!(close(book.value(items::CHARGES), 1.0));
        assert!(close(book.value(items::CHARGE_S), 2.0));
        assert!(close(book.value(items::CHARGE_AH), 0.01));
        assert!(close(book.value(items::ODOMETER_M), 0.5));
        assert!(
            close(book.value(items::SERVER_RUN_S), 1.0),
            "time runs from the first"
        );
    }

    /// A book the last boot left at `stored_base` and `stored_on`, and a run that could
    /// not tell whether the host booted since, its first sample at `first_up`.
    fn watched_after(
        stored_base: f64,
        stored_on: f64,
        first_up: u64,
    ) -> (Arc<CounterBook>, Sampler, Instant) {
        let book = Arc::new(CounterBook::default());
        book.add(items::PC_ON_BOOT_BASE_S, stored_base);
        book.add(items::PC_ON_S, stored_on);
        let t0 = Instant::now();
        let sampler = Sampler::new(Arc::clone(&book), reading(t0, first_up), PcTime::Watched);
        (book, sampler, t0)
    }

    /// The host did boot: its clock reads 10 s, far below the 700 s the old base would
    /// need before it added anything.
    #[test]
    fn a_boot_that_could_not_be_told_counts_what_the_host_clock_advanced() {
        let (book, mut sampler, t0) = watched_after(1_000.0, 1_700.0, 10);
        sampler.sample(reading(t0 + Duration::from_secs(1), 11));
        assert!(close(book.value(items::PC_ON_S), 1_701.0));
        assert!(close(book.value(items::OS_BOOTS), 0.0));
        let mut unread = reading(t0 + Duration::from_secs(2), 0);
        unread.host_up = None;
        sampler.sample(unread);
        sampler.sample(reading(t0 + Duration::from_secs(3), 13));
        assert!(
            close(book.value(items::PC_ON_S), 1_703.0),
            "across an unread clock"
        );
        // A later run told it is this boot goes on from here and fills its gap once.
        assert!(close(book.value(items::PC_ON_BOOT_BASE_S), 1_690.0));
        let t1 = t0 + Duration::from_secs(3);
        let mut next = Sampler::new(Arc::clone(&book), reading(t1, 100), PcTime::FromBase);
        next.sample(reading(t1 + Duration::from_secs(1), 101));
        assert!(close(book.value(items::PC_ON_S), 1_791.0));
    }

    /// Had the host not booted, the base was right: the watched run leaves it be, so a
    /// later run in the same boot fills the span the server was down.
    #[test]
    fn a_watched_run_in_the_same_boot_keeps_the_base() {
        // Committed at 700 s of this boot; the server comes back at 750 s.
        let (book, mut sampler, t0) = watched_after(1_000.0, 1_700.0, 750);
        sampler.sample(reading(t0 + Duration::from_secs(1), 751));
        assert!(
            close(book.value(items::PC_ON_S), 1_701.0),
            "the 50 s down not guessed"
        );
        assert!(close(book.value(items::PC_ON_BOOT_BASE_S), 1_000.0));
        let t1 = t0 + Duration::from_secs(1);
        let mut next = Sampler::new(Arc::clone(&book), reading(t1, 800), PcTime::FromBase);
        next.sample(reading(t1 + Duration::from_secs(1), 801));
        assert!(close(book.value(items::PC_ON_S), 1_801.0));
    }

    /// Charge `number` of the run, begun at BMS stamp `start_ms` and last flowing at
    /// `last_flow_ms`.
    fn charge(number: u64, start_ms: u64, last_flow_ms: u64) -> Charge {
        Charge {
            number,
            start_ms,
            last_flow_ms,
            flow_ms: last_flow_ms - start_ms,
            charge_mams: 3_600_000_000,
            start_soc: 0.25,
            end_soc: 0.75,
            max_cell_temp_c: Some(33.0),
        }
    }

    /// A reading at `wall_ms` whose BMS frame was stamped `frame_ms`, seeing `charge`.
    fn seeing(wall_ms: u64, frame_ms: u64, charge: Charge) -> Reading {
        Reading {
            wall_ms,
            charge: Some(charge),
            last_frame_ms: Some(frame_ms),
            ..reading(Instant::now(), 1)
        }
    }

    #[test]
    fn a_charge_is_under_way_until_a_long_stop_ends_it_and_is_recorded_once() {
        let book = Arc::new(CounterBook::default());
        let mut sampler = Sampler::new(
            Arc::clone(&book),
            seeing(1_000_000, 10_000, charge(1, 0, 10_000)),
            PcTime::FromBase,
        );
        let pending = book.pending_charges();
        assert_eq!(pending.len(), 1);
        let (number, under_way) = &pending[0];
        assert_eq!(*number, 1);
        assert_eq!(
            (under_way.started_ms, under_way.ended_ms, under_way.end),
            (990_000, 1_000_000, ChargeEnd::UnderWay)
        );
        assert!((under_way.charge_ah - 1.0).abs() < 1e-9);
        assert!((under_way.span_s - 10.0).abs() < 1e-9);
        assert_eq!(under_way.max_cell_temp_c, Some(33.0));

        // The current stopped at 10 s; a minute on it is still one charge.
        sampler.sample(seeing(1_060_000, 70_000, charge(1, 0, 10_000)));
        assert_eq!(book.pending_charges()[0].1.end, ChargeEnd::UnderWay);
        sampler.sample(seeing(1_060_001, 70_001, charge(1, 0, 10_000)));
        let pending = book.pending_charges();
        assert_eq!(pending.len(), 1, "the ended one, no longer under way");
        assert_eq!(pending[0].1.end, ChargeEnd::Stopped);
        assert_eq!(pending[0].1.started_ms, 990_000, "dated once");
        sampler.sample(seeing(1_061_000, 71_000, charge(1, 0, 10_000)));
        assert_eq!(book.pending_charges().len(), 1, "recorded once");
    }

    /// A BMS gone silent leaves its last frame as it was: the charge's end stays
    /// where that frame put it however long the silence, and the next frame dates
    /// what it reports on the wall clock of the sample that saw it.
    #[test]
    fn a_silent_bms_does_not_move_a_charges_end() {
        let book = Arc::new(CounterBook::default());
        let c = charge(1, 0, 10_000);
        let mut sampler = Sampler::new(
            Arc::clone(&book),
            seeing(1_000_000, 10_000, c),
            PcTime::FromBase,
        );
        sampler.sample(seeing(1_030_000, 10_000, c));
        let pending = book.pending_charges();
        assert_eq!(
            (
                pending[0].1.started_ms,
                pending[0].1.ended_ms,
                pending[0].1.end
            ),
            (990_000, 1_000_000, ChargeEnd::UnderWay),
            "no new flow was read"
        );
        assert!((pending[0].1.span_s - 10.0).abs() < 1e-9);

        // Frames come again, the current still stopped: the end stays.
        sampler.sample(seeing(1_031_000, 41_000, c));
        assert_eq!(book.pending_charges()[0].1.ended_ms, 1_000_000);
        // It flows again: the end is that frame's, seen now.
        sampler.sample(seeing(1_032_000, 42_000, charge(1, 0, 42_000)));
        let pending = book.pending_charges();
        assert_eq!(pending[0].1.ended_ms, 1_032_000);
        assert_eq!(pending[0].1.started_ms, 990_000, "dated once");
    }

    #[test]
    fn a_new_charge_ends_the_one_before_it_as_last_seen() {
        let book = Arc::new(CounterBook::default());
        let mut sampler = Sampler::new(
            Arc::clone(&book),
            seeing(1_000_000, 10_000, charge(1, 0, 10_000)),
            PcTime::FromBase,
        );
        // The next charge begins in the very frame that ends the first.
        sampler.sample(seeing(1_080_000, 80_000, charge(2, 80_000, 80_000)));
        let pending = book.pending_charges();
        let ends: Vec<(u64, ChargeEnd)> = pending.iter().map(|(n, r)| (*n, r.end)).collect();
        assert_eq!(ends, [(1, ChargeEnd::Stopped), (2, ChargeEnd::UnderWay)]);
        assert_eq!(pending[0].1.ended_ms, 1_000_000);
    }

    #[test]
    fn a_charge_first_seen_ended_is_recorded_ended() {
        let book = Arc::new(CounterBook::default());
        let _sampler = Sampler::new(
            Arc::clone(&book),
            seeing(1_000_000, 100_000, charge(1, 0, 10_000)),
            PcTime::FromBase,
        );
        let pending = book.pending_charges();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].1.end, ChargeEnd::Stopped);
        assert_eq!(pending[0].1.ended_ms, 910_000);
    }

    /// A part's cycles go under its key, the ones before the first sample included; a
    /// part not fitted counts nothing.
    #[test]
    fn part_cycles_count_under_the_part_from_the_first_reading() {
        let book = Arc::new(CounterBook::default());
        let t0 = Instant::now();
        let mut first = reading(t0, 1);
        first.brake_engagements = 2;
        first.main_contactor_closes = 1;
        let brake = PartKey::new("brakes", None);
        let bank = PartKey::new("mc", None);
        let mut sampler =
            Sampler::new(Arc::clone(&book), first, PcTime::FromBase).with_parts(Parts {
                brake: Some(brake.clone()),
                contactor: Some(bank.clone()),
            });
        let mut next = first;
        next.brake_engagements = 5;
        next.charge_contactor_closes = 3;
        sampler.sample(next);
        sampler.sample(next);
        let part = |key: &PartKey, item: crate::counters::CounterItem| book.part_value(key, item);
        assert!(close(part(&brake, part_items::BRAKE_ENGAGEMENTS), 5.0));
        assert!(close(part(&bank, part_items::MAIN_CONTACTOR_CLOSES), 1.0));
        assert!(close(part(&bank, part_items::CHARGE_CONTACTOR_CLOSES), 3.0));

        let alone = Arc::new(CounterBook::default());
        let mut unfitted = Sampler::new(Arc::clone(&alone), first, PcTime::FromBase);
        unfitted.sample(next);
        assert!(close(
            alone.part_value(&brake, part_items::BRAKE_ENGAGEMENTS),
            0.0
        ));
    }
}

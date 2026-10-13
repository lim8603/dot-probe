//! The sampler that turns what the run counted into lifetime counters.
//!
//! Every sample reads the host's clock since boot, what the robot is doing and what
//! the control loop tallied, and adds to the book what changed since the sample
//! before; the first adds what the run tallied before it. Time is measured on
//! monotonic clocks only, the process's and the host's, so setting the wall clock
//! neither adds nor takes away time. A span between two samples counts toward the
//! mode and the task the second one sees. See ADR-091.

use std::sync::Arc;
use std::time::{Duration, Instant};

use probe_robot::RobotModeState;
use probe_runtime::control_thread::DutySample;
use probe_runtime::tally::Tally;
use tokio::sync::watch;

use crate::counters::{CounterBook, items};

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
}

impl Sampler {
    /// A sampler going on from `first`: the drive server's time runs from there, and
    /// what the run tallied before it is added now, as the tally starts from nothing
    /// with the process.
    #[must_use]
    pub fn new(book: Arc<CounterBook>, first: Reading, pc: PcTime) -> Self {
        let sampler = Self {
            book,
            last: first,
            pc,
            host_up: first.host_up,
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
        sampler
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
        self.last = now;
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
                let base = book.value(items::PC_ON_S) - up.as_secs_f64();
                book.add(
                    items::PC_ON_BOOT_BASE_S,
                    base - book.value(items::PC_ON_BOOT_BASE_S),
                );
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
    }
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn reading(at: Instant, host_up_s: u64) -> Reading {
        Reading {
            at,
            host_up: Some(Duration::from_secs(host_up_s)),
            duty: DutySample::START,
            odometer_m: 0.0,
            estop_entries: 0,
            charge_s: 0.0,
            charge_ah: 0.0,
            charges: 0,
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
}

//! The sampler that turns what the run counted into lifetime counters.
//!
//! Every sample reads the host's clock since boot, what the robot is doing and what
//! the control loop tallied, and adds to the book what changed since the sample
//! before. Time is measured on monotonic clocks only, the process's and the host's,
//! so setting the wall clock neither adds nor takes away time. A span between two
//! samples counts toward the mode and the task the second one sees. See ADR-091.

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

/// Adds the run's counts to a [`CounterBook`]. See the module documentation.
pub struct Sampler {
    book: Arc<CounterBook>,
    last: Reading,
}

impl Sampler {
    /// A sampler going on from `first`: the drive server's time runs from there.
    #[must_use]
    pub fn new(book: Arc<CounterBook>, first: Reading) -> Self {
        Self { book, last: first }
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
            let on = book.value(items::PC_ON_BOOT_BASE_S) + up.as_secs_f64();
            book.add(items::PC_ON_S, on - book.value(items::PC_ON_S));
        }
        book.add(items::ODOMETER_M, now.odometer_m - self.last.odometer_m);
        book.add(items::CHARGE_S, now.charge_s - self.last.charge_s);
        book.add(items::CHARGE_AH, now.charge_ah - self.last.charge_ah);
        let estops = now.estop_entries.saturating_sub(self.last.estop_entries);
        let charges = now.charges.saturating_sub(self.last.charges);
        // Lossless: a run sees far fewer than 2^53 of either.
        #[allow(clippy::cast_precision_loss)]
        {
            book.add(items::ESTOP_ENTRIES, estops as f64);
            book.add(items::CHARGES, charges as f64);
        }
        self.last = now;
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
        let mut sampler = Sampler::new(Arc::clone(&book), reading(t0, 100));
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
        let mut sampler = Sampler::new(Arc::clone(&book), reading(t0, 30));
        sampler.sample(reading(t0 + Duration::from_secs(1), 31));
        assert!(close(book.value(items::PC_ON_S), 1_031.0), "up since boot");

        // The server was down from 31 s to 500 s of this boot; the next run fills it.
        let t1 = t0 + Duration::from_secs(1);
        let mut next = Sampler::new(Arc::clone(&book), reading(t1, 500));
        next.sample(reading(t1 + Duration::from_secs(1), 501));
        assert!(close(book.value(items::PC_ON_S), 1_501.0));
        next.sample(reading(t1 + Duration::from_secs(2), 502));
        assert!(close(book.value(items::PC_ON_S), 1_502.0), "once");
    }

    #[test]
    fn an_unreadable_host_clock_adds_nothing_to_the_pc() {
        let book = Arc::new(CounterBook::default());
        let t0 = Instant::now();
        let mut sampler = Sampler::new(Arc::clone(&book), reading(t0, 10));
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
        let mut sampler = Sampler::new(Arc::clone(&book), reading(t0, 1));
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
}

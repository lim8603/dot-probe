//! How a periodic loop keeps its deadlines: the timing of every tick, kept for
//! whoever measures the robot or the fleet.
//!
//! Each tick has three times. **Wake** is how late the thread woke after the
//! deadline it slept to. **Exec** is how long its work took. **Response** is how
//! long after its deadline the work was done, wake and preemption included: the
//! figure a real-time budget is checked against. A platform passes when the
//! real-time threads' worst execution times leave half the core free and each
//! one's worst response fits its budget. See ADR-078.
//!
//! The thread records each tick with a few relaxed atomic adds into fixed
//! histograms, with no lock and no allocation; a reader elsewhere takes a
//! [`TickSummary`] whenever it likes. The histograms are log-linear: exact below
//! 16 µs, and in steps of a sixteenth of each power of two above, so a
//! percentile read from them is within about 6 % of the true value.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Values below this many µs, `2^BASE`, have a bucket each.
const LINEAR_US: u64 = 1 << BASE;
const BASE: u64 = 4;
/// Buckets per power of two above [`LINEAR_US`].
const STEPS: u64 = 16;
/// Powers of two above [`LINEAR_US`] the histogram covers: up to 2^34 µs, far
/// past any tick; longer values land in the last bucket.
const OCTAVES: u64 = 30;
#[allow(
    clippy::cast_possible_truncation,
    reason = "a few hundred buckets fit any usize"
)]
const BUCKETS: usize = (LINEAR_US + OCTAVES * STEPS) as usize;
// `bucket` splits each power of two by its top bits below the leading one.
const _: () = assert!(STEPS == LINEAR_US);

/// The timing of one periodic thread's ticks. See the module documentation.
#[derive(Debug)]
pub struct TickStats {
    /// The thread's period (µs), set by the timer that records here.
    interval_us: AtomicU64,
    ticks: AtomicU64,
    overruns: AtomicU64,
    wake: Histogram,
    exec: Histogram,
    response: Histogram,
}

impl TickStats {
    /// Stats with nothing recorded, for a thread whose period its timer sets.
    #[must_use]
    pub fn new() -> Self {
        Self {
            interval_us: AtomicU64::new(0),
            ticks: AtomicU64::new(0),
            overruns: AtomicU64::new(0),
            wake: Histogram::new(),
            exec: Histogram::new(),
            response: Histogram::new(),
        }
    }

    /// Records that the thread ticks every `interval`.
    pub fn set_interval(&self, interval: Duration) {
        self.interval_us.store(micros(interval), Ordering::Relaxed);
    }

    /// Records the thread waking `late` past the deadline it slept to.
    pub fn woke(&self, late: Duration) {
        self.wake.record(late);
    }

    /// Records a tick whose work took `exec` and was done `response` past the
    /// tick's deadline; `None` for the first tick, which had no deadline.
    pub fn ticked(&self, exec: Duration, response: Option<Duration>, overran: bool) {
        self.ticks.fetch_add(1, Ordering::Relaxed);
        if overran {
            self.overruns.fetch_add(1, Ordering::Relaxed);
        }
        self.exec.record(exec);
        if let Some(response) = response {
            self.response.record(response);
        }
    }

    /// Forgets every tick recorded, keeping the period, so what follows is
    /// measured on its own. A tick recorded while this runs may be half
    /// kept: a count without its sample, or the reverse.
    pub fn reset(&self) {
        self.ticks.store(0, Ordering::Relaxed);
        self.overruns.store(0, Ordering::Relaxed);
        self.wake.reset();
        self.exec.reset();
        self.response.reset();
    }

    /// How many ticks have run past their period so far, without the histograms a
    /// [`Self::summary`] reads.
    #[must_use]
    pub fn overruns(&self) -> u64 {
        self.overruns.load(Ordering::Relaxed)
    }

    /// What the thread has recorded so far.
    #[must_use]
    pub fn summary(&self) -> TickSummary {
        TickSummary {
            interval_us: self.interval_us.load(Ordering::Relaxed),
            ticks: self.ticks.load(Ordering::Relaxed),
            overruns: self.overruns.load(Ordering::Relaxed),
            wake: self.wake.summary(),
            exec: self.exec.summary(),
            response: self.response.summary(),
        }
    }
}

impl Default for TickStats {
    fn default() -> Self {
        Self::new()
    }
}

/// [`TickStats`] read at one moment.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TickSummary {
    /// The thread's period (µs).
    pub interval_us: u64,
    pub ticks: u64,
    /// Ticks whose work ran past the next deadline.
    pub overruns: u64,
    pub wake: Spread,
    pub exec: Spread,
    pub response: Spread,
}

/// How one of a tick's times spread over the ticks recorded (µs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub struct Spread {
    /// How many values were recorded.
    pub samples: u64,
    /// The largest, exact.
    pub max_us: u64,
    /// Percentiles, each the lower edge of the bucket it falls in.
    pub p50_us: u64,
    pub p99_us: u64,
    pub p999_us: u64,
}

/// A log-linear histogram of µs values with its exact maximum.
#[derive(Debug)]
struct Histogram {
    max_us: AtomicU64,
    buckets: [AtomicU64; BUCKETS],
}

impl Histogram {
    fn new() -> Self {
        Self {
            max_us: AtomicU64::new(0),
            buckets: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }

    fn record(&self, value: Duration) {
        let us = micros(value);
        self.max_us.fetch_max(us, Ordering::Relaxed);
        self.buckets[bucket(us)].fetch_add(1, Ordering::Relaxed);
    }

    fn reset(&self) {
        self.max_us.store(0, Ordering::Relaxed);
        for count in &self.buckets {
            count.store(0, Ordering::Relaxed);
        }
    }

    fn summary(&self) -> Spread {
        let counts: [u64; BUCKETS] =
            std::array::from_fn(|i| self.buckets[i].load(Ordering::Relaxed));
        let samples = counts.iter().sum();
        let at = |fraction: f64| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "a rank within the sample count, which f64 holds well past any run"
            )]
            let rank = ((samples as f64) * fraction).ceil().max(1.0) as u64;
            let mut seen = 0;
            counts
                .iter()
                .position(|&n| {
                    seen += n;
                    seen >= rank
                })
                .map_or(0, lower_edge)
        };
        Spread {
            samples,
            max_us: self.max_us.load(Ordering::Relaxed),
            p50_us: at(0.5),
            p99_us: at(0.99),
            p999_us: at(0.999),
        }
    }
}

/// Whole µs in `d`, saturating.
fn micros(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

/// The bucket `us` falls in.
fn bucket(us: u64) -> usize {
    let index = if us < LINEAR_US {
        us
    } else {
        // `us` lies in [2^octave, 2^(octave + 1)), split into STEPS equal steps.
        let octave = u64::from(us.ilog2());
        let step = (us >> (octave - BASE)) & (STEPS - 1);
        LINEAR_US + (octave - BASE) * STEPS + step
    };
    usize::try_from(index).map_or(BUCKETS - 1, |i| i.min(BUCKETS - 1))
}

/// The smallest µs value in bucket `index`.
fn lower_edge(index: usize) -> u64 {
    let index = index as u64;
    if index < LINEAR_US {
        return index;
    }
    let octave = (index - LINEAR_US) / STEPS + BASE;
    let step = (index - LINEAR_US) % STEPS;
    (1 << octave) + (step << (octave - BASE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bucket_holds_the_values_from_its_lower_edge_to_the_next() {
        for us in [0, 1, 15, 16, 17, 31, 32, 33, 100, 499, 500, 1_000, 123_456] {
            let b = bucket(us);
            assert!(lower_edge(b) <= us, "{us} below its bucket {b}");
            assert!(us < lower_edge(b + 1), "{us} past its bucket {b}");
        }
        assert_eq!(bucket(u64::MAX), BUCKETS - 1);
        // Within a sixteenth above the linear range.
        let b = bucket(1_000);
        assert!((lower_edge(b + 1) - lower_edge(b)) * 16 <= 1_024);
    }

    #[test]
    fn a_summary_reads_the_spread_of_each_time() {
        let stats = TickStats::new();
        stats.set_interval(Duration::from_millis(10));
        for us in 1..=1_000u64 {
            stats.woke(Duration::from_micros(us % 20));
            stats.ticked(
                Duration::from_micros(us),
                Some(Duration::from_micros(us + 5)),
                us == 1_000,
            );
        }
        stats.ticked(Duration::from_micros(3), None, false);
        let s = stats.summary();
        assert_eq!((s.interval_us, s.ticks, s.overruns), (10_000, 1_001, 1));
        assert_eq!(s.exec.samples, 1_001);
        assert_eq!(s.response.samples, 1_000, "the first tick has no deadline");
        assert_eq!(s.exec.max_us, 1_000);
        assert_eq!(s.response.max_us, 1_005);
        assert_eq!(s.wake.max_us, 19);
        // Lower bucket edges, each within a sixteenth of the true percentile.
        assert!((480..=500).contains(&s.exec.p50_us), "{:?}", s.exec);
        assert!((928..=990).contains(&s.exec.p99_us), "{:?}", s.exec);
        assert!(s.exec.p999_us <= 1_000, "{:?}", s.exec);
    }

    #[test]
    fn nothing_recorded_reads_as_zero() {
        let s = TickStats::new().summary();
        assert_eq!(s.exec, Spread::default());
        assert_eq!(s.ticks, 0);
    }
}

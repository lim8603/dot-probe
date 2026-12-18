//! The fleet's copy of the counters rows each robot reported (ADR-091 D5).
//!
//! The robot counts and keeps the whole chain; the fleet keeps every row a
//! robot reported until the Solution has taken it, in the ledger, so a robot's
//! PC replaced before the Solution's next read does not take the only copy of
//! its newest rows with it. Nothing the fleet decides reads the rows, so they
//! go from the robot actors straight to [`spawn`], past the tick. How many rows
//! wait untaken goes to the tick as a [`CountersBacklog`], which raises the
//! alarm.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use probe_fleet_interface::RobotCounters;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::ledger::Ledger;

/// How often rows the ledger did not take are tried again, and untaken rows are
/// counted.
pub const RETRY_EVERY: Duration = Duration::from_secs(30);

/// Rows kept for one robot at most, in the ledger and while waiting for it.
/// Past it the oldest are dropped, with an error logged.
pub const ROW_CAP: usize = 5_000;

/// Untaken rows of one robot from which the fleet alarms that the Solution is
/// not taking them.
pub const ALARM_AT: usize = 1_000;

/// What a row recorded in the ledger turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountersKept {
    /// A row the ledger did not hold: now it does.
    New,
    /// The ledger held this row already.
    Same,
}

/// A counters row as the fleet keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptCounters {
    /// The row's number in the robot's chain.
    pub seq: u64,
    /// As stored: `report`, `part_replaced`, `baseline`, or `kind_<n>`.
    pub kind: String,
    /// The robot's encoding of the counters, as it came.
    pub body: Vec<u8>,
    /// The SHA-256 of `body`, as the robot sent it.
    pub hash: Vec<u8>,
    /// When the fleet kept it.
    pub received_at: chrono::DateTime<chrono::Utc>,
}

pub use crate::fleet_core::CountersBacklog;

/// Keeps every row `rows` brings in the ledger `ledger` holds, from the moment
/// it holds one, and publishes the untaken rows' count on `backlog`.
///
/// Rows the ledger cannot take yet (not reached, not migrated, not answering)
/// wait, every row of each robot in the order it came (at most [`ROW_CAP`] a
/// robot), and are written in that order every [`RETRY_EVERY`]. Ends when every
/// robot actor is gone.
pub fn spawn(
    ledger: watch::Receiver<Option<Ledger>>,
    rows: mpsc::Receiver<RobotCounters>,
    backlog: watch::Sender<CountersBacklog>,
) {
    tokio::spawn(keep(ledger, rows, backlog));
}

async fn keep(
    ledger: watch::Receiver<Option<Ledger>>,
    mut rows: mpsc::Receiver<RobotCounters>,
    backlog: watch::Sender<CountersBacklog>,
) {
    let mut waiting: HashMap<Uuid, VecDeque<RobotCounters>> = HashMap::new();
    let mut last_held: HashMap<Uuid, usize> = HashMap::new();
    let mut retry = tokio::time::interval(RETRY_EVERY);
    retry.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let mut count_due = false;
        tokio::select! {
            row = rows.recv() => match row {
                Some(row) => wait(&mut waiting, row),
                None => break,
            },
            _ = retry.tick() => count_due = true,
        }
        let ledger = ledger.borrow().clone();
        if let Some(ledger) = &ledger {
            'robots: for queue in waiting.values_mut() {
                while let Some(row) = queue.front() {
                    if let Err(e) = ledger.record_robot_counters(row).await {
                        tracing::warn!(
                            robot = %row.robot_id, seq = row.seq, error = %e,
                            "the ledger did not take a robot's counters; trying again",
                        );
                        break 'robots;
                    }
                    queue.pop_front();
                }
            }
            waiting.retain(|_, queue| !queue.is_empty());
        }
        // Counting groups the whole table, so it happens on the tick, not per row.
        if count_due {
            let counted = match &ledger {
                Some(ledger) => Some(ledger.counters_by_robot().await),
                None => None,
            };
            backlog.send_replace(backlog_after(&mut last_held, counted, &waiting));
        }
    }
}

/// The backlog after a tick's count: [`backlog_of`] the counts [`held_after`]
/// keeps, marked stale unless they are of now. A count that failed leaves them
/// stale whatever was carried over: the ledger may hold rows no count saw. With
/// no ledger, the waiting rows are all there is, and only counts carried over
/// from an earlier ledger are stale.
fn backlog_after<E: std::fmt::Display>(
    last: &mut HashMap<Uuid, usize>,
    counted: Option<Result<HashMap<Uuid, usize>, E>>,
    waiting: &HashMap<Uuid, VecDeque<RobotCounters>>,
) -> CountersBacklog {
    let failed = matches!(counted, Some(Err(_)));
    let no_ledger = counted.is_none();
    let held = held_after(last, counted);
    CountersBacklog {
        stale: failed || (no_ledger && !held.is_empty()),
        ..backlog_of(held, waiting)
    }
}

/// The ledger's per-robot counts as of the last tick that could count them.
///
/// A count that fails (or no ledger yet) keeps the last one that succeeded: an
/// alarm raised on rows the ledger holds must not clear because the database
/// cannot answer.
fn held_after<E: std::fmt::Display>(
    last: &mut HashMap<Uuid, usize>,
    counted: Option<Result<HashMap<Uuid, usize>, E>>,
) -> &HashMap<Uuid, usize> {
    match counted {
        Some(Ok(counts)) => *last = counts,
        Some(Err(e)) => tracing::warn!(
            error = %e,
            "could not count the counters rows the Solution has not taken; \
             the last count stands",
        ),
        None => {}
    }
    last
}

/// The backlog the alarm judges: per robot, the rows the ledger held at the
/// last count (`held`) plus the rows still waiting in memory, capped at
/// [`ROW_CAP`]. A robot counts from [`ALARM_AT`] rows and is at the cap from
/// [`ROW_CAP`].
///
/// A waiting row the ledger holds already (its write succeeded but was not
/// seen to) is counted twice, which would need a ledger query per tick to
/// exclude; the cap bounds that over-count to the robot's own cap.
#[must_use]
fn backlog_of(
    held: &HashMap<Uuid, usize>,
    waiting: &HashMap<Uuid, VecDeque<RobotCounters>>,
) -> CountersBacklog {
    let mut totals: HashMap<Uuid, usize> = held.clone();
    for (robot, queue) in waiting {
        *totals.entry(*robot).or_default() += queue.len();
    }
    backlog_from_counts(totals.into_values().map(|n| n.min(ROW_CAP)))
}

/// The backlog of robots holding `counts` untaken rows each.
#[must_use]
pub(crate) fn backlog_from_counts(counts: impl IntoIterator<Item = usize>) -> CountersBacklog {
    let counts: Vec<usize> = counts.into_iter().filter(|n| *n >= ALARM_AT).collect();
    CountersBacklog {
        robots: counts.len(),
        most: counts.iter().copied().max().unwrap_or(0),
        at_cap: counts.iter().filter(|n| **n >= ROW_CAP).count(),
        stale: false,
    }
}

/// Queues `row` behind the rows its robot has waiting, dropping the oldest
/// past [`ROW_CAP`]. A row whose `(seq, hash)` its robot has waiting already
/// is ignored, as the ledger would ignore it.
fn wait(waiting: &mut HashMap<Uuid, VecDeque<RobotCounters>>, row: RobotCounters) {
    let queue = waiting.entry(row.robot_id).or_default();
    if queue.iter().any(|q| q.seq == row.seq && q.hash == row.hash) {
        return;
    }
    queue.push_back(row);
    let mut dropped = Vec::new();
    while queue.len() > ROW_CAP {
        dropped.extend(queue.pop_front());
    }
    if let (Some(first), Some(last)) = (dropped.first(), dropped.last()) {
        tracing::error!(
            robot = %first.robot_id, first_seq = first.seq, last_seq = last.seq,
            rows = dropped.len(),
            "the ledger is not taking a robot's counters and its waiting rows passed the cap; \
             the oldest were dropped",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::CounterRowKind;

    fn row(robot: Uuid, seq: u64) -> RobotCounters {
        RobotCounters {
            robot_id: robot,
            seq,
            kind: CounterRowKind::Report,
            body: vec![0x08],
            hash: vec![0; 32],
        }
    }

    /// Rows waiting for the ledger are all kept, in arrival order, per robot.
    #[test]
    fn waiting_rows_keep_every_row_in_arrival_order() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let mut waiting = HashMap::new();
        for (robot, seq) in [(a, 1), (b, 7), (a, 2), (a, 3)] {
            wait(&mut waiting, row(robot, seq));
        }
        let seqs = |robot: Uuid| waiting[&robot].iter().map(|r| r.seq).collect::<Vec<_>>();
        assert_eq!(seqs(a), vec![1, 2, 3]);
        assert_eq!(seqs(b), vec![7]);
    }

    /// Past the cap the oldest waiting rows go, the newest stay.
    #[test]
    fn waiting_rows_drop_the_oldest_past_the_cap() {
        let a = Uuid::new_v4();
        let mut waiting = HashMap::new();
        let last = ROW_CAP as u64 + 3;
        for seq in 1..=last {
            wait(&mut waiting, row(a, seq));
        }
        let queue = &waiting[&a];
        assert_eq!(queue.len(), ROW_CAP);
        assert_eq!(queue.front().map(|r| r.seq), Some(4));
        assert_eq!(queue.back().map(|r| r.seq), Some(last));
    }

    /// A row sent again while the ledger is out of reach is queued once, so
    /// repeats do not push the robot's older rows past the cap.
    #[test]
    fn a_repeated_row_waits_once() {
        let a = Uuid::new_v4();
        let mut waiting = HashMap::new();
        wait(&mut waiting, row(a, 1));
        for _ in 0..=ROW_CAP {
            wait(&mut waiting, row(a, 2));
        }
        let queue = &waiting[&a];
        assert_eq!(queue.len(), 2);
        assert_eq!(queue.front().map(|r| r.seq), Some(1));
        // Same seq, another hash: a different row.
        let mut other = row(a, 2);
        other.hash = vec![1; 32];
        wait(&mut waiting, other);
        assert_eq!(waiting[&a].len(), 3);
    }

    /// A robot one row short of the threshold is left out; one at it counts,
    /// one at the cap is also at the cap.
    #[test]
    fn the_backlog_leaves_out_a_robot_one_row_short_of_the_threshold() {
        let short = backlog_from_counts([ALARM_AT - 1]);
        assert_eq!((short.robots, short.most, short.at_cap), (0, 0, 0));
        let all = backlog_from_counts([ALARM_AT - 1, ALARM_AT, ROW_CAP, ROW_CAP - 1]);
        assert_eq!((all.robots, all.most, all.at_cap), (3, ROW_CAP, 1));
    }

    fn queue_of(robot: Uuid, rows: usize) -> VecDeque<RobotCounters> {
        (1..=rows as u64).map(|seq| row(robot, seq)).collect()
    }

    /// A count that fails does not clear an alarm already raised: the last
    /// count that succeeded stands in for it.
    #[test]
    fn a_failed_count_keeps_the_last_successful_one() {
        let a = Uuid::new_v4();
        let mut last = HashMap::new();
        let ok: Result<_, String> = Ok(HashMap::from([(a, 1500)]));
        held_after(&mut last, Some(ok));

        let failed: Result<HashMap<Uuid, usize>, String> = Err("down".into());
        let held = held_after(&mut last, Some(failed));
        let mut waiting = HashMap::new();
        waiting.insert(a, queue_of(a, 10));
        let backlog = backlog_of(held, &waiting);
        assert_eq!((backlog.robots, backlog.most), (1, 1510));

        let no_ledger = held_after::<String>(&mut last, None);
        assert_eq!(backlog_of(no_ledger, &HashMap::new()).robots, 1);

        let emptied: Result<_, String> = Ok(HashMap::new());
        let held = held_after(&mut last, Some(emptied));
        assert_eq!(
            backlog_of(held, &HashMap::new()).robots,
            0,
            "the next count that succeeds stands, even an empty one"
        );
    }

    /// Counts that are not of now are stale: whenever this tick's count
    /// failed, and with no ledger when counts are carried over from an earlier
    /// one. Counts of this tick, and waiting rows alone with no ledger and
    /// nothing carried over, are not.
    #[test]
    fn counts_not_of_now_are_stale() {
        let a = Uuid::new_v4();
        let mut last = HashMap::new();
        let mut waiting = HashMap::new();
        waiting.insert(a, queue_of(a, ALARM_AT));
        let none = backlog_after::<String>(&mut last, None, &waiting);
        assert_eq!(
            (none.robots, none.stale),
            (1, false),
            "no ledger, nothing carried over"
        );
        let first: Result<HashMap<Uuid, usize>, String> = Err("down".into());
        let first = backlog_after(&mut last, Some(first), &waiting);
        assert_eq!(
            (first.robots, first.stale),
            (1, true),
            "a failed count with nothing carried over"
        );

        let counted: Result<_, String> = Ok(HashMap::from([(a, 1500)]));
        assert!(!backlog_after(&mut last, Some(counted), &HashMap::new()).stale);
        let failed: Result<HashMap<Uuid, usize>, String> = Err("down".into());
        let failed = backlog_after(&mut last, Some(failed), &HashMap::new());
        assert_eq!((failed.most, failed.stale), (1500, true));
        let gone = backlog_after::<String>(&mut last, None, &HashMap::new());
        assert_eq!(
            (gone.most, gone.stale),
            (1500, true),
            "the ledger went away"
        );
    }

    /// A robot's count never passes the cap, whatever the ledger and the
    /// waiting rows add up to.
    #[test]
    fn a_robots_backlog_never_passes_the_cap() {
        let a = Uuid::new_v4();
        let held = HashMap::from([(a, ROW_CAP)]);
        let mut waiting = HashMap::new();
        waiting.insert(a, queue_of(a, 600));
        let backlog = backlog_of(&held, &waiting);
        assert_eq!(
            (backlog.robots, backlog.most, backlog.at_cap),
            (1, ROW_CAP, 1)
        );
    }

    /// Waiting rows count towards the backlog with the ledger's own, and alone
    /// when the ledger's count is not available.
    #[test]
    fn the_backlog_counts_waiting_rows_with_the_ledgers() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let mut waiting = HashMap::new();
        waiting.insert(a, queue_of(a, 600));
        waiting.insert(b, queue_of(b, ROW_CAP));
        let held = HashMap::from([(a, 500), (Uuid::new_v4(), ALARM_AT - 1)]);

        let with_ledger = backlog_of(&held, &waiting);
        assert_eq!(
            (with_ledger.robots, with_ledger.most, with_ledger.at_cap),
            (2, ROW_CAP, 1),
            "a: 500 held + 600 waiting; b: 5000 waiting; the third is below the threshold"
        );

        let alone = backlog_of(&HashMap::new(), &waiting);
        assert_eq!((alone.robots, alone.most, alone.at_cap), (1, ROW_CAP, 1));

        waiting.remove(&b);
        let alone = backlog_of(&HashMap::new(), &waiting);
        assert_eq!(
            (alone.robots, alone.most, alone.at_cap),
            (0, 0, 0),
            "600 waiting rows alone are below the threshold"
        );
    }
}

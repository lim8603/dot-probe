//! The fleet's copy of each robot's lifetime counters (ADR-091 D5).
//!
//! The robot counts and keeps the whole chain; the fleet keeps the newest row
//! each robot reported, in the ledger, so a restart or a standby taking over
//! still answers what the robot last said. Nothing the fleet decides reads the
//! copy, so the rows go from the robot actors straight to [`spawn`], past the
//! tick.

use std::collections::HashMap;
use std::time::Duration;

use probe_fleet_interface::RobotCounters;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::ledger::Ledger;

/// How often rows the ledger did not take are tried again.
pub const RETRY_EVERY: Duration = Duration::from_secs(30);

/// What keeping a row replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountersKept {
    /// The first row kept for the robot.
    First,
    /// The row before, by its number in the robot's chain.
    Replaced { before: u64 },
    /// The kept row was this one already.
    Same,
}

/// A robot's counters as the fleet keeps them.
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

/// Keeps every row `rows` brings in the ledger `ledger` holds, from the moment
/// it holds one.
///
/// Rows the ledger cannot take yet (not reached, not migrated, not answering)
/// wait, the newest of each robot only, and are tried again every
/// [`RETRY_EVERY`]: a row is a robot's whole count, so a newer one makes an
/// older one waiting worthless. Ends when every robot actor is gone.
pub fn spawn(ledger: watch::Receiver<Option<Ledger>>, rows: mpsc::Receiver<RobotCounters>) {
    tokio::spawn(keep(ledger, rows));
}

async fn keep(ledger: watch::Receiver<Option<Ledger>>, mut rows: mpsc::Receiver<RobotCounters>) {
    let mut waiting: HashMap<Uuid, RobotCounters> = HashMap::new();
    let mut retry = tokio::time::interval(RETRY_EVERY);
    retry.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            row = rows.recv() => match row {
                Some(row) => {
                    waiting.insert(row.robot_id, row);
                }
                None => break,
            },
            _ = retry.tick() => {}
        }
        let Some(ledger) = ledger.borrow().clone() else {
            continue;
        };
        let mut kept = Vec::new();
        for row in waiting.values() {
            match ledger.record_robot_counters(row).await {
                Ok(outcome) => {
                    note(row, outcome);
                    kept.push(row.robot_id);
                }
                Err(e) => {
                    tracing::warn!(
                        robot = %row.robot_id, seq = row.seq, error = %e,
                        "the ledger did not take a robot's counters; trying again",
                    );
                    break;
                }
            }
        }
        for robot in kept {
            waiting.remove(&robot);
        }
    }
}

/// Logs a row that went back in the robot's chain: its store started over, or
/// rows arrived out of order. Kept either way; the Solution judges the chain.
fn note(row: &RobotCounters, outcome: CountersKept) {
    if let CountersKept::Replaced { before } = outcome
        && row.seq < before
    {
        tracing::warn!(
            robot = %row.robot_id, seq = row.seq, before,
            "a robot's counters went back in its chain",
        );
    }
}

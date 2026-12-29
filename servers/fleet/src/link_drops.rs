//! Gaps in a robot's reports, kept as the evidence of its dead spots (ADR-110
//! D4).
//!
//! A weak spot is where samples do not arrive, so the link a robot reports
//! cannot map it alone: the fleet records each gap itself from when reports
//! arrive, with where the robot was last heard and heard again. The gaps go
//! from the robot actors to the ledger past the tick, since nothing the fleet
//! decides reads them.

#[cfg(feature = "serve")]
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use probe_fleet_interface::LinkSample;
use probe_world::BundleRef;
#[cfg(feature = "serve")]
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

#[cfg(feature = "serve")]
use crate::ledger::Ledger;

/// How often drops the ledger did not take are tried again.
pub const RETRY_EVERY: Duration = Duration::from_secs(30);

/// The most drops kept waiting for the ledger. Past it the oldest go: the map
/// is a statistic, and a fleet that long without its ledger has louder alarms.
pub const WAITING_LIMIT: usize = 10_000;

/// One gap in a robot's reports.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkDrop {
    pub robot_id: Uuid,
    /// When the robot was last heard before the gap, Unix ms.
    pub started_wall_ms: i64,
    pub duration: Duration,
    /// Where the robot was last heard, map metres.
    pub from: (f64, f64),
    /// Where the robot was heard again, map metres.
    pub to: (f64, f64),
    /// The link sample of the last report before the gap, when it carried one.
    pub link_before: Option<LinkSample>,
    /// The layout the fleet ran on when the robot was last heard before the gap;
    /// `None` with none yet.
    pub layout: Option<Arc<BundleRef>>,
    /// The robot started anew in the gap: it was off, which says nothing about
    /// the wireless.
    pub rebooted: bool,
}

/// Keeps every drop `drops` brings in the ledger `ledger` holds, from the
/// moment it holds one.
///
/// Drops the ledger cannot take yet wait, up to [`WAITING_LIMIT`], and are
/// tried again every [`RETRY_EVERY`]. Ends when every robot actor is gone.
#[cfg(feature = "serve")]
pub fn spawn(ledger: watch::Receiver<Option<Ledger>>, drops: mpsc::Receiver<LinkDrop>) {
    tokio::spawn(keep(ledger, drops));
}

#[cfg(feature = "serve")]
async fn keep(ledger: watch::Receiver<Option<Ledger>>, mut drops: mpsc::Receiver<LinkDrop>) {
    let mut waiting: VecDeque<LinkDrop> = VecDeque::new();
    let mut retry = tokio::time::interval(RETRY_EVERY);
    retry.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            row = drops.recv() => match row {
                Some(row) => {
                    if waiting.len() >= WAITING_LIMIT {
                        waiting.pop_front();
                    }
                    waiting.push_back(row);
                }
                None => break,
            },
            _ = retry.tick() => {}
        }
        let Some(ledger) = ledger.borrow().clone() else {
            continue;
        };
        while let Some(row) = waiting.front() {
            if let Err(e) = ledger.record_link_drop(row).await {
                tracing::warn!(
                    robot = %row.robot_id, error = %e,
                    "the ledger did not take a link drop; trying again",
                );
                break;
            }
            waiting.pop_front();
        }
    }
}

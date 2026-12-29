//! Finished orders leave the ledger once they are older than the retention
//! period (ADR-077 ①: 90 days unless the site sets its own, see
//! [`OrderRetentionConfig`](crate::order_retention_config::OrderRetentionConfig)).
//! Each sweep goes by the period as it is then.
//!
//! The sweep runs once the ledger is reached and then every
//! [`PRUNE_EVERY`]. An order's external id is freed with its row (the
//! duplicate index follows the row), and its status leaves the upstream queue
//! with it, so `GetOrderStatus` answers `NOT_FOUND` for it either way.

use std::time::Duration;

use probe_host_interface::HostInterfacePort as _;
use tokio::sync::watch;

use crate::host_queue::QueuedHost;
use crate::ledger::{Ledger, snake_name};

/// How often the sweep runs.
pub const PRUNE_EVERY: Duration = Duration::from_hours(1);

/// Rows deleted per statement, so a first sweep over a long backlog does not
/// hold one huge transaction.
const BATCH: i64 = 1_000;

/// Delete every order finished longer ago than `ledger`'s retention period and
/// forget the statuses `host` holds for them. The lines about payload instances
/// nobody took for as long go with them, with an error logged. Returns how many
/// orders were deleted.
///
/// # Errors
///
/// Any database error; what earlier batches deleted stays deleted.
pub async fn prune(ledger: &Ledger, host: &QueuedHost) -> Result<usize, sqlx::Error> {
    let host_system = snake_name(&host.system());
    let mut total = 0;
    loop {
        let pruned = ledger.prune_finished(BATCH).await?;
        for order in &pruned {
            if order.host_system == host_system {
                host.forget(&order.external_id, order.order_id);
            }
        }
        total += pruned.len();
        if i64::try_from(pruned.len()).unwrap_or(i64::MAX) < BATCH {
            break;
        }
    }
    let untaken = ledger.prune_payload_moves().await?;
    if untaken > 0 {
        tracing::error!(
            lines = untaken,
            days = ledger.retention_days(),
            "no Solution took these lines about payload instances for as long as finished orders are kept; they were deleted, and the places and use counts of those payloads miss them",
        );
    }
    Ok(total)
}

/// Run the sweep in the background once `reached` holds a ledger, then every
/// [`PRUNE_EVERY`]. Failures are logged when they start and when they stop.
///
/// Must be called inside a Tokio runtime.
pub fn spawn(mut reached: watch::Receiver<Option<Ledger>>, host: QueuedHost) {
    tokio::spawn(async move {
        let held = reached.borrow().clone();
        let ledger = match held {
            Some(ready) => ready,
            None => match reached.wait_for(Option::is_some).await {
                Ok(ready) => match ready.clone() {
                    Some(ready) => ready,
                    None => return,
                },
                Err(_) => return,
            },
        };
        let mut failing = false;
        loop {
            match prune(&ledger, &host).await {
                Ok(pruned) => {
                    if failing {
                        tracing::info!("order ledger: retention sweep works again");
                    }
                    if pruned > 0 {
                        tracing::info!(
                            "order ledger: removed {pruned} orders finished more than {} days ago",
                            ledger.retention_days()
                        );
                    }
                    failing = false;
                }
                Err(e) => {
                    if !failing {
                        tracing::warn!(
                            "order ledger: retention sweep failed, retrying every {} min: {e}",
                            PRUNE_EVERY.as_secs() / 60
                        );
                    }
                    failing = true;
                }
            }
            tokio::time::sleep(PRUNE_EVERY).await;
        }
    });
}

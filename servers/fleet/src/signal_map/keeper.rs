//! Keeps the signal map: takes the robot actors' notes, adds what was gathered
//! to the ledger every few minutes, and tells of a dead zone that is new.
//!
//! Gathering and writing run side by side: a database that is slow or gone
//! holds up neither the notes nor the robots. What was gathered waits in memory
//! until it is taken, up to a limit past which notes are counted as lost.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use probe_world::BundleRef;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::store::{SignalBatch, SignalMap, in_time};
use super::{Gathered, SeenZones, SignalNote, Zone, ZoneShape, graded, zones};
use crate::clock;
use crate::comms_config::CommsConfig;
use crate::fleet_core::FleetAlarmText;
use crate::ledger::Ledger;
use crate::serve::ServerCommand;

/// The code of the one-off event that tells of a new dead zone.
pub const DEAD_ZONE_CODE: &str = "signal_dead_zone_found";

/// The days a new dead zone is judged over: those the console shows at first.
pub const JUDGED_DAYS: u32 = 7;

/// How long after a write the ledger did not take it is tried again.
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// How long a write is waited for.
const WRITE_WAIT: Duration = Duration::from_secs(30);

/// How often rows past their keep are deleted.
const PRUNE_EVERY: Duration = Duration::from_hours(1);

/// New dead zones told of one by one at a time. A threshold changed from the
/// console can make many at once; the map shows the rest.
const TOLD_AT_ONCE: usize = 5;

/// The robot actors' notes, and how many of them found no room on the way.
#[derive(Debug)]
pub struct SignalFeed {
    pub notes: mpsc::Receiver<SignalNote>,
    pub lost: Arc<AtomicU64>,
}

/// Where the keeper writes, and whom it tells.
#[derive(Debug, Clone)]
pub struct KeeperLinks {
    /// Holds the ledger from the moment it is reached.
    pub ledger: watch::Receiver<Option<Ledger>>,
    pub map: Arc<SignalMap>,
    /// The site's weak thresholds.
    pub comms: Arc<CommsConfig>,
    pub commands: mpsc::Sender<ServerCommand>,
}

/// Keeps the signal map from what `feed` brings until every robot actor is gone,
/// then writes what is left and ends.
///
/// Must be called inside a Tokio runtime.
#[must_use]
pub fn spawn(feed: SignalFeed, links: KeeperLinks) -> JoinHandle<()> {
    tokio::spawn(keep(feed, links))
}

/// What goes on from one round of work at the ledger to the next.
#[derive(Default)]
struct Kept {
    /// The batch the ledger has not taken.
    waiting: Option<SignalBatch>,
    seen: SeenZones,
    pruned: Option<Instant>,
    failing: bool,
}

type Work = Pin<Box<dyn Future<Output = Kept> + Send>>;

/// What `work` comes to; never where there is none.
async fn finished(work: &mut Option<Work>) -> Kept {
    match work {
        Some(work) => work.await,
        None => std::future::pending().await,
    }
}

async fn keep(mut feed: SignalFeed, links: KeeperLinks) {
    let every = links.map.settings.every;
    let mut gathered = Gathered::new(links.map.settings.cell_mm);
    let mut kept = Kept::default();
    let mut work: Option<Work> = None;
    let mut due = Instant::now() + every;
    loop {
        tokio::select! {
            note = feed.notes.recv() => match note {
                Some(note) => gathered.add(&note),
                None => break,
            },
            () = tokio::time::sleep_until(due), if work.is_none() => {
                due = Instant::now() + every;
                tell_lost(&feed.lost, &mut gathered);
                let Some(ledger) = links.ledger.borrow().clone() else {
                    continue;
                };
                let mut kept = std::mem::take(&mut kept);
                if kept.waiting.is_none() && !gathered.is_empty() {
                    kept.waiting = Some(SignalBatch::new(gathered.take()));
                }
                work = Some(Box::pin(round(ledger, links.clone(), kept)));
            }
            done = finished(&mut work) => {
                work = None;
                kept = done;
                if kept.waiting.is_some() {
                    due = Instant::now() + RETRY_AFTER.min(every);
                }
            }
        }
    }
    if work.is_some() {
        kept = finished(&mut work).await;
    }
    tell_lost(&feed.lost, &mut gathered);
    write_the_last(&links, kept.waiting, gathered).await;
}

/// Writes what the last round left and what was gathered since, once.
async fn write_the_last(links: &KeeperLinks, waiting: Option<SignalBatch>, mut gathered: Gathered) {
    let rest = (!gathered.is_empty()).then(|| SignalBatch::new(gathered.take()));
    let ledger = links.ledger.borrow().clone();
    for batch in waiting.into_iter().chain(rest) {
        let written = match &ledger {
            Some(ledger) => write(ledger, &links.map, &batch).await,
            None => Err("the ledger was never reached".to_owned()),
        };
        if let Err(e) = written {
            tracing::warn!(
                lost = batch.notes(),
                "signal map: what was gathered last is lost as the fleet stops: {e}"
            );
        }
    }
}

/// Logs how many notes were lost since the last time, if any.
fn tell_lost(on_the_way: &AtomicU64, gathered: &mut Gathered) {
    let lost = on_the_way.swap(0, Ordering::Relaxed) + gathered.take_lost();
    if lost > 0 {
        tracing::warn!(
            lost,
            "signal map: samples and link drops with no room or no place on the floor are \
             missing from it"
        );
    }
}

async fn write(ledger: &Ledger, map: &SignalMap, batch: &SignalBatch) -> Result<(), String> {
    let write = ledger.add_signal(batch, map.settings.cell_mm);
    match tokio::time::timeout(WRITE_WAIT, write).await {
        Ok(written) => written.map_err(|e| e.to_string()),
        Err(_) => Err(format!("no answer within {WRITE_WAIT:?}")),
    }
}

/// One round at the ledger: writes the batch that waits, tells of dead zones it
/// made, and deletes what is past its keep.
async fn round(ledger: Ledger, links: KeeperLinks, mut kept: Kept) -> Kept {
    if let Some(batch) = kept.waiting.take() {
        let layout = links.map.layout();
        // Read before the batch is in, so the zones it makes are new.
        if let Some(layout) = layout.clone().filter(|layout| !kept.seen.knows(layout))
            && let Some(zones) = dead_zones(&ledger, &links, &layout).await
        {
            kept.seen.start(layout, &zones);
        }
        if let Err(e) = write(&ledger, &links.map, &batch).await {
            if !kept.failing {
                tracing::warn!(
                    "signal map: the ledger did not take what was gathered; trying again: {e}"
                );
            }
            kept.failing = true;
            kept.waiting = Some(batch);
            return kept;
        }
        if kept.failing {
            tracing::info!("signal map: the ledger takes what is gathered again");
        }
        kept.failing = false;
        if let Some(layout) = layout.filter(|layout| kept.seen.knows(layout))
            && let Some(zones) = dead_zones(&ledger, &links, &layout).await
        {
            tell_new(&links, &kept.seen.note(&zones)).await;
        }
    }
    if kept.pruned.is_none_or(|at| at.elapsed() >= PRUNE_EVERY) {
        kept.pruned = Some(Instant::now());
        let keep_days = links.map.settings.keep_days;
        match in_time(ledger.prune_signal(keep_days)).await {
            Ok((0, 0)) => {}
            Ok((rows, drops)) => tracing::info!(
                rows,
                drops,
                "signal map: removed what is older than {keep_days} days"
            ),
            Err(e) => tracing::warn!("signal map: the retention sweep failed: {e}"),
        }
    }
    kept
}

/// The dead zones of `layout` over the last days; `None` where they could not
/// be read.
async fn dead_zones(
    ledger: &Ledger,
    links: &KeeperLinks,
    layout: &Arc<BundleRef>,
) -> Option<Vec<Zone>> {
    let asked = SignalMap::last_days(Arc::clone(layout), JUDGED_DAYS, clock::wall_ms());
    let read = in_time(ledger.signal_cells(&asked, links.map.settings.cell_mm)).await;
    let cells = match read {
        Ok(cells) => cells,
        Err(e) => {
            tracing::debug!("signal map: the dead zones were not read: {e}");
            return None;
        }
    };
    let notes = links.comms.link_notes();
    let cells: Vec<_> = cells.into_iter().map(|cell| graded(cell, &notes)).collect();
    Some(zones(&cells))
}

/// The event of a new dead zone, joined from cells of side `cell_mm`.
#[must_use]
pub fn dead_zone_event(zone: &Zone, cell_mm: i32) -> FleetAlarmText {
    let shape = ZoneShape::of(zone, cell_mm);
    (
        DEAD_ZONE_CODE,
        format!(
            "A new dead zone of the wireless ({}): {:.0} m² around ({:.1}, {:.1})",
            zone.medium.as_str(),
            shape.area_m2,
            shape.center.0,
            shape.center.1,
        ),
        crate::fleet_core::alarm_params([
            ("medium", zone.medium.as_str().to_owned()),
            ("x", format!("{:.1}", shape.center.0)),
            ("y", format!("{:.1}", shape.center.1)),
            ("area_m2", format!("{:.0}", shape.area_m2)),
        ]),
    )
}

async fn tell_new(links: &KeeperLinks, new: &[Zone]) {
    if new.len() > TOLD_AT_ONCE {
        tracing::info!(
            new = new.len(),
            told = TOLD_AT_ONCE,
            "signal map: more new dead zones at once than are told of one by one"
        );
    }
    for zone in new.iter().take(TOLD_AT_ONCE) {
        let event = dead_zone_event(zone, links.map.settings.cell_mm);
        let command = ServerCommand::FleetEvent { event, noted: None };
        if links.commands.send(command).await.is_err() {
            return;
        }
    }
}

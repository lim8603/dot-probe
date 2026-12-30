//! The signal map in the ledger: the rows a gathered batch adds to, and what
//! the last days hold of a map.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Mutex, watch};
use tokio::time::Instant;
use uuid::Uuid;

use super::{
    CellSum, GATHERED_LIMIT, QUALITY_STEPS, RowKey, SIGNAL_STEPS, SignalMedium, Tally, Zone,
    day_of, day_start_ms,
};
use crate::ledger::{Ledger, text_without_nul};

/// How the signal map is kept, as the host sets it for a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignalSettings {
    /// How often what was gathered goes to the ledger.
    pub every: Duration,
    /// The side of a cell, mm. Rows of another side stay apart from these.
    pub cell_mm: i32,
    /// Days the map and the link drops are kept.
    pub keep_days: u32,
}

impl Default for SignalSettings {
    fn default() -> Self {
        Self {
            every: Duration::from_mins(10),
            cell_mm: 2_000,
            keep_days: 90,
        }
    }
}

/// Rows added per statement, so a large site's write holds no long lock.
const ROWS_AT_ONCE: usize = 1_000;

/// Rows deleted per statement, so a first sweep over a long backlog does not
/// hold one huge transaction.
const PRUNED_AT_ONCE: i64 = 5_000;

/// The most cells read of a map: twice what is gathered of one at most.
const CELLS_READ: usize = 2 * GATHERED_LIMIT;

/// How long the database may work on a read of the map. It shares the ledger's
/// few connections with the orders.
const READ_FOR: &str = "SET LOCAL statement_timeout = '20s'";

/// How long a read is waited for: the database's own limit and a little more, for
/// one that answers nothing at all.
const READ_WAIT: Duration = Duration::from_secs(25);

/// How long a read of the map answers the requests after it. The rows change
/// every few minutes at most.
const READ_HOLDS: Duration = Duration::from_mins(1);

/// What goes to the ledger in one write.
#[derive(Debug, Clone)]
pub struct SignalBatch {
    /// Its own: the ledger takes a row of a batch once, however often it is sent.
    pub id: Uuid,
    pub rows: HashMap<RowKey, Tally>,
}

impl SignalBatch {
    #[must_use]
    pub fn new(rows: HashMap<RowKey, Tally>) -> Self {
        Self {
            id: Uuid::new_v4(),
            rows,
        }
    }

    /// Samples and link drops in it.
    #[must_use]
    pub fn notes(&self) -> u64 {
        let of_row = |row: &Tally| u64::from(row.samples) + u64::from(row.drops);
        self.rows.values().map(of_row).sum()
    }
}

/// A link drop as the map lists it.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct DropRow {
    pub robot_id: Uuid,
    pub started_ms: i64,
    pub duration_ms: i64,
    pub from_x: f64,
    pub from_y: f64,
    pub to_x: f64,
    pub to_y: f64,
    pub medium: String,
    pub signal_dbm: Option<i32>,
}

/// What of the ledger is asked for: a map from a day on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub map: Arc<str>,
    /// The first UTC day, in days since 1970.
    pub from_day: i32,
}

type CellRow = (
    String,
    i32,
    i32,
    Vec<i64>,
    Vec<i64>,
    i64,
    i64,
    i64,
    i64,
    i64,
);

/// `sum(name[1]), sum(name[2]), …` as one array: the histograms of a cell's days
/// added up by the database, which a sum over the arrays themselves is not.
fn summed(name: &str, steps: usize) -> String {
    let sums: Vec<String> = (1..=steps)
        .map(|step| format!("sum({name}[{step}])::bigint"))
        .collect();
    format!("ARRAY[{}]", sums.join(", "))
}

fn count(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

impl Ledger {
    /// Adds `batch`, gathered by cells of side `cell_mm`, to the signal map.
    ///
    /// Adding is all it does to a row, so two fleets that write the same day, as
    /// around a takeover, both count. A batch sent again after its answer was
    /// lost adds nothing to the rows that hold it.
    ///
    /// # Errors
    ///
    /// Any database error; the rows before it stay added, and sending the batch
    /// again adds the rest.
    pub async fn add_signal(&self, batch: &SignalBatch, cell_mm: i32) -> Result<(), sqlx::Error> {
        let mut rows: Vec<(&RowKey, &Tally)> = batch.rows.iter().collect();
        // One order for every writer, so no two wait for each other's rows.
        rows.sort_unstable_by(|(a, _), (b, _)| {
            let order = |key: &RowKey| (key.day, key.medium, key.cell);
            (&a.map, order(a)).cmp(&(&b.map, order(b)))
        });
        for rows in rows.chunks(ROWS_AT_ONCE) {
            let rows: Vec<serde_json::Value> = rows
                .iter()
                .map(|(key, row)| {
                    serde_json::json!({
                        "map_id": text_without_nul(&key.map),
                        "day": key.day,
                        "medium": key.medium.as_str(),
                        "cx": key.cell.0,
                        "cy": key.cell.1,
                        "signal": row.signal,
                        "quality": row.quality,
                        "samples": row.samples,
                        "drops": row.drops,
                        "drop_ms": row.drop_ms,
                        "first_ms": row.first_ms,
                        "last_ms": row.last_ms,
                    })
                })
                .collect();
            sqlx::query(
                "INSERT INTO ledger.signal_cells AS held \
                 (map_id, cell_mm, day, medium, cx, cy, signal, quality, samples, \
                  drops, drop_ms, first_at, last_at, last_batch) \
                 SELECT r.map_id, $2, DATE '1970-01-01' + r.day, r.medium, r.cx, r.cy, \
                        r.signal, r.quality, r.samples, r.drops, r.drop_ms, \
                        to_timestamp(r.first_ms / 1000.0), to_timestamp(r.last_ms / 1000.0), $3 \
                   FROM jsonb_to_recordset($1) AS r( \
                        map_id text, day integer, medium text, cx integer, \
                        cy integer, signal integer[], quality integer[], samples integer, \
                        drops integer, drop_ms bigint, first_ms bigint, last_ms bigint) \
                 ON CONFLICT (map_id, cell_mm, day, medium, cx, cy) DO UPDATE SET \
                        signal = (SELECT array_agg(a + b ORDER BY step) \
                                    FROM unnest(held.signal, excluded.signal) \
                                         WITH ORDINALITY AS steps(a, b, step)), \
                        quality = (SELECT array_agg(a + b ORDER BY step) \
                                     FROM unnest(held.quality, excluded.quality) \
                                          WITH ORDINALITY AS steps(a, b, step)), \
                        samples = held.samples + excluded.samples, \
                        drops = held.drops + excluded.drops, \
                        drop_ms = held.drop_ms + excluded.drop_ms, \
                        first_at = least(held.first_at, excluded.first_at), \
                        last_at = greatest(held.last_at, excluded.last_at), \
                        last_batch = excluded.last_batch \
                  WHERE held.last_batch <> excluded.last_batch",
            )
            .bind(serde_json::Value::Array(rows))
            .bind(cell_mm)
            .bind(batch.id)
            .execute(self.pool())
            .await?;
        }
        Ok(())
    }

    /// What `asked` holds of each cell of side `cell_mm` and medium.
    ///
    /// # Errors
    ///
    /// Any database error, one that takes too long included.
    pub async fn signal_cells(
        &self,
        asked: &Asked,
        cell_mm: i32,
    ) -> Result<Vec<CellSum>, sqlx::Error> {
        let sql = format!(
            "SELECT medium, cx, cy, {}, {}, sum(samples)::bigint, sum(drops)::bigint, \
                    sum(drop_ms)::bigint, \
                    (extract(epoch FROM min(first_at)) * 1000)::bigint, \
                    (extract(epoch FROM max(last_at)) * 1000)::bigint \
               FROM ledger.signal_cells \
              WHERE map_id = $1 AND cell_mm = $2 AND day >= DATE '1970-01-01' + $3 \
              GROUP BY medium, cx, cy LIMIT $4",
            summed("signal", SIGNAL_STEPS),
            summed("quality", QUALITY_STEPS),
        );
        let mut read = self.pool().begin().await?;
        sqlx::query(READ_FOR).execute(&mut *read).await?;
        let rows: Vec<CellRow> = sqlx::query_as(&sql)
            .bind(&*asked.map)
            .bind(cell_mm)
            .bind(asked.from_day)
            .bind(i64::try_from(CELLS_READ).unwrap_or(i64::MAX))
            .fetch_all(&mut *read)
            .await?;
        read.commit().await?;
        let counts = |steps: Vec<i64>| steps.into_iter().map(count).collect();
        Ok(rows
            .into_iter()
            .map(
                |(medium, cx, cy, signal, quality, samples, drops, drop_ms, first_ms, last_ms)| {
                    CellSum {
                        medium: SignalMedium::named(&medium),
                        cell: (cx, cy),
                        signal: counts(signal),
                        quality: counts(quality),
                        samples: count(samples),
                        drops: count(drops),
                        drop_ms: count(drop_ms),
                        first_ms,
                        last_ms,
                    }
                },
            )
            .collect())
    }

    /// The link drops `asked` holds, over `medium` where one is named, the newest
    /// first and at most `limit`. Not those of robots that were off meanwhile.
    ///
    /// # Errors
    ///
    /// Any database error, one that takes too long included.
    pub async fn signal_drops(
        &self,
        asked: &Asked,
        medium: Option<SignalMedium>,
        limit: u32,
    ) -> Result<Vec<DropRow>, sqlx::Error> {
        let mut read = self.pool().begin().await?;
        sqlx::query(READ_FOR).execute(&mut *read).await?;
        let rows = sqlx::query_as(
            "SELECT robot_id, (extract(epoch FROM started_at) * 1000)::bigint AS started_ms, \
                    duration_ms, from_x, from_y, to_x, to_y, \
                    coalesce(medium, 'unknown') AS medium, signal_dbm \
               FROM ledger.link_drops \
              WHERE map_id = $1 AND started_at >= to_timestamp($2 / 1000.0) \
                AND NOT rebooted AND ($3::text IS NULL OR coalesce(medium, 'unknown') = $3) \
              ORDER BY started_at DESC, id DESC LIMIT $4",
        )
        .bind(&*asked.map)
        .bind(day_start_ms(asked.from_day))
        .bind(medium.map(SignalMedium::as_str))
        .bind(i64::from(limit))
        .fetch_all(&mut *read)
        .await?;
        read.commit().await?;
        Ok(rows)
    }

    /// How many robots lost their link in each of `zones`, joined from cells of
    /// side `cell_mm`, over what `asked` holds.
    ///
    /// # Errors
    ///
    /// Any database error, one that takes too long included.
    pub async fn zone_robots(
        &self,
        asked: &Asked,
        cell_mm: i32,
        zones: &[Zone],
    ) -> Result<Vec<u64>, sqlx::Error> {
        let (mut of, mut media, mut cx, mut cy) = (vec![], vec![], vec![], vec![]);
        for (n, zone) in (0_i32..).zip(zones) {
            for cell in &zone.cells {
                of.push(n);
                media.push(zone.medium.as_str());
                cx.push(cell.0);
                cy.push(cell.1);
            }
        }
        let mut read = self.pool().begin().await?;
        sqlx::query(READ_FOR).execute(&mut *read).await?;
        let rows: Vec<(i32, i64)> = sqlx::query_as(
            "SELECT z.zone, count(DISTINCT d.robot_id) \
               FROM unnest($1::integer[], $2::text[], $3::integer[], $4::integer[]) \
                    AS z(zone, medium, cx, cy) \
               JOIN ledger.link_drops d \
                 ON floor(d.from_x / $5) = z.cx AND floor(d.from_y / $5) = z.cy \
                AND coalesce(d.medium, 'unknown') = z.medium \
              WHERE d.map_id = $6 AND d.started_at >= to_timestamp($7 / 1000.0) \
                AND NOT d.rebooted \
              GROUP BY z.zone",
        )
        .bind(of)
        .bind(media)
        .bind(cx)
        .bind(cy)
        .bind(f64::from(cell_mm) / 1_000.0)
        .bind(&*asked.map)
        .bind(day_start_ms(asked.from_day))
        .fetch_all(&mut *read)
        .await?;
        read.commit().await?;
        let mut robots = vec![0; zones.len()];
        for (zone, seen) in rows {
            if let Some(robots) = usize::try_from(zone).ok().and_then(|n| robots.get_mut(n)) {
                *robots = count(seen);
            }
        }
        Ok(robots)
    }

    /// Deletes the signal map's rows and the link drops older than `keep_days`,
    /// and returns how many of each.
    ///
    /// # Errors
    ///
    /// Any database error, or [`NOT_THE_HOLDER`](crate::ledger::NOT_THE_HOLDER) on a fenced
    /// ledger whose lease is another run's; what was deleted before it stays deleted.
    pub async fn prune_signal(&self, keep_days: u32) -> Result<(u64, u64), sqlx::Error> {
        let mut gone = [0, 0];
        let statements = [
            "DELETE FROM ledger.signal_cells WHERE ctid = ANY(ARRAY( \
                SELECT ctid FROM ledger.signal_cells \
                 WHERE day < (now() AT TIME ZONE 'UTC')::date - $1 LIMIT $2))",
            "DELETE FROM ledger.link_drops WHERE id IN ( \
                SELECT id FROM ledger.link_drops \
                 WHERE started_at < now() - make_interval(days => $1) LIMIT $2)",
        ];
        for (gone, statement) in gone.iter_mut().zip(statements) {
            loop {
                let mut tx = self.begin_fenced().await?;
                let deleted = sqlx::query(statement)
                    .bind(i32::try_from(keep_days).unwrap_or(i32::MAX))
                    .bind(PRUNED_AT_ONCE)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
                self.commit_fenced(tx).await?;
                *gone += deleted;
                if deleted < PRUNED_AT_ONCE.unsigned_abs() {
                    break;
                }
            }
        }
        let [rows, drops] = gone;
        Ok((rows, drops))
    }
}

/// A read of the map, kept for the requests after it.
#[derive(Debug)]
struct Read {
    asked: Asked,
    at: Instant,
    cells: Arc<Vec<CellSum>>,
}

/// The signal map of the map the fleet runs on, as it is read.
///
/// One read of the cells goes to the database at a time and answers the requests
/// after it for a while: several consoles on a map of many days would otherwise
/// take the connections the orders are written over.
#[derive(Debug)]
pub struct SignalMap {
    pub settings: SignalSettings,
    map_id: watch::Receiver<Option<String>>,
    last: Mutex<Option<Read>>,
}

impl SignalMap {
    /// The map as `settings` keep it, of whatever map `map_id` says the fleet runs on.
    #[must_use]
    pub fn new(settings: SignalSettings, map_id: watch::Receiver<Option<String>>) -> Self {
        Self {
            settings,
            map_id,
            last: Mutex::new(None),
        }
    }

    /// The map the fleet runs on; `None` before it has one.
    #[must_use]
    pub fn map_id(&self) -> Option<Arc<str>> {
        self.map_id.borrow().as_deref().map(Arc::from)
    }

    /// The last `days` UTC days up to the one `wall_ms` falls on, that one
    /// counted, of `map`.
    #[must_use]
    pub fn last_days(map: Arc<str>, days: u32, wall_ms: i64) -> Asked {
        let back = i32::try_from(days.max(1) - 1).unwrap_or(i32::MAX);
        Asked {
            map,
            from_day: day_of(wall_ms).saturating_sub(back),
        }
    }

    /// What `asked` holds, from the last read when that asked the same and is not
    /// old.
    ///
    /// # Errors
    ///
    /// Any database error, one that takes too long included.
    pub async fn cells(
        &self,
        ledger: &Ledger,
        asked: &Asked,
    ) -> Result<Arc<Vec<CellSum>>, sqlx::Error> {
        let mut last = self.last.lock().await;
        if let Some(read) = last.as_ref()
            && read.asked == *asked
            && read.at.elapsed() < READ_HOLDS
        {
            return Ok(Arc::clone(&read.cells));
        }
        let cells = in_time(ledger.signal_cells(asked, self.settings.cell_mm)).await?;
        let cells = Arc::new(cells);
        *last = Some(Read {
            asked: asked.clone(),
            at: Instant::now(),
            cells: Arc::clone(&cells),
        });
        Ok(cells)
    }
}

/// `read`, given up on after [`READ_WAIT`].
///
/// # Errors
///
/// What `read` returns, and [`sqlx::Error::Io`] of a database that gave no answer.
pub async fn in_time<T>(
    read: impl Future<Output = Result<T, sqlx::Error>>,
) -> Result<T, sqlx::Error> {
    tokio::time::timeout(READ_WAIT, read).await.map_err(|_| {
        sqlx::Error::Io(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("no answer within {READ_WAIT:?}"),
        ))
    })?
}

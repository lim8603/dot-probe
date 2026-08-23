//! Ops-history event index — the daily timeline's query source (ADR-056, TASK-172).
//!
//! The operations panel's 심각/경고/정보 counts and their list must answer "what
//! happened today" over a **calendar day** — a window far larger than the client's
//! 200-event render buffer can hold. So the fleet forks each tick's domain events
//! into a compact, time-indexed `SQLite` table (a *second sink* beside the mcap
//! recording, ADR-056 D1): the recorder keeps mcap for rewind replay, this keeps
//! rows for aggregate queries. `wall_ms` is the calendar-day key (ADR-056 D2);
//! counts and the paged list both read this one table (ADR-056 D3), so the number
//! a chip shows always matches the list it opens (#168 lesson).
//!
//! Only the query use-cases live here — a normalized multi-row table with a
//! `wall_ms` index, unlike [`crate::persist::SqlitePersist`]'s single-row snapshot
//! blob. It reuses that module's rusqlite idioms (bundled `SQLite`, WAL, the
//! `persist-sqlite` gate) but nothing of its shape.

/// How long rows are kept before the writer prunes them (ADR-056 D4). Thirty
/// days by default (Master #169); made configurable in S3.
pub const RETENTION_MS_DEFAULT: u64 = 30 * 24 * 60 * 60 * 1000;

/// One indexed event — a domain event flattened to just what the ops timeline
/// queries need (ADR-056 D1). Built at the tick loop from a [`FleetEvent`] plus
/// the frame's `wall_time_ms` (the calendar-day key `FleetEvent` itself lacks).
///
/// [`FleetEvent`]: crate::wire::FleetEvent
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexRow {
    /// Wall-clock time (Unix epoch ms) — the calendar-day key.
    pub wall_ms: u64,
    /// Sim time (ms) — the ordering key within a run.
    pub sim_ms: u64,
    /// `ProbeEvent` discriminant name (the i18n key on the client).
    pub kind: String,
    /// Lane the console files it under (`Order`/`Mission`/`Robot`/`Alarm`/`System`).
    pub category: String,
    /// Severity grade for `Alarm`-lane events, if any (`Warning`, `Critical`, …).
    pub grade: Option<String>,
    /// Subject robot, when the event names one.
    pub robot_id: Option<String>,
    /// Free-form detail (error text, zone, reason) — the most specific string.
    pub detail: Option<String>,
}

/// One `(category, grade)` bucket's count within a window — the summary shape
/// the counts chips fold (`Alarm` category, `grade` → 심각/경고/정보 client-side).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GradeCount {
    pub category: String,
    /// `None` for events with no severity (most non-alarm lanes).
    pub grade: Option<String>,
    pub count: u64,
}

/// A page of the day's events (newest first) plus the cursor to continue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListPage {
    pub rows: Vec<ListedRow>,
    /// Opaque cursor for the next (older) page — `None` when the page is the last.
    pub next_cursor: Option<i64>,
}

/// One listed row — an [`IndexRow`] plus its stable `id` (the list cursor).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedRow {
    /// Row id — monotonic, the paging cursor (order is `id DESC` = newest first).
    pub id: i64,
    pub row: IndexRow,
}

#[cfg(feature = "persist-sqlite")]
mod store {
    use super::{GradeCount, IndexRow, ListPage, ListedRow};
    use rusqlite::{Connection, params};

    /// The ops-event index over a `SQLite` table (ADR-056). Holds one connection;
    /// the writer thread owns a write connection, HTTP handlers open their own
    /// read connections to the same WAL file.
    pub struct TimelineIndex {
        conn: Connection,
    }

    impl TimelineIndex {
        /// Open (creating if absent) the index at `path`, in WAL mode, ensuring
        /// the schema exists. WAL lets the HTTP read connections run while the
        /// writer thread inserts (ADR-056 D5).
        ///
        /// # Errors
        /// Returns the `rusqlite` error if the database cannot be opened or the
        /// schema cannot be created.
        pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, rusqlite::Error> {
            Self::from_conn(Connection::open(path)?)
        }

        /// # Errors
        /// Returns the `rusqlite` error if the in-memory database cannot be built.
        #[cfg(test)]
        pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
            Self::from_conn(Connection::open_in_memory()?)
        }

        fn from_conn(conn: Connection) -> Result<Self, rusqlite::Error> {
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.execute(
                "CREATE TABLE IF NOT EXISTS ops_events (
                    id       INTEGER PRIMARY KEY,
                    wall_ms  INTEGER NOT NULL,
                    sim_ms   INTEGER NOT NULL,
                    kind     TEXT NOT NULL,
                    category TEXT NOT NULL,
                    grade    TEXT,
                    robot_id TEXT,
                    detail   TEXT
                )",
                [],
            )?;
            conn.execute(
                "CREATE INDEX IF NOT EXISTS ix_ops_events_wall ON ops_events(wall_ms)",
                [],
            )?;
            Ok(Self { conn })
        }

        /// Append a batch of rows (one tick's events). Best-effort per the
        /// recording contract — a write failure is logged, never propagated to
        /// the control loop.
        ///
        /// # Errors
        /// Returns the `rusqlite` error if the statement fails to prepare or execute.
        pub fn insert_batch(&self, rows: &[IndexRow]) -> Result<(), rusqlite::Error> {
            let mut stmt = self.conn.prepare_cached(
                "INSERT INTO ops_events (wall_ms, sim_ms, kind, category, grade, robot_id, detail)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for r in rows {
                stmt.execute(params![
                    r.wall_ms, r.sim_ms, r.kind, r.category, r.grade, r.robot_id, r.detail,
                ])?;
            }
            Ok(())
        }

        /// Counts by `(category, grade)` within `[from_ms, to_ms)` — the summary
        /// the chips fold (ADR-056 D3).
        ///
        /// # Errors
        /// Returns the `rusqlite` error if the query fails.
        pub fn summary(
            &self,
            from_ms: u64,
            to_ms: u64,
        ) -> Result<Vec<GradeCount>, rusqlite::Error> {
            let mut stmt = self.conn.prepare(
                "SELECT category, grade, COUNT(*) FROM ops_events
                 WHERE wall_ms >= ?1 AND wall_ms < ?2
                 GROUP BY category, grade
                 ORDER BY category, grade",
            )?;
            let rows = stmt.query_map(params![from_ms, to_ms], |row| {
                Ok(GradeCount {
                    category: row.get(0)?,
                    grade: row.get(1)?,
                    count: row.get::<_, i64>(2)?.max(0).unsigned_abs(),
                })
            })?;
            rows.collect()
        }

        /// A page of events in `[from_ms, to_ms)`, newest first, of at most
        /// `limit` rows. `cursor` (a prior page's `next_cursor`) pages older
        /// (ADR-056 D3).
        ///
        /// # Errors
        /// Returns the `rusqlite` error if the query fails.
        pub fn list(
            &self,
            from_ms: u64,
            to_ms: u64,
            cursor: Option<i64>,
            limit: u32,
        ) -> Result<ListPage, rusqlite::Error> {
            let lim = i64::from(limit.max(1));
            let mut stmt = self.conn.prepare(
                "SELECT id, wall_ms, sim_ms, kind, category, grade, robot_id, detail
                 FROM ops_events
                 WHERE wall_ms >= ?1 AND wall_ms < ?2 AND (?3 IS NULL OR id < ?3)
                 ORDER BY id DESC
                 LIMIT ?4",
            )?;
            let mapped = stmt.query_map(params![from_ms, to_ms, cursor, lim], |row| {
                Ok(ListedRow {
                    id: row.get(0)?,
                    row: IndexRow {
                        wall_ms: row.get::<_, i64>(1)?.max(0).unsigned_abs(),
                        sim_ms: row.get::<_, i64>(2)?.max(0).unsigned_abs(),
                        kind: row.get(3)?,
                        category: row.get(4)?,
                        grade: row.get(5)?,
                        robot_id: row.get(6)?,
                        detail: row.get(7)?,
                    },
                })
            })?;
            let rows: Vec<ListedRow> = mapped.collect::<Result<_, _>>()?;
            // A full page implies more may follow; hand back the last id as the
            // cursor. A short page is the last one.
            let full = i64::try_from(rows.len()).unwrap_or(i64::MAX) == lim;
            let next_cursor = if full {
                rows.last().map(|r| r.id)
            } else {
                None
            };
            Ok(ListPage { rows, next_cursor })
        }

        /// Drop rows older than `cutoff_ms` (wall time) — the 30-day retention
        /// prune (ADR-056 D4). Returns how many were removed.
        ///
        /// # Errors
        /// Returns the `rusqlite` error if the delete fails.
        pub fn prune(&self, cutoff_ms: u64) -> Result<usize, rusqlite::Error> {
            self.conn.execute(
                "DELETE FROM ops_events WHERE wall_ms < ?1",
                params![cutoff_ms],
            )
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn row(wall_ms: u64, category: &str, grade: Option<&str>) -> IndexRow {
            IndexRow {
                wall_ms,
                sim_ms: wall_ms,
                kind: "AlarmRaised".into(),
                category: category.into(),
                grade: grade.map(Into::into),
                robot_id: Some("R-1".into()),
                detail: Some("d".into()),
            }
        }

        #[test]
        fn summary_counts_by_category_and_grade_within_window() {
            let idx = TimelineIndex::open_in_memory().unwrap();
            idx.insert_batch(&[
                row(1_000, "Alarm", Some("Critical")),
                row(2_000, "Alarm", Some("Critical")),
                row(3_000, "Alarm", Some("Warning")),
                row(4_000, "Mission", None),
                row(9_999, "Alarm", Some("Critical")), // outside the window below
            ])
            .unwrap();
            let s = idx.summary(1_000, 5_000).unwrap();
            let crit = s
                .iter()
                .find(|g| g.category == "Alarm" && g.grade.as_deref() == Some("Critical"))
                .unwrap();
            assert_eq!(crit.count, 2, "the 9_999 row is outside [1000,5000)");
            assert!(
                s.iter()
                    .any(|g| g.grade.as_deref() == Some("Warning") && g.count == 1)
            );
            assert!(
                s.iter()
                    .any(|g| g.category == "Mission" && g.grade.is_none())
            );
        }

        #[test]
        fn list_pages_newest_first_via_cursor() {
            let idx = TimelineIndex::open_in_memory().unwrap();
            for t in 1..=5 {
                idx.insert_batch(&[row(t * 1_000, "Alarm", Some("Warning"))])
                    .unwrap();
            }
            let p1 = idx.list(0, 100_000, None, 2).unwrap();
            assert_eq!(p1.rows.len(), 2);
            assert_eq!(p1.rows[0].row.wall_ms, 5_000, "newest first");
            assert!(p1.next_cursor.is_some());
            let p2 = idx.list(0, 100_000, p1.next_cursor, 2).unwrap();
            assert_eq!(p2.rows[0].row.wall_ms, 3_000, "continues older");
            let p3 = idx.list(0, 100_000, p2.next_cursor, 2).unwrap();
            assert_eq!(p3.rows.len(), 1, "last page is short");
            assert!(p3.next_cursor.is_none());
        }

        #[test]
        fn prune_drops_rows_older_than_cutoff() {
            let idx = TimelineIndex::open_in_memory().unwrap();
            idx.insert_batch(&[row(1_000, "Alarm", None), row(9_000, "Alarm", None)])
                .unwrap();
            let removed = idx.prune(5_000).unwrap();
            assert_eq!(removed, 1);
            let left = idx.list(0, 100_000, None, 10).unwrap();
            assert_eq!(left.rows.len(), 1);
            assert_eq!(left.rows[0].row.wall_ms, 9_000);
        }
    }
}

#[cfg(feature = "persist-sqlite")]
pub use store::TimelineIndex;

// ── Writer thread + handle ──────────────────────────────────────────────────
//
// Mirrors the recorder's write side (recorder.rs): a dedicated OS thread fed by
// a bounded channel, so the tick loop only ever `try_send`s and recording never
// stalls control (ADR-056 D1). Insert is synchronous SQLite, hence its own
// thread. The thread prunes opportunistically (every ~hour of wall time) so the
// table stays bounded without a separate scheduler (retention config = S3).

/// Channel depth between the tick loop and the index thread — one minute of
/// ticks at 5 Hz, matching the recorder.
#[cfg(feature = "serve")]
const INDEX_BUFFER: usize = 256;

/// Prune at most this often (wall ms) — an hour. Cheap and keeps the table from
/// carrying more than a prune interval past retention.
#[cfg(feature = "serve")]
const PRUNE_INTERVAL_MS: u64 = 60 * 60 * 1000;

/// Handle the tick loop records ops-events through — a bounded, non-blocking
/// send (the loop must never block on the index).
#[cfg(feature = "serve")]
#[derive(Clone)]
pub struct IndexHandle {
    tx: tokio::sync::mpsc::Sender<Vec<IndexRow>>,
}

#[cfg(feature = "serve")]
impl IndexHandle {
    /// Queue a batch. Returns `false` if the channel is full or closed — the
    /// batch is dropped (a gap in the index, logged by the caller on transition),
    /// never a stalled tick.
    #[must_use]
    pub fn try_record(&self, batch: Vec<IndexRow>) -> bool {
        self.tx.try_send(batch).is_ok()
    }
}

/// Open the index at `path` and spawn its writer thread; returns a handle for the
/// tick loop. `retention_ms` bounds how far back rows are kept (ADR-056 D4).
///
/// # Errors
/// Returns the `rusqlite` error if the database cannot be opened or the writer
/// thread cannot be spawned.
#[cfg(feature = "serve")]
pub fn spawn(
    path: impl AsRef<std::path::Path>,
    retention_ms: u64,
) -> Result<IndexHandle, rusqlite::Error> {
    let index = TimelineIndex::open(&path)?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<IndexRow>>(INDEX_BUFFER);
    std::thread::Builder::new()
        .name("ops-timeline-index".into())
        .spawn(move || {
            let mut last_prune_ms: u64 = 0;
            while let Some(batch) = rx.blocking_recv() {
                if let Err(e) = index.insert_batch(&batch) {
                    tracing::error!("ops-timeline index insert failed: {e}");
                    // Keep the thread alive: a single failed insert is a gap, not
                    // a reason to stop indexing the rest of the day.
                    continue;
                }
                // Opportunistic prune keyed off the batch's newest wall time — no
                // separate clock, and it only fires about once an hour.
                if let Some(newest) = batch.iter().map(|r| r.wall_ms).max()
                    && newest.saturating_sub(last_prune_ms) >= PRUNE_INTERVAL_MS
                {
                    last_prune_ms = newest;
                    let cutoff = newest.saturating_sub(retention_ms);
                    if let Err(e) = index.prune(cutoff) {
                        tracing::warn!("ops-timeline prune failed: {e}");
                    }
                }
            }
        })
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    Ok(IndexHandle { tx })
}

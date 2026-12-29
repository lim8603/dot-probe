//! Ops-history event index: the daily timeline's query source. See ADR-056.
//!
//! The operations panel's critical, warning, and info counts and their list must
//! answer "what happened today" over a **calendar day**, a window far larger than
//! the client's 200-event render buffer can hold. So the fleet forks each tick's
//! domain events into a compact, time-indexed `SQLite` table, a *second sink*
//! beside the MCAP recording: the recorder keeps MCAP for rewind replay, this
//! keeps rows for aggregate queries. `wall_ms` is the calendar-day key, and the
//! counts and the paged list both read this one table, so the number a chip shows
//! always matches the list it opens.
//!
//! A normalized multi-row table with a `wall_ms` index, in bundled `SQLite`
//! with WAL, behind the `serve` feature.

/// Default retention in days: the single source the `fleet-serve` binary
/// derives its `OPS_HISTORY_RETENTION_DAYS` fallback from.
pub const RETENTION_DAYS_DEFAULT: u64 = 30;

/// One indexed event: a domain event flattened to just what the ops timeline
/// queries need. Built at the tick loop from a [`FleetEvent`] plus the frame's
/// `wall_time_ms` (the calendar-day key `FleetEvent` itself lacks).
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
    /// Alarm code, for alarm rows: the console words the sentence from it.
    pub code: Option<String>,
    /// Values the alarm sentence is filled with.
    pub params: Option<std::collections::BTreeMap<String, String>>,
    /// Why the order or mission of a row that says one ended did so.
    pub end_reason: Option<String>,
}

/// One `(category, grade)` bucket's count within a window: the summary shape
/// the count chips fold (`Alarm` category; the client maps `grade` to critical,
/// warning, and info).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GradeCount {
    pub category: String,
    /// `None` for events with no severity (most non-alarm lanes).
    pub grade: Option<String>,
    pub count: u64,
}

/// How much work came in and finished in a window: the completion counts by
/// kind plus the orders received (the throughput KPI). Counted from
/// `OrderCompleted`/`MissionCompleted`/`TaskCompleted` and `OrderReceived`
/// rows, distinct from the frame's instant metrics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Throughput {
    pub orders: u64,
    pub missions: u64,
    pub tasks: u64,
    /// Orders the fleet took ownership of in the window; set against `orders`
    /// it tells whether the fleet keeps up with what comes in.
    pub received_orders: u64,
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

/// One wall-clock bucket of a marks read: how many events fell in it, the
/// highest alarm grade among them, and the one event that stands for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkBucket {
    /// 0-based bucket from the window's start.
    pub index: u32,
    /// Events in the bucket, `AlarmCleared` left out.
    pub count: u64,
    /// Highest alarm grade in the bucket; `None` when it holds no graded alarm.
    pub top_grade: Option<String>,
    /// The highest-graded event, the latest of them on a tie.
    pub event: ListedRow,
}

/// Rank of an alarm grade, lowest first; `0` for none or one not known.
#[cfg(feature = "serve")]
const GRADE_RANK_SQL: &str = "CASE grade WHEN 'Caution' THEN 1 WHEN 'Warning' THEN 2 \
     WHEN 'Danger' THEN 3 WHEN 'Emergency' THEN 4 WHEN 'Critical' THEN 5 ELSE 0 END";

#[cfg(feature = "serve")]
mod store {
    use super::{
        GRADE_RANK_SQL, GradeCount, IndexRow, ListPage, ListedRow, MarkBucket, Throughput,
    };
    use rusqlite::{Connection, params};

    /// The ops-event index over a `SQLite` table (ADR-056). Holds one connection;
    /// the writer thread owns a write connection, HTTP handlers open their own
    /// read connections to the same WAL file.
    pub struct TimelineIndex {
        conn: Connection,
    }

    /// How long a connection waits on another's lock before it gives up.
    const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

    impl TimelineIndex {
        /// Open (creating if absent) the index at `path`, in WAL mode, ensuring
        /// the schema exists. WAL lets the HTTP read connections run while the
        /// writer thread inserts.
        ///
        /// # Errors
        /// Returns the `rusqlite` error if the database cannot be opened or the
        /// schema cannot be created.
        pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, rusqlite::Error> {
            Self::from_conn(Connection::open(path)?)
        }

        /// Open an in-memory index (tests only).
        ///
        /// # Errors
        /// Returns the `rusqlite` error if the in-memory database cannot be built.
        #[cfg(test)]
        pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
            Self::from_conn(Connection::open_in_memory()?)
        }

        fn from_conn(conn: Connection) -> Result<Self, rusqlite::Error> {
            // A connection that meets another's lock, as a prune or a checkpoint
            // takes it, waits rather than fail at once; the index syncs at
            // checkpoints, not every commit, as WAL allows without risking its
            // consistency.
            conn.busy_timeout(BUSY_TIMEOUT)?;
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "NORMAL")?;
            conn.execute(
                "CREATE TABLE IF NOT EXISTS ops_events (
                    id       INTEGER PRIMARY KEY,
                    wall_ms  INTEGER NOT NULL,
                    sim_ms   INTEGER NOT NULL,
                    kind     TEXT NOT NULL,
                    category TEXT NOT NULL,
                    grade    TEXT,
                    robot_id TEXT,
                    detail   TEXT,
                    code     TEXT,
                    params   TEXT,
                    end_reason TEXT
                )",
                [],
            )?;
            // An index written before rows had these columns gains them; its old rows
            // keep `detail` alone.
            for column in ["code", "params", "end_reason"] {
                let has = conn
                    .prepare("SELECT 1 FROM pragma_table_info('ops_events') WHERE name = ?1")?
                    .exists([column])?;
                if !has {
                    conn.execute_batch(&format!(
                        "ALTER TABLE ops_events ADD COLUMN {column} TEXT;"
                    ))?;
                }
            }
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
            // One commit for the batch: committed row by row, each row waits on
            // its own write to disk.
            let tx = self.conn.unchecked_transaction()?;
            let mut stmt = tx.prepare_cached(
                "INSERT INTO ops_events
                     (wall_ms, sim_ms, kind, category, grade, robot_id, detail, code, params,
                      end_reason)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            for r in rows {
                let params_json = r
                    .params
                    .as_ref()
                    .and_then(|p| serde_json::to_string(p).ok());
                stmt.execute(params![
                    r.wall_ms,
                    r.sim_ms,
                    r.kind,
                    r.category,
                    r.grade,
                    r.robot_id,
                    r.detail,
                    r.code,
                    params_json,
                    r.end_reason,
                ])?;
            }
            drop(stmt);
            tx.commit()
        }

        /// Counts by `(category, grade)` within `[from_ms, to_ms)`: the summary
        /// the chips fold. `AlarmCleared` rows are left out: a clear closes an
        /// alarm rather than raising one, so it never counts as an alarm.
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
                 WHERE wall_ms >= ?1 AND wall_ms < ?2 AND kind <> 'AlarmCleared'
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

        /// Completion counts (`orders`/`missions`/`tasks`) and orders received
        /// within `[from_ms, to_ms)`: the window's throughput. Counts the three
        /// `*Completed` kinds and `OrderReceived` with one grouped scan of the
        /// `kind` column.
        ///
        /// # Errors
        /// Returns the `rusqlite` error if the query fails.
        pub fn throughput(&self, from_ms: u64, to_ms: u64) -> Result<Throughput, rusqlite::Error> {
            let mut stmt = self.conn.prepare(
                "SELECT kind, COUNT(*) FROM ops_events
                 WHERE wall_ms >= ?1 AND wall_ms < ?2
                   AND kind IN ('OrderCompleted', 'MissionCompleted', 'TaskCompleted',
                                'OrderReceived')
                 GROUP BY kind",
            )?;
            let rows = stmt.query_map(params![from_ms, to_ms], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?.max(0).unsigned_abs(),
                ))
            })?;
            let mut out = Throughput::default();
            for row in rows {
                let (kind, count) = row?;
                match kind.as_str() {
                    "OrderCompleted" => out.orders = count,
                    "MissionCompleted" => out.missions = count,
                    "TaskCompleted" => out.tasks = count,
                    "OrderReceived" => out.received_orders = count,
                    _ => {}
                }
            }
            Ok(out)
        }

        /// A page of events in `[from_ms, to_ms)`, newest first, of at most
        /// `limit` rows. `cursor` (a prior page's `next_cursor`) pages older.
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
                "SELECT id, wall_ms, sim_ms, kind, category, grade, robot_id, detail, code, params,
                        end_reason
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
                        code: row.get(8)?,
                        params: row
                            .get::<_, Option<String>>(9)?
                            .and_then(|raw| serde_json::from_str(&raw).ok()),
                        end_reason: row.get(10)?,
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

        /// Events in `[from_ms, to_ms)` gathered into buckets of `bucket_ms`
        /// wall time from `from_ms`: the marks a rewind track draws, one read
        /// however long the track. Empty buckets are left out; `AlarmCleared`
        /// rows are not counted, as in [`Self::summary`].
        ///
        /// # Errors
        /// Returns the `rusqlite` error if the query fails.
        pub fn marks(
            &self,
            from_ms: u64,
            to_ms: u64,
            bucket_ms: u64,
        ) -> Result<Vec<MarkBucket>, rusqlite::Error> {
            // One aggregate picks each bucket's event: SQLite takes the bare
            // columns from the row holding the single MAX(). The key ranks by
            // grade, then by id, which grows with time.
            const RANK_STEP: i64 = 1_000_000_000_000_000;
            let sql = format!(
                "SELECT (wall_ms - ?1) / ?3 AS bucket, COUNT(*),
                        MAX(({GRADE_RANK_SQL}) * {RANK_STEP} + id),
                        id, wall_ms, sim_ms, kind, category, grade, robot_id, detail, code, params,
                        end_reason
                 FROM ops_events
                 WHERE wall_ms >= ?1 AND wall_ms < ?2 AND kind <> 'AlarmCleared'
                 GROUP BY bucket
                 ORDER BY bucket"
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let mapped = stmt.query_map(params![from_ms, to_ms, bucket_ms.max(1)], |row| {
                let key: i64 = row.get(2)?;
                let grade: Option<String> = row.get(8)?;
                Ok(MarkBucket {
                    index: u32::try_from(row.get::<_, i64>(0)?.max(0)).unwrap_or(u32::MAX),
                    count: row.get::<_, i64>(1)?.max(0).unsigned_abs(),
                    top_grade: if key >= RANK_STEP {
                        grade.clone()
                    } else {
                        None
                    },
                    event: ListedRow {
                        id: row.get(3)?,
                        row: IndexRow {
                            wall_ms: row.get::<_, i64>(4)?.max(0).unsigned_abs(),
                            sim_ms: row.get::<_, i64>(5)?.max(0).unsigned_abs(),
                            kind: row.get(6)?,
                            category: row.get(7)?,
                            grade,
                            robot_id: row.get(9)?,
                            detail: row.get(10)?,
                            code: row.get(11)?,
                            params: row
                                .get::<_, Option<String>>(12)?
                                .and_then(|raw| serde_json::from_str(&raw).ok()),
                            end_reason: row.get(13)?,
                        },
                    },
                })
            })?;
            mapped.collect()
        }

        /// Drop rows older than `cutoff_ms` (wall time): the retention prune.
        /// Returns how many were removed.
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
                code: None,
                params: None,
                end_reason: None,
            }
        }

        /// On a file, as the fleet runs it: readers open the index while the writer
        /// commits its batches, and every row of every batch is there.
        #[test]
        fn readers_share_the_file_with_the_batch_writer() {
            let dir = std::env::temp_dir().join(format!("probe-timeline-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let db = dir.join("ops.sqlite");
            // The writer thread makes the file at the fleet's start, before any reader.
            drop(TimelineIndex::open(&db).unwrap());
            let rows: Vec<IndexRow> = (0..200)
                .map(|i| row(i * 10, "Alarm", Some("Warning")))
                .collect();
            std::thread::scope(|s| {
                s.spawn(|| {
                    let writer = TimelineIndex::open(&db).unwrap();
                    for _ in 0..10 {
                        writer.insert_batch(&rows).unwrap();
                    }
                });
                s.spawn(|| {
                    for _ in 0..20 {
                        TimelineIndex::open(&db)
                            .unwrap()
                            .summary(0, 1_000_000)
                            .unwrap();
                    }
                });
            });
            let total: u64 = TimelineIndex::open(&db)
                .unwrap()
                .summary(0, 1_000_000)
                .unwrap()
                .iter()
                .map(|g| g.count)
                .sum();
            assert_eq!(total, 2_000);
            let _ = std::fs::remove_dir_all(&dir);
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
        fn summary_leaves_alarm_cleared_out_of_the_alarm_counts() {
            let idx = TimelineIndex::open_in_memory().unwrap();
            let cleared = IndexRow {
                kind: "AlarmCleared".into(),
                ..row(2_000, "Alarm", None)
            };
            idx.insert_batch(&[row(1_000, "Alarm", Some("Critical")), cleared])
                .unwrap();
            let s = idx.summary(0, 5_000).unwrap();
            assert!(
                !s.iter().any(|g| g.category == "Alarm" && g.grade.is_none()),
                "a clear closes an alarm, it is not an ungraded one: {s:?}"
            );
            assert_eq!(idx.list(0, 5_000, None, 10).unwrap().rows.len(), 2);
        }

        fn kind_row(wall_ms: u64, kind: &str) -> IndexRow {
            IndexRow {
                wall_ms,
                sim_ms: wall_ms,
                kind: kind.into(),
                category: "Order".into(),
                grade: None,
                robot_id: None,
                detail: None,
                code: None,
                params: None,
                end_reason: None,
            }
        }

        #[test]
        fn throughput_counts_completions_and_receipts_within_window() {
            let idx = TimelineIndex::open_in_memory().unwrap();
            idx.insert_batch(&[
                kind_row(500, "OrderReceived"), // before the window below
                kind_row(1_000, "OrderCompleted"),
                kind_row(2_000, "OrderCompleted"),
                kind_row(2_500, "MissionCompleted"),
                kind_row(3_000, "TaskCompleted"),
                kind_row(3_100, "OrderReceived"),
                kind_row(3_200, "OrderReceived"),
                kind_row(3_300, "OrderRejected"), // neither — ignored
                kind_row(9_999, "OrderCompleted"), // outside the window below
            ])
            .unwrap();
            let tp = idx.throughput(1_000, 5_000).unwrap();
            assert_eq!(tp.orders, 2, "the 9_999 order is outside [1000,5000)");
            assert_eq!(tp.missions, 1);
            assert_eq!(tp.tasks, 1);
            assert_eq!(
                tp.received_orders, 2,
                "the 500 receipt is outside [1000,5000)"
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
        fn an_alarm_row_keeps_its_code_and_values() {
            let idx = TimelineIndex::open_in_memory().unwrap();
            let mut alarm = row(1_000, "Alarm", Some("Warning"));
            alarm.code = Some("off_graph".into());
            alarm.params = Some(
                [("distance".to_owned(), "3.2".to_owned())]
                    .into_iter()
                    .collect(),
            );
            idx.insert_batch(std::slice::from_ref(&alarm)).unwrap();
            assert_eq!(idx.list(0, 10_000, None, 5).unwrap().rows[0].row, alarm);
        }

        /// A row that says an order ended reads back with why, in the list and in the marks.
        #[test]
        fn an_ending_row_keeps_why_it_ended() {
            let idx = TimelineIndex::open_in_memory().unwrap();
            let mut ended = kind_row(1_000, "OrderFailed");
            ended.end_reason = Some("task_failed".into());
            idx.insert_batch(std::slice::from_ref(&ended)).unwrap();
            assert_eq!(idx.list(0, 10_000, None, 5).unwrap().rows[0].row, ended);
            assert_eq!(idx.marks(0, 10_000, 1_000).unwrap()[0].event.row, ended);
        }

        /// An index file written before rows carried a code, or before they carried why work
        /// ended, opens and gains the columns, once. Its old rows read back with what they
        /// have, and new ones beside them keep why.
        #[test]
        fn an_older_index_gains_the_columns() {
            const FIRST: &str = "id INTEGER PRIMARY KEY, wall_ms INTEGER NOT NULL,
                 sim_ms INTEGER NOT NULL, kind TEXT NOT NULL, category TEXT NOT NULL,
                 grade TEXT, robot_id TEXT, detail TEXT";
            for later in ["", ", code TEXT, params TEXT"] {
                let dir = std::env::temp_dir().join(format!(
                    "probe-ops-old-{}-{}",
                    std::process::id(),
                    later.len()
                ));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).unwrap();
                let path = dir.join("ops.sqlite");
                let old = Connection::open(&path).unwrap();
                old.execute_batch(&format!(
                    "CREATE TABLE ops_events ({FIRST}{later});
                     INSERT INTO ops_events (wall_ms, sim_ms, kind, category, detail)
                         VALUES (1000, 1, 'OrderFailed', 'Order', 'old');"
                ))
                .unwrap();
                drop(old);
                let mut ended = kind_row(2_000, "OrderFailed");
                ended.end_reason = Some("task_failed".into());
                let idx = TimelineIndex::open(&path).unwrap();
                idx.insert_batch(std::slice::from_ref(&ended)).unwrap();
                drop(idx);
                let idx = TimelineIndex::open(&path).unwrap();
                let rows = idx.list(0, 10_000, None, 5).unwrap().rows;
                assert_eq!(rows[0].row, ended, "{later}");
                let old = &rows[1].row;
                assert_eq!(old.detail.as_deref(), Some("old"), "{later}");
                assert_eq!((&old.code, &old.end_reason), (&None, &None), "{later}");
                assert_eq!(rows.len(), 2);
                drop(idx);
                let _ = std::fs::remove_dir_all(&dir);
            }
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

#[cfg(feature = "serve")]
pub use store::TimelineIndex;

// ── Writer thread + handle ──────────────────────────────────────────────────
//
// A dedicated OS thread fed by a bounded channel, so the tick loop only ever
// `try_send`s and recording never stalls control. Insert is synchronous SQLite,
// hence its own thread.
//
// Retention: the thread prunes on a **real wall clock**, not the event stream. It
// prunes once at startup and then at most once an hour of real time, woken by a
// `recv_timeout` so a quiet fleet (no events for hours) still drops rows past
// retention. Keying the cutoff off incoming batches would stall pruning whenever
// the fleet went idle and tie the "now" to the newest observed event rather than
// the actual clock.
//
// The ops-history window (30 days by default) is a **separate axis** from the
// MCAP rewind recording's retention (24 h by default): MCAP holds frame-seekable
// replay for scrubbing recent time, this index holds event rows for the daily
// counts and list. They are set together on one settings page but are not one
// value; the index deliberately outlives the MCAP frames so the last 30 days stay
// queryable long after the replay window rolls off.

/// Channel depth between the tick loop and the index thread: about 50 s of
/// ticks at 5 Hz, the same depth as the recorder's.
#[cfg(feature = "serve")]
const INDEX_BUFFER: usize = 256;

/// Prune at most this often (real wall ms) — an hour. Cheap, and bounds how far
/// past retention the table can carry before the next sweep.
#[cfg(feature = "serve")]
const PRUNE_INTERVAL_MS: u64 = 60 * 60 * 1000;

/// How long the writer waits for a batch before waking to re-check the prune
/// clock (idle-safe pruning). Ten minutes: short enough that a quiet fleet
/// prunes close to the hourly interval, long enough to be a negligible wakeup.
#[cfg(feature = "serve")]
const PRUNE_WAKE: std::time::Duration = std::time::Duration::from_mins(10);

/// Handle the tick loop records ops-events through — a bounded, non-blocking
/// send (the loop must never block on the index).
#[cfg(feature = "serve")]
#[derive(Clone)]
pub struct IndexHandle {
    tx: std::sync::mpsc::SyncSender<Vec<IndexRow>>,
    /// How the writer's inserts went: the channel still takes batches while
    /// they fail, so acceptance alone would hide the gap.
    health: std::sync::Arc<crate::serve::WriteHealth>,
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

    /// Whether no insert has failed since the count in `seen` and the last one
    /// went through; moves `seen` on (see [`crate::serve::WriteHealth`]).
    #[must_use]
    pub fn whole_since(&self, seen: &mut u64) -> bool {
        self.health.whole_since(seen)
    }
}

/// Both clocks now: Unix epoch ms (the reading the tick loop stamps frames
/// with) and monotonic ms since `started`.
#[cfg(feature = "serve")]
fn now_since(started: std::time::Instant) -> crate::recorder::Now {
    crate::recorder::Now {
        wall_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
        mono_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    }
}

/// Open the index at `path` and spawn its writer thread; returns a handle for the
/// tick loop. `retention_ms` is a **shared, runtime-mutable** bound on how far
/// back rows are kept: the writer reads it every prune, so the settings page can
/// change retention without a restart ([`crate::retention_config`]). Prunes at
/// startup and hourly thereafter on the real clock.
///
/// # Errors
/// Returns the `rusqlite` error if the database cannot be opened or the writer
/// thread cannot be spawned.
#[cfg(feature = "serve")]
pub fn spawn(
    path: impl AsRef<std::path::Path>,
    retention_ms: std::sync::Arc<std::sync::atomic::AtomicU64>,
) -> Result<IndexHandle, rusqlite::Error> {
    let started = std::time::Instant::now();
    spawn_with(
        path,
        retention_ms,
        PRUNE_WAKE,
        PRUNE_INTERVAL_MS,
        move || now_since(started),
    )
}

/// Testable core of [`spawn`]: the prune wake interval, prune cadence, and both
/// clocks are injected so a test can drive idle/startup pruning without real
/// time. `spawn` supplies the production values. The cadence runs on monotonic
/// time; the cutoff on the wall clock as far as it can be trusted.
///
/// # Errors
/// Returns the `rusqlite` error if the database cannot be opened or the writer
/// thread cannot be spawned.
#[cfg(feature = "serve")]
fn spawn_with<C>(
    path: impl AsRef<std::path::Path>,
    retention_ms: std::sync::Arc<std::sync::atomic::AtomicU64>,
    wake: std::time::Duration,
    prune_interval_ms: u64,
    clock: C,
) -> Result<IndexHandle, rusqlite::Error>
where
    C: Fn() -> crate::recorder::Now + Send + 'static,
{
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{RecvTimeoutError, sync_channel};

    let index = TimelineIndex::open(&path)?;
    let (tx, rx) = sync_channel::<Vec<IndexRow>>(INDEX_BUFFER);
    let health = std::sync::Arc::new(crate::serve::WriteHealth::default());
    let writer_health = std::sync::Arc::clone(&health);
    std::thread::Builder::new()
        .name("ops-timeline-index".into())
        .spawn(move || {
            let prune_to = |at: u64| {
                // Read the live retention each prune: the settings page can
                // change it without a restart.
                let cutoff = at.saturating_sub(retention_ms.load(Ordering::Relaxed));
                if let Err(e) = index.prune(cutoff) {
                    tracing::warn!("ops-timeline prune failed: {e}");
                }
            };
            // Startup sweep: drop anything already past retention before serving
            // a single query (a fleet back after a long downtime must not answer
            // "today" with stale rows).
            let anchor = clock();
            let mut last_prune_ms = anchor.mono_ms;
            prune_to(anchor.wall_ms);
            loop {
                match rx.recv_timeout(wake) {
                    Ok(batch) => {
                        // Keep the thread alive: a failed insert is a gap, not a
                        // reason to stop indexing the rest of the day. Logged on
                        // the change only; the tick raises the alarm from the flag.
                        let failed = index.insert_batch(&batch).err();
                        let was = writer_health.record(failed.is_none());
                        match (failed, was) {
                            (Some(e), false) => {
                                tracing::error!("ops-timeline index insert failed: {e}");
                            }
                            (None, true) => tracing::info!("ops-timeline index inserts again"),
                            _ => {}
                        }
                    }
                    // No batch this window — fall through to the prune check so a
                    // quiet fleet still ages rows out on the real clock.
                    Err(RecvTimeoutError::Timeout) => {}
                    // Every handle dropped: the fleet is shutting down.
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                let now = clock();
                if now.mono_ms.saturating_sub(last_prune_ms) >= prune_interval_ms {
                    last_prune_ms = now.mono_ms;
                    prune_to(crate::recorder::trusted_wall_ms(
                        anchor,
                        now,
                        "ops-timeline",
                    ));
                }
            }
        })
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    Ok(IndexHandle { tx, health })
}

/// Writer-thread tests: startup and idle-safe pruning on an injected clock,
/// and the batch path through the handle. They need the `serve` (writer)
/// surface and a real file so a fresh read connection can observe the
/// writer's WAL commits.
#[cfg(all(test, feature = "serve"))]
mod writer_tests {
    // `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but not the
    // fixtures they call (scratch dirs, poll loops). A panic there is this
    // suite failing.
    #![allow(clippy::expect_used, clippy::unwrap_used)]
    use super::{IndexRow, TimelineIndex, spawn_with};
    use crate::recorder::Now;

    /// A clock whose wall and monotonic readings move together from `ms`.
    fn steady(clock: &Arc<AtomicU64>) -> impl Fn() -> Now + Send + 'static {
        let ck = Arc::clone(clock);
        move || {
            let ms = ck.load(Ordering::Relaxed);
            Now {
                wall_ms: ms,
                mono_ms: ms,
            }
        }
    }

    /// Wraps `clock` to count the readings taken from it.
    ///
    /// The writer anchors on its first reading and prunes at startup before
    /// its second, so a test that moves the clock waits for two readings
    /// first; otherwise the move can land before the anchor and become it.
    fn counted(
        clock: impl Fn() -> Now + Send + 'static,
    ) -> (impl Fn() -> Now + Send + 'static, Arc<AtomicU64>) {
        let reads = Arc::new(AtomicU64::new(0));
        let r = Arc::clone(&reads);
        let read = move || {
            let now = clock();
            r.fetch_add(1, Ordering::Release);
            now
        };
        (read, reads)
    }

    /// Waits until `reads` reaches `n`, failing the test after five seconds.
    fn wait_for_reads(reads: &AtomicU64, n: u64) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while reads.load(Ordering::Acquire) < n {
            assert!(
                Instant::now() < deadline,
                "the writer never read its clock {n} times"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    /// Fresh, empty scratch dir, cleaned at the *start* so a panicked run never
    /// poisons the next.
    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("probe-ops-idx-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn row(wall_ms: u64) -> IndexRow {
        IndexRow {
            wall_ms,
            sim_ms: wall_ms,
            kind: "AlarmRaised".into(),
            category: "Alarm".into(),
            grade: Some("Warning".into()),
            robot_id: Some("R-1".into()),
            detail: Some("d".into()),
            code: None,
            params: None,
            end_reason: None,
        }
    }

    /// Poll a fresh read connection until `want` rows remain (or time out). WAL
    /// lets this read while the writer thread holds its own write connection.
    fn wait_for_count(path: &std::path::Path, want: usize) -> usize {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let n = TimelineIndex::open(path)
                .unwrap()
                .list(0, i64::MAX as u64, None, 1_000)
                .unwrap()
                .rows
                .len();
            if n == want || Instant::now() >= deadline {
                return n;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn startup_prune_drops_stale_rows_before_any_batch() {
        let dir = scratch("startup");
        let path = dir.join("ops.sqlite");
        // Seed an old (stale) and a recent row, then close the connection.
        {
            let idx = TimelineIndex::open(&path).unwrap();
            idx.insert_batch(&[row(1_000), row(50_000)]).unwrap();
        }
        // Clock says "now" = 60_000; retention 20_000 → cutoff 40_000, so the
        // 1_000 row is stale and the 50_000 row survives. No batch is ever sent.
        let clock = Arc::new(AtomicU64::new(60_000));
        let _handle = spawn_with(
            &path,
            Arc::new(AtomicU64::new(20_000)),
            Duration::from_millis(10),
            60 * 60 * 1000,
            steady(&clock),
        )
        .unwrap();
        assert_eq!(
            wait_for_count(&path, 1),
            1,
            "startup sweep drops the stale row with no batch flowing"
        );
        let left = TimelineIndex::open(&path)
            .unwrap()
            .list(0, i64::MAX as u64, None, 10)
            .unwrap();
        assert_eq!(left.rows[0].row.wall_ms, 50_000, "the recent row survives");
    }

    #[test]
    fn idle_prune_fires_on_clock_advance_without_batches() {
        let dir = scratch("idle");
        let path = dir.join("ops.sqlite");
        {
            let idx = TimelineIndex::open(&path).unwrap();
            idx.insert_batch(&[row(10_000), row(80_000)]).unwrap();
        }
        // Start with a clock where nothing is stale (cutoff underflows to 0), so
        // the startup sweep keeps both rows — proving the later drop is the idle
        // periodic prune, not startup. prune_interval 0 → every wake re-checks.
        let clock = Arc::new(AtomicU64::new(10_000));
        let (read, reads) = counted(steady(&clock));
        let _handle = spawn_with(
            &path,
            Arc::new(AtomicU64::new(50_000)),
            Duration::from_millis(10),
            0,
            read,
        )
        .unwrap();
        wait_for_reads(&reads, 2);
        assert_eq!(
            wait_for_count(&path, 2),
            2,
            "startup keeps both (none stale)"
        );
        // Advance the clock past retention for the older row (no batch sent):
        // now 70_000, cutoff 20_000 → the 10_000 row ages out, 80_000 stays.
        clock.store(70_000, Ordering::Relaxed);
        assert_eq!(
            wait_for_count(&path, 1),
            1,
            "an idle fleet still ages rows out when the wall clock advances"
        );
    }

    /// The wall clock stepping a day forward, with no time passing, does not
    /// age out a day of history.
    #[test]
    fn a_wall_clock_stepped_forward_does_not_prune_the_history() {
        let dir = scratch("stepforward");
        let path = dir.join("ops.sqlite");
        {
            let idx = TimelineIndex::open(&path).unwrap();
            idx.insert_batch(&[row(10_000), row(80_000)]).unwrap();
        }
        let wall = Arc::new(AtomicU64::new(100_000));
        let w = Arc::clone(&wall);
        let (read, reads) = counted(move || Now {
            wall_ms: w.load(Ordering::Relaxed),
            mono_ms: 100_000,
        });
        let _handle = spawn_with(
            &path,
            Arc::new(AtomicU64::new(3_600_000)),
            Duration::from_millis(10),
            0,
            read,
        )
        .unwrap();
        wait_for_reads(&reads, 2);
        assert_eq!(wait_for_count(&path, 2), 2);
        wall.store(100_000 + 86_400_000, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            wait_for_count(&path, 2),
            2,
            "a day's step of the wall clock is not a day of age"
        );
    }

    #[test]
    fn records_batches_through_handle() {
        let dir = scratch("record");
        let path = dir.join("ops.sqlite");
        let clock = Arc::new(AtomicU64::new(1_000));
        let handle = spawn_with(
            &path,
            Arc::new(AtomicU64::new(u64::MAX)), // never prune
            Duration::from_millis(10),
            60 * 60 * 1000,
            steady(&clock),
        )
        .unwrap();
        assert!(handle.try_record(vec![row(1_000), row(2_000)]));
        assert_eq!(wait_for_count(&path, 2), 2, "the batch lands in the index");
    }
}

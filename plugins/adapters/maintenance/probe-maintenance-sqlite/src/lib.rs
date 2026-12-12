//! `SQLite` [`MaintenanceStore`] driver
//! (ADR-006 §7).
//!
//! The robot-local store of what the robot counts over its life. It holds:
//!
//! - one row per device of the cumulative counters a device reports itself
//!   ([`MaintenanceRecord`]), kept for the fleet to pull or for off-line export;
//! - the robot's **lifetime counters** ([`MaintenanceStore::load_counters`],
//!   [`MaintenanceStore::commit_counters`]): its own, and each part's under the
//!   part's name and serial. A replaced part keeps the row it counted on and a new
//!   part starts from zero ([`SqliteStore::replace_part`]);
//! - the **report chain**: every report the robot sends, and every replacement or
//!   baseline, as a row naming the hash of the one before it
//!   ([`SqliteStore::append_chain`]). Rows are never deleted: a reader that missed
//!   some asks for them later ([`SqliteStore::chain_after`]). Each row also
//!   carries its chain's identity, picked before the store's first row
//!   ([`SqliteStore::chain_id`]) and named by the asker of a restore;
//! - a record of each **charge** ([`MaintenanceStore::save_charge`]), the newest
//!   ones up to the number the robot keeps;
//! - the host boot the computer's time-on base belongs to ([`PcBoot`]), written in
//!   the same transaction as the base. See ADR-091.
//!
//! The file lives outside the install root, so a new version, a rollback and a
//! reinstall all read the same values. It carries its schema version and the
//! lowest version able to read it; a version below that refuses the file and
//! leaves it untouched, and an older version that can read it never lowers either.
//!
//! Writes go through the write-ahead log with `synchronous = FULL`: a commit is on
//! disk when it returns, which a report relies on. Counters are committed in
//! batches about a minute apart, so that costs one sync a minute.
//!
//! `rusqlite` is synchronous; the async methods run their blocking work on
//! [`tokio::task::spawn_blocking`], guarding the shared [`rusqlite::Connection`]
//! with a mutex.

use std::sync::{Arc, Mutex};

use probe_recording::{
    ChainCommand, ChainHead, ChargeEnd, ChargeRecord, CounterSnapshot, CounterValue,
    MaintenanceError, MaintenanceRecord, MaintenanceStore, PartCounters, PartKey, PcBoot,
    RestoredFrom, StoredCounters,
};
pub use probe_recording::{ChainLink, ChainRow};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};

/// The schema this build writes: 2 added the charge records, 3 the boot the
/// time-on base belongs to, 4 the request ids of the commands that wrote chain rows,
/// 5 the shape of each such command, 6 the rows of a fresh chain a restore set aside,
/// 7 the identity of the chain each row belongs to, 8 the identity picked before the
/// first row of a chain.
const SCHEMA_VERSION: i64 = 8;

/// The lowest version able to read what this build writes. Raised only by a change
/// an older reader would misread; an added table or column leaves it.
const MIN_READER: i64 = 1;

/// Chain row kind: a report of the counters.
pub const KIND_REPORT: &str = "report";
/// Chain row kind: a part was replaced.
pub const KIND_PART_REPLACED: &str = "part_replaced";
/// Chain row kind: the values at this moment became the baseline.
pub const KIND_BASELINE: &str = "baseline";
/// Chain row kind: the robot's copy from elsewhere was added to what the store held.
pub const KIND_RESTORED: &str = "restored";

const META: &str = "CREATE TABLE IF NOT EXISTS meta (
    key   TEXT    PRIMARY KEY,
    value INTEGER NOT NULL
);";

/// `part_id` NULL in `baseline_value` is the robot's own counter.
const SCHEMA: &str = "\
CREATE TABLE IF NOT EXISTS device_maintenance (
    device_id   TEXT    PRIMARY KEY,
    total_hours REAL    NOT NULL,
    cycle_count INTEGER NOT NULL,
    error_count INTEGER NOT NULL,
    updated_ms  INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS robot_counter (
    item       TEXT    PRIMARY KEY,
    value      REAL    NOT NULL,
    unit       TEXT    NOT NULL,
    source     TEXT    NOT NULL,
    updated_ms INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS chain (
    seq       INTEGER PRIMARY KEY,
    kind      TEXT    NOT NULL,
    prev_hash BLOB    NOT NULL,
    hash      BLOB    NOT NULL,
    body      BLOB    NOT NULL,
    at_ms     INTEGER NOT NULL,
    chain_id  BLOB
);
CREATE TABLE IF NOT EXISTS part (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    name         TEXT    NOT NULL,
    serial       TEXT,
    installed_ms INTEGER NOT NULL,
    retired_ms   INTEGER,
    retired_seq  INTEGER REFERENCES chain(seq)
);
CREATE UNIQUE INDEX IF NOT EXISTS part_current ON part(name) WHERE retired_ms IS NULL;
CREATE TABLE IF NOT EXISTS part_counter (
    part_id    INTEGER NOT NULL REFERENCES part(id),
    item       TEXT    NOT NULL,
    value      REAL    NOT NULL,
    unit       TEXT    NOT NULL,
    source     TEXT    NOT NULL,
    updated_ms INTEGER NOT NULL,
    PRIMARY KEY (part_id, item)
);
CREATE TABLE IF NOT EXISTS baseline_value (
    seq     INTEGER NOT NULL REFERENCES chain(seq),
    part_id INTEGER REFERENCES part(id),
    item    TEXT    NOT NULL,
    value   REAL    NOT NULL
);
CREATE INDEX IF NOT EXISTS baseline_value_seq ON baseline_value(seq);
CREATE TABLE IF NOT EXISTS charge (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    started_ms      INTEGER NOT NULL,
    ended_ms        INTEGER NOT NULL,
    flow_s          REAL    NOT NULL,
    span_s          REAL    NOT NULL,
    charge_ah       REAL    NOT NULL,
    start_soc       REAL    NOT NULL,
    end_soc         REAL    NOT NULL,
    max_cell_temp_c REAL,
    ended           TEXT    NOT NULL
);
CREATE TABLE IF NOT EXISTS pc_boot (
    id     INTEGER PRIMARY KEY CHECK (id = 1),
    boot   TEXT,
    base_s REAL    NOT NULL
);
CREATE TABLE IF NOT EXISTS command (
    request_id TEXT    PRIMARY KEY,
    first_seq  INTEGER NOT NULL REFERENCES chain(seq),
    seq        INTEGER NOT NULL REFERENCES chain(seq),
    shape      TEXT
);
CREATE TABLE IF NOT EXISTS chain_before_restore (
    seq          INTEGER NOT NULL,
    kind         TEXT    NOT NULL,
    prev_hash    BLOB    NOT NULL,
    hash         BLOB    NOT NULL,
    body         BLOB    NOT NULL,
    at_ms        INTEGER NOT NULL,
    restored_seq INTEGER NOT NULL,
    chain_id     BLOB
);
CREATE TABLE IF NOT EXISTS chain_start (
    id       INTEGER PRIMARY KEY CHECK (id = 1),
    chain_id BLOB    NOT NULL
);";

/// A [`MaintenanceStore`] backed by an embedded `SQLite` database.
#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
}

impl std::fmt::Debug for SqliteStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteStore").finish_non_exhaustive()
    }
}

impl SqliteStore {
    /// Open (creating if absent) a maintenance database at `path` and
    /// ensure the schema exists.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] if the database cannot be opened,
    /// was written by a schema this build cannot read, or the schema cannot be
    /// created. A refused file is left as it was.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, MaintenanceError> {
        let conn = Connection::open(path).map_err(store_err)?;
        Self::from_conn(conn)
    }

    /// Open an in-memory database (for tests / simulation).
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] if the schema cannot be created.
    pub fn open_in_memory() -> Result<Self, MaintenanceError> {
        let conn = Connection::open_in_memory().map_err(store_err)?;
        Self::from_conn(conn)
    }

    fn from_conn(mut conn: Connection) -> Result<Self, MaintenanceError> {
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(store_err)?;
        // An in-memory database answers `memory`: it has no log to write ahead.
        let _mode: String = conn
            .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
            .map_err(store_err)?;
        conn.pragma_update(None, "synchronous", "FULL")
            .map_err(store_err)?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(store_err)?;
        let tx = conn.transaction().map_err(store_err)?;
        tx.execute_batch(META).map_err(store_err)?;
        let stored = |key: &str| -> Result<i64, MaintenanceError> {
            tx.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
                .optional()
                .map_err(store_err)
                .map(Option::unwrap_or_default)
        };
        let (version, min_reader) = (stored("schema_version")?, stored("min_reader")?);
        if min_reader > SCHEMA_VERSION {
            return Err(MaintenanceError::Store(format!(
                "the store was written by schema {version}, which needs schema {min_reader} \
                 or later to read; this build reads schema {SCHEMA_VERSION}"
            )));
        }
        tx.execute_batch(SCHEMA).map_err(store_err)?;
        add_command_shape(&tx)?;
        add_chain_id(&tx)?;
        for (key, value) in [
            ("schema_version", version.max(SCHEMA_VERSION)),
            ("min_reader", min_reader.max(MIN_READER)),
        ] {
            tx.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(store_err)?;
        }
        tx.commit().map_err(store_err)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Read the stored record for `device_id`, if any. Synchronous —
    /// intended for inspection / tests.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] on a query failure.
    pub fn get(&self, device_id: &str) -> Result<Option<MaintenanceRecord>, MaintenanceError> {
        let guard = self.conn.lock().map_err(|_| poisoned())?;
        let mut stmt = guard
            .prepare(
                "SELECT total_hours, cycle_count, error_count, updated_ms \
                 FROM device_maintenance WHERE device_id = ?1",
            )
            .map_err(store_err)?;
        stmt.query_row(params![device_id], |row| {
            Ok(MaintenanceRecord::new(
                device_id,
                row.get::<_, f64>(0)?,
                u64_from_i64(row.get::<_, i64>(1)?),
                u64_from_i64(row.get::<_, i64>(2)?),
                u64_from_i64(row.get::<_, i64>(3)?),
            ))
        })
        .optional()
        .map_err(store_err)
    }

    /// Count of stored devices. Synchronous — for inspection / tests.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] on a query failure.
    pub fn count(&self) -> Result<usize, MaintenanceError> {
        let guard = self.conn.lock().map_err(|_| poisoned())?;
        let n: i64 = guard
            .query_row("SELECT COUNT(*) FROM device_maintenance", [], |r| r.get(0))
            .map_err(store_err)?;
        Ok(usize::try_from(n).unwrap_or(0))
    }

    /// Appends a row of `kind` to the report chain at `at_ms`, its body built by
    /// `body` from the link it takes, and returns the new head.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] if the row cannot be committed.
    pub async fn append_chain(
        &self,
        kind: &str,
        at_ms: u64,
        body: impl FnOnce(ChainLink) -> Vec<u8> + Send + 'static,
    ) -> Result<ChainHead, MaintenanceError> {
        let kind = kind.to_owned();
        self.blocking(move |tx| append(tx, &kind, at_ms, body))
            .await
    }

    /// Replaces the current part named `name` with a new one, `serial` if known, as
    /// `command`: the old part keeps what it counted, the new one starts from zero,
    /// and the replacement is a chain row built by `body`, kept under the command's
    /// request id. Returns the row.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] if nothing could be committed, a command
    /// of the same request id carried out before among the causes; then the old part
    /// is still current.
    pub async fn replace_part(
        &self,
        name: &str,
        serial: Option<String>,
        command: &ChainCommand,
        body: impl FnOnce(ChainLink) -> Vec<u8> + Send + 'static,
    ) -> Result<ChainRow, MaintenanceError> {
        let name = name.to_owned();
        let command = command.clone();
        self.blocking(move |tx| {
            let row = append_row(tx, KIND_PART_REPLACED, command.at_ms, body)?;
            keep_command(tx, &command, row.seq)?;
            tx.execute(
                "UPDATE part SET retired_ms = ?1, retired_seq = ?2 \
                 WHERE name = ?3 AND retired_ms IS NULL",
                params![i64_from_u64(command.at_ms), i64_from_u64(row.seq), name],
            )
            .map_err(store_err)?;
            tx.execute(
                "INSERT INTO part (name, serial, installed_ms) VALUES (?1, ?2, ?3)",
                params![name, serial, i64_from_u64(command.at_ms)],
            )
            .map_err(store_err)?;
            Ok(row)
        })
        .await
    }

    /// Makes the values at this moment the baseline as `command`: they are copied
    /// under a chain row built by `body`, kept under the command's request id, and
    /// nothing is cleared, so a reader shows the values since the baseline and the
    /// whole remains. Returns the row.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] if nothing could be committed, a command
    /// of the same request id carried out before among the causes.
    pub async fn set_baseline(
        &self,
        command: &ChainCommand,
        body: impl FnOnce(ChainLink) -> Vec<u8> + Send + 'static,
    ) -> Result<ChainRow, MaintenanceError> {
        let command = command.clone();
        self.blocking(move |tx| {
            let row = append_row(tx, KIND_BASELINE, command.at_ms, body)?;
            keep_command(tx, &command, row.seq)?;
            let seq = i64_from_u64(row.seq);
            tx.execute(
                "INSERT INTO baseline_value (seq, part_id, item, value) \
                 SELECT ?1, NULL, item, value FROM robot_counter",
                [seq],
            )
            .map_err(store_err)?;
            tx.execute(
                "INSERT INTO baseline_value (seq, part_id, item, value) \
                 SELECT ?1, c.part_id, c.item, c.value FROM part_counter c \
                 JOIN part p ON p.id = c.part_id WHERE p.retired_ms IS NULL",
                [seq],
            )
            .map_err(store_err)?;
            Ok(row)
        })
        .await
    }

    /// The rows the command `request_id` made, oldest first; empty when none of that
    /// id was carried out.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] on a query failure.
    pub async fn command_rows(&self, request_id: &str) -> Result<Vec<ChainRow>, MaintenanceError> {
        let request_id = request_id.to_owned();
        self.blocking(move |tx| {
            let span: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT first_seq, seq FROM command WHERE request_id = ?1",
                    [&request_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(store_err)?;
            let Some((first, last)) = span else {
                return Ok(Vec::new());
            };
            let mut stmt = tx
                .prepare(
                    "SELECT seq, kind, prev_hash, hash, body, at_ms FROM chain \
                     WHERE seq BETWEEN ?1 AND ?2 ORDER BY seq",
                )
                .map_err(store_err)?;
            let rows = stmt
                .query_map([first, last], chain_row)
                .map_err(store_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(store_err)
        })
        .await
    }

    /// Restores the robot's copy from elsewhere as `command`, in one transaction:
    /// refused unless this store is a fresh start, then `counters` (the copy added
    /// to what the store holds, so never below it) are committed, the rows of the
    /// store's own chain are set aside in `chain_before_restore`, not dropped, and
    /// a `restored` row built by `body` goes on from `from`. Returns the row.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Refused`] when the store is no fresh start or
    /// `from` is of its own chain, [`MaintenanceError::Store`] if nothing could be
    /// committed. Nothing is written then.
    pub async fn restore_counters(
        &self,
        from: &RestoredFrom,
        counters: &CounterSnapshot,
        command: &ChainCommand,
        body: impl FnOnce(ChainLink) -> Vec<u8> + Send + 'static,
    ) -> Result<ChainRow, MaintenanceError> {
        let (from, counters, command) = (from.clone(), counters.clone(), command.clone());
        self.blocking(move |tx| {
            if let Some(why) = restore_refusal(tx, &from)? {
                return Err(MaintenanceError::Refused(why));
            }
            commit(tx, &counters)?;
            let link = ChainLink {
                seq: from.seq + 1,
                prev_hash: from.hash,
                chain_id: from
                    .continue_chain_id
                    .or(from.chain_id)
                    .unwrap_or_else(new_chain_id),
            };
            tx.execute(
                "INSERT INTO chain_before_restore \
                   (seq, kind, prev_hash, hash, body, at_ms, restored_seq, chain_id) \
                 SELECT seq, kind, prev_hash, hash, body, at_ms, ?1, chain_id FROM chain",
                [i64_from_u64(link.seq)],
            )
            .map_err(store_err)?;
            tx.execute("DELETE FROM chain", []).map_err(store_err)?;
            // The restored row carries the chain's identity from now on.
            tx.execute("DELETE FROM chain_start", [])
                .map_err(store_err)?;
            let row = insert_row(tx, KIND_RESTORED, command.at_ms, link, body)?;
            keep_command(tx, &command, row.seq)?;
            Ok(row)
        })
        .await
    }

    /// The shape the command `request_id` was kept with; `None` when none of that
    /// id was carried out, or it was kept without one.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] on a query failure.
    pub async fn command_shape(
        &self,
        request_id: &str,
    ) -> Result<Option<String>, MaintenanceError> {
        let request_id = request_id.to_owned();
        self.blocking(move |tx| {
            tx.query_row(
                "SELECT shape FROM command WHERE request_id = ?1",
                [&request_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .map(Option::flatten)
            .map_err(store_err)
        })
        .await
    }

    /// The identity of the chain the store's next row goes on: that of its newest
    /// row carrying one, else the one picked before its first row, picked and kept
    /// now when there is none. See [`MaintenanceStore::chain_id`].
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] on a query failure.
    pub async fn chain_id(&self) -> Result<[u8; 16], MaintenanceError> {
        self.blocking(live_chain_id).await
    }

    /// The chain rows after `seq`, oldest first, at most `limit` of them.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] on a query failure.
    pub async fn chain_after(
        &self,
        seq: u64,
        limit: usize,
    ) -> Result<Vec<ChainRow>, MaintenanceError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.blocking(move |tx| {
            let mut stmt = tx
                .prepare(
                    "SELECT seq, kind, prev_hash, hash, body, at_ms FROM chain \
                     WHERE seq > ?1 ORDER BY seq LIMIT ?2",
                )
                .map_err(store_err)?;
            let rows = stmt
                .query_map([i64_from_u64(seq), limit], chain_row)
                .map_err(store_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(store_err)
        })
        .await
    }

    /// Runs `work` in one transaction off the async threads; commits when it returns
    /// `Ok`, rolls back otherwise.
    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, MaintenanceError> + Send + 'static,
    ) -> Result<T, MaintenanceError> {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = conn.lock().map_err(|_| poisoned())?;
            let tx = guard.transaction().map_err(store_err)?;
            let out = work(&tx)?;
            tx.commit().map_err(store_err)?;
            Ok(out)
        })
        .await
        .map_err(|e| MaintenanceError::Store(format!("spawn_blocking join failed: {e}")))?
    }
}

/// A chain row as `SELECT seq, kind, prev_hash, hash, body, at_ms` reads it.
fn chain_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChainRow> {
    Ok(ChainRow {
        seq: u64_from_i64(r.get(0)?),
        kind: r.get(1)?,
        prev_hash: hash_from(&r.get::<_, Vec<u8>>(2)?),
        hash: hash_from(&r.get::<_, Vec<u8>>(3)?),
        body: r.get(4)?,
        at_ms: u64_from_i64(r.get(5)?),
    })
}

/// Appends a chain row of `kind` inside `tx` and returns it as stored.
fn append_row(
    tx: &Transaction<'_>,
    kind: &str,
    at_ms: u64,
    body: impl FnOnce(ChainLink) -> Vec<u8>,
) -> Result<ChainRow, MaintenanceError> {
    let mut built = None;
    let head = append(tx, kind, at_ms, |link| {
        let bytes = body(link);
        built = Some((link, bytes.clone()));
        bytes
    })?;
    let (link, body) =
        built.ok_or_else(|| MaintenanceError::Store("the row's body was not built".into()))?;
    Ok(ChainRow {
        seq: head.seq,
        kind: kind.to_owned(),
        prev_hash: link.prev_hash,
        hash: head.hash,
        body,
        at_ms,
    })
}

/// Why a copy taken from `from` cannot be restored into the store `tx` holds,
/// `None` when it can: the store's chain must be only its own fresh start, its
/// reports, never restored and holding no row a command wrote (those rows are
/// named by other tables and cannot be set aside), and `from` must not be of the
/// store's own chain, which would count it twice: neither its row nor its chain's
/// row 1 may be the store's, and without that row 1 a disk cloned from the
/// copy's chain before the copy's row cannot be told from a fresh start. The
/// copy's chain identity tells it first, when known: a store holding a row of
/// that chain is a copy of it, and a store whose own row 1 carries another began
/// its own, row 1 hash or not. A store that has reported its
/// own counts is still a fresh start: a new controller reports seconds after it
/// starts, and its counts are added to the copy, not lost. See ADR-091.
fn restore_refusal(
    tx: &Transaction<'_>,
    from: &RestoredFrom,
) -> Result<Option<String>, MaintenanceError> {
    let restored_before: bool = tx
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM chain_before_restore)",
            [],
            |r| r.get(0),
        )
        .map_err(store_err)?;
    if restored_before {
        return Ok(Some("this store took a copy before".into()));
    }
    let other: Option<String> = tx
        .query_row(
            "SELECT kind FROM chain WHERE kind <> ?1 ORDER BY seq LIMIT 1",
            [KIND_REPORT],
            |r| r.get(0),
        )
        .optional()
        .map_err(store_err)?;
    if let Some(kind) = other {
        return Ok(Some(format!(
            "this store's chain holds a {kind} row: a copy is added only to a fresh start"
        )));
    }
    let own: bool = tx
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM chain WHERE hash = ?1)",
            [from.hash.as_slice()],
            |r| r.get(0),
        )
        .map_err(store_err)?;
    if own {
        return Ok(Some(format!(
            "the copy's row {} is a row of this store's own chain",
            from.seq
        )));
    }
    if let Some(id) = from.chain_id {
        let held: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM chain WHERE chain_id = ?1)",
                [id.as_slice()],
                |r| r.get(0),
            )
            .map_err(store_err)?;
        if held {
            return Ok(Some(
                "the copy is of the chain this store holds: a copy of that chain, \
                 not a fresh start"
                    .into(),
            ));
        }
        // A row 1 carrying an identity began this store's own chain after stores
        // knew identities, so another identity is another chain. A chain begun
        // before had its identity picked later, as a disk cloned from it did too.
        let first_id: Option<Option<Vec<u8>>> = tx
            .query_row("SELECT chain_id FROM chain WHERE seq = 1", [], |r| r.get(0))
            .optional()
            .map_err(store_err)?;
        if first_id.flatten().is_some() {
            return Ok(None);
        }
    }
    let Some(first_hash) = from.first_hash else {
        return Ok(Some(
            "the copy names no row 1 of its chain: whether this store began as that chain \
             did cannot be told"
                .into(),
        ));
    };
    let first: Option<Vec<u8>> = tx
        .query_row("SELECT hash FROM chain WHERE seq = 1", [], |r| r.get(0))
        .optional()
        .map_err(store_err)?;
    if first.as_deref() == Some(first_hash.as_slice()) {
        return Ok(Some(
            "this store's chain began as the copy's did: it is a copy of that chain, \
             not a fresh start"
                .into(),
        ));
    }
    Ok(None)
}

/// Inserts a chain row of `kind` at `link` inside `tx`, its body built by `body`,
/// and returns it as stored.
fn insert_row(
    tx: &Transaction<'_>,
    kind: &str,
    at_ms: u64,
    link: ChainLink,
    body: impl FnOnce(ChainLink) -> Vec<u8>,
) -> Result<ChainRow, MaintenanceError> {
    let body = body(link);
    let hash: [u8; 32] = Sha256::digest(&body).into();
    tx.execute(
        "INSERT INTO chain (seq, kind, prev_hash, hash, body, at_ms, chain_id) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            i64_from_u64(link.seq),
            kind,
            link.prev_hash.as_slice(),
            hash.as_slice(),
            body,
            i64_from_u64(at_ms),
            link.chain_id.as_slice(),
        ],
    )
    .map_err(store_err)?;
    Ok(ChainRow {
        seq: link.seq,
        kind: kind.to_owned(),
        prev_hash: link.prev_hash,
        hash,
        body,
        at_ms,
    })
}

/// Gives a `command` table made by schema 4 the `shape` column schema 5 added: a
/// table that exists already is not made again. Commands kept before it have no
/// shape.
fn add_command_shape(tx: &Transaction<'_>) -> Result<(), MaintenanceError> {
    let has_shape: bool = tx
        .query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('command') WHERE name = 'shape'",
            [],
            |r| r.get(0),
        )
        .map_err(store_err)?;
    if !has_shape {
        tx.execute_batch("ALTER TABLE command ADD COLUMN shape TEXT")
            .map_err(store_err)?;
    }
    Ok(())
}

/// Gives the chain tables made before schema 7 the `chain_id` column: rows kept
/// before it carry no identity, and their bodies are never written again, so their
/// hashes still hold.
fn add_chain_id(tx: &Transaction<'_>) -> Result<(), MaintenanceError> {
    for table in ["chain", "chain_before_restore"] {
        let has: bool = tx
            .query_row(
                &format!(
                    "SELECT COUNT(*) > 0 FROM pragma_table_info('{table}') WHERE name = 'chain_id'"
                ),
                [],
                |r| r.get(0),
            )
            .map_err(store_err)?;
        if !has {
            tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN chain_id BLOB"))
                .map_err(store_err)?;
        }
    }
    Ok(())
}

/// The identity of the chain the next row goes on: that of the newest row that
/// carries one. None does in a fresh store, in a store whose rows were all kept
/// before identities, and after a restore an older build carried out; the one
/// kept in `chain_start` is taken then, picked and kept here when there is none,
/// so the store names the same identity before its next row as the row records.
/// A restore moves the rows of the chain before it aside, so they are never read
/// here.
fn live_chain_id(tx: &Transaction<'_>) -> Result<[u8; 16], MaintenanceError> {
    let as_id = |id: Vec<u8>| <[u8; 16]>::try_from(id.as_slice()).ok();
    let newest: Option<Vec<u8>> = tx
        .query_row(
            "SELECT chain_id FROM chain WHERE chain_id IS NOT NULL ORDER BY seq DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(store_err)?;
    if let Some(id) = newest.and_then(as_id) {
        return Ok(id);
    }
    let kept: Option<Vec<u8>> = tx
        .query_row("SELECT chain_id FROM chain_start WHERE id = 1", [], |r| {
            r.get(0)
        })
        .optional()
        .map_err(store_err)?;
    if let Some(id) = kept.and_then(as_id) {
        return Ok(id);
    }
    let id = new_chain_id();
    tx.execute(
        "INSERT INTO chain_start (id, chain_id) VALUES (1, ?1) \
         ON CONFLICT(id) DO UPDATE SET chain_id = excluded.chain_id",
        [id.as_slice()],
    )
    .map_err(store_err)?;
    Ok(id)
}

fn new_chain_id() -> [u8; 16] {
    *uuid::Uuid::new_v4().as_bytes()
}

/// Keeps `command`'s request id with the rows it made, up to `seq`, inside `tx`.
/// Fails on an id kept already, which rolls the command's row back with it.
fn keep_command(
    tx: &Transaction<'_>,
    command: &ChainCommand,
    seq: u64,
) -> Result<(), MaintenanceError> {
    tx.execute(
        "INSERT INTO command (request_id, first_seq, seq, shape) VALUES (?1, ?2, ?3, ?4)",
        params![
            command.request_id,
            i64_from_u64(command.since.unwrap_or(seq)),
            i64_from_u64(seq),
            command.shape
        ],
    )
    .map_err(store_err)?;
    Ok(())
}

/// Appends a chain row inside `tx`.
fn append(
    tx: &Transaction<'_>,
    kind: &str,
    at_ms: u64,
    body: impl FnOnce(ChainLink) -> Vec<u8>,
) -> Result<ChainHead, MaintenanceError> {
    let head = chain_head(tx)?;
    let link = ChainLink {
        seq: head.map_or(1, |h| h.seq + 1),
        prev_hash: head.map_or([0; 32], |h| h.hash),
        chain_id: live_chain_id(tx)?,
    };
    let body = body(link);
    let hash: [u8; 32] = Sha256::digest(&body).into();
    tx.execute(
        "INSERT INTO chain (seq, kind, prev_hash, hash, body, at_ms, chain_id) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            i64_from_u64(link.seq),
            kind,
            link.prev_hash.as_slice(),
            hash.as_slice(),
            body,
            i64_from_u64(at_ms),
            link.chain_id.as_slice(),
        ],
    )
    .map_err(store_err)?;
    Ok(ChainHead {
        seq: link.seq,
        hash,
    })
}

fn chain_head(conn: &Connection) -> Result<Option<ChainHead>, MaintenanceError> {
    conn.query_row(
        "SELECT seq, hash FROM chain ORDER BY seq DESC LIMIT 1",
        [],
        |r| {
            Ok(ChainHead {
                seq: u64_from_i64(r.get(0)?),
                hash: hash_from(&r.get::<_, Vec<u8>>(1)?),
            })
        },
    )
    .optional()
    .map_err(store_err)
}

fn counter_values(
    conn: &Connection,
    sql: &str,
    key: Option<i64>,
) -> Result<Vec<CounterValue>, MaintenanceError> {
    let mut stmt = conn.prepare(sql).map_err(store_err)?;
    let map = |r: &rusqlite::Row<'_>| {
        Ok(CounterValue::new(
            r.get::<_, String>(0)?,
            r.get::<_, f64>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    };
    let rows = match key {
        Some(key) => stmt.query_map([key], map),
        None => stmt.query_map([], map),
    }
    .map_err(store_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(store_err)
}

fn load(conn: &Connection) -> Result<StoredCounters, MaintenanceError> {
    let robot = counter_values(
        conn,
        "SELECT item, value, unit, source FROM robot_counter ORDER BY item",
        None,
    )?;
    let mut stmt = conn
        .prepare("SELECT id, name, serial FROM part WHERE retired_ms IS NULL ORDER BY name")
        .map_err(store_err)?;
    let current = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })
        .map_err(store_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(store_err)?;
    let mut parts = Vec::with_capacity(current.len());
    for (id, name, serial) in current {
        let values = counter_values(
            conn,
            "SELECT item, value, unit, source FROM part_counter WHERE part_id = ?1 ORDER BY item",
            Some(id),
        )?;
        parts.push(PartCounters::new(PartKey::new(name, serial), values));
    }
    let pc_boot = conn
        .query_row("SELECT boot, base_s FROM pc_boot WHERE id = 1", [], |r| {
            Ok(PcBoot::new(r.get(0)?, r.get(1)?))
        })
        .optional()
        .map_err(store_err)?;
    let mut counters = CounterSnapshot::new(robot, parts, 0);
    counters.pc_boot = pc_boot;
    Ok(StoredCounters::new(counters, chain_head(conn)?))
}

/// The id of the current part `key` names, adding it when none is current. `None`
/// when the current part reports another serial: a replacement must be recorded
/// before its counts can go anywhere.
fn current_part(
    tx: &Transaction<'_>,
    key: &PartKey,
    at_ms: i64,
) -> Result<Option<i64>, MaintenanceError> {
    let found: Option<(i64, Option<String>)> = tx
        .query_row(
            "SELECT id, serial FROM part WHERE name = ?1 AND retired_ms IS NULL",
            [&key.name],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(store_err)?;
    match (found, &key.serial) {
        (Some((_, Some(held))), Some(seen)) if held != *seen => Ok(None),
        (Some((id, None)), Some(seen)) => {
            tx.execute(
                "UPDATE part SET serial = ?1 WHERE id = ?2",
                params![seen, id],
            )
            .map_err(store_err)?;
            Ok(Some(id))
        }
        (Some((id, _)), _) => Ok(Some(id)),
        (None, serial) => {
            tx.execute(
                "INSERT INTO part (name, serial, installed_ms) VALUES (?1, ?2, ?3)",
                params![key.name, serial, at_ms],
            )
            .map_err(store_err)?;
            Ok(Some(tx.last_insert_rowid()))
        }
    }
}

fn commit(tx: &Transaction<'_>, snapshot: &CounterSnapshot) -> Result<(), MaintenanceError> {
    let at = i64_from_u64(snapshot.taken_ms);
    for v in &snapshot.robot {
        tx.execute(
            "INSERT INTO robot_counter (item, value, unit, source, updated_ms) \
             VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT(item) DO UPDATE SET value = max(value, excluded.value), \
               unit = excluded.unit, source = excluded.source, updated_ms = excluded.updated_ms",
            params![v.item, v.value, v.unit, v.source, at],
        )
        .map_err(store_err)?;
    }
    for part in &snapshot.parts {
        let Some(id) = current_part(tx, &part.part, at)? else {
            tracing::warn!(
                part = %part.part.name,
                "the part reports another serial than the one recorded; its counts wait \
                 for the replacement to be recorded"
            );
            continue;
        };
        for v in &part.values {
            tx.execute(
                "INSERT INTO part_counter (part_id, item, value, unit, source, updated_ms) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
                 ON CONFLICT(part_id, item) DO UPDATE SET value = max(value, excluded.value), \
                   unit = excluded.unit, source = excluded.source, \
                   updated_ms = excluded.updated_ms",
                params![id, v.item, v.value, v.unit, v.source, at],
            )
            .map_err(store_err)?;
        }
    }
    if let Some(pc_boot) = &snapshot.pc_boot {
        tx.execute(
            "INSERT INTO pc_boot (id, boot, base_s) VALUES (1, ?1, ?2)              ON CONFLICT(id) DO UPDATE SET boot = excluded.boot, base_s = excluded.base_s",
            params![pc_boot.boot, pc_boot.base_s],
        )
        .map_err(store_err)?;
    }
    Ok(())
}

#[async_trait::async_trait]
impl MaintenanceStore for SqliteStore {
    async fn upsert(&self, records: &[MaintenanceRecord]) -> Result<(), MaintenanceError> {
        for r in records {
            if r.device_id.is_empty() {
                return Err(MaintenanceError::EmptyDeviceId);
            }
        }
        if records.is_empty() {
            return Ok(());
        }
        let records = records.to_vec();
        self.blocking(move |tx| {
            for r in &records {
                tx.execute(
                    "INSERT INTO device_maintenance \
                       (device_id, total_hours, cycle_count, error_count, updated_ms) \
                     VALUES (?1, ?2, ?3, ?4, ?5) \
                     ON CONFLICT(device_id) DO UPDATE SET \
                       total_hours = excluded.total_hours, \
                       cycle_count = excluded.cycle_count, \
                       error_count = excluded.error_count, \
                       updated_ms  = excluded.updated_ms",
                    params![
                        r.device_id,
                        r.total_hours,
                        i64_from_u64(r.cycle_count),
                        i64_from_u64(r.error_count),
                        i64_from_u64(r.timestamp_ms),
                    ],
                )
                .map_err(store_err)?;
            }
            Ok(())
        })
        .await
    }

    async fn load_counters(&self) -> Result<StoredCounters, MaintenanceError> {
        self.blocking(|tx| load(tx)).await
    }

    async fn commit_counters(&self, snapshot: &CounterSnapshot) -> Result<(), MaintenanceError> {
        let snapshot = snapshot.clone();
        self.blocking(move |tx| commit(tx, &snapshot)).await
    }

    async fn save_charge(
        &self,
        row: Option<u64>,
        record: &ChargeRecord,
        keep: usize,
    ) -> Result<u64, MaintenanceError> {
        let record = record.clone();
        self.blocking(move |tx| save_charge(tx, row, &record, keep))
            .await
    }

    async fn close_open_charges(&self) -> Result<u64, MaintenanceError> {
        self.blocking(|tx| {
            tx.execute(
                "UPDATE charge SET ended = ?1 WHERE ended = ?2",
                params![ChargeEnd::CutShort.name(), ChargeEnd::UnderWay.name()],
            )
            .map(|n| u64::try_from(n).unwrap_or(u64::MAX))
            .map_err(store_err)
        })
        .await
    }

    async fn charges(&self, limit: usize) -> Result<Vec<ChargeRecord>, MaintenanceError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.blocking(move |tx| {
            let mut query = tx
                .prepare(
                    "SELECT started_ms, ended_ms, flow_s, span_s, charge_ah, start_soc, \
                            end_soc, max_cell_temp_c, ended \
                     FROM charge ORDER BY id DESC LIMIT ?1",
                )
                .map_err(store_err)?;
            let rows = query
                .query_map([limit], |r| {
                    let ended: String = r.get(8)?;
                    let mut charge = ChargeRecord::new(
                        u64_from_i64(r.get(0)?),
                        u64_from_i64(r.get(1)?),
                        // A name a later build wrote reads as cut short: ended, its
                        // way unknown here.
                        ChargeEnd::from_name(&ended).unwrap_or(ChargeEnd::CutShort),
                    );
                    charge.flow_s = r.get(2)?;
                    charge.span_s = r.get(3)?;
                    charge.charge_ah = r.get(4)?;
                    charge.start_soc = r.get(5)?;
                    charge.end_soc = r.get(6)?;
                    charge.max_cell_temp_c = r.get(7)?;
                    Ok(charge)
                })
                .map_err(store_err)?;
            rows.collect::<Result<_, _>>().map_err(store_err)
        })
        .await
    }

    async fn append_report(
        &self,
        at_ms: u64,
        body: Box<dyn FnOnce(ChainLink) -> Vec<u8> + Send>,
    ) -> Result<ChainRow, MaintenanceError> {
        self.blocking(move |tx| append_row(tx, KIND_REPORT, at_ms, body))
            .await
    }

    async fn chain_id(&self) -> Result<[u8; 16], MaintenanceError> {
        SqliteStore::chain_id(self).await
    }

    async fn chain_after(&self, seq: u64, limit: usize) -> Result<Vec<ChainRow>, MaintenanceError> {
        SqliteStore::chain_after(self, seq, limit).await
    }

    async fn replace_part(
        &self,
        name: &str,
        serial: Option<String>,
        command: &ChainCommand,
        body: Box<dyn FnOnce(ChainLink) -> Vec<u8> + Send>,
    ) -> Result<ChainRow, MaintenanceError> {
        SqliteStore::replace_part(self, name, serial, command, body).await
    }

    async fn set_baseline(
        &self,
        command: &ChainCommand,
        body: Box<dyn FnOnce(ChainLink) -> Vec<u8> + Send>,
    ) -> Result<ChainRow, MaintenanceError> {
        SqliteStore::set_baseline(self, command, body).await
    }

    async fn command_rows(&self, request_id: &str) -> Result<Vec<ChainRow>, MaintenanceError> {
        SqliteStore::command_rows(self, request_id).await
    }

    async fn command_shape(&self, request_id: &str) -> Result<Option<String>, MaintenanceError> {
        SqliteStore::command_shape(self, request_id).await
    }

    async fn restore_counters(
        &self,
        from: &RestoredFrom,
        counters: &CounterSnapshot,
        command: &ChainCommand,
        body: Box<dyn FnOnce(ChainLink) -> Vec<u8> + Send>,
    ) -> Result<ChainRow, MaintenanceError> {
        SqliteStore::restore_counters(self, from, counters, command, body).await
    }
}

/// Saves `record` inside `tx` over `row`, or as a new charge, then removes the ended
/// charges older than the `keep` newest. Returns the charge's row.
fn save_charge(
    tx: &Transaction<'_>,
    row: Option<u64>,
    record: &ChargeRecord,
    keep: usize,
) -> Result<u64, MaintenanceError> {
    // A NULL id takes the next row.
    let row: i64 = tx
        .query_row(
            "INSERT INTO charge (id, started_ms, ended_ms, flow_s, span_s, charge_ah, \
               start_soc, end_soc, max_cell_temp_c, ended) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) \
             ON CONFLICT(id) DO UPDATE SET \
               started_ms = excluded.started_ms, ended_ms = excluded.ended_ms, \
               flow_s = excluded.flow_s, span_s = excluded.span_s, \
               charge_ah = excluded.charge_ah, start_soc = excluded.start_soc, \
               end_soc = excluded.end_soc, max_cell_temp_c = excluded.max_cell_temp_c, \
               ended = excluded.ended \
             RETURNING id",
            params![
                row.map(i64_from_u64),
                i64_from_u64(record.started_ms),
                i64_from_u64(record.ended_ms),
                record.flow_s,
                record.span_s,
                record.charge_ah,
                record.start_soc,
                record.end_soc,
                record.max_cell_temp_c,
                record.end.name(),
            ],
            |r| r.get(0),
        )
        .map_err(store_err)?;
    let row = u64_from_i64(row);
    tx.execute(
        "DELETE FROM charge WHERE id IN (\
           SELECT id FROM charge WHERE ended <> ?1 ORDER BY id DESC LIMIT -1 OFFSET ?2)",
        params![
            ChargeEnd::UnderWay.name(),
            i64::try_from(keep).unwrap_or(i64::MAX)
        ],
    )
    .map_err(store_err)?;
    Ok(row)
}

// RATIONALE: used as a `map_err` function which receives an owned
// `rusqlite::Error`; taking it by value avoids a closure at every call site.
#[allow(clippy::needless_pass_by_value)]
fn store_err(e: rusqlite::Error) -> MaintenanceError {
    MaintenanceError::Store(e.to_string())
}

fn poisoned() -> MaintenanceError {
    MaintenanceError::Store("connection mutex poisoned".to_owned())
}

/// A stored hash; a blob of another length, which this store never writes, reads as
/// zeros.
fn hash_from(blob: &[u8]) -> [u8; 32] {
    blob.try_into().unwrap_or([0; 32])
}

/// Saturating `u64` → `i64` for `SQLite` INTEGER storage. Counts and
/// millisecond timestamps never approach `i64::MAX` in practice; saturating
/// avoids a silent wrap on the pathological case.
fn i64_from_u64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

/// `i64` → `u64`, clamping negatives to 0. Stored values are always
/// non-negative (written via [`i64_from_u64`]); the clamp is defensive.
fn u64_from_i64(v: i64) -> u64 {
    u64::try_from(v).unwrap_or(0)
}

#[cfg(test)]
mod tests;

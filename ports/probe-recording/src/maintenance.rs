//! Predictive-maintenance port: [`MaintenanceStore`] + [`MaintenanceRecord`].
//!
//! See ADR-006 §7. Where [`recording`](crate::recording) captures high-rate
//! time series, this captures the slow-moving **cumulative aggregates** used
//! for predictive maintenance: operating hours, actuation cycles, and lifetime
//! error counts per device. The runtime's `MaintenanceTask` periodically
//! upserts one [`MaintenanceRecord`] per device to the robot-local store
//! (`SQLite` in production), keyed by [`MaintenanceRecord::device_id`].
//!
//! The same store keeps the robot's **lifetime counters**: values the robot counts
//! itself, for the robot as a whole and for each part, read back at start-up so
//! counting goes on from the last committed value
//! ([`MaintenanceStore::load_counters`]) and committed in batches
//! ([`MaintenanceStore::commit_counters`]). A committed value never goes down. It
//! also keeps a record of each charge ([`MaintenanceStore::save_charge`]), the newest
//! ones up to a number the robot sets. See ADR-091.

use thiserror::Error;

/// One lifetime counter: what it counts, its value, its unit and where the value
/// comes from.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CounterValue {
    /// The counter's stable name, such as `server_starts`.
    pub item: String,
    /// The cumulative value.
    pub value: f64,
    /// Its unit, such as `count`, `s`, `m` or `Ah`.
    pub unit: String,
    /// What produced it: the robot's own count, or a device that reports the value.
    pub source: String,
}

impl CounterValue {
    /// A counter `item` at `value`, in `unit`, produced by `source`.
    #[must_use]
    pub fn new(
        item: impl Into<String>,
        value: f64,
        unit: impl Into<String>,
        source: impl Into<String>,
    ) -> Self {
        Self {
            item: item.into(),
            value,
            unit: unit.into(),
            source: source.into(),
        }
    }
}

/// Which part counters belong to: the device's name in the model, and its serial
/// when the device reports one. One part is current under a name at a time; a
/// replaced part keeps what it counted.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub struct PartKey {
    /// The device's name in the model configuration.
    pub name: String,
    /// The serial the device reports, if it reports one.
    pub serial: Option<String>,
}

impl PartKey {
    /// The part named `name`, with `serial` if known.
    #[must_use]
    pub fn new(name: impl Into<String>, serial: Option<String>) -> Self {
        Self {
            name: name.into(),
            serial,
        }
    }
}

/// The counters of one part.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PartCounters {
    pub part: PartKey,
    pub values: Vec<CounterValue>,
}

impl PartCounters {
    #[must_use]
    pub fn new(part: PartKey, values: Vec<CounterValue>) -> Self {
        Self { part, values }
    }
}

/// The lifetime counters at one moment: the robot's own and its current parts'.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct CounterSnapshot {
    pub robot: Vec<CounterValue>,
    pub parts: Vec<PartCounters>,
    /// Wall-clock milliseconds the snapshot was taken, for the record only.
    pub taken_ms: u64,
    /// Which host boot the computer's time-on base belongs to, committed with the
    /// counters that hold the base. `None` in a commit leaves what the store holds;
    /// `None` on load means the store holds none.
    pub pc_boot: Option<PcBoot>,
}

impl CounterSnapshot {
    #[must_use]
    pub fn new(robot: Vec<CounterValue>, parts: Vec<PartCounters>, taken_ms: u64) -> Self {
        Self {
            robot,
            parts,
            taken_ms,
            pc_boot: None,
        }
    }

    /// The snapshot with `pc_boot` beside its counters.
    #[must_use]
    pub fn with_pc_boot(mut self, pc_boot: PcBoot) -> Self {
        self.pc_boot = Some(pc_boot);
        self
    }
}

/// The host boot a time-on base was moved in, kept beside the base so that a start
/// tells the boot from what was committed with it rather than from a marker written
/// apart from it.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PcBoot {
    /// The OS's identity of that boot; `None` when the base was moved in a boot that
    /// could not be told.
    pub boot: Option<String>,
    /// The base as committed with the record. A base that no longer reads so was
    /// moved by a build that keeps no record, and the record then tells nothing.
    pub base_s: f64,
}

impl PcBoot {
    #[must_use]
    pub fn new(boot: Option<String>, base_s: f64) -> Self {
        Self { boot, base_s }
    }
}

/// The last link of the report chain: its sequence number and hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainHead {
    pub seq: u64,
    pub hash: [u8; 32],
}

/// Where a new chain row goes: its sequence number, the hash of the row before it
/// (all zeros before the first) and the identity of the chain it goes on. The
/// row's body carries all three, so the reader that checks the chain needs nothing
/// but the bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainLink {
    pub seq: u64,
    pub prev_hash: [u8; 32],
    /// The chain's identity, a random UUID's bytes the store picks when the chain
    /// starts and a restore takes from the copy's chain. Rows of one chain written
    /// before stores knew it carry none in their bodies. See ADR-091.
    pub chain_id: [u8; 16],
}

/// One row of the report chain. `hash` is the SHA-256 of `body`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainRow {
    pub seq: u64,
    pub kind: String,
    pub prev_hash: [u8; 32],
    pub hash: [u8; 32],
    pub body: Vec<u8>,
    pub at_ms: u64,
}

/// A command that writes a row to the report chain: who asked, by the request's
/// id, and when the robot carried it out. A store keeps the id with the rows the
/// command made, so the same command sent again makes none and is answered with
/// them; and with the command's shape, so the id sent again with another command
/// can be told apart. See ADR-091.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ChainCommand {
    /// The command's request id, unique per command.
    pub request_id: String,
    /// The robot's wall clock when it carried the command out, Unix ms; a record only.
    pub at_ms: u64,
    /// The first row the command made before the one the store writes now, such as
    /// a report of what a replaced part counted to the end; `None` when it made none.
    pub since: Option<u64>,
    /// What the command asked, in a form the robot compares whole: its kind and
    /// what it names. `None` keeps no shape.
    pub shape: Option<String>,
}

impl ChainCommand {
    #[must_use]
    pub fn new(request_id: impl Into<String>, at_ms: u64) -> Self {
        Self {
            request_id: request_id.into(),
            at_ms,
            since: None,
            shape: None,
        }
    }

    /// The command having made row `seq` already, before the one written now.
    #[must_use]
    pub fn since(mut self, seq: u64) -> Self {
        self.since = Some(seq);
        self
    }

    /// The command's shape, kept with its request id.
    #[must_use]
    pub fn shaped(mut self, shape: impl Into<String>) -> Self {
        self.shape = Some(shape.into());
        self
    }
}

/// The row of the robot's chain a restored copy was taken from: kept elsewhere
/// before this store, the store's chain goes on from it. See ADR-091.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RestoredFrom {
    /// The row's number in that chain.
    pub seq: u64,
    /// The row's hash, the restored row's `prev_hash`.
    pub hash: [u8; 32],
    /// The hash of that chain's row 1, when known: a store whose own row 1 has it
    /// began as that chain did, and is no fresh start.
    pub first_hash: Option<[u8; 32]>,
    /// That chain's identity, when known. A store that holds a row of it holds
    /// that chain already; a store whose own row 1 carries another began a chain
    /// of its own.
    pub chain_id: Option<[u8; 16]>,
    /// The identity the restored row and the rows after it carry, picked by the
    /// one who asked for the restore, so a row of it is a row of this restore.
    /// `None` = that chain's (`chain_id`), else a new one, never the store's own,
    /// whose rows were seen as another chain's.
    pub continue_chain_id: Option<[u8; 16]>,
}

impl RestoredFrom {
    #[must_use]
    pub fn new(seq: u64, hash: [u8; 32]) -> Self {
        Self {
            seq,
            hash,
            first_hash: None,
            chain_id: None,
            continue_chain_id: None,
        }
    }

    /// That chain's identity, known.
    #[must_use]
    pub fn chain_id(mut self, id: [u8; 16]) -> Self {
        self.chain_id = Some(id);
        self
    }

    /// The identity the chain goes on with after the restore.
    #[must_use]
    pub fn continue_chain_id(mut self, id: [u8; 16]) -> Self {
        self.continue_chain_id = Some(id);
        self
    }

    /// That chain's row 1 hash, known.
    #[must_use]
    pub fn first_hash(mut self, hash: [u8; 32]) -> Self {
        self.first_hash = Some(hash);
        self
    }
}

/// What a store held at start-up.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct StoredCounters {
    /// The last committed values of the robot and its current parts.
    pub counters: CounterSnapshot,
    /// The last link of the report chain; `None` while this store has reported
    /// nothing.
    pub chain_head: Option<ChainHead>,
}

impl StoredCounters {
    #[must_use]
    pub fn new(counters: CounterSnapshot, chain_head: Option<ChainHead>) -> Self {
        Self {
            counters,
            chain_head,
        }
    }

    /// Nothing from this store has been reported yet.
    ///
    /// Only such a store may take a copy restored from elsewhere: no one else holds a
    /// copy of anything it counted, so the copy and its own counts add up without
    /// counting anything twice. Counting alone does not end this — a fresh controller
    /// counts its first starts before it ever reaches the fleet.
    #[must_use]
    pub fn never_reported(&self) -> bool {
        self.chain_head.is_none()
    }
}

/// A cumulative maintenance snapshot for one device.
///
/// Mirrors the device's `MaintenanceCounters` (from `probe-device`) plus
/// its id and a capture timestamp. Defined independently of `probe-device`
/// so this port crate stays dependency-light.
///
/// A producer (e.g. a runtime sampler that reads each device's
/// `device_id()` + `maintenance()` counters + a clock) builds these and
/// pushes them to the runtime's `MaintenanceTask`. **That sampler does not
/// exist in the runtime yet**; today only tests construct records, so a
/// deployed `MaintenanceTask` persists nothing.
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4); construct via
/// [`new`](Self::new).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct MaintenanceRecord {
    /// Device this record describes — the upsert key.
    pub device_id: String,
    /// Total operating hours over the device's lifetime.
    pub total_hours: f64,
    /// Completed actuation cycles.
    pub cycle_count: u64,
    /// Cumulative lifetime error / fault count.
    pub error_count: u64,
    /// Millisecond timestamp this snapshot was captured.
    pub timestamp_ms: u64,
}

impl MaintenanceRecord {
    /// Construct a record for `device_id`.
    #[must_use]
    pub fn new(
        device_id: impl Into<String>,
        total_hours: f64,
        cycle_count: u64,
        error_count: u64,
        timestamp_ms: u64,
    ) -> Self {
        Self {
            device_id: device_id.into(),
            total_hours,
            cycle_count,
            error_count,
            timestamp_ms,
        }
    }
}

/// How a recorded charge ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChargeEnd {
    /// Still under way when it was saved.
    UnderWay,
    /// The current stopped for long enough that the next to flow begins another.
    Stopped,
    /// The drive server ended while it was under way: what it saved last stands.
    CutShort,
}

impl ChargeEnd {
    /// The stable name a store keeps.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::UnderWay => "under_way",
            Self::Stopped => "stopped",
            Self::CutShort => "cut_short",
        }
    }

    /// The end named `name`, as [`Self::name`] gives it.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::UnderWay, Self::Stopped, Self::CutShort]
            .into_iter()
            .find(|end| end.name() == name)
    }
}

/// One charge of the robot's battery: when, how long, how much, and the pack at its
/// start and end. Times of day are the wall clock's, for the record; lengths are
/// measured on monotonic clocks.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ChargeRecord {
    /// When the current first and last flowed, in ms since the Unix epoch.
    pub started_ms: u64,
    pub ended_ms: u64,
    /// The time the current flowed, in s: the lifetime charge time counts the same.
    pub flow_s: f64,
    /// The time from the first flow to the last, short stops included, in s.
    pub span_s: f64,
    /// The charge that flowed into the pack, in Ah.
    pub charge_ah: f64,
    /// The state of charge at the first and the last flow, 0.0 to 1.0.
    pub start_soc: f64,
    pub end_soc: f64,
    /// The highest cell temperature while it flowed, in °C; `None` when the BMS read
    /// none.
    pub max_cell_temp_c: Option<f64>,
    pub end: ChargeEnd,
}

impl ChargeRecord {
    /// A charge from `started_ms` to `ended_ms` that ended as `end`, with nothing yet
    /// measured.
    #[must_use]
    pub fn new(started_ms: u64, ended_ms: u64, end: ChargeEnd) -> Self {
        Self {
            started_ms,
            ended_ms,
            flow_s: 0.0,
            span_s: 0.0,
            charge_ah: 0.0,
            start_soc: 0.0,
            end_soc: 0.0,
            max_cell_temp_c: None,
            end,
        }
    }
}

/// Failure upserting to a [`MaintenanceStore`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum MaintenanceError {
    /// The record carried an empty `device_id` — not a valid upsert key.
    #[error("maintenance record has an empty device_id")]
    EmptyDeviceId,
    /// The underlying store failed (open, schema, write).
    #[error("maintenance store error: {0}")]
    Store(String),
    /// The store does not keep lifetime counters.
    #[error("this maintenance store does not keep lifetime counters")]
    Unsupported,
    /// The store will not carry the command out as given, and never will: a copy
    /// restored into a store that is not a fresh start, or of its own chain.
    #[error("refused: {0}")]
    Refused(String),
}

/// A store that persists the latest [`MaintenanceRecord`] per device.
///
/// Implementations: the `SQLite` driver (`plugins/adapters/maintenance`)
/// and the in-memory [`MemoryStore`] for tests.
///
/// `upsert` is keyed by [`MaintenanceRecord::device_id`]: a later record
/// for the same device replaces the earlier one.
#[async_trait::async_trait]
pub trait MaintenanceStore: Send + Sync {
    /// Upsert a batch of records (latest-wins per `device_id`). An empty
    /// slice is a no-op success.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::EmptyDeviceId`] if any record has an
    /// empty id, or [`MaintenanceError::Store`] if the backing store fails.
    async fn upsert(&self, records: &[MaintenanceRecord]) -> Result<(), MaintenanceError>;

    /// Flush any buffered writes. Default no-op for synchronous stores.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] if a buffered flush fails.
    async fn flush(&self) -> Result<(), MaintenanceError> {
        Ok(())
    }

    /// The last committed lifetime counters, read once at start-up so counting goes
    /// on from them.
    ///
    /// # Errors
    ///
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails.
    async fn load_counters(&self) -> Result<StoredCounters, MaintenanceError> {
        Err(MaintenanceError::Unsupported)
    }

    /// Commits `snapshot` as one batch, durably before it returns: only a committed
    /// value may be reported, so a report never runs ahead of what survives a power
    /// cut. A part not yet known under its name
    /// becomes the current one. A value lower than the one committed leaves the
    /// committed one: a lifetime counter does not go down.
    ///
    /// # Errors
    ///
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails, in which case nothing of the batch is committed.
    async fn commit_counters(&self, snapshot: &CounterSnapshot) -> Result<(), MaintenanceError> {
        let _ = snapshot;
        Err(MaintenanceError::Unsupported)
    }

    /// Saves `record` durably: as a new charge when `row` is `None`, else over the
    /// charge saved as `row`, which a charge under way is saved as until it ends.
    /// Keeps the `keep` newest charges that ended, removing older ones in the same
    /// write; a charge under way is never removed. Returns the charge's row.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails, in which case nothing is saved.
    async fn save_charge(
        &self,
        row: Option<u64>,
        record: &ChargeRecord,
        keep: usize,
    ) -> Result<u64, MaintenanceError> {
        let _ = (row, record, keep);
        Err(MaintenanceError::Unsupported)
    }

    /// Marks every charge still saved as under way [`ChargeEnd::CutShort`]: read at
    /// start-up, before this run saves any, so they are the last run's. Returns how
    /// many it marked.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails.
    async fn close_open_charges(&self) -> Result<u64, MaintenanceError> {
        Err(MaintenanceError::Unsupported)
    }

    /// Up to `limit` charges, the newest first.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails.
    async fn charges(&self, limit: usize) -> Result<Vec<ChargeRecord>, MaintenanceError> {
        let _ = limit;
        Err(MaintenanceError::Unsupported)
    }

    /// Appends a report row to the report chain at `at_ms`, its body built by `body`
    /// from the link it takes, and returns the row. The body is what the robot sends
    /// and the hash covers.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default, for a store that keeps no chain;
    /// [`MaintenanceError::Store`] if the backing store fails, in which case no row is
    /// added.
    async fn append_report(
        &self,
        at_ms: u64,
        body: Box<dyn FnOnce(ChainLink) -> Vec<u8> + Send>,
    ) -> Result<ChainRow, MaintenanceError> {
        let _ = (at_ms, body);
        Err(MaintenanceError::Unsupported)
    }

    /// The identity of the chain the store's next row goes on: that of its newest
    /// row that carries one, else one picked now and kept, which its next row
    /// then carries. A store names it before it has written any row, so a new
    /// controller can say which chain it is as soon as it connects, and the
    /// answer stays the same until a restore gives the chain another.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default, for a store that keeps no chain;
    /// [`MaintenanceError::Store`] if the backing store fails.
    async fn chain_id(&self) -> Result<[u8; 16], MaintenanceError> {
        Err(MaintenanceError::Unsupported)
    }

    /// The report chain's rows after `seq`, oldest first, at most `limit` of them:
    /// a chain kept for years is not read whole to answer for a gap in it.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails.
    async fn chain_after(&self, seq: u64, limit: usize) -> Result<Vec<ChainRow>, MaintenanceError> {
        let _ = (seq, limit);
        Err(MaintenanceError::Unsupported)
    }

    /// Replaces the current part named `name` with a new one, `serial` if known, as
    /// `command`: the old part keeps what it counted, the new one counts from zero,
    /// and the replacement is a chain row whose body `body` builds. Returns the row.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails, in which case the old part is still current and no
    /// row is added.
    async fn replace_part(
        &self,
        name: &str,
        serial: Option<String>,
        command: &ChainCommand,
        body: Box<dyn FnOnce(ChainLink) -> Vec<u8> + Send>,
    ) -> Result<ChainRow, MaintenanceError> {
        let _ = (name, serial, command, body);
        Err(MaintenanceError::Unsupported)
    }

    /// Makes the committed values the baseline as `command`: they are kept under a
    /// chain row whose body `body` builds, and nothing is cleared. Returns the row.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails, in which case no row is added.
    async fn set_baseline(
        &self,
        command: &ChainCommand,
        body: Box<dyn FnOnce(ChainLink) -> Vec<u8> + Send>,
    ) -> Result<ChainRow, MaintenanceError> {
        let _ = (command, body);
        Err(MaintenanceError::Unsupported)
    }

    /// The rows the command `request_id` made, oldest first; empty when no command
    /// of that id was carried out.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails.
    async fn command_rows(&self, request_id: &str) -> Result<Vec<ChainRow>, MaintenanceError> {
        let _ = request_id;
        Err(MaintenanceError::Unsupported)
    }

    /// The shape the command `request_id` was kept with; `None` when no command of
    /// that id was carried out, or it was kept without one.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails.
    async fn command_shape(&self, request_id: &str) -> Result<Option<String>, MaintenanceError> {
        let _ = request_id;
        Err(MaintenanceError::Unsupported)
    }

    /// Restores the robot's copy from elsewhere as `command`: `counters`, the copy
    /// added to what this store holds, become its values, and its chain goes on
    /// from `from` with a row whose body `body` builds. The rows of the store's own
    /// fresh chain are kept aside, not dropped. Returns the row.
    ///
    /// # Errors
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Refused`]
    /// when the store is not a fresh start, as one restored before or one that took
    /// a command, or `from` is a row of its own chain; [`MaintenanceError::Store`]
    /// if the backing store fails. Nothing is written then.
    async fn restore_counters(
        &self,
        from: &RestoredFrom,
        counters: &CounterSnapshot,
        command: &ChainCommand,
        body: Box<dyn FnOnce(ChainLink) -> Vec<u8> + Send>,
    ) -> Result<ChainRow, MaintenanceError> {
        let _ = (from, counters, command, body);
        Err(MaintenanceError::Unsupported)
    }
}

/// In-memory [`MaintenanceStore`] holding the latest record per device and the
/// lifetime counters — for tests and simulation. It keeps no report chain.
#[derive(Debug, Default)]
pub struct MemoryStore {
    records: std::sync::Mutex<std::collections::HashMap<String, MaintenanceRecord>>,
    counters: std::sync::Mutex<CounterSnapshot>,
    /// The charges by row, the oldest first.
    charges: std::sync::Mutex<Vec<(u64, ChargeRecord)>>,
}

/// Folds `batch` into `held`: each value rises to the batch's and never falls; a new
/// item or part is added.
fn fold_counters(held: &mut CounterSnapshot, batch: &CounterSnapshot) {
    fn fold(held: &mut Vec<CounterValue>, batch: &[CounterValue]) {
        for value in batch {
            match held.iter_mut().find(|h| h.item == value.item) {
                Some(h) => {
                    h.value = h.value.max(value.value);
                    h.unit.clone_from(&value.unit);
                    h.source.clone_from(&value.source);
                }
                None => held.push(value.clone()),
            }
        }
    }
    fold(&mut held.robot, &batch.robot);
    for part in &batch.parts {
        match held
            .parts
            .iter_mut()
            .find(|h| h.part.name == part.part.name)
        {
            Some(h) => fold(&mut h.values, &part.values),
            None => held.parts.push(part.clone()),
        }
    }
    held.taken_ms = batch.taken_ms;
    if batch.pc_boot.is_some() {
        held.pc_boot.clone_from(&batch.pc_boot);
    }
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it, and the inherent accessors are infallible."
)]
impl MemoryStore {
    /// Create an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Latest record for `device_id`, if any.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn get(&self, device_id: &str) -> Option<MaintenanceRecord> {
        self.records
            .lock()
            .expect("MemoryStore mutex poisoned")
            .get(device_id)
            .cloned()
    }

    /// Number of distinct devices stored.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records
            .lock()
            .expect("MemoryStore mutex poisoned")
            .len()
    }

    /// Whether no records are stored.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records
            .lock()
            .expect("MemoryStore mutex poisoned")
            .is_empty()
    }
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it — there is no consistent state left to report and the trait method's error type describes storage failures, not that."
)]
#[async_trait::async_trait]
impl MaintenanceStore for MemoryStore {
    async fn upsert(&self, records: &[MaintenanceRecord]) -> Result<(), MaintenanceError> {
        for r in records {
            if r.device_id.is_empty() {
                return Err(MaintenanceError::EmptyDeviceId);
            }
        }
        let mut guard = self.records.lock().expect("MemoryStore mutex poisoned");
        for r in records {
            guard.insert(r.device_id.clone(), r.clone());
        }
        Ok(())
    }

    async fn load_counters(&self) -> Result<StoredCounters, MaintenanceError> {
        let held = self
            .counters
            .lock()
            .expect("MemoryStore mutex poisoned")
            .clone();
        Ok(StoredCounters::new(held, None))
    }

    async fn commit_counters(&self, snapshot: &CounterSnapshot) -> Result<(), MaintenanceError> {
        fold_counters(
            &mut self.counters.lock().expect("MemoryStore mutex poisoned"),
            snapshot,
        );
        Ok(())
    }

    async fn save_charge(
        &self,
        row: Option<u64>,
        record: &ChargeRecord,
        keep: usize,
    ) -> Result<u64, MaintenanceError> {
        let mut charges = self.charges.lock().expect("MemoryStore mutex poisoned");
        let row = if let Some((row, saved)) =
            row.and_then(|row| charges.iter_mut().find(|(r, _)| *r == row))
        {
            saved.clone_from(record);
            *row
        } else {
            let row = charges.last().map_or(1, |(r, _)| r + 1);
            charges.push((row, record.clone()));
            row
        };
        let ended = charges
            .iter()
            .filter(|(_, c)| c.end != ChargeEnd::UnderWay)
            .count();
        let mut over = ended.saturating_sub(keep);
        charges.retain(|(_, c)| {
            let drop = over > 0 && c.end != ChargeEnd::UnderWay;
            over -= usize::from(drop);
            !drop
        });
        Ok(row)
    }

    async fn close_open_charges(&self) -> Result<u64, MaintenanceError> {
        let mut closed = 0;
        for (_, charge) in self
            .charges
            .lock()
            .expect("MemoryStore mutex poisoned")
            .iter_mut()
            .filter(|(_, c)| c.end == ChargeEnd::UnderWay)
        {
            charge.end = ChargeEnd::CutShort;
            closed += 1;
        }
        Ok(closed)
    }

    async fn charges(&self, limit: usize) -> Result<Vec<ChargeRecord>, MaintenanceError> {
        Ok(self
            .charges
            .lock()
            .expect("MemoryStore mutex poisoned")
            .iter()
            .rev()
            .take(limit)
            .map(|(_, c)| c.clone())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_store_upserts_latest_per_device() {
        let store = MemoryStore::new();
        assert!(store.is_empty());
        store
            .upsert(&[
                MaintenanceRecord::new("lift-1", 10.0, 5, 0, 1_000),
                MaintenanceRecord::new("bms-1", 100.0, 0, 2, 1_000),
            ])
            .await
            .unwrap();
        assert_eq!(store.len(), 2);

        // Later record for the same device wins.
        store
            .upsert(&[MaintenanceRecord::new("lift-1", 11.0, 6, 1, 2_000)])
            .await
            .unwrap();
        assert_eq!(store.len(), 2);
        let lift = store.get("lift-1").unwrap();
        assert_eq!(lift.cycle_count, 6);
        assert_eq!(lift.timestamp_ms, 2_000);
    }

    #[tokio::test]
    async fn memory_store_rejects_empty_device_id() {
        let store = MemoryStore::new();
        assert_eq!(
            store
                .upsert(&[MaintenanceRecord::new("", 0.0, 0, 0, 0)])
                .await,
            Err(MaintenanceError::EmptyDeviceId),
        );
        assert!(store.is_empty());
    }

    #[tokio::test]
    async fn memory_store_counters_rise_and_never_fall() {
        let store = MemoryStore::new();
        assert!(store.load_counters().await.unwrap().never_reported());
        let snapshot = |starts: f64, cycles: f64| {
            CounterSnapshot::new(
                vec![CounterValue::new("server_starts", starts, "count", "robot")],
                vec![PartCounters::new(
                    PartKey::new("brake", None),
                    vec![CounterValue::new("cycles", cycles, "count", "robot")],
                )],
                0,
            )
        };
        store.commit_counters(&snapshot(3.0, 10.0)).await.unwrap();
        store.commit_counters(&snapshot(2.0, 12.0)).await.unwrap();
        let held = store.load_counters().await.unwrap().counters;
        assert!(
            (held.robot[0].value - 3.0).abs() < f64::EPSILON,
            "a lower value leaves the higher one"
        );
        assert_eq!(held.parts.len(), 1);
        assert!((held.parts[0].values[0].value - 12.0).abs() < f64::EPSILON);
    }

    #[tokio::test]
    async fn memory_store_empty_batch_and_flush() {
        let store = MemoryStore::new();
        store.upsert(&[]).await.unwrap();
        store.flush().await.unwrap();
        assert!(store.is_empty());
    }

    fn charge(started_ms: u64, end: ChargeEnd) -> ChargeRecord {
        ChargeRecord::new(started_ms, started_ms + 1, end)
    }

    #[tokio::test]
    async fn memory_store_keeps_the_newest_ended_charges_and_every_one_under_way() {
        let store = MemoryStore::new();
        let open = store
            .save_charge(None, &charge(1, ChargeEnd::UnderWay), 2)
            .await
            .unwrap();
        for started in 2..=4 {
            store
                .save_charge(None, &charge(started, ChargeEnd::Stopped), 2)
                .await
                .unwrap();
        }
        let kept: Vec<u64> = store
            .charges(10)
            .await
            .unwrap()
            .iter()
            .map(|c| c.started_ms)
            .collect();
        assert_eq!(kept, [4, 3, 1]);

        let again = store
            .save_charge(Some(open), &charge(1, ChargeEnd::UnderWay), 2)
            .await
            .unwrap();
        assert_eq!(again, open, "saved over its row");
        assert_eq!(store.close_open_charges().await.unwrap(), 1);
        assert_eq!(store.charges(1).await.unwrap()[0].end, ChargeEnd::Stopped);
        assert!(
            store
                .charges(10)
                .await
                .unwrap()
                .iter()
                .any(|c| c.end == ChargeEnd::CutShort)
        );
    }

    #[test]
    fn a_charge_end_reads_back_from_its_name() {
        for end in [ChargeEnd::UnderWay, ChargeEnd::Stopped, ChargeEnd::CutShort] {
            assert_eq!(ChargeEnd::from_name(end.name()), Some(end));
        }
        assert_eq!(ChargeEnd::from_name("lost"), None);
    }
}

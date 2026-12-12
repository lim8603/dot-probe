//! The robot's lifetime counters: a book that goes on from the values the store
//! held at start-up, and a task that commits it.
//!
//! The book is the one place counts are added. It lives in the drive server, off
//! the real-time path, behind a mutex: real-time threads never touch it, they
//! publish what they count for a sampler here to add. The writer commits the book
//! when it starts, about once a minute while anything changed, and once more when
//! stopped — after the robot process has shut down, so the counting threads have
//! stopped. What a power cut loses is what was counted since the last commit; only
//! committed values are ever reported. The charges the sampler records wait in the
//! book too and are saved with each commit, a charge under way over its own row
//! until it ends. See ADR-091.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use probe_fleet_interface::CountersTarget;
use probe_fleet_interface_conduit::pb;
use probe_recording::{
    ChainCommand, ChainHead, ChainLink, ChainRow, ChargeRecord, CounterSnapshot, CounterValue,
    MaintenanceError, MaintenanceStore, PartCounters, PartKey, PcBoot, RestoredFrom,
    StoredCounters,
};
use prost::Message as _;

/// A counter: its stable name, unit and what produces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CounterItem {
    pub name: &'static str,
    pub unit: &'static str,
    pub source: &'static str,
}

/// The robot's own counters.
pub mod items {
    use super::CounterItem;

    /// Starts of the drive server process.
    pub const SERVER_STARTS: CounterItem = CounterItem {
        name: "server_starts",
        unit: "count",
        source: "robot_server",
    };

    /// Boots of the host operating system, told by the per-boot value the OS keeps.
    pub const OS_BOOTS: CounterItem = CounterItem {
        name: "os_boots",
        unit: "count",
        source: "os_boot_id",
    };

    /// Time the robot's computer was on, suspend not counted, read off the host's
    /// clock since boot: a gap while the drive server was down is filled by its next
    /// sample.
    pub const PC_ON_S: CounterItem = CounterItem {
        name: "pc_on_s",
        unit: "s",
        source: "host_clock",
    };

    /// [`PC_ON_S`] as it stood when the current host boot began, so the boot's time
    /// is that plus the host's clock. Rises with every boot, as a counter must.
    pub const PC_ON_BOOT_BASE_S: CounterItem = CounterItem {
        name: "pc_on_boot_base_s",
        unit: "s",
        source: "host_clock",
    };

    /// Time the drive server ran.
    pub const SERVER_RUN_S: CounterItem = CounterItem {
        name: "server_run_s",
        unit: "s",
        source: "robot_server",
    };

    /// Time the operating mode was automatic.
    pub const AUTOMATIC_S: CounterItem = CounterItem {
        name: "automatic_s",
        unit: "s",
        source: "duty_mode",
    };

    /// Time the robot held a task.
    pub const TASK_S: CounterItem = CounterItem {
        name: "task_s",
        unit: "s",
        source: "duty_task",
    };

    /// Distance driven. Its source says how it was measured: with no wheel encoder
    /// it is the commanded velocity integrated, which a push or a slip is not in.
    pub const ODOMETER_M: CounterItem = CounterItem {
        name: "odometer_m",
        unit: "m",
        source: "commanded_velocity",
    };

    /// Times the fault axis went into the E-Stop.
    pub const ESTOP_ENTRIES: CounterItem = CounterItem {
        name: "estop_entries",
        unit: "count",
        source: "duty_fault",
    };

    /// Time charge current flowed into the pack: the BMS reported charging and the
    /// current was above the no-flow threshold, which a charger's contact alone is not.
    pub const CHARGE_S: CounterItem = CounterItem {
        name: "charge_s",
        unit: "s",
        source: "bms_current",
    };

    /// Charge that flowed into the pack, integrated frame by frame.
    pub const CHARGE_AH: CounterItem = CounterItem {
        name: "charge_ah",
        unit: "Ah",
        source: "bms_current",
    };

    /// Charges begun: a current that stopped for less than a minute is the same one.
    pub const CHARGES: CounterItem = CounterItem {
        name: "charges",
        unit: "count",
        source: "bms_current",
    };

    /// Tasks the fleet link carried out to their end. A robot driving without a fleet
    /// counts none.
    pub const TASKS_DONE: CounterItem = CounterItem {
        name: "tasks_done",
        unit: "count",
        source: "fleet_link",
    };

    /// Payload transfers ended well at equipment, either way: a charge is no transfer.
    pub const TRANSFERS: CounterItem = CounterItem {
        name: "transfers",
        unit: "count",
        source: "port_work",
    };
}

/// The counters of a part, kept under its key.
pub mod part_items {
    use super::CounterItem;

    /// Times a brake bank went from every brake released to holding.
    pub const BRAKE_ENGAGEMENTS: CounterItem = CounterItem {
        name: "engagements",
        unit: "count",
        source: "brake_telemetry",
    };

    /// Times a contactor bank's main contactor closed.
    pub const MAIN_CONTACTOR_CLOSES: CounterItem = CounterItem {
        name: "main_closes",
        unit: "count",
        source: "contactor_telemetry",
    };

    /// Times a contactor bank's charge contactor closed.
    pub const CHARGE_CONTACTOR_CLOSES: CounterItem = CounterItem {
        name: "charge_closes",
        unit: "count",
        source: "contactor_telemetry",
    };
}

/// How often the writer commits a changed book.
pub const COMMIT_INTERVAL: Duration = Duration::from_mins(1);

/// How often the writer samples what the run counted into the book.
pub const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

/// How often, at most, the writer reports committed values that changed, as a new
/// row of the report chain. Lifetime values are read by the hour, so a copy ten
/// minutes behind serves; a row a time keeps the chain, which is never trimmed, at
/// some 120 MB a year of a robot always on. See ADR-091.
pub const REPORT_INTERVAL: Duration = Duration::from_mins(10);

/// How many ended charges the store keeps, the newest: some 2 MB, years of charges
/// even at twenty a day, the span a battery's own life is analysed over.
pub const CHARGES_KEPT: usize = 20_000;

/// Charges waiting to be saved, each by its number in this run.
#[derive(Debug, Default)]
struct ChargeLog {
    ended: Vec<(u64, ChargeRecord)>,
    under_way: Option<(u64, ChargeRecord)>,
    /// The row the charge under way was saved as.
    row: Option<(u64, u64)>,
    /// The store may still hold charges the last run left under way, to be closed
    /// before this run saves any: then every charge under way is the last run's.
    last_run_open: bool,
}

impl ChargeLog {
    /// The row charge `number` was saved as, if it was.
    fn row_of(&self, number: u64) -> Option<u64> {
        self.row.filter(|(n, _)| *n == number).map(|(_, row)| row)
    }
}

#[derive(Debug, Default)]
struct Book {
    robot: Vec<CounterValue>,
    parts: Vec<PartCounters>,
    /// The host boot the time-on base belongs to; `None` leaves the store's record as
    /// it is.
    pc_boot: Option<HostBoot>,
    /// The boot the base belongs to once a sample has moved it there.
    pc_boot_once_moved: Option<String>,
    changed: bool,
}

/// The host boot a time-on base belongs to, as a run records it beside the base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostBoot {
    /// The boot the OS names so.
    Told(String),
    /// A boot that could not be told.
    Untold,
}

/// The values the writer last committed, and how many commits this run has made:
/// a report carries only these.
#[derive(Debug, Default)]
struct Committed {
    snapshot: Option<CounterSnapshot>,
    commits: u64,
}

/// The newest row of the report chain, for the fleet link to publish.
#[derive(Debug)]
struct Head(tokio::sync::watch::Sender<Option<ChainRow>>);

impl Default for Head {
    fn default() -> Self {
        Self(tokio::sync::watch::channel(None).0)
    }
}

/// The store the report chain is kept in, for those who read the chain back.
#[derive(Clone)]
struct ChainStore(Arc<dyn MaintenanceStore>);

impl std::fmt::Debug for ChainStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChainStore")
    }
}

/// A command that writes a row to the report chain, carried out by the writer
/// between its commits so a count never lands on the wrong side of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainWrite {
    /// The part counted under `name` was replaced, by one of `serial` when known.
    ReplacePart {
        name: String,
        serial: Option<String>,
    },
    /// The committed values become the baseline.
    SetBaseline,
    /// The robot's counters kept elsewhere before this controller are added to
    /// what this store counted, and the chain goes on from the copy's row.
    Restore(RestoreCopy),
}

/// The robot's copy a restore gives: the last row the Solution holds of its chain
/// before this controller, that chain's row 1 hash when held, that chain's
/// identity as the Solution knows it (empty when it does not), and the identity
/// the Solution picked for the rows the restore makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreCopy {
    pub seq: u64,
    pub body: Vec<u8>,
    pub hash: Vec<u8>,
    pub first_hash: Option<Vec<u8>>,
    pub copy_chain_id: String,
    pub continue_chain_id: String,
}

impl ChainWrite {
    /// What the command asks, whole, for telling a request id used again for
    /// another command: its kind and what it names, each quoted.
    fn shape(&self) -> String {
        match self {
            Self::ReplacePart { name, serial } => format!("part_replaced {name:?} {serial:?}"),
            Self::SetBaseline => "baseline".to_owned(),
            Self::Restore(copy) => format!("restore {} {}", copy.seq, hex::encode(&copy.hash)),
        }
    }
}

impl RestoreCopy {
    /// The copy's values and the row the chain goes on from, once the copy is found
    /// sound: its body hashes to its hash, is readable, and names its row's number
    /// and this robot, and the restore names a UUID to go on with.
    ///
    /// # Errors
    /// Why the copy cannot be restored, for the refusal.
    fn read(&self, robot_id: uuid::Uuid) -> Result<(CounterSnapshot, RestoredFrom), String> {
        use sha2::Digest as _;
        let hash: [u8; 32] = self
            .hash
            .as_slice()
            .try_into()
            .map_err(|_| format!("the copy's hash is {} bytes, not 32", self.hash.len()))?;
        if <[u8; 32]>::from(sha2::Sha256::digest(&self.body)) != hash {
            return Err("the copy's body does not hash to its hash".into());
        }
        let body = pb::CountersBody::decode(self.body.as_slice())
            .map_err(|e| format!("the copy's body does not read: {e}"))?;
        if body.seq != self.seq {
            return Err(format!(
                "the copy's body is row {}, not row {}",
                body.seq, self.seq
            ));
        }
        if body.robot_id != robot_id.to_string() {
            return Err(format!(
                "the copy is robot {}'s, not this robot's",
                body.robot_id
            ));
        }
        let mut from = RestoredFrom::new(self.seq, hash);
        if let Some(first) = &self.first_hash {
            let first: [u8; 32] = first
                .as_slice()
                .try_into()
                .map_err(|_| format!("the copy's first hash is {} bytes, not 32", first.len()))?;
            from = from.first_hash(first);
        }
        if let Some(id) = copy_chain_id(&self.copy_chain_id, &body.chain_id)? {
            from = from.chain_id(id);
        }
        if self.continue_chain_id.is_empty() {
            return Err("the restore names no chain identity to go on with".into());
        }
        let go_on = uuid::Uuid::parse_str(&self.continue_chain_id).map_err(|e| {
            format!(
                "the chain identity to go on with `{}` is not a UUID: {e}",
                self.continue_chain_id
            )
        })?;
        from = from.continue_chain_id(*go_on.as_bytes());
        let values = |values: &[pb::CounterValue]| {
            values
                .iter()
                .map(|v| CounterValue::new(&v.item, v.value, &v.unit, &v.source))
                .collect()
        };
        let parts = body
            .parts
            .iter()
            .map(|p| PartCounters::new(PartKey::new(&p.name, p.serial.clone()), values(&p.values)))
            .collect();
        Ok((CounterSnapshot::new(values(&body.robot), parts, 0), from))
    }
}

/// The identity of the chain a copy is a row of: the one the asker `named`, else
/// the one the copy's `body` carries; `None` when neither does. The row a copy
/// gives may have been written by a build that carried none after the chain had
/// one, which only the asker then knows.
///
/// # Errors
/// Either is not a UUID, or both are given and differ: the copy is not a row of
/// the chain named.
fn copy_chain_id(named: &str, body: &str) -> Result<Option<[u8; 16]>, String> {
    let parse = |id: &str, whose: &str| {
        uuid::Uuid::parse_str(id)
            .map(|id| *id.as_bytes())
            .map_err(|e| format!("{whose} chain identity `{id}` is not a UUID: {e}"))
    };
    match (named.is_empty(), body.is_empty()) {
        (true, true) => Ok(None),
        (false, true) => parse(named, "the named").map(Some),
        (true, false) => parse(body, "the copy's").map(Some),
        (false, false) => {
            let (named_id, body_id) = (parse(named, "the named")?, parse(body, "the copy's")?);
            if named_id == body_id {
                Ok(Some(named_id))
            } else {
                Err(format!(
                    "the copy is a row of chain {body}, not of the chain {named} named"
                ))
            }
        }
    }
}

/// The values of a restore: the `copy` added to the store's `own`, taken at
/// `at_ms`. Every counter adds, but the base of the computer's time on, which is
/// this host's: it rises by the copy's time on, so the base plus this boot's
/// time reads the added time on. A part is the same part when no two serials
/// tell otherwise; a part of another serial in the copy keeps only this store's
/// values. The boot record goes with the added base.
fn restored(copy: &CounterSnapshot, own: CounterSnapshot, at_ms: u64) -> CounterSnapshot {
    let base = items::PC_ON_BOOT_BASE_S.name;
    let value_of = |values: &[CounterValue], item: &str| {
        values
            .iter()
            .find(|v| v.item == item)
            .map_or(0.0, |v| v.value)
    };
    let mut robot = add_values(&own.robot, &copy.robot, &[base]);
    let added_base = value_of(&own.robot, base) + value_of(&copy.robot, items::PC_ON_S.name);
    match robot.iter_mut().find(|v| v.item == base) {
        Some(v) => v.value = added_base,
        None if added_base > 0.0 => robot.push(CounterValue::new(
            base,
            added_base,
            items::PC_ON_BOOT_BASE_S.unit,
            items::PC_ON_BOOT_BASE_S.source,
        )),
        None => {}
    }
    let mut parts = own.parts;
    for theirs in &copy.parts {
        match parts.iter_mut().find(|p| p.part.name == theirs.part.name) {
            Some(ours) => {
                if let (Some(a), Some(b)) = (&ours.part.serial, &theirs.part.serial)
                    && a != b
                {
                    continue;
                }
                ours.values = add_values(&ours.values, &theirs.values, &[]);
                if ours.part.serial.is_none() {
                    ours.part.serial.clone_from(&theirs.part.serial);
                }
            }
            None => parts.push(theirs.clone()),
        }
    }
    let mut snapshot = CounterSnapshot::new(robot, parts, at_ms);
    if let Some(pc_boot) = own.pc_boot {
        snapshot = snapshot.with_pc_boot(PcBoot::new(pc_boot.boot, added_base));
    }
    snapshot
}

/// `ours` with `theirs` added item by item, but the `kept` items, which stay ours;
/// an item only one side holds is taken as it is, under our unit and source when
/// we hold it.
fn add_values(ours: &[CounterValue], theirs: &[CounterValue], kept: &[&str]) -> Vec<CounterValue> {
    let mut added = ours.to_vec();
    for v in theirs {
        if kept.contains(&v.item.as_str()) {
            continue;
        }
        match added.iter_mut().find(|a| a.item == v.item) {
            Some(a) => a.value += v.value,
            None => added.push(v.clone()),
        }
    }
    added
}

/// Why `target` is not this controller, whose store goes on the chain `own` and
/// whose hardware value is `host`; `None` when it is. Both compare as given, an
/// empty value as a value: a target that names no hardware value is not for a
/// controller that reads one, nor the other way round. A target naming no chain
/// is for no controller. See ADR-091.
fn not_this_controller(target: &CountersTarget, own: &str, host: &str) -> Option<String> {
    if target.chain_id.is_empty() {
        return Some("the command names no controller to carry it out".into());
    }
    if target.chain_id != own {
        return Some(format!(
            "the command is for the controller of chain {}; this one goes on chain {own}",
            target.chain_id
        ));
    }
    if target.host_id != host {
        let shown = |v: &str| {
            if v.is_empty() {
                "none".to_owned()
            } else {
                v.to_owned()
            }
        };
        return Some(format!(
            "the command is for the computer of hardware value {}; this one reads {}",
            shown(&target.host_id),
            shown(host)
        ));
    }
    None
}

/// How the writer answered a [`ChainWrite`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteAnswer {
    /// Carried out, or carried out before under the same request id: the rows the
    /// command made, oldest first.
    Done(Vec<ChainRow>),
    /// The command is for another controller: nothing was written. `chain_id` and
    /// `host_id` are this controller's own.
    WrongController {
        why: String,
        chain_id: String,
        host_id: String,
    },
    /// It cannot be carried out as given, and never will.
    Refused(String),
    /// The store failed; the same command may succeed later.
    Failed(String),
    /// The robot keeps no chain to write it to.
    Unsupported(String),
}

/// A [`ChainWrite`] on its way to the writer, with where its answer goes.
#[derive(Debug)]
struct WriteJob {
    request_id: String,
    target: CountersTarget,
    write: ChainWrite,
    answer: tokio::sync::oneshot::Sender<WriteAnswer>,
}

/// The lifetime counters of one run. See the module documentation.
#[derive(Debug, Default)]
pub struct CounterBook {
    book: Mutex<Book>,
    charges: Mutex<ChargeLog>,
    /// Nothing from the store had been reported when this run began.
    began_unreported: bool,
    /// The chain's last link when this run began.
    chain_head: Option<ChainHead>,
    committed: Mutex<Committed>,
    head: Head,
    /// The fleet link asks for a report as it connects.
    report_asked: tokio::sync::Notify,
    /// Where the report chain is kept, once a writer reports the book.
    chain: OnceLock<ChainStore>,
    /// Where commands that write to the chain go, once a writer reports the book.
    writes: OnceLock<tokio::sync::mpsc::Sender<WriteJob>>,
    /// The names of the parts this run counts: a replacement names one of them.
    counted_parts: Mutex<Vec<String>>,
    /// This computer's hardware value, once a writer reports the book.
    host_id: OnceLock<String>,
}

impl CounterBook {
    /// A book that goes on from what the store held at start-up, closing the charges
    /// the last run left under way before it saves any of its own.
    #[must_use]
    pub fn new(stored: StoredCounters) -> Self {
        let began_unreported = stored.never_reported();
        Self {
            book: Mutex::new(Book {
                robot: stored.counters.robot,
                parts: stored.counters.parts,
                pc_boot: None,
                pc_boot_once_moved: None,
                changed: false,
            }),
            charges: Mutex::new(ChargeLog {
                last_run_open: true,
                ..ChargeLog::default()
            }),
            began_unreported,
            chain_head: stored.chain_head,
            ..Self::default()
        }
    }

    /// The newest row of the report chain as it changes; `None` while the store holds
    /// none or this run has not read it yet.
    #[must_use]
    pub fn head(&self) -> tokio::sync::watch::Receiver<Option<ChainRow>> {
        self.head.0.subscribe()
    }

    /// The number of the newest row of the report chain; `None` while there is none.
    #[must_use]
    pub fn head_seq(&self) -> Option<u64> {
        self.head.0.borrow().as_ref().map(|row| row.seq)
    }

    /// Asks the writer for a report: the fleet link connected. It reports the values
    /// committed since its last report at once, without waiting out
    /// [`REPORT_INTERVAL`]; nothing changed, it reports nothing.
    pub fn ask_report(&self) {
        self.report_asked.notify_one();
    }

    fn committed(&self) -> std::sync::MutexGuard<'_, Committed> {
        self.committed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The store this run's report chain is kept in, for reading rows back to
    /// whoever asks for a gap in the chain; `None` while no writer reports the
    /// book, as on a robot that does not report its counters.
    #[must_use]
    pub fn chain(&self) -> Option<Arc<dyn MaintenanceStore>> {
        self.chain.get().map(|store| Arc::clone(&store.0))
    }

    /// This computer's hardware value as the robot reports it, empty when it read
    /// none or no writer reports the book.
    #[must_use]
    pub fn host_id(&self) -> &str {
        self.host_id.get().map_or("", String::as_str)
    }

    /// The identity of the chain this run's store goes on, lowercase and
    /// hyphenated: what a command that writes must name as its target. `None`
    /// while no writer reports the book, or the store cannot tell.
    pub async fn chain_id(&self) -> Option<String> {
        let store = self.chain()?;
        match store.chain_id().await {
            Ok(id) => Some(uuid::Uuid::from_bytes(id).to_string()),
            Err(e) => {
                tracing::warn!(error = %e, "lifetime counters: reading the chain's identity failed");
                None
            }
        }
    }

    /// Has the writer carry `write` out as `request_id` for the controller
    /// `target` names, and answers how it went. A request id carried out before
    /// is answered with the rows it made then, and nothing is written again;
    /// otherwise a target that is not this controller is answered
    /// [`WriteAnswer::WrongController`] and nothing is written.
    pub async fn write(
        &self,
        request_id: String,
        target: CountersTarget,
        write: ChainWrite,
    ) -> WriteAnswer {
        let Some(writes) = self.writes.get() else {
            return WriteAnswer::Unsupported("this robot reports no counters chain".into());
        };
        let (answer, heard) = tokio::sync::oneshot::channel();
        let job = WriteJob {
            request_id,
            target,
            write,
            answer,
        };
        if writes.send(job).await.is_err() {
            return WriteAnswer::Failed("the counters writer has stopped".into());
        }
        heard.await.unwrap_or_else(|_| {
            WriteAnswer::Failed("the counters writer stopped before it answered".into())
        })
    }

    /// Records the names of the parts this run counts, the only ones a
    /// replacement may name.
    pub fn count_parts(&self, names: impl IntoIterator<Item = String>) {
        *self
            .counted_parts
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = names.into_iter().collect();
    }

    /// Why replacing the part `name` with one of `serial` cannot be carried out:
    /// no part of that name is counted, or the new serial is the one fitted
    /// already. Two serials compare only when both are known: a part fitted again
    /// without one is a replacement all the same.
    fn refuse_replacement(&self, name: &str, serial: Option<&str>) -> Option<String> {
        if name.is_empty() {
            return Some("a replacement names the part it replaces".into());
        }
        let counted = self
            .counted_parts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if !counted.iter().any(|n| n == name) {
            return Some(format!(
                "this robot counts no part named {name:?}; it counts {counted:?}"
            ));
        }
        let fitted = self
            .lock()
            .parts
            .iter()
            .find(|p| p.part.name == name)
            .and_then(|p| p.part.serial.clone());
        match (fitted, serial) {
            (Some(fitted), Some(new)) if fitted == new => Some(format!(
                "the part fitted under {name:?} has serial {new:?} already"
            )),
            _ => None,
        }
    }

    /// The part `name` was replaced by one of `serial`: it counts from zero. The
    /// book is left unchanged otherwise: the store holds the new part at zero
    /// already, and marking it changed would report a row that says nothing new.
    fn part_replaced(&self, name: &str, serial: Option<String>) {
        let mut book = self.lock();
        match book.parts.iter_mut().find(|p| p.part.name == name) {
            Some(part) => {
                part.part.serial = serial;
                for value in &mut part.values {
                    value.value = 0.0;
                }
            }
            // A part not counted yet: its first count goes under the new serial, the
            // key the store and the replacement row hold.
            None => book
                .parts
                .push(PartCounters::new(PartKey::new(name, serial), Vec::new())),
        }
    }

    /// A restored `copy` was added to the store: the book adds it too, over what was
    /// counted meanwhile, as [`restored`] added it. The book is left unchanged
    /// otherwise: the store holds these values already.
    fn add_copy(&self, copy: &CounterSnapshot) {
        let mut book = self.lock();
        let own_parts = std::mem::take(&mut book.parts);
        let own = CounterSnapshot::new(std::mem::take(&mut book.robot), own_parts, 0);
        let added = restored(copy, own, 0);
        book.robot = added.robot;
        book.parts = added.parts;
    }

    /// Nothing from the store had been reported when this run began: the only kind
    /// of store a copy from elsewhere may be restored into.
    #[must_use]
    pub fn began_unreported(&self) -> bool {
        self.began_unreported
    }

    /// Adds `delta` to the robot's `item`. A negative `delta` is ignored: a lifetime
    /// counter does not go down.
    pub fn add(&self, item: CounterItem, delta: f64) {
        if delta.is_nan() || delta <= 0.0 {
            return;
        }
        let mut book = self.lock();
        add_to(&mut book.robot, item, delta);
        book.changed = true;
    }

    /// Adds `delta` to `item` of the current part `part`.
    pub fn add_part(&self, part: &PartKey, item: CounterItem, delta: f64) {
        if delta.is_nan() || delta <= 0.0 {
            return;
        }
        let mut book = self.lock();
        let at = if let Some(i) = book.parts.iter().position(|p| p.part.name == part.name) {
            i
        } else {
            book.parts.push(PartCounters::new(part.clone(), Vec::new()));
            book.parts.len() - 1
        };
        let values = &mut book.parts[at].values;
        add_to(values, item, delta);
        book.changed = true;
    }

    /// `item` of the current part `part` as counted so far, zero when never counted.
    #[must_use]
    pub fn part_value(&self, part: &PartKey, item: CounterItem) -> f64 {
        self.lock()
            .parts
            .iter()
            .find(|p| p.part.name == part.name)
            .and_then(|p| p.values.iter().find(|v| v.item == item.name))
            .map_or(0.0, |v| v.value)
    }

    /// The robot's `item` as counted so far, zero when never counted.
    #[must_use]
    pub fn value(&self, item: CounterItem) -> f64 {
        self.lock()
            .robot
            .iter()
            .find(|v| v.item == item.name)
            .map_or(0.0, |v| v.value)
    }

    /// Records that the time-on base belongs to `host_boot`: every commit from now on
    /// carries it beside the base.
    pub fn record_pc_boot(&self, host_boot: HostBoot) {
        let mut book = self.lock();
        book.pc_boot = Some(host_boot);
        book.changed = true;
    }

    /// Records the base as belonging to a boot that cannot be told until a sample
    /// moves it up to `host_boot` ([`Self::base_moved`]): until then it may still
    /// be another boot's, and naming this one beside it would have the next start go
    /// on from the wrong base.
    pub fn record_pc_boot_once_moved(&self, host_boot: String) {
        let mut book = self.lock();
        book.pc_boot = Some(HostBoot::Untold);
        book.pc_boot_once_moved = Some(host_boot);
        book.changed = true;
    }

    /// A sample moved the base up to this boot's time on.
    pub fn base_moved(&self) {
        let mut book = self.lock();
        if let Some(host_boot) = book.pc_boot_once_moved.take() {
            book.pc_boot = Some(HostBoot::Told(host_boot));
            book.changed = true;
        }
    }

    /// The book at `now_ms` if anything changed since the last call, marking it
    /// unchanged. The boot record is read under the same lock as the base it goes
    /// with, so a commit never pairs a base with another boot.
    pub(crate) fn take_changed(&self, now_ms: u64) -> Option<CounterSnapshot> {
        let mut book = self.lock();
        if !book.changed {
            return None;
        }
        book.changed = false;
        let snapshot = CounterSnapshot::new(book.robot.clone(), book.parts.clone(), now_ms);
        Some(match &book.pc_boot {
            Some(host_boot) => {
                let base_s = book
                    .robot
                    .iter()
                    .find(|v| v.item == items::PC_ON_BOOT_BASE_S.name)
                    .map_or(0.0, |v| v.value);
                let told = match host_boot {
                    HostBoot::Told(id) => Some(id.clone()),
                    HostBoot::Untold => None,
                };
                snapshot.with_pc_boot(PcBoot::new(told, base_s))
            }
            None => snapshot,
        })
    }

    fn mark_changed(&self) {
        self.lock().changed = true;
    }

    /// A panic while holding the lock leaves whole numbers behind: every change is a
    /// single add.
    fn lock(&self) -> std::sync::MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Charge `number` of this run, under way, as it stands: saved with the next
    /// commit over what it saved before.
    pub fn charge_under_way(&self, number: u64, record: ChargeRecord) {
        self.charge_log().under_way = Some((number, record));
    }

    /// Charge `number` of this run ended as `record`: saved with the next commit, over
    /// its row if it was saved under way.
    pub fn charge_ended(&self, number: u64, record: ChargeRecord) {
        let mut log = self.charge_log();
        if log.under_way.as_ref().is_some_and(|(n, _)| *n == number) {
            log.under_way = None;
        }
        log.ended.push((number, record));
    }

    /// The charges waiting to be saved: the ended ones, oldest first, then the one
    /// under way.
    #[cfg(test)]
    pub(crate) fn pending_charges(&self) -> Vec<(u64, ChargeRecord)> {
        let log = self.charge_log();
        log.ended.iter().chain(&log.under_way).cloned().collect()
    }

    fn charge_log(&self) -> std::sync::MutexGuard<'_, ChargeLog> {
        self.charges.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn add_to(values: &mut Vec<CounterValue>, item: CounterItem, delta: f64) {
    match values.iter_mut().find(|v| v.item == item.name) {
        Some(v) => {
            v.value += delta;
            item.unit.clone_into(&mut v.unit);
            item.source.clone_into(&mut v.source);
        }
        None => values.push(CounterValue::new(item.name, delta, item.unit, item.source)),
    }
}

/// Handle to a running counter writer.
pub struct CounterWriterHandle {
    book: Arc<CounterBook>,
    stop: tokio::sync::watch::Sender<bool>,
    join: Option<tokio::task::JoinHandle<()>>,
}

impl CounterWriterHandle {
    /// The book it commits, for whoever counts an event into it.
    #[must_use]
    pub fn book(&self) -> Arc<CounterBook> {
        Arc::clone(&self.book)
    }

    /// Signals the writer to commit once more and end (non-blocking).
    pub fn stop(&self) {
        self.stop.send_replace(true);
    }

    /// Stops the writer and awaits its last commit.
    pub async fn join(mut self) {
        self.stop();
        if let Some(join) = self.join.take()
            && let Err(e) = join.await
        {
            tracing::error!("lifetime counters: the writer ended abnormally: {e}");
        }
    }
}

/// Spawns the writer committing `book` to `store` at once, every `interval` while it
/// changed, and once more when stopped. A failed commit leaves the book changed, so
/// the next one carries it. `failed` hears how each commit went, `true` for a failure,
/// so the robot can say its store is failing until a commit succeeds again.
///
/// `sample` adds what the run counted to the book: called every [`SAMPLE_INTERVAL`]
/// and before every commit, the last one included, so a stop commits the last
/// sample. Must be called from within a tokio runtime context.
#[must_use]
pub fn spawn(
    store: Arc<dyn MaintenanceStore>,
    book: Arc<CounterBook>,
    interval: Duration,
    failed: impl Fn(bool) + Send + 'static,
    sample: impl FnMut() + Send + 'static,
) -> CounterWriterHandle {
    spawn_reporting(store, book, (interval, None), failed, sample)
}

/// Who the robot reports its counters as, on which computer, and how often at
/// most.
#[derive(Debug, Clone)]
pub struct Reporting {
    pub robot_id: uuid::Uuid,
    /// This computer's hardware value, lowercase and hyphenated, or empty when
    /// it read none (see [`probe_system::host`]): each row carries it, and a
    /// command that writes must name it.
    pub host_id: String,
    pub every: Duration,
}

/// What a writer does on one turn.
enum Turn {
    Sample,
    Commit,
    Stop,
    Report,
    Write(Box<WriteJob>),
}

/// How many commands that write may wait for the writer. The fleet link carries
/// out one counters command at a time, so one waits at most; the rest is room.
const WRITES_WAITING: usize = 4;

/// The next command that writes, or never on a writer that reports nothing.
async fn next_write(
    writes: &mut Option<tokio::sync::mpsc::Receiver<WriteJob>>,
) -> Option<WriteJob> {
    match writes {
        Some(writes) => writes.recv().await,
        None => std::future::pending().await,
    }
}

/// Carries `job` out on the writer's turn, between its commits. A request id
/// carried out before is answered with the rows it made: only this store holds
/// them, and the chain it goes on may have changed since, as a restore changes
/// it. Otherwise a target that is not this controller is refused before
/// anything else is looked at. The book is committed first, so the row is written
/// over everything counted until now; a replacement also reports first what the
/// old part counted since the last report, the only row its last count is kept
/// in. See ADR-091.
async fn carry_out(
    job: &WriteJob,
    reporter: Option<&mut Reporter>,
    store: &dyn MaintenanceStore,
    book: &CounterBook,
    // Taken as `&mut`, which is `Send` with the callback, where `&` would need it
    // `Sync` across the awaits.
    failed: &mut (impl Fn(bool) + Send),
) -> WriteAnswer {
    let Some(reporter) = reporter.filter(|r| !r.off) else {
        return WriteAnswer::Unsupported("this robot's store keeps no report chain".into());
    };
    match carried_out_before(job, store).await {
        Ok(Some(answer)) => return answer,
        Ok(None) => {}
        Err(MaintenanceError::Unsupported) => {
            return WriteAnswer::Unsupported("this robot's store writes no commands".into());
        }
        Err(e) => return WriteAnswer::Failed(e.to_string()),
    }
    let own = match store.chain_id().await {
        Ok(id) => uuid::Uuid::from_bytes(id).to_string(),
        Err(MaintenanceError::Unsupported) => {
            return WriteAnswer::Unsupported("this robot's store keeps no report chain".into());
        }
        Err(e) => return WriteAnswer::Failed(e.to_string()),
    };
    let host = reporter.to.host_id.as_str();
    if let Some(why) = not_this_controller(&job.target, &own, host) {
        return WriteAnswer::WrongController {
            why,
            chain_id: own,
            host_id: host.to_owned(),
        };
    }
    if let ChainWrite::ReplacePart { name, serial } = &job.write
        && let Some(why) = book.refuse_replacement(name, serial.as_deref())
    {
        return WriteAnswer::Refused(why);
    }
    let restoring = match &job.write {
        ChainWrite::Restore(copy) => match copy.read(reporter.to.robot_id) {
            Ok(read) => Some(read),
            Err(why) => return WriteAnswer::Refused(why),
        },
        _ => None,
    };
    if let Some(ok) = commit(store, book).await {
        failed(!ok);
        if !ok {
            return WriteAnswer::Failed("committing the counters failed".into());
        }
    }
    let mut made = Vec::new();
    if let ChainWrite::ReplacePart { .. } = &job.write {
        match report(Some(&mut *reporter), store, book, true).await {
            Some(true) => made.extend(book.head.0.borrow().clone()),
            Some(false) => {
                failed(true);
                return WriteAnswer::Failed("reporting the old part's count failed".into());
            }
            None => {}
        }
    }
    let stored = match store.load_counters().await {
        Ok(stored) => stored.counters,
        Err(e) => return WriteAnswer::Failed(e.to_string()),
    };
    let at_ms = wall_ms();
    let mut command = ChainCommand::new(job.request_id.clone(), at_ms).shaped(job.write.shape());
    if let Some(first) = made.first() {
        command = command.since(first.seq);
    }
    let written = write_row(
        job,
        restoring.as_ref(),
        store,
        stored,
        &command,
        &reporter.to,
    )
    .await;
    let row = match written {
        Ok(row) => row,
        Err(MaintenanceError::Unsupported) => {
            return WriteAnswer::Unsupported("this robot's store writes no commands".into());
        }
        Err(MaintenanceError::Refused(why)) => return WriteAnswer::Refused(why),
        Err(e) => {
            failed(true);
            return WriteAnswer::Failed(e.to_string());
        }
    };
    if let ChainWrite::ReplacePart { name, serial } = &job.write {
        book.part_replaced(name, serial.clone());
    }
    if let Some((copy, _)) = &restoring {
        book.add_copy(copy);
    }
    // The row carries every committed value: reporting them again would add a
    // row that says nothing new.
    reporter.reported = Some(book.committed().commits);
    book.head.0.send_replace(Some(row.clone()));
    made.push(row);
    WriteAnswer::Done(made)
}

/// Writes the row `job` asks for over the store's committed `stored` values, as
/// `command` and by the robot `to` names: the replacement, the baseline, or the
/// restore of the copy read as `restoring`.
async fn write_row(
    job: &WriteJob,
    restoring: Option<&(CounterSnapshot, RestoredFrom)>,
    store: &dyn MaintenanceStore,
    stored: CounterSnapshot,
    command: &ChainCommand,
    to: &Reporting,
) -> Result<ChainRow, MaintenanceError> {
    let at_ms = command.at_ms;
    let (robot_id, host_id) = (to.robot_id, to.host_id.clone());
    let request_id = job.request_id.clone();
    let body_of = move |snapshot: CounterSnapshot| {
        Box::new(move |link: ChainLink| {
            command_body(robot_id, &host_id, link, &snapshot, request_id)
        })
    };
    match &job.write {
        ChainWrite::ReplacePart { name, serial } => {
            let body = body_of(replaced(stored, name, serial.clone(), at_ms));
            store
                .replace_part(name, serial.clone(), command, body)
                .await
        }
        ChainWrite::SetBaseline => {
            let body = body_of(CounterSnapshot::new(stored.robot, stored.parts, at_ms));
            store.set_baseline(command, body).await
        }
        ChainWrite::Restore(_) => {
            let Some((copy, from)) = restoring else {
                return Err(MaintenanceError::Store("the copy was not read".into()));
            };
            let snapshot = restored(copy, stored, at_ms);
            let body = body_of(snapshot.clone());
            store.restore_counters(from, &snapshot, command, body).await
        }
    }
}

/// How `job` is answered when its request id was carried out before: with the
/// rows it made when it is the same command, refused when the id was used for
/// another, as answering with that one's rows would report this one done. A
/// command kept without a shape is taken as the same. `None` when the id is new.
async fn carried_out_before(
    job: &WriteJob,
    store: &dyn MaintenanceStore,
) -> Result<Option<WriteAnswer>, MaintenanceError> {
    let rows = store.command_rows(&job.request_id).await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let asked = job.write.shape();
    Ok(Some(match store.command_shape(&job.request_id).await? {
        Some(kept) if kept != asked => WriteAnswer::Refused(format!(
            "request id {} was used for another command ({kept}), not {asked}",
            job.request_id
        )),
        _ => WriteAnswer::Done(rows),
    }))
}

/// `stored` with the part `name` replaced at `at_ms` by one of `serial`: the same
/// items at zero, the other values as they are.
fn replaced(
    stored: CounterSnapshot,
    name: &str,
    serial: Option<String>,
    at_ms: u64,
) -> CounterSnapshot {
    let mut parts = stored.parts;
    let zeroed = |values: &[CounterValue]| {
        values
            .iter()
            .map(|v| CounterValue::new(v.item.clone(), 0.0, v.unit.clone(), v.source.clone()))
            .collect()
    };
    match parts.iter_mut().find(|p| p.part.name == name) {
        Some(part) => *part = PartCounters::new(PartKey::new(name, serial), zeroed(&part.values)),
        None => parts.push(PartCounters::new(PartKey::new(name, serial), Vec::new())),
    }
    CounterSnapshot::new(stored.robot, parts, at_ms)
}

/// [`spawn`], reporting too as `reporting` says when it says: after a commit, when
/// the committed values changed since the last report and its `every` has passed
/// since; and at once when the fleet link asks ([`CounterBook::ask_report`]) and as
/// it stops, the values committed meanwhile. A report is a row of the store's chain
/// over the committed values, its newest the book's [`head`](CounterBook::head),
/// which it reads from the store as it starts. A failed report is tried again on
/// the next turn and heard by `failed` as a failed commit is.
#[must_use]
pub fn spawn_reporting(
    store: Arc<dyn MaintenanceStore>,
    book: Arc<CounterBook>,
    (interval, reporting): (Duration, Option<Reporting>),
    mut failed: impl Fn(bool) + Send + 'static,
    mut sample: impl FnMut() + Send + 'static,
) -> CounterWriterHandle {
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let mut writes = None;
    if reporting.is_some() {
        // Set before the writer task starts, so a fleet link started after this
        // call already announces that it answers for the chain.
        let _ = book.chain.set(ChainStore(Arc::clone(&store)));
        let _ = book.host_id.set(
            reporting
                .as_ref()
                .map_or_else(String::new, |r| r.host_id.clone()),
        );
        let (sender, receiver) = tokio::sync::mpsc::channel(WRITES_WAITING);
        let _ = book.writes.set(sender);
        writes = Some(receiver);
    }
    let kept = Arc::clone(&book);
    let join = tokio::spawn(async move {
        let mut reporter = reporting.map(Reporter::new);
        if let Some(reporter) = &mut reporter {
            reporter.read_head(store.as_ref(), &book).await;
        }
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut sampler = tokio::time::interval(SAMPLE_INTERVAL);
        sampler.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let turn = tokio::select! {
                _ = ticker.tick() => Turn::Commit,
                _ = sampler.tick() => Turn::Sample,
                _ = stopped.wait_for(|s| *s) => Turn::Stop,
                () = book.report_asked.notified(), if reporter.is_some() => Turn::Report,
                Some(job) = next_write(&mut writes) => Turn::Write(Box::new(job)),
            };
            let turn = match turn {
                Turn::Write(job) => {
                    // The sample first: what the old part counted to the end is
                    // counted to it, not to the new one.
                    sample();
                    let answer =
                        carry_out(&job, reporter.as_mut(), store.as_ref(), &book, &mut failed)
                            .await;
                    let _ = job.answer.send(answer);
                    continue;
                }
                turn => turn,
            };
            if let Turn::Report = turn {
                if let Some(ok) = report(reporter.as_mut(), store.as_ref(), &book, true).await {
                    failed(!ok);
                }
                continue;
            }
            sample();
            if let Turn::Sample = turn {
                continue;
            }
            let committed = commit(store.as_ref(), &book).await;
            let stopping = matches!(turn, Turn::Stop);
            let sent = report(reporter.as_mut(), store.as_ref(), &book, stopping).await;
            match (committed, sent) {
                (None, None) => {}
                (committed, sent) => {
                    failed(!(committed.unwrap_or(true) && sent.unwrap_or(true)));
                }
            }
            if stopping {
                break;
            }
        }
    });
    CounterWriterHandle {
        book: kept,
        stop,
        join: Some(join),
    }
}

/// What the writer has reported this run.
struct Reporter {
    to: Reporting,
    /// The commit of this run the last report carried.
    reported: Option<u64>,
    /// When the last report was made.
    at: Option<std::time::Instant>,
    /// The store keeps no chain: nothing is reported.
    off: bool,
}

impl Reporter {
    fn new(to: Reporting) -> Self {
        Self {
            to,
            reported: None,
            at: None,
            off: false,
        }
    }

    /// Reads the chain's newest row into the book's head, for the fleet link to
    /// publish again as it connects.
    async fn read_head(&mut self, store: &dyn MaintenanceStore, book: &CounterBook) {
        let Some(head) = book.chain_head else { return };
        match store.chain_after(head.seq.saturating_sub(1), 1).await {
            Ok(rows) => {
                if let Some(row) = rows.into_iter().last() {
                    book.head.0.send_replace(Some(row));
                }
            }
            Err(MaintenanceError::Unsupported) => self.off = true,
            Err(e) => {
                tracing::warn!(error = %e, "lifetime counters: reading the last report failed");
            }
        }
    }
}

/// Reports the values last committed as a new row of the chain, when they changed
/// since `reporter`'s last report and, unless `now`, its interval has passed since:
/// `None` when there was nothing to report, else whether the row was added.
async fn report(
    reporter: Option<&mut Reporter>,
    store: &dyn MaintenanceStore,
    book: &CounterBook,
    now: bool,
) -> Option<bool> {
    let reporter = reporter.filter(|r| !r.off)?;
    let (snapshot, commits) = {
        let committed = book.committed();
        (committed.snapshot.clone()?, committed.commits)
    };
    if reporter.reported == Some(commits) {
        return None;
    }
    if !now
        && reporter
            .at
            .is_some_and(|at| at.elapsed() < reporter.to.every)
    {
        return None;
    }
    let (robot_id, host_id) = (reporter.to.robot_id, reporter.to.host_id.clone());
    let body = Box::new(move |link: ChainLink| body(robot_id, &host_id, link, &snapshot));
    match store.append_report(wall_ms(), body).await {
        Ok(row) => {
            reporter.reported = Some(commits);
            reporter.at = Some(std::time::Instant::now());
            book.head.0.send_replace(Some(row));
            Some(true)
        }
        Err(MaintenanceError::Unsupported) => {
            reporter.off = true;
            None
        }
        Err(e) => {
            tracing::warn!(error = %e, "lifetime counters: a report failed; the next turn tries again");
            Some(false)
        }
    }
}

/// The body of the chain row at `link` reporting `snapshot` for `robot_id` on
/// the computer of hardware value `host_id`: the bytes the hash covers and the
/// fleet keeps as they came. See ADR-091.
#[must_use]
pub fn body(
    robot_id: uuid::Uuid,
    host_id: &str,
    link: ChainLink,
    snapshot: &CounterSnapshot,
) -> Vec<u8> {
    command_body(robot_id, host_id, link, snapshot, String::new())
}

/// [`body`], for a row the command `request_id` writes.
fn command_body(
    robot_id: uuid::Uuid,
    host_id: &str,
    link: ChainLink,
    snapshot: &CounterSnapshot,
    request_id: String,
) -> Vec<u8> {
    let values = |values: &[CounterValue]| {
        values
            .iter()
            .map(|v| pb::CounterValue {
                item: v.item.clone(),
                value: v.value,
                unit: v.unit.clone(),
                source: v.source.clone(),
            })
            .collect()
    };
    pb::CountersBody {
        seq: link.seq,
        prev_hash: link.prev_hash.to_vec(),
        robot_id: robot_id.to_string(),
        taken_ms: i64::try_from(snapshot.taken_ms).unwrap_or(i64::MAX),
        robot: values(&snapshot.robot),
        parts: snapshot
            .parts
            .iter()
            .map(|p| pb::PartCounters {
                name: p.part.name.clone(),
                serial: p.part.serial.clone(),
                values: values(&p.values),
            })
            .collect(),
        request_id,
        chain_id: uuid::Uuid::from_bytes(link.chain_id).to_string(),
        host_id: host_id.to_owned(),
    }
    .encode_to_vec()
}

/// The robot's wall clock, Unix ms, UTC.
fn wall_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Commits the book if it changed and saves the charges waiting: `None` when there was
/// nothing to write, else whether it all succeeded.
async fn commit(store: &dyn MaintenanceStore, book: &CounterBook) -> Option<bool> {
    let counters = commit_counters(store, book).await;
    let charges = save_charges(store, book).await;
    match (counters, charges) {
        (None, None) => None,
        (counters, charges) => Some(counters.unwrap_or(true) && charges.unwrap_or(true)),
    }
}

/// Saves the charges waiting in the book, one at a time and oldest first, each kept
/// waiting until it is saved, once the charges the last run left under way are
/// closed: `None` when there was nothing to do or the store keeps no charges, else
/// whether it all succeeded.
async fn save_charges(store: &dyn MaintenanceStore, book: &CounterBook) -> Option<bool> {
    let mut saved = None;
    if book.charge_log().last_run_open {
        match store.close_open_charges().await {
            Ok(closed) => {
                if closed > 0 {
                    tracing::info!("lifetime counters: {closed} charge cut short by the last stop");
                }
                book.charge_log().last_run_open = false;
                saved = Some(true);
            }
            Err(MaintenanceError::Unsupported) => {
                *book.charge_log() = ChargeLog::default();
                return None;
            }
            Err(e) => {
                tracing::warn!(error = %e, "lifetime counters: closing the last run's charges failed; this run saves none until the next commit closes them");
                return Some(false);
            }
        }
    }
    loop {
        let next = {
            let log = book.charge_log();
            log.ended
                .first()
                .map(|(number, record)| (*number, record.clone(), false))
                .or_else(|| {
                    log.under_way
                        .clone()
                        .map(|(number, record)| (number, record, true))
                })
        };
        let Some((number, record, under_way)) = next else {
            return saved;
        };
        let row = book.charge_log().row_of(number);
        match store.save_charge(row, &record, CHARGES_KEPT).await {
            Ok(row) => {
                let mut log = book.charge_log();
                if under_way {
                    log.row = Some((number, row));
                    log.under_way = None;
                } else {
                    log.ended.remove(0);
                    if log.row.is_some_and(|(n, _)| n == number) {
                        log.row = None;
                    }
                }
            }
            Err(MaintenanceError::Unsupported) => {
                *book.charge_log() = ChargeLog::default();
                return None;
            }
            Err(e) => {
                tracing::warn!(error = %e, "lifetime counters: saving a charge failed; the next commit tries again");
                return Some(false);
            }
        }
        saved = Some(true);
    }
}

/// Commits the book if it changed: `None` when there was nothing to commit, else
/// whether the commit succeeded.
async fn commit_counters(store: &dyn MaintenanceStore, book: &CounterBook) -> Option<bool> {
    let snapshot = book.take_changed(wall_ms())?;
    match store.commit_counters(&snapshot).await {
        Ok(()) => {
            let mut committed = book.committed();
            committed.snapshot = Some(snapshot);
            committed.commits += 1;
            Some(true)
        }
        Err(e) => {
            book.mark_changed();
            tracing::warn!(error = %e, "lifetime counters: commit failed; the next one carries them");
            Some(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_recording::MemoryStore;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < f64::EPSILON
    }

    #[test]
    fn the_book_goes_on_from_the_stored_values() {
        let stored = StoredCounters::new(
            CounterSnapshot::new(
                vec![CounterValue::new(
                    "server_starts",
                    41.0,
                    "count",
                    "robot_server",
                )],
                Vec::new(),
                0,
            ),
            None,
        );
        let book = CounterBook::new(stored);
        assert!(book.began_unreported());
        book.add(items::SERVER_STARTS, 1.0);
        assert!(close(book.value(items::SERVER_STARTS), 42.0));
        assert!(close(book.value(items::OS_BOOTS), 0.0));
    }

    #[test]
    fn nothing_takes_a_counter_down() {
        let book = CounterBook::default();
        book.add(items::OS_BOOTS, 2.0);
        book.add(items::OS_BOOTS, -5.0);
        book.add(items::OS_BOOTS, f64::NAN);
        assert!(close(book.value(items::OS_BOOTS), 2.0));
    }

    #[test]
    fn an_unchanged_book_gives_nothing_to_commit() {
        let book = CounterBook::default();
        assert!(book.take_changed(0).is_none());
        book.add(items::OS_BOOTS, 1.0);
        assert!(book.take_changed(0).is_some());
        assert!(book.take_changed(0).is_none());
    }

    #[tokio::test]
    async fn the_writer_commits_at_start_and_once_more_when_stopped() {
        let store = Arc::new(MemoryStore::new());
        let book = Arc::new(CounterBook::default());
        book.add(items::SERVER_STARTS, 1.0);
        book.add_part(
            &PartKey::new("brake", None),
            CounterItem {
                name: "cycles",
                unit: "count",
                source: "robot",
            },
            3.0,
        );
        let writer = spawn(
            store.clone(),
            book.clone(),
            Duration::from_hours(1),
            |_| {},
            || {},
        );
        tokio::task::yield_now().await;
        for _ in 0..100 {
            if !store
                .load_counters()
                .await
                .unwrap()
                .counters
                .robot
                .is_empty()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let held = store.load_counters().await.unwrap().counters;
        assert!(close(held.robot[0].value, 1.0), "committed at start");
        assert!(close(held.parts[0].values[0].value, 3.0));

        book.add(items::SERVER_STARTS, 1.0);
        writer.join().await;
        let held = store.load_counters().await.unwrap().counters;
        assert!(close(held.robot[0].value, 2.0), "committed when stopped");
    }

    /// Fails every commit.
    struct Broken;

    #[async_trait::async_trait]
    impl MaintenanceStore for Broken {
        async fn upsert(
            &self,
            _: &[probe_recording::MaintenanceRecord],
        ) -> Result<(), probe_recording::MaintenanceError> {
            Ok(())
        }
        async fn commit_counters(
            &self,
            _: &CounterSnapshot,
        ) -> Result<(), probe_recording::MaintenanceError> {
            Err(probe_recording::MaintenanceError::Store("disk full".into()))
        }
    }

    #[tokio::test]
    async fn a_failed_commit_leaves_the_book_changed_and_says_so() {
        let book = CounterBook::default();
        assert_eq!(commit(&Broken, &book).await, None, "nothing to commit");
        book.add(items::OS_BOOTS, 1.0);
        assert_eq!(commit(&Broken, &book).await, Some(false));
        assert!(book.take_changed(0).is_some());
        book.add(items::OS_BOOTS, 1.0);
        assert_eq!(commit(&MemoryStore::new(), &book).await, Some(true));
    }

    /// A charge under way is saved over its row each commit, and its end over the same
    /// row: the store holds one record of it.
    #[tokio::test]
    async fn a_charge_is_saved_under_way_then_ended_over_one_row() {
        use probe_recording::{ChargeEnd, ChargeRecord};

        let store = MemoryStore::new();
        let book = CounterBook::default();
        assert_eq!(commit(&store, &book).await, None, "nothing to write");
        book.charge_under_way(1, ChargeRecord::new(0, 10, ChargeEnd::UnderWay));
        assert_eq!(commit(&store, &book).await, Some(true));
        book.charge_under_way(1, ChargeRecord::new(0, 20, ChargeEnd::UnderWay));
        assert_eq!(commit(&store, &book).await, Some(true));
        book.charge_ended(1, ChargeRecord::new(0, 30, ChargeEnd::Stopped));
        book.charge_under_way(2, ChargeRecord::new(100, 110, ChargeEnd::UnderWay));
        assert_eq!(commit(&store, &book).await, Some(true));
        let saved: Vec<(u64, ChargeEnd)> = store
            .charges(10)
            .await
            .unwrap()
            .iter()
            .map(|c| (c.ended_ms, c.end))
            .collect();
        assert_eq!(
            saved,
            [(110, ChargeEnd::UnderWay), (30, ChargeEnd::Stopped)]
        );
        assert!(book.pending_charges().is_empty());
    }

    /// A store whose closing of the last run's charges fails until `fails` runs out.
    struct CloseFails {
        store: MemoryStore,
        fails: std::sync::atomic::AtomicU32,
    }

    #[async_trait::async_trait]
    impl MaintenanceStore for CloseFails {
        async fn upsert(
            &self,
            _: &[probe_recording::MaintenanceRecord],
        ) -> Result<(), probe_recording::MaintenanceError> {
            Ok(())
        }
        async fn save_charge(
            &self,
            row: Option<u64>,
            record: &probe_recording::ChargeRecord,
            keep: usize,
        ) -> Result<u64, probe_recording::MaintenanceError> {
            self.store.save_charge(row, record, keep).await
        }
        async fn close_open_charges(&self) -> Result<u64, probe_recording::MaintenanceError> {
            use std::sync::atomic::Ordering;
            if self
                .fails
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok()
            {
                return Err(probe_recording::MaintenanceError::Store("busy".into()));
            }
            self.store.close_open_charges().await
        }
    }

    /// The last run's charge left under way is closed before this run saves any: a
    /// close that fails keeps this run's charges waiting and says the store is
    /// failing, and the next commit closes only the last run's, this run's charge
    /// then saved under way.
    #[tokio::test]
    async fn the_last_runs_charge_is_closed_before_this_run_saves_any() {
        use probe_recording::{ChargeEnd, ChargeRecord};

        let store = CloseFails {
            store: MemoryStore::new(),
            fails: 1.into(),
        };
        store
            .save_charge(None, &ChargeRecord::new(0, 10, ChargeEnd::UnderWay), 10)
            .await
            .unwrap();
        let book = CounterBook::new(StoredCounters::default());
        book.charge_under_way(1, ChargeRecord::new(100, 110, ChargeEnd::UnderWay));
        let saved = || async {
            store
                .store
                .charges(10)
                .await
                .unwrap()
                .iter()
                .map(|c| (c.ended_ms, c.end))
                .collect::<Vec<_>>()
        };

        assert_eq!(commit(&store, &book).await, Some(false));
        assert_eq!(
            saved().await,
            [(10, ChargeEnd::UnderWay)],
            "nothing saved yet"
        );
        assert_eq!(book.pending_charges().len(), 1, "this run's charge waits");

        assert_eq!(commit(&store, &book).await, Some(true));
        assert_eq!(
            saved().await,
            [(110, ChargeEnd::UnderWay), (10, ChargeEnd::CutShort)]
        );
        assert_eq!(commit(&store, &book).await, None, "closed once");
    }

    /// Rows of `store`'s chain, oldest first.
    async fn rows(store: &probe_maintenance_sqlite::SqliteStore) -> Vec<ChainRow> {
        MaintenanceStore::chain_after(store, 0, usize::MAX)
            .await
            .unwrap()
    }

    /// Waits until `store`'s chain holds `n` rows.
    async fn until_rows(store: &probe_maintenance_sqlite::SqliteStore, n: usize) {
        for _ in 0..400 {
            if rows(store).await.len() >= n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("{} rows, not {n}", rows(store).await.len());
    }

    /// The writer reports what it committed: at its first commit, then only values
    /// that changed, after its interval or when asked, and as it stops. A writer
    /// started again on the same store reads the newest row back as its head.
    #[tokio::test]
    async fn the_writer_reports_committed_values_that_changed() {
        let dir = std::env::temp_dir().join(format!("probe-counters-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = probe_maintenance_sqlite::SqliteStore::open(dir.join("robot.sqlite")).unwrap();
        let robot_id = uuid::Uuid::new_v4();
        let reporting = Some(Reporting {
            robot_id,
            host_id: String::new(),
            every: Duration::from_hours(1),
        });
        let book = Arc::new(CounterBook::default());
        book.add(items::SERVER_STARTS, 1.0);
        let writer = spawn_reporting(
            Arc::new(store.clone()),
            Arc::clone(&book),
            (Duration::from_millis(20), reporting.clone()),
            |_| {},
            || {},
        );
        until_rows(&store, 1).await;
        assert_eq!(book.head_seq(), Some(1), "reported at the first commit");

        book.ask_report();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            rows(&store).await.len(),
            1,
            "nothing changed, nothing reported"
        );

        book.add(items::SERVER_STARTS, 1.0);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            rows(&store).await.len(),
            1,
            "committed, within the interval"
        );
        book.ask_report();
        until_rows(&store, 2).await;
        assert_eq!(book.head_seq(), Some(2), "asked");

        book.add(items::SERVER_STARTS, 1.0);
        writer.join().await;
        let chain = rows(&store).await;
        assert_eq!(chain.len(), 3, "reported as it stopped");
        let last = pb::CountersBody::decode(chain[2].body.as_slice()).unwrap();
        assert_eq!(last.prev_hash, chain[1].hash.to_vec());
        assert_eq!(
            last.robot
                .iter()
                .find(|v| v.item == items::SERVER_STARTS.name)
                .map(|v| v.value),
            Some(3.0)
        );

        let again = Arc::new(CounterBook::new(store.load_counters().await.unwrap()));
        let writer = spawn_reporting(
            Arc::new(store.clone()),
            Arc::clone(&again),
            (Duration::from_hours(1), reporting.clone()),
            |_| {},
            || {},
        );
        let mut head = again.head();
        tokio::time::timeout(Duration::from_secs(5), head.wait_for(Option::is_some))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(again.head_seq(), Some(3), "the newest row, read back");
        writer.join().await;
        assert_eq!(
            rows(&store).await.len(),
            3,
            "nothing counted, nothing reported"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A store that keeps no chain reports nothing, and that is no failure.
    #[tokio::test]
    async fn a_store_without_a_chain_reports_nothing() {
        let book = Arc::new(CounterBook::default());
        book.add(items::SERVER_STARTS, 1.0);
        let failures = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&failures);
        let writer = spawn_reporting(
            Arc::new(MemoryStore::new()),
            Arc::clone(&book),
            (
                Duration::from_millis(20),
                Some(Reporting {
                    robot_id: uuid::Uuid::new_v4(),
                    host_id: String::new(),
                    every: Duration::ZERO,
                }),
            ),
            move |failed| heard.lock().unwrap().push(failed),
            || {},
        );
        book.ask_report();
        writer.join().await;
        assert_eq!(book.head_seq(), None);
        assert!(!failures.lock().unwrap().contains(&true), "{failures:?}");
    }

    /// A writer reporting to a fresh store in its own directory, which
    /// counts a brake fitted with serial `A1`, ten engagements committed and
    /// reported as the first row.
    async fn brake_writer() -> (
        std::path::PathBuf,
        probe_maintenance_sqlite::SqliteStore,
        Arc<CounterBook>,
        CounterWriterHandle,
    ) {
        let dir = std::env::temp_dir().join(format!("probe-counters-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = probe_maintenance_sqlite::SqliteStore::open(dir.join("robot.sqlite")).unwrap();
        let book = Arc::new(CounterBook::default());
        book.count_parts(["brake".to_owned()]);
        book.add_part(
            &PartKey::new("brake", Some("A1".into())),
            part_items::BRAKE_ENGAGEMENTS,
            10.0,
        );
        let writer = spawn_reporting(
            Arc::new(store.clone()),
            Arc::clone(&book),
            (
                Duration::from_hours(1),
                Some(Reporting {
                    robot_id: BRAKE_ROBOT,
                    host_id: BRAKE_HOST.to_owned(),
                    every: Duration::from_hours(1),
                }),
            ),
            |_| {},
            || {},
        );
        until_rows(&store, 1).await;
        (dir, store, book, writer)
    }

    /// The controller [`CounterBook::write`] carries a command out on: the chain
    /// `book`'s store goes on and the computer it reports from.
    async fn here(book: &CounterBook) -> CountersTarget {
        CountersTarget {
            chain_id: book.chain_id().await.expect("a store that keeps a chain"),
            host_id: book.host_id().to_owned(),
        }
    }

    /// [`CounterBook::write`] for the controller that holds `book`.
    async fn write_here(book: &CounterBook, request_id: String, write: ChainWrite) -> WriteAnswer {
        let target = here(book).await;
        book.write(request_id, target, write).await
    }

    fn decoded(row: &ChainRow) -> pb::CountersBody {
        pb::CountersBody::decode(row.body.as_slice()).unwrap()
    }

    /// The brake's serial and engagements in `body`.
    fn brake_in(body: &pb::CountersBody) -> (Option<String>, f64) {
        let brake = body.parts.iter().find(|p| p.name == "brake").unwrap();
        let value = brake
            .values
            .iter()
            .find(|v| v.item == part_items::BRAKE_ENGAGEMENTS.name)
            .map_or(f64::NAN, |v| v.value);
        (brake.serial.clone(), value)
    }

    fn replace(serial: Option<&str>) -> ChainWrite {
        ChainWrite::ReplacePart {
            name: "brake".into(),
            serial: serial.map(str::to_owned),
        }
    }

    /// A replacement first reports what the old part counted since the last
    /// report, then writes its row with the new part at zero; the new part counts
    /// on from zero, and no later commit brings the old part's count back.
    #[tokio::test]
    async fn a_replacement_reports_the_old_part_to_the_end_and_counts_the_new_one_from_zero() {
        let (dir, store, book, writer) = brake_writer().await;
        let sampled = PartKey::new("brake", None);
        book.add_part(&sampled, part_items::BRAKE_ENGAGEMENTS, 5.0);

        let WriteAnswer::Done(made) = write_here(&book, "r1".into(), replace(Some("B2"))).await
        else {
            panic!("not done");
        };
        let kinds: Vec<_> = made.iter().map(|r| r.kind.as_str()).collect();
        assert_eq!(kinds, ["report", "part_replaced"]);
        assert_eq!(brake_in(&decoded(&made[0])), (Some("A1".into()), 15.0));
        let replaced = decoded(&made[1]);
        assert_eq!(brake_in(&replaced), (Some("B2".into()), 0.0));
        assert_eq!(replaced.request_id, "r1");
        assert_eq!(
            decoded(&made[0]).request_id,
            "",
            "a report row names no command"
        );
        assert_eq!(book.head_seq(), Some(made[1].seq));
        assert!(close(
            book.part_value(&sampled, part_items::BRAKE_ENGAGEMENTS),
            0.0
        ));

        book.add_part(&sampled, part_items::BRAKE_ENGAGEMENTS, 2.0);
        writer.join().await;
        let chain = rows(&store).await;
        assert_eq!(chain.len(), 4, "reported as it stopped");
        assert_eq!(brake_in(&decoded(&chain[3])), (Some("B2".into()), 2.0));
        let stored = store.load_counters().await.unwrap();
        let brake = stored
            .counters
            .parts
            .iter()
            .find(|p| p.part.name == "brake")
            .unwrap();
        assert_eq!(brake.part.serial.as_deref(), Some("B2"));
        assert!(close(brake.values[0].value, 2.0), "{brake:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A replacement with nothing counted since the last report makes one row.
    /// The same request id sent again is answered with the rows it made, and none
    /// is written again.
    #[tokio::test]
    async fn the_same_command_is_carried_out_once() {
        let (dir, store, book, writer) = brake_writer().await;
        let first = write_here(&book, "r1".into(), replace(Some("B2"))).await;
        let WriteAnswer::Done(made) = &first else {
            panic!("{first:?}");
        };
        assert_eq!(made.len(), 1, "nothing to report first");
        assert_eq!(
            write_here(&book, "r1".into(), replace(Some("B2"))).await,
            first
        );
        assert_eq!(rows(&store).await.len(), 2);
        writer.join().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A request id carried out before and sent again with another command, another
    /// part, serial or kind, is refused: answering with the first command's rows
    /// would report as done a command that never was.
    #[tokio::test]
    async fn a_request_id_used_for_another_command_is_refused() {
        let (dir, store, book, writer) = brake_writer().await;
        book.count_parts(["brake".to_owned(), "contactor".to_owned()]);
        let first = write_here(&book, "r1".into(), replace(Some("B2"))).await;
        assert!(matches!(first, WriteAnswer::Done(_)), "{first:?}");
        let others = [
            replace(Some("B3")),
            replace(None),
            ChainWrite::ReplacePart {
                name: "contactor".into(),
                serial: Some("B2".into()),
            },
            ChainWrite::SetBaseline,
        ];
        for (i, other) in others.into_iter().enumerate() {
            let answer = write_here(&book, "r1".into(), other).await;
            assert!(matches!(answer, WriteAnswer::Refused(_)), "{i}: {answer:?}");
        }
        assert_eq!(rows(&store).await.len(), 2, "nothing written");
        assert_eq!(
            write_here(&book, "r1".into(), replace(Some("B2"))).await,
            first
        );
        writer.join().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A part never counted yet takes its replacement's serial in the book as in
    /// the store, so its first count is reported under the new serial, and the same
    /// serial fitted again under another request id is refused.
    #[tokio::test]
    async fn a_part_replaced_before_it_counted_reports_its_new_serial() {
        let (dir, store, book, writer) = brake_writer().await;
        book.count_parts(["brake".to_owned(), "contactor".to_owned()]);
        let fitted = |serial: &str| ChainWrite::ReplacePart {
            name: "contactor".into(),
            serial: Some(serial.into()),
        };
        let first = write_here(&book, "r1".into(), fitted("C1")).await;
        assert!(matches!(first, WriteAnswer::Done(_)), "{first:?}");
        let again = write_here(&book, "r2".into(), fitted("C1")).await;
        assert!(matches!(again, WriteAnswer::Refused(_)), "{again:?}");

        book.add_part(
            &PartKey::new("contactor", None),
            part_items::MAIN_CONTACTOR_CLOSES,
            1.0,
        );
        writer.join().await;
        let chain = rows(&store).await;
        let last = decoded(chain.last().unwrap());
        let contactor = last.parts.iter().find(|p| p.name == "contactor").unwrap();
        assert_eq!(contactor.serial.as_deref(), Some("C1"), "{last:?}");
        let stored = store.load_counters().await.unwrap();
        let contactor = stored
            .counters
            .parts
            .iter()
            .find(|p| p.part.name == "contactor")
            .unwrap();
        assert_eq!(contactor.part.serial.as_deref(), Some("C1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A part replaced twice without a serial known is replaced twice: without two
    /// serials there is nothing to tell the parts apart by.
    #[tokio::test]
    async fn two_replacements_without_a_serial_are_both_carried_out() {
        let (dir, store, book, writer) = brake_writer().await;
        for id in ["r1", "r2"] {
            let answer = write_here(&book, id.into(), replace(None)).await;
            assert!(matches!(answer, WriteAnswer::Done(_)), "{id}: {answer:?}");
        }
        assert_eq!(rows(&store).await.len(), 3);
        writer.join().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A replacement naming a part the robot does not count, or none, or the
    /// serial of the part fitted, is refused, and nothing is written.
    #[tokio::test]
    async fn a_replacement_that_cannot_be_is_refused() {
        let (dir, store, book, writer) = brake_writer().await;
        let wrong = [
            ChainWrite::ReplacePart {
                name: "wheel".into(),
                serial: None,
            },
            ChainWrite::ReplacePart {
                name: String::new(),
                serial: None,
            },
            replace(Some("A1")),
        ];
        for (i, write) in wrong.into_iter().enumerate() {
            let answer = write_here(&book, format!("r{i}"), write).await;
            assert!(matches!(answer, WriteAnswer::Refused(_)), "{i}: {answer:?}");
        }
        assert_eq!(rows(&store).await.len(), 1);
        writer.join().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A baseline is one row over the values committed as it is carried out,
    /// what was counted since the last commit included.
    #[tokio::test]
    async fn a_baseline_carries_the_values_committed_as_it_is_set() {
        let (dir, store, book, writer) = brake_writer().await;
        book.add(items::SERVER_STARTS, 3.0);
        let WriteAnswer::Done(made) = write_here(&book, "b1".into(), ChainWrite::SetBaseline).await
        else {
            panic!("not done");
        };
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].kind, "baseline");
        let body = decoded(&made[0]);
        assert_eq!(body.request_id, "b1");
        assert_eq!(brake_in(&body), (Some("A1".into()), 10.0));
        let starts = body
            .robot
            .iter()
            .find(|v| v.item == items::SERVER_STARTS.name)
            .map(|v| v.value);
        assert_eq!(starts, Some(3.0));
        writer.join().await;
        assert_eq!(
            rows(&store).await.len(),
            2,
            "the baseline's values are not reported again"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The robot [`brake_writer`] reports as.
    const BRAKE_ROBOT: uuid::Uuid = uuid::Uuid::from_u128(0x0b6c_1a52);

    /// The hardware value of the computer [`brake_writer`] reports from.
    const BRAKE_HOST: &str = "4c4c4544-0042-3510-8051-b4c04f4e3332";

    /// The identity [`copy_row`]'s restores go on with.
    const GO_ON: uuid::Uuid = uuid::Uuid::from_u128(0x60_0e);

    /// A copy of `robot_id`'s row `seq` of a chain kept elsewhere, holding
    /// `robot` values and `parts` (name, serial, item, value).
    fn copy_row(
        robot_id: uuid::Uuid,
        seq: u64,
        robot: &[(&str, f64)],
        parts: &[(&str, Option<&str>, &str, f64)],
    ) -> RestoreCopy {
        use sha2::Digest as _;
        let value = |item: &str, value: f64| pb::CounterValue {
            item: item.to_owned(),
            value,
            unit: "count".to_owned(),
            source: "elsewhere".to_owned(),
        };
        let body = pb::CountersBody {
            seq,
            prev_hash: vec![7; 32],
            robot_id: robot_id.to_string(),
            taken_ms: 1,
            robot: robot.iter().map(|(i, v)| value(i, *v)).collect(),
            parts: parts
                .iter()
                .map(|(name, serial, item, v)| pb::PartCounters {
                    name: (*name).to_owned(),
                    serial: serial.map(str::to_owned),
                    values: vec![value(item, *v)],
                })
                .collect(),
            request_id: String::new(),
            chain_id: String::new(),
            host_id: String::new(),
        }
        .encode_to_vec();
        let hash = sha2::Sha256::digest(&body).to_vec();
        RestoreCopy {
            seq,
            body,
            hash,
            // Another chain's row 1: the copy's chain is not the store's.
            first_hash: Some(vec![1; 32]),
            copy_chain_id: String::new(),
            continue_chain_id: GO_ON.to_string(),
        }
    }

    fn value_in(values: &[pb::CounterValue], item: &str) -> Option<f64> {
        values.iter().find(|v| v.item == item).map(|v| v.value)
    }

    /// A restore adds the copy to what the fresh store counted, every counter but
    /// the time-on base, which rises by the copy's time on; a part is the same part
    /// without two serials to tell otherwise; the store's own reports are set
    /// aside and the chain goes on from the copy's row.
    #[tokio::test]
    async fn a_restore_adds_the_copy_and_goes_on_from_its_row() {
        let (dir, store, book, writer) = brake_writer().await;
        book.add(items::SERVER_STARTS, 2.0);
        book.add(items::PC_ON_S, 50.0);
        book.add(items::PC_ON_BOOT_BASE_S, 30.0);
        let copy = copy_row(
            BRAKE_ROBOT,
            40,
            &[
                (items::SERVER_STARTS.name, 5.0),
                (items::PC_ON_S.name, 1_000.0),
                (items::PC_ON_BOOT_BASE_S.name, 900.0),
            ],
            &[
                ("brake", None, part_items::BRAKE_ENGAGEMENTS.name, 7.0),
                ("lift", Some("L9"), "strokes", 3.0),
            ],
        );

        let WriteAnswer::Done(made) =
            write_here(&book, "x1".into(), ChainWrite::Restore(copy.clone())).await
        else {
            panic!("not done");
        };
        assert_eq!(made.len(), 1);
        assert_eq!((made[0].seq, made[0].kind.as_str()), (41, "restored"));
        assert_eq!(made[0].prev_hash.to_vec(), copy.hash);
        let body = decoded(&made[0]);
        assert_eq!(body.request_id, "x1");
        assert_eq!(
            body.chain_id,
            GO_ON.to_string(),
            "the identity the restore named"
        );
        assert_eq!(body.host_id, BRAKE_HOST);
        assert_eq!(book.chain_id().await, Some(GO_ON.to_string()));
        assert_eq!(value_in(&body.robot, items::SERVER_STARTS.name), Some(7.0));
        assert_eq!(value_in(&body.robot, items::PC_ON_S.name), Some(1_050.0));
        assert_eq!(
            value_in(&body.robot, items::PC_ON_BOOT_BASE_S.name),
            Some(1_030.0),
            "this host's base, risen by the copy's time on"
        );
        assert_eq!(brake_in(&body), (Some("A1".into()), 17.0));
        let lift = body.parts.iter().find(|p| p.name == "lift").unwrap();
        assert_eq!(lift.serial.as_deref(), Some("L9"));
        assert_eq!(
            rows(&store).await,
            made,
            "the fresh store's report set aside"
        );
        assert!(close(book.value(items::SERVER_STARTS), 7.0));
        assert!(close(book.value(items::PC_ON_BOOT_BASE_S), 1_030.0));

        book.add(items::SERVER_STARTS, 1.0);
        writer.join().await;
        let chain = rows(&store).await;
        assert_eq!(chain.len(), 2);
        let last = decoded(&chain[1]);
        assert_eq!(
            (last.seq, last.prev_hash.clone()),
            (42, made[0].hash.to_vec())
        );
        assert_eq!(value_in(&last.robot, items::SERVER_STARTS.name), Some(8.0));
        assert_eq!(last.chain_id, GO_ON.to_string());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A copy that is not sound, not this robot's, of the store's own chain, or of
    /// a chain whose row 1 is not known, and a store that took a command, are
    /// refused, and nothing is written.
    #[tokio::test]
    async fn a_restore_that_cannot_be_is_refused() {
        let (dir, store, book, writer) = brake_writer().await;
        let own = rows(&store).await.remove(0);
        let sound = copy_row(BRAKE_ROBOT, 40, &[(items::SERVER_STARTS.name, 5.0)], &[]);
        let mut tampered = sound.clone();
        tampered.body[0] ^= 1;
        let mut began_as_ours = sound.clone();
        began_as_ours.first_hash = Some(own.hash.to_vec());
        let mut lineage_unknown = sound.clone();
        lineage_unknown.first_hash = None;
        let wrong = [
            tampered,
            copy_row(uuid::Uuid::from_u128(9), 40, &[], &[]),
            RestoreCopy {
                seq: own.seq,
                body: own.body.clone(),
                hash: own.hash.to_vec(),
                first_hash: Some(vec![1; 32]),
                copy_chain_id: String::new(),
                continue_chain_id: GO_ON.to_string(),
            },
            began_as_ours,
            lineage_unknown,
        ];
        for (i, copy) in wrong.into_iter().enumerate() {
            let answer = write_here(&book, format!("x{i}"), ChainWrite::Restore(copy)).await;
            assert!(matches!(answer, WriteAnswer::Refused(_)), "{i}: {answer:?}");
        }
        assert_eq!(rows(&store).await.len(), 1);

        let replaced = write_here(&book, "r1".into(), replace(Some("B2"))).await;
        assert!(matches!(replaced, WriteAnswer::Done(_)), "{replaced:?}");
        let answer = write_here(&book, "x9".into(), ChainWrite::Restore(sound)).await;
        assert!(
            matches!(answer, WriteAnswer::Refused(_)),
            "after a command: {answer:?}"
        );
        assert_eq!(rows(&store).await.len(), 2);
        writer.join().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A restore is carried out once: the same request id and copy is answered with
    /// its row, another copy under that id is refused, and a second restore too.
    #[tokio::test]
    async fn a_restore_is_carried_out_once() {
        let (dir, store, book, writer) = brake_writer().await;
        let copy = copy_row(BRAKE_ROBOT, 40, &[(items::SERVER_STARTS.name, 5.0)], &[]);
        let other = copy_row(BRAKE_ROBOT, 41, &[(items::SERVER_STARTS.name, 6.0)], &[]);
        let first = write_here(&book, "x1".into(), ChainWrite::Restore(copy.clone())).await;
        assert!(matches!(first, WriteAnswer::Done(_)), "{first:?}");
        assert_eq!(
            write_here(&book, "x1".into(), ChainWrite::Restore(copy)).await,
            first
        );
        for id in ["x1", "x2"] {
            let answer = write_here(&book, id.into(), ChainWrite::Restore(other.clone())).await;
            assert!(
                matches!(answer, WriteAnswer::Refused(_)),
                "{id}: {answer:?}"
            );
        }
        assert_eq!(rows(&store).await.len(), 1);
        writer.join().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A row's body carries the identity of the chain its link goes on, as text,
    /// and the hardware value of the computer that wrote it.
    #[test]
    fn a_row_body_carries_its_chains_identity() {
        let id = uuid::Uuid::from_u128(0x5a5a);
        let link = ChainLink {
            seq: 3,
            prev_hash: [2; 32],
            chain_id: *id.as_bytes(),
        };
        let body = pb::CountersBody::decode(
            body(
                BRAKE_ROBOT,
                BRAKE_HOST,
                link,
                &CounterSnapshot::new(vec![], vec![], 1),
            )
            .as_slice(),
        )
        .unwrap();
        assert_eq!(body.chain_id, id.to_string());
        assert_eq!(body.host_id, BRAKE_HOST);
    }

    /// A copy's chain is the one the asker names, else the one the copy's body
    /// carries; the two differing, or one not a UUID, refuse the copy.
    #[test]
    fn a_copy_is_named_by_the_asker_then_by_its_body() {
        let (a, b) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
        let (a_text, b_text) = (a.to_string(), b.to_string());
        assert_eq!(copy_chain_id("", ""), Ok(None));
        assert_eq!(copy_chain_id(&a_text, ""), Ok(Some(*a.as_bytes())));
        assert_eq!(copy_chain_id("", &b_text), Ok(Some(*b.as_bytes())));
        assert_eq!(copy_chain_id(&a_text, &a_text), Ok(Some(*a.as_bytes())));
        assert!(copy_chain_id(&a_text, &b_text).is_err());
        assert!(copy_chain_id("not a uuid", "").is_err());
    }

    /// The copy's identity reaches the store, named by the asker over a body that
    /// carries none, as a row an older build wrote after the chain had one, and
    /// apart from it the identity the restore goes on with. A restore naming none
    /// to go on with, or one that is not a UUID, is refused.
    #[test]
    fn a_restore_names_the_store_the_copys_identity_and_the_one_to_go_on_with() {
        let robot = uuid::Uuid::from_u128(7);
        let mut copy = copy_row(robot, 40, &[("server_starts", 5.0)], &[]);
        let named = uuid::Uuid::from_u128(0x5a);
        copy.copy_chain_id = named.to_string();
        let (_, from) = copy.read(robot).unwrap();
        assert_eq!(from.chain_id, Some(*named.as_bytes()));
        assert_eq!(from.continue_chain_id, Some(*GO_ON.as_bytes()));
        copy.copy_chain_id = String::new();
        assert_eq!(copy.read(robot).unwrap().1.chain_id, None);
        for wrong in ["", "not a uuid"] {
            copy.continue_chain_id = wrong.to_owned();
            assert!(copy.read(robot).is_err(), "{wrong:?}");
        }
    }

    fn target(chain_id: &str, host_id: &str) -> CountersTarget {
        CountersTarget {
            chain_id: chain_id.to_owned(),
            host_id: host_id.to_owned(),
        }
    }

    /// A command that writes and names another chain, no chain, or this chain on
    /// another computer or on none, is refused as for another controller, naming
    /// this one, and writes nothing: a replacement, a baseline and a restore
    /// alike. The refusal keeps no trace of the request id, so the controller it
    /// was meant for can still carry it out.
    #[tokio::test]
    async fn a_command_for_another_controller_writes_nothing() {
        let (dir, store, book, writer) = brake_writer().await;
        let own = book.chain_id().await.unwrap();
        let other_chain = uuid::Uuid::from_u128(0x0e1).to_string();
        let copy = copy_row(BRAKE_ROBOT, 40, &[(items::SERVER_STARTS.name, 5.0)], &[]);
        let aimed_elsewhere = [
            target(&other_chain, BRAKE_HOST),
            target("", BRAKE_HOST),
            target("", ""),
            target(&own, ""),
            target(&own, "4c4c4544-0042-3510-8051-000000000001"),
        ];
        for (i, aimed) in aimed_elsewhere.into_iter().enumerate() {
            let commands = [
                replace(Some("B2")),
                ChainWrite::SetBaseline,
                ChainWrite::Restore(copy.clone()),
            ];
            for (j, write) in commands.into_iter().enumerate() {
                let answer = book.write(format!("w{i}-{j}"), aimed.clone(), write).await;
                assert!(
                    matches!(
                        &answer,
                        WriteAnswer::WrongController { chain_id, host_id, .. }
                            if *chain_id == own && host_id == BRAKE_HOST
                    ),
                    "{i}-{j}: {answer:?}"
                );
            }
        }
        assert_eq!(rows(&store).await.len(), 1, "nothing written");
        let answer = write_here(&book, "w0-1".into(), ChainWrite::SetBaseline).await;
        assert!(matches!(answer, WriteAnswer::Done(_)), "{answer:?}");
        writer.join().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A restore carried out is answered from its rows when it comes again under
    /// the same request id, though the target it names is the chain the store went
    /// on before the restore changed it; a new command naming that chain is for no
    /// controller now.
    #[tokio::test]
    async fn a_restore_sent_again_is_answered_from_its_rows_after_the_chain_moved_on() {
        let (dir, store, book, writer) = brake_writer().await;
        let before = here(&book).await;
        let copy = copy_row(BRAKE_ROBOT, 40, &[(items::SERVER_STARTS.name, 5.0)], &[]);
        let first = book
            .write(
                "x1".into(),
                before.clone(),
                ChainWrite::Restore(copy.clone()),
            )
            .await;
        assert!(matches!(first, WriteAnswer::Done(_)), "{first:?}");
        assert_eq!(book.chain_id().await, Some(GO_ON.to_string()));
        assert_eq!(
            book.write("x1".into(), before.clone(), ChainWrite::Restore(copy))
                .await,
            first
        );
        let late = book.write("r9".into(), before, replace(Some("B2"))).await;
        assert!(
            matches!(late, WriteAnswer::WrongController { .. }),
            "{late:?}"
        );
        assert_eq!(rows(&store).await.len(), 1);
        writer.join().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same store on another computer, as a disk copied to it, refuses a
    /// command meant for the computer it came from, and carries out one naming its
    /// own hardware value; a computer that reads none carries out one naming none.
    #[tokio::test]
    async fn a_copied_disk_refuses_the_command_meant_for_the_computer_it_came_from() {
        let (dir, store, book, writer) = brake_writer().await;
        let meant = here(&book).await;
        writer.join().await;
        for other_host in ["0f0e0d0c-0b0a-0908-0706-050403020100", ""] {
            let copied = Arc::new(CounterBook::new(store.load_counters().await.unwrap()));
            copied.count_parts(["brake".to_owned()]);
            let copied_writer = spawn_reporting(
                Arc::new(store.clone()),
                Arc::clone(&copied),
                (
                    Duration::from_hours(1),
                    Some(Reporting {
                        robot_id: BRAKE_ROBOT,
                        host_id: other_host.to_owned(),
                        every: Duration::from_hours(1),
                    }),
                ),
                |_| {},
                || {},
            );
            let refused = copied
                .write(format!("r-{other_host}"), meant.clone(), replace(None))
                .await;
            assert!(
                matches!(
                    &refused,
                    WriteAnswer::WrongController { chain_id, host_id, .. }
                        if *chain_id == meant.chain_id && host_id == other_host
                ),
                "{other_host:?}: {refused:?}"
            );
            let own = target(&meant.chain_id, other_host);
            let done = copied
                .write(format!("b-{other_host}"), own, ChainWrite::SetBaseline)
                .await;
            assert!(
                matches!(done, WriteAnswer::Done(_)),
                "{other_host:?}: {done:?}"
            );
            copied_writer.join().await;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

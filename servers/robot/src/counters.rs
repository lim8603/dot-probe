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

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use probe_recording::{
    ChargeRecord, CounterSnapshot, CounterValue, MaintenanceError, MaintenanceStore, PartCounters,
    PartKey, PcBoot, StoredCounters,
};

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

/// The lifetime counters of one run. See the module documentation.
#[derive(Debug, Default)]
pub struct CounterBook {
    book: Mutex<Book>,
    charges: Mutex<ChargeLog>,
    /// Nothing from the store had been reported when this run began.
    began_unreported: bool,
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
        }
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
    mut sample: impl FnMut() + Send + 'static,
) -> CounterWriterHandle {
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let kept = Arc::clone(&book);
    let join = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut sampler = tokio::time::interval(SAMPLE_INTERVAL);
        sampler.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let last = tokio::select! {
                _ = ticker.tick() => Some(false),
                _ = sampler.tick() => None,
                _ = stopped.wait_for(|s| *s) => Some(true),
            };
            sample();
            let Some(last) = last else { continue };
            if let Some(ok) = commit(store.as_ref(), &book).await {
                failed(!ok);
            }
            if last {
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
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let snapshot = book.take_changed(now_ms)?;
    match store.commit_counters(&snapshot).await {
        Ok(()) => Some(true),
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
}

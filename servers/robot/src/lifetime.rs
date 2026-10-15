//! The robot's lifetime counters at start-up: open the store in the data directory,
//! read what it holds and count this start.
//!
//! Every start of the drive server counts one, and a start that is the first since
//! the host booted counts one boot of the host as well, and moves the base the
//! computer's time on is counted from in this boot up to that time as it stands. A
//! host boot that cannot be told is not counted: guessing would count a restart as a
//! boot, and a base moved on a restart would count the boot's time again.
//!
//! The boot is told from the OS's identity of it, compared with the one the store
//! committed beside the base: the base and the boot it belongs to go in one
//! transaction, so neither can be on disk without the other. A boot marker written
//! apart from the store could fail where the store did not, and a run that counted
//! its boot's time without telling the boot would then have that time counted again
//! by the next run told it was a new boot. The marker is still written every start
//! and is read only when the store holds no record to compare: the first start
//! after an upgrade, an older build rolled back to, or a host whose OS gives no
//! identity (Windows). See ADR-091.

use std::sync::Arc;

use crate::counters::{CounterBook, HostBoot, items};
use crate::sampler::PcTime;
use probe_maintenance_sqlite::SqliteStore;
use probe_recording::{MaintenanceStore, PcBoot};
use probe_system::boot::{BootCheck, boot_identity, check_boot};

use crate::data_dir::DataDir;

/// The store and the book of this run.
#[derive(Debug)]
pub struct Lifetime {
    pub store: SqliteStore,
    pub book: Arc<CounterBook>,
    /// How this run counts the computer's time on, by whether the host boot was told.
    pub pc: PcTime,
}

/// Opens the store in `dir`, reads it and counts this start.
///
/// # Errors
/// The store cannot be opened or read; nothing is counted then.
pub async fn start(dir: &DataDir) -> Result<Lifetime, String> {
    let file = dir.store_file();
    let store = SqliteStore::open(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let stored = store
        .load_counters()
        .await
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let recorded = stored.counters.pc_boot.clone();
    let book = Arc::new(CounterBook::new(stored));
    let marker = check_boot(dir.path(), &dir.boot_marker());
    let pc = begin(&book, recorded.as_ref(), boot_identity(), marker);
    Ok(Lifetime { store, book, pc })
}

/// Counts this start into `book`, told by the store's `recorded` boot, the OS's
/// `identity` of this boot and the `marker`, and records the boot the base belongs to.
fn begin(
    book: &CounterBook,
    recorded: Option<&PcBoot>,
    identity: Result<String, String>,
    marker: BootCheck,
) -> PcTime {
    let (host, record) = tell_boot(
        recorded,
        book.value(items::PC_ON_BOOT_BASE_S),
        identity,
        marker,
    );
    let pc = count_start(book, &host);
    match (record, pc) {
        (Some(HostBoot::Told(id)), PcTime::Watched) => book.record_pc_boot_once_moved(id),
        (Some(host_boot), _) => book.record_pc_boot(host_boot),
        (None, _) => {}
    }
    pc
}

/// What this start is to the host's boots, and the boot the base belongs to from here
/// on (`None` leaves the record): at once when the start is told, once a sample moves
/// the base when it is not.
///
/// `recorded` is the store's record and `base_s` the base it holds; `identity` is the
/// OS's identity of this boot and `marker` what the boot marker said.
///
/// A record committed beside another base than the store holds was outrun by a build
/// that moves the base without one, and tells nothing. A record of a boot that could
/// not be told says a run counted time on in some boot it could not name; that may be
/// this one, so this start counts only what it sees rather than moving the base.
fn tell_boot(
    recorded: Option<&PcBoot>,
    base_s: f64,
    identity: Result<String, String>,
    marker: BootCheck,
) -> (BootCheck, Option<HostBoot>) {
    let Ok(now) = identity else {
        let untold = matches!(marker, BootCheck::Unknown(_)).then_some(HostBoot::Untold);
        return (marker, untold);
    };
    // Bit for bit: the record holds the very value committed with it.
    let host = match recorded.filter(|r| r.base_s.to_bits() == base_s.to_bits()) {
        Some(PcBoot {
            boot: Some(then), ..
        }) if *then == now => BootCheck::SameBoot,
        Some(PcBoot { boot: Some(_), .. }) => BootCheck::NewBoot,
        Some(PcBoot { boot: None, .. }) => BootCheck::Unknown(
            "the base was last moved in a host boot that could not be told".to_owned(),
        ),
        None => marker,
    };
    (host, Some(HostBoot::Told(now)))
}

fn count_start(book: &CounterBook, host: &BootCheck) -> PcTime {
    book.add(items::SERVER_STARTS, 1.0);
    match host {
        BootCheck::NewBoot => {
            book.add(items::OS_BOOTS, 1.0);
            book.add(
                items::PC_ON_BOOT_BASE_S,
                book.value(items::PC_ON_S) - book.value(items::PC_ON_BOOT_BASE_S),
            );
            PcTime::FromBase
        }
        BootCheck::SameBoot => PcTime::FromBase,
        BootCheck::Unknown(why) => {
            tracing::warn!(
                "lifetime counters: whether the host booted is unknown ({why}); not counted, and the computer's time on counts only what this run sees"
            );
            PcTime::Watched
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < f64::EPSILON
    }

    #[test]
    fn a_start_counts_once_and_a_host_boot_only_when_told() {
        let book = CounterBook::default();
        assert_eq!(count_start(&book, &BootCheck::NewBoot), PcTime::FromBase);
        assert_eq!(count_start(&book, &BootCheck::SameBoot), PcTime::FromBase);
        assert_eq!(
            count_start(&book, &BootCheck::Unknown("no boot id".into())),
            PcTime::Watched
        );
        assert!(close(book.value(items::SERVER_STARTS), 3.0));
        assert!(close(book.value(items::OS_BOOTS), 1.0));
    }

    use crate::sampler::Sampler;
    use crate::sampler::tests::reading;
    use std::time::{Duration, Instant};

    /// A store that held `pc_on_s` on a base of `base_s`, with `record` beside it.
    fn stored(pc_on_s: f64, base_s: f64, record: Option<PcBoot>) -> Arc<CounterBook> {
        let book = Arc::new(CounterBook::default());
        book.add(items::PC_ON_S, pc_on_s);
        book.add(items::PC_ON_BOOT_BASE_S, base_s);
        if let Some(record) = record {
            book.record_pc_boot(as_recorded(&record));
        }
        book
    }

    /// The boot `record` names, as a run records it.
    fn as_recorded(record: &PcBoot) -> HostBoot {
        record.boot.clone().map_or(HostBoot::Untold, HostBoot::Told)
    }

    /// The record the next commit of `book` carries.
    fn committed(book: &CounterBook) -> Option<PcBoot> {
        book.take_changed(0).and_then(|s| s.pc_boot)
    }

    /// One run in host boot `named` (`None` = the OS gives no identity), the marker
    /// saying `marker`: starts on what `book` committed, samples the host up `from_s`
    /// and then `to_s`, and returns the record it commits.
    fn run(
        book: &Arc<CounterBook>,
        named: Option<&str>,
        marker: BootCheck,
        from_s: u64,
        to_s: u64,
    ) -> Option<PcBoot> {
        let recorded = committed(book);
        let identity = named
            .map(str::to_owned)
            .ok_or_else(|| "no identity".to_owned());
        let pc = begin(book, recorded.as_ref(), identity, marker);
        let t0 = Instant::now();
        let mut sampler = Sampler::new(Arc::clone(book), reading(t0, from_s), pc);
        sampler.sample(reading(t0 + Duration::from_secs(to_s - from_s), to_s));
        let next = committed(book).or(recorded);
        if let Some(next) = &next {
            // What the store would hand the next start.
            book.record_pc_boot(as_recorded(next));
        }
        next
    }

    fn marker_failed() -> BootCheck {
        BootCheck::Unknown("recording the boot failed".into())
    }

    /// The last boot ended at 1700 s on a base of 1000 s. This boot's marker cannot be
    /// written while the store can: the first run is told a new boot by the record, and
    /// a restart in the same boot goes on from the base that run moved.
    #[test]
    fn a_marker_that_fails_while_the_store_commits_does_not_count_the_boot_twice() {
        let book = stored(
            1_700.0,
            1_000.0,
            Some(PcBoot::new(Some("x".into()), 1_000.0)),
        );
        run(&book, Some("y"), marker_failed(), 10, 110);
        assert!(close(book.value(items::PC_ON_S), 1_810.0));
        run(&book, Some("y"), BootCheck::NewBoot, 110, 111);
        assert!(close(book.value(items::PC_ON_S), 1_811.0));
        assert!(close(book.value(items::OS_BOOTS), 1.0));
    }

    /// The case the report gave: a store from before the record, the marker failing in
    /// the first run of a boot and written in the next. The first run counts what it
    /// watched, and the next goes on from the base it moved instead of counting the
    /// boot's time on again.
    #[test]
    fn a_boot_counted_as_watched_is_not_counted_again_once_the_marker_is_written() {
        let book = stored(1_700.0, 1_000.0, None);
        run(&book, Some("y"), marker_failed(), 10, 110);
        assert!(close(book.value(items::PC_ON_S), 1_800.0));
        run(&book, Some("y"), BootCheck::NewBoot, 110, 111);
        assert!(
            book.value(items::PC_ON_S) <= 1_811.0,
            "no overlap counted twice: {}",
            book.value(items::PC_ON_S)
        );
        assert!(close(book.value(items::PC_ON_S), 1_801.0));
    }

    /// A host on long before the first run watched it puts this boot's base below the
    /// stored one, which a counter cannot go down to. The run counts what it watched
    /// and leaves the boot untold, so a restart in the same boot watches again rather
    /// than going on from the old base with the whole of the host's time up.
    #[test]
    fn a_base_below_the_stored_one_leaves_the_boot_untold() {
        let book = stored(1_700.0, 1_000.0, None);
        let record = run(&book, Some("y"), marker_failed(), 1_000, 1_100);
        assert!(close(book.value(items::PC_ON_S), 1_800.0));
        assert_eq!(record, Some(PcBoot::new(None, 1_000.0)));
        run(&book, Some("y"), marker_failed(), 1_100, 1_101);
        assert!(close(book.value(items::PC_ON_S), 1_801.0));
        run(&book, Some("y"), BootCheck::NewBoot, 1_101, 1_102);
        assert!(
            close(book.value(items::PC_ON_S), 1_802.0),
            "a marker written later tells nothing against the untold record: {}",
            book.value(items::PC_ON_S)
        );
        assert!(close(book.value(items::OS_BOOTS), 0.0));
    }

    /// A watched run names this boot only once a sample moved the base: before that
    /// the base may be another boot's, and the next start must not go on from it.
    #[test]
    fn a_watched_run_names_its_boot_only_once_the_base_is_moved() {
        let book = stored(1_700.0, 1_000.0, None);
        let pc = begin(&book, None, Ok("y".into()), marker_failed());
        assert_eq!(pc, PcTime::Watched);
        assert_eq!(committed(&book), Some(PcBoot::new(None, 1_000.0)));
        let t0 = Instant::now();
        let mut sampler = Sampler::new(Arc::clone(&book), reading(t0, 10), PcTime::Watched);
        sampler.sample(reading(t0 + Duration::from_secs(100), 110));
        assert_eq!(
            committed(&book),
            Some(PcBoot::new(Some("y".into()), 1_690.0))
        );
    }

    /// The controls: the next host boot moves the base, a restart in the same boot
    /// does not, and a host that keeps no identity and cannot be told keeps counting
    /// only what each run sees.
    #[test]
    fn the_record_tells_the_next_boot_and_a_restart_apart() {
        let book = stored(
            1_700.0,
            1_000.0,
            Some(PcBoot::new(Some("x".into()), 1_000.0)),
        );
        run(&book, Some("x"), BootCheck::SameBoot, 700, 800);
        assert!(close(book.value(items::PC_ON_S), 1_800.0));
        run(&book, Some("z"), BootCheck::NewBoot, 5, 50);
        assert!(close(book.value(items::PC_ON_BOOT_BASE_S), 1_800.0));
        assert!(close(book.value(items::PC_ON_S), 1_850.0));

        let book = stored(1_700.0, 1_000.0, None);
        let untold = run(&book, None, marker_failed(), 10, 110);
        assert_eq!(untold.and_then(|r| r.boot), None);
        run(&book, None, marker_failed(), 110, 210);
        assert!(close(book.value(items::PC_ON_S), 1_900.0));
        assert!(close(book.value(items::OS_BOOTS), 0.0));
    }

    /// A record of a boot that could not be told leaves the next start, told by its
    /// identity, counting what it watches rather than moving the base.
    #[test]
    fn after_a_boot_that_could_not_be_told_a_start_only_watches() {
        let untold = PcBoot::new(None, 1_000.0);
        let (host, record) = tell_boot(Some(&untold), 1_000.0, Ok("y".into()), BootCheck::NewBoot);
        assert!(matches!(host, BootCheck::Unknown(_)));
        assert_eq!(record, Some(HostBoot::Told("y".into())));
    }

    /// A record beside another base than the store holds was left behind by a build
    /// that moves the base without one: the marker that build keeps tells the boot.
    #[test]
    fn a_record_beside_another_base_gives_way_to_the_marker() {
        let left = PcBoot::new(Some("y".into()), 1_000.0);
        let (host, _) = tell_boot(Some(&left), 1_800.0, Ok("z".into()), BootCheck::SameBoot);
        assert_eq!(host, BootCheck::SameBoot);
        let (host, _) = tell_boot(Some(&left), 1_000.0, Ok("z".into()), BootCheck::SameBoot);
        assert_eq!(host, BootCheck::NewBoot);
    }

    /// Where the OS gives no identity, the marker tells the boot and a told start
    /// leaves the record as it is.
    #[test]
    fn without_an_identity_the_marker_tells_and_only_an_untold_start_is_recorded() {
        let (host, record) = tell_boot(None, 0.0, Err("none".into()), BootCheck::NewBoot);
        assert_eq!((host, record), (BootCheck::NewBoot, None));
        let (_, record) = tell_boot(None, 0.0, Err("none".into()), marker_failed());
        assert_eq!(record, Some(HostBoot::Untold));
    }

    #[test]
    fn only_a_new_boot_moves_the_base_up_to_the_time_on() {
        let book = CounterBook::default();
        book.add(items::PC_ON_S, 700.0);
        count_start(&book, &BootCheck::SameBoot);
        count_start(&book, &BootCheck::Unknown("no boot id".into()));
        assert!(close(book.value(items::PC_ON_BOOT_BASE_S), 0.0));
        count_start(&book, &BootCheck::NewBoot);
        assert!(close(book.value(items::PC_ON_BOOT_BASE_S), 700.0));
    }

    #[tokio::test]
    async fn starts_go_on_from_the_store_in_the_data_directory() {
        let path = std::env::temp_dir().join(format!("probe-lifetime-{}", std::process::id()));
        let dir = DataDir::at(path.clone()).unwrap();
        for _ in 0..2 {
            let lifetime = start(&dir).await.unwrap();
            lifetime
                .store
                .commit_counters(&probe_recording::CounterSnapshot::new(
                    vec![probe_recording::CounterValue::new(
                        items::SERVER_STARTS.name,
                        lifetime.book.value(items::SERVER_STARTS),
                        items::SERVER_STARTS.unit,
                        items::SERVER_STARTS.source,
                    )],
                    Vec::new(),
                    0,
                ))
                .await
                .unwrap();
        }
        let lifetime = start(&dir).await.unwrap();
        assert!(close(lifetime.book.value(items::SERVER_STARTS), 3.0));
        drop(lifetime);
        let _ = std::fs::remove_dir_all(&path);
    }

    /// The charge the last run left under way is closed by this run's writer, before
    /// it saves any charge of its own.
    #[tokio::test]
    async fn a_start_closes_the_charge_the_last_run_left_under_way() {
        use probe_recording::{ChargeEnd, ChargeRecord};

        let path =
            std::env::temp_dir().join(format!("probe-lifetime-charge-{}", std::process::id()));
        let dir = DataDir::at(path.clone()).unwrap();
        start(&dir)
            .await
            .unwrap()
            .store
            .save_charge(None, &ChargeRecord::new(1, 2, ChargeEnd::UnderWay), 10)
            .await
            .unwrap();
        let lifetime = start(&dir).await.unwrap();
        let charges = lifetime.store.charges(10).await.unwrap();
        assert_eq!(charges[0].end, ChargeEnd::UnderWay, "until the writer runs");
        let writer = crate::counters::spawn(
            Arc::new(lifetime.store.clone()),
            Arc::clone(&lifetime.book),
            std::time::Duration::from_hours(1),
            |_| {},
            || {},
        );
        writer.join().await;
        let charges = lifetime.store.charges(10).await.unwrap();
        assert_eq!(charges[0].end, ChargeEnd::CutShort);
        drop(lifetime);
        let _ = std::fs::remove_dir_all(&path);
    }
}

//! The robot's lifetime counters at start-up: open the store in the data directory,
//! read what it holds and count this start.
//!
//! Every start of the drive server counts one, and a start that is the first since
//! the host booted counts one boot of the host as well — told by the per-boot value
//! the operating system keeps, as the agent tells it — and moves the base the
//! computer's time on is counted from in this boot up to that time as it stands. A
//! host boot that cannot be told is not counted: guessing would count a restart as a
//! boot, and a base moved on a restart would count the boot's time again. See
//! ADR-091.

use std::sync::Arc;

use crate::counters::{CounterBook, items};
use crate::sampler::PcTime;
use probe_maintenance_sqlite::SqliteStore;
use probe_recording::MaintenanceStore;
use probe_system::boot::{BootCheck, check_boot};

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
    let book = Arc::new(CounterBook::new(stored));
    let pc = count_start(&book, &check_boot(dir.path(), &dir.boot_marker()));
    Ok(Lifetime { store, book, pc })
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

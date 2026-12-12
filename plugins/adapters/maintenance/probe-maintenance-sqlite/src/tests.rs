use super::*;

/// A database file in a directory of its own, removed when dropped.
struct TempDb {
    dir: std::path::PathBuf,
}

impl TempDb {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "probe-maintenance-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn path(&self) -> std::path::PathBuf {
        self.dir.join("robot.sqlite")
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn counter(item: &str, value: f64) -> CounterValue {
    CounterValue::new(item, value, "count", "robot")
}

fn snapshot(robot: &[(&str, f64)], parts: &[(&str, &[(&str, f64)])]) -> CounterSnapshot {
    CounterSnapshot::new(
        robot.iter().map(|(i, v)| counter(i, *v)).collect(),
        parts
            .iter()
            .map(|(name, values)| {
                PartCounters::new(
                    PartKey::new(*name, None),
                    values.iter().map(|(i, v)| counter(i, *v)).collect(),
                )
            })
            .collect(),
        1_000,
    )
}

fn value(values: &[CounterValue], item: &str) -> f64 {
    values
        .iter()
        .find(|v| v.item == item)
        .map_or(f64::NAN, |v| v.value)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < f64::EPSILON
}

#[tokio::test]
async fn upsert_then_get_roundtrip() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .upsert(&[MaintenanceRecord::new("lift-1", 12.5, 7, 1, 1_000)])
        .await
        .unwrap();
    let got = store.get("lift-1").unwrap().expect("row present");
    assert!((got.total_hours - 12.5).abs() < f64::EPSILON);
    assert_eq!(got.cycle_count, 7);
    assert_eq!(got.error_count, 1);
    assert_eq!(got.timestamp_ms, 1_000);
    assert_eq!(store.count().unwrap(), 1);
}

#[tokio::test]
async fn upsert_is_latest_wins_per_device() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .upsert(&[MaintenanceRecord::new("lift-1", 1.0, 1, 0, 100)])
        .await
        .unwrap();
    store
        .upsert(&[MaintenanceRecord::new("lift-1", 2.0, 4, 1, 200)])
        .await
        .unwrap();
    assert_eq!(store.count().unwrap(), 1);
    let got = store.get("lift-1").unwrap().unwrap();
    assert_eq!(got.cycle_count, 4);
    assert_eq!(got.timestamp_ms, 200);
}

#[tokio::test]
async fn upsert_batch_multiple_devices() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .upsert(&[
            MaintenanceRecord::new("lift-1", 1.0, 1, 0, 100),
            MaintenanceRecord::new("bms-1", 50.0, 0, 3, 100),
        ])
        .await
        .unwrap();
    assert_eq!(store.count().unwrap(), 2);
    assert_eq!(store.get("bms-1").unwrap().unwrap().error_count, 3);
}

#[tokio::test]
async fn get_missing_device_is_none() {
    let store = SqliteStore::open_in_memory().unwrap();
    assert!(store.get("nope").unwrap().is_none());
}

#[tokio::test]
async fn rejects_empty_device_id_without_writing() {
    let store = SqliteStore::open_in_memory().unwrap();
    assert_eq!(
        store
            .upsert(&[MaintenanceRecord::new("", 0.0, 0, 0, 0)])
            .await,
        Err(MaintenanceError::EmptyDeviceId),
    );
    assert_eq!(store.count().unwrap(), 0);
}

#[tokio::test]
async fn empty_batch_is_noop() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.upsert(&[]).await.unwrap();
    assert_eq!(store.count().unwrap(), 0);
}

#[tokio::test]
async fn a_new_store_holds_nothing_and_has_reported_nothing() {
    let store = SqliteStore::open_in_memory().unwrap();
    let stored = store.load_counters().await.unwrap();
    assert!(stored.never_reported());
    assert!(stored.counters.robot.is_empty());
    assert!(stored.counters.parts.is_empty());
}

#[tokio::test]
async fn counters_read_back_after_reopening_the_file() {
    let db = TempDb::new("reopen");
    {
        let store = SqliteStore::open(db.path()).unwrap();
        store
            .commit_counters(&snapshot(
                &[("server_starts", 3.0)],
                &[("brake", &[("cycles", 40.0)])],
            ))
            .await
            .unwrap();
    }
    let store = SqliteStore::open(db.path()).unwrap();
    let stored = store.load_counters().await.unwrap();
    assert!(close(value(&stored.counters.robot, "server_starts"), 3.0));
    assert_eq!(stored.counters.parts.len(), 1);
    assert_eq!(stored.counters.parts[0].part, PartKey::new("brake", None));
    assert!(close(
        value(&stored.counters.parts[0].values, "cycles"),
        40.0
    ));
}

#[tokio::test]
async fn the_file_writes_ahead_and_syncs_every_commit() {
    let db = TempDb::new("pragmas");
    let store = SqliteStore::open(db.path()).unwrap();
    let guard = store.conn.lock().unwrap();
    let mode: String = guard
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    let sync: i64 = guard
        .query_row("PRAGMA synchronous", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    assert_eq!(sync, 2, "FULL");
}

#[tokio::test]
async fn a_lower_value_never_overwrites_a_committed_one() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .commit_counters(&snapshot(
            &[("estops", 5.0)],
            &[("brake", &[("cycles", 9.0)])],
        ))
        .await
        .unwrap();
    store
        .commit_counters(&snapshot(
            &[("estops", 2.0)],
            &[("brake", &[("cycles", 1.0)])],
        ))
        .await
        .unwrap();
    let stored = store.load_counters().await.unwrap().counters;
    assert!(close(value(&stored.robot, "estops"), 5.0));
    assert!(close(value(&stored.parts[0].values, "cycles"), 9.0));
}

#[tokio::test]
async fn a_replaced_part_keeps_its_counts_and_the_new_one_starts_from_zero() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .commit_counters(&snapshot(&[], &[("brake", &[("cycles", 900.0)])]))
        .await
        .unwrap();
    let row = MaintenanceStore::replace_part(
        &store,
        "brake",
        None,
        &ChainCommand::new("r-1", 2_000),
        Box::new(|link| format!("replace {}", link.seq).into_bytes()),
    )
    .await
    .unwrap();
    assert_eq!(
        (row.seq, row.kind.as_str(), row.at_ms),
        (1, KIND_PART_REPLACED, 2_000)
    );
    assert_eq!(row.body, b"replace 1");
    let stored = store.load_counters().await.unwrap();
    assert!(
        stored.counters.parts[0].values.is_empty(),
        "the new part has counted nothing"
    );
    store
        .commit_counters(&snapshot(&[], &[("brake", &[("cycles", 3.0)])]))
        .await
        .unwrap();
    let stored = store.load_counters().await.unwrap();
    assert!(close(
        value(&stored.counters.parts[0].values, "cycles"),
        3.0
    ));

    let guard = store.conn.lock().unwrap();
    let retired: (f64, i64) = guard
        .query_row(
            "SELECT c.value, p.retired_seq FROM part p JOIN part_counter c ON c.part_id = p.id \
             WHERE p.name = 'brake' AND p.retired_ms IS NOT NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(
        close(retired.0, 900.0),
        "the old part keeps what it counted"
    );
    assert_eq!(retired.1, 1, "the retirement names its chain row");
}

#[tokio::test]
async fn a_part_reporting_another_serial_waits_for_its_replacement() {
    let store = SqliteStore::open_in_memory().unwrap();
    let with_serial = |serial: &str, cycles: f64| {
        CounterSnapshot::new(
            vec![counter("server_starts", cycles)],
            vec![PartCounters::new(
                PartKey::new("bms", Some(serial.to_owned())),
                vec![counter("cycles", cycles)],
            )],
            0,
        )
    };
    store
        .commit_counters(&with_serial("A1", 10.0))
        .await
        .unwrap();
    store
        .commit_counters(&with_serial("B2", 20.0))
        .await
        .unwrap();
    let stored = store.load_counters().await.unwrap().counters;
    assert!(
        close(value(&stored.robot, "server_starts"), 20.0),
        "the rest commits"
    );
    assert_eq!(stored.parts[0].part.serial.as_deref(), Some("A1"));
    assert!(close(value(&stored.parts[0].values, "cycles"), 10.0));
}

#[tokio::test]
async fn a_baseline_copies_the_values_and_clears_nothing() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .commit_counters(&snapshot(
            &[("odometer", 1_500.0)],
            &[("brake", &[("cycles", 70.0)])],
        ))
        .await
        .unwrap();
    let head = MaintenanceStore::set_baseline(
        &store,
        &ChainCommand::new("b-1", 5_000),
        Box::new(|_| b"baseline".to_vec()),
    )
    .await
    .unwrap();
    assert_eq!(head.kind, KIND_BASELINE);
    let stored = store.load_counters().await.unwrap().counters;
    assert!(close(value(&stored.robot, "odometer"), 1_500.0));
    let guard = store.conn.lock().unwrap();
    let copied: i64 = guard
        .query_row(
            "SELECT COUNT(*) FROM baseline_value WHERE seq = ?1",
            [i64_from_u64(head.seq)],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(copied, 2);
}

#[tokio::test]
async fn chain_rows_link_by_the_hash_of_the_row_before() {
    let store = SqliteStore::open_in_memory().unwrap();
    for n in 0..3 {
        store
            .append_chain(KIND_REPORT, n, move |link| {
                format!("{} {}", link.seq, hex(&link.prev_hash)).into_bytes()
            })
            .await
            .unwrap();
    }
    let rows = store.chain_after(0, usize::MAX).await.unwrap();
    assert_eq!(rows.iter().map(|r| r.seq).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(rows[0].prev_hash, [0; 32]);
    for pair in rows.windows(2) {
        assert_eq!(pair[1].prev_hash, pair[0].hash);
    }
    for row in &rows {
        let digest: [u8; 32] = Sha256::digest(&row.body).into();
        assert_eq!(row.hash, digest);
    }
    assert_eq!(store.chain_after(2, usize::MAX).await.unwrap().len(), 1);
    let first_two = store.chain_after(0, 2).await.unwrap();
    assert_eq!(
        first_two.iter().map(|r| r.seq).collect::<Vec<_>>(),
        [1, 2],
        "the limit keeps the oldest rows"
    );
    let head = store.load_counters().await.unwrap().chain_head.unwrap();
    assert_eq!((head.seq, head.hash), (3, rows[2].hash));
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Rewrites the file's schema marks as a later build would.
fn mark_schema(path: &std::path::Path, version: i64, min_reader: i64) {
    let conn = Connection::open(path).unwrap();
    conn.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'schema_version'",
        [version],
    )
    .unwrap();
    conn.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'min_reader'",
        [min_reader],
    )
    .unwrap();
}

fn schema_marks(path: &std::path::Path) -> (i64, i64) {
    let conn = Connection::open(path).unwrap();
    let get = |key: &str| -> i64 {
        conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .unwrap()
    };
    (get("schema_version"), get("min_reader"))
}

#[tokio::test]
async fn a_rollback_reads_a_later_schema_it_can_read_and_keeps_its_marks() {
    let db = TempDb::new("rollback");
    SqliteStore::open(db.path())
        .unwrap()
        .commit_counters(&snapshot(&[("server_starts", 7.0)], &[]))
        .await
        .unwrap();
    mark_schema(&db.path(), SCHEMA_VERSION + 1, MIN_READER);
    let store = SqliteStore::open(db.path()).unwrap();
    let stored = store.load_counters().await.unwrap().counters;
    assert!(close(value(&stored.robot, "server_starts"), 7.0));
    drop(store);
    assert_eq!(schema_marks(&db.path()), (SCHEMA_VERSION + 1, MIN_READER));
}

#[tokio::test]
async fn a_schema_this_build_cannot_read_is_refused_and_left_as_it_was() {
    let db = TempDb::new("refuse");
    SqliteStore::open(db.path())
        .unwrap()
        .commit_counters(&snapshot(&[("server_starts", 7.0)], &[]))
        .await
        .unwrap();
    mark_schema(&db.path(), SCHEMA_VERSION + 1, SCHEMA_VERSION + 1);
    assert!(matches!(
        SqliteStore::open(db.path()),
        Err(MaintenanceError::Store(_))
    ));
    assert_eq!(
        schema_marks(&db.path()),
        (SCHEMA_VERSION + 1, SCHEMA_VERSION + 1)
    );
    let conn = Connection::open(db.path()).unwrap();
    let starts: f64 = conn
        .query_row(
            "SELECT value FROM robot_counter WHERE item = 'server_starts'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(close(starts, 7.0));
}

/// What one counter commit writes to the log, in bytes: a robot of the size the
/// counters reach (thirteen counters of its own, ten parts of three), every value
/// changed. Checkpoints are held off so the log holds every frame.
fn wal_bytes_per_commit(db: &TempDb) -> u64 {
    let robot: Vec<(String, f64)> = (0..13).map(|i| (format!("item_{i}"), 0.0)).collect();
    let parts: Vec<String> = (0..10).map(|i| format!("device_{i}")).collect();
    let batch = |n: f64| {
        CounterSnapshot::new(
            robot.iter().map(|(i, _)| counter(i, n)).collect(),
            parts
                .iter()
                .map(|p| {
                    PartCounters::new(
                        PartKey::new(p.clone(), None),
                        (0..3).map(|i| counter(&format!("c{i}"), n)).collect(),
                    )
                })
                .collect(),
            0,
        )
    };
    let store = SqliteStore::open(db.path()).unwrap();
    store
        .conn
        .lock()
        .unwrap()
        .pragma_update(None, "wal_autocheckpoint", 0)
        .unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    rt.block_on(store.commit_counters(&batch(1.0))).unwrap();
    let wal = db.dir.join("robot.sqlite-wal");
    let before = std::fs::metadata(&wal).unwrap().len();
    for n in 2..12 {
        rt.block_on(store.commit_counters(&batch(f64::from(n))))
            .unwrap();
    }
    (std::fs::metadata(&wal).unwrap().len() - before) / 10
}

#[test]
fn a_counter_commit_writes_a_few_pages() {
    let db = TempDb::new("wal");
    let bytes = wal_bytes_per_commit(&db);
    eprintln!("bytes per commit: {bytes}");
    // A log frame is a page and its 24-byte header.
    assert!(bytes <= 3 * (4096 + 24), "{bytes} bytes per commit");
}

fn charge(started_ms: u64, end: ChargeEnd) -> ChargeRecord {
    let mut charge = ChargeRecord::new(started_ms, started_ms + 60_000, end);
    charge.flow_s = 55.0;
    charge.span_s = 60.0;
    charge.charge_ah = 0.5;
    charge.start_soc = 0.25;
    charge.end_soc = 0.75;
    charge.max_cell_temp_c = Some(31.5);
    charge
}

#[tokio::test]
async fn a_charge_under_way_is_saved_over_its_row_until_it_ends() {
    let store = SqliteStore::open_in_memory().unwrap();
    let row = store
        .save_charge(None, &charge(1_000, ChargeEnd::UnderWay), 10)
        .await
        .unwrap();
    let mut ended = charge(1_000, ChargeEnd::Stopped);
    ended.charge_ah = 0.75;
    ended.max_cell_temp_c = None;
    assert_eq!(store.save_charge(Some(row), &ended, 10).await.unwrap(), row);
    assert_eq!(store.charges(10).await.unwrap(), [ended]);
}

#[tokio::test]
async fn the_newest_ended_charges_are_kept_and_one_under_way_always() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .save_charge(None, &charge(0, ChargeEnd::UnderWay), 2)
        .await
        .unwrap();
    for started in 1..=4 {
        store
            .save_charge(None, &charge(started, ChargeEnd::Stopped), 2)
            .await
            .unwrap();
    }
    let kept: Vec<(u64, ChargeEnd)> = store
        .charges(10)
        .await
        .unwrap()
        .iter()
        .map(|c| (c.started_ms, c.end))
        .collect();
    assert_eq!(
        kept,
        [
            (4, ChargeEnd::Stopped),
            (3, ChargeEnd::Stopped),
            (0, ChargeEnd::UnderWay)
        ]
    );
}

#[tokio::test]
async fn a_charge_the_last_run_left_under_way_reads_cut_short_after_a_restart() {
    let db = TempDb::new("charge-restart");
    SqliteStore::open(db.path())
        .unwrap()
        .save_charge(None, &charge(1_000, ChargeEnd::UnderWay), 10)
        .await
        .unwrap();
    let store = SqliteStore::open(db.path()).unwrap();
    assert_eq!(store.close_open_charges().await.unwrap(), 1);
    assert_eq!(store.close_open_charges().await.unwrap(), 0);
    let cut = charge(1_000, ChargeEnd::CutShort);
    assert_eq!(store.charges(10).await.unwrap(), [cut]);
}

/// A store a build before the charge records wrote: the table comes with the new
/// schema, the counters stay, and the marks still let that build read the file.
#[tokio::test]
async fn a_store_of_the_first_schema_takes_the_charge_records_and_stays_readable_by_it() {
    let db = TempDb::new("schema-1");
    SqliteStore::open(db.path())
        .unwrap()
        .commit_counters(&snapshot(&[("server_starts", 7.0)], &[]))
        .await
        .unwrap();
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch("DROP TABLE charge").unwrap();
    }
    mark_schema(&db.path(), 1, 1);
    let store = SqliteStore::open(db.path()).unwrap();
    let stored = store.load_counters().await.unwrap().counters;
    assert!(close(value(&stored.robot, "server_starts"), 7.0));
    store
        .save_charge(None, &charge(1_000, ChargeEnd::Stopped), 10)
        .await
        .unwrap();
    drop(store);
    assert_eq!(
        schema_marks(&db.path()),
        (SCHEMA_VERSION, 1),
        "schema 1 still reads it"
    );
}

/// The boot the time-on base belongs to is committed with the counters, and a
/// commit that carries none leaves the one held.
#[tokio::test]
async fn the_boot_of_the_time_on_base_goes_with_the_counters() {
    let db = TempDb::new("pc-boot");
    let store = SqliteStore::open(db.path()).unwrap();
    assert_eq!(store.load_counters().await.unwrap().counters.pc_boot, None);
    let told = PcBoot::new(Some("boot-a".to_owned()), 1_700.0);
    store
        .commit_counters(
            &snapshot(&[("pc_on_boot_base_s", 1_700.0)], &[]).with_pc_boot(told.clone()),
        )
        .await
        .unwrap();
    store
        .commit_counters(&snapshot(&[("server_starts", 2.0)], &[]))
        .await
        .unwrap();
    drop(store);
    let store = SqliteStore::open(db.path()).unwrap();
    assert_eq!(
        store.load_counters().await.unwrap().counters.pc_boot,
        Some(told)
    );
    let untold = PcBoot::new(None, 1_810.0);
    store
        .commit_counters(&snapshot(&[], &[]).with_pc_boot(untold.clone()))
        .await
        .unwrap();
    assert_eq!(
        store.load_counters().await.unwrap().counters.pc_boot,
        Some(untold)
    );
}

/// A store a build before the boot record wrote takes the table, holds no record,
/// and stays readable by that build.
#[tokio::test]
async fn a_store_of_the_second_schema_takes_the_boot_record_and_stays_readable_by_it() {
    let db = TempDb::new("schema-2");
    SqliteStore::open(db.path())
        .unwrap()
        .commit_counters(&snapshot(&[("server_starts", 7.0)], &[]))
        .await
        .unwrap();
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch("DROP TABLE pc_boot").unwrap();
    }
    mark_schema(&db.path(), 2, 1);
    let store = SqliteStore::open(db.path()).unwrap();
    let stored = store.load_counters().await.unwrap().counters;
    assert!(close(value(&stored.robot, "server_starts"), 7.0));
    assert_eq!(stored.pc_boot, None);
    drop(store);
    assert_eq!(
        schema_marks(&db.path()),
        (SCHEMA_VERSION, 1),
        "schema 2 still reads it"
    );
}

/// A store a build before the commands' request ids wrote takes the table, holds
/// no command, and stays readable by that build.
#[tokio::test]
async fn a_store_of_the_third_schema_takes_the_command_table_and_stays_readable_by_it() {
    let db = TempDb::new("schema-3");
    SqliteStore::open(db.path())
        .unwrap()
        .commit_counters(&snapshot(&[("server_starts", 7.0)], &[]))
        .await
        .unwrap();
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch("DROP TABLE command").unwrap();
    }
    mark_schema(&db.path(), 3, 1);
    let store = SqliteStore::open(db.path()).unwrap();
    assert!(store.command_rows("r-1").await.unwrap().is_empty());
    drop(store);
    assert_eq!(
        schema_marks(&db.path()),
        (SCHEMA_VERSION, 1),
        "schema 3 still reads it"
    );
}

/// A command's rows are kept under its request id, the rows it made before the
/// one written last included, and found by it; another id finds none.
#[tokio::test]
async fn a_command_keeps_its_rows_under_its_request_id() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .commit_counters(&snapshot(&[], &[("brake", &[("cycles", 900.0)])]))
        .await
        .unwrap();
    let report = store
        .append_report(1_000, Box::new(|_| b"last counts".to_vec()))
        .await
        .unwrap();
    let replaced = MaintenanceStore::replace_part(
        &store,
        "brake",
        Some("SN-2".to_owned()),
        &ChainCommand::new("r-1", 2_000).since(report.seq),
        Box::new(|_| b"replaced".to_vec()),
    )
    .await
    .unwrap();
    assert_eq!(
        store.command_rows("r-1").await.unwrap(),
        [report.clone(), replaced.clone()]
    );
    assert!(store.command_rows("r-2").await.unwrap().is_empty());

    let baseline = MaintenanceStore::set_baseline(
        &store,
        &ChainCommand::new("b-1", 3_000),
        Box::new(|_| b"baseline".to_vec()),
    )
    .await
    .unwrap();
    assert_eq!(store.command_rows("b-1").await.unwrap(), [baseline]);
    let current = store.load_counters().await.unwrap().counters;
    assert_eq!(current.parts[0].part.serial.as_deref(), Some("SN-2"));
}

/// A command's shape is kept with its request id and read back by it; a command
/// kept without one, and an id never carried out, read as none.
#[tokio::test]
async fn a_command_keeps_its_shape_under_its_request_id() {
    let store = SqliteStore::open_in_memory().unwrap();
    MaintenanceStore::set_baseline(
        &store,
        &ChainCommand::new("b-1", 1_000).shaped("baseline"),
        Box::new(|_| b"baseline".to_vec()),
    )
    .await
    .unwrap();
    MaintenanceStore::set_baseline(
        &store,
        &ChainCommand::new("b-2", 2_000),
        Box::new(|_| b"baseline".to_vec()),
    )
    .await
    .unwrap();
    assert_eq!(
        store.command_shape("b-1").await.unwrap().as_deref(),
        Some("baseline")
    );
    assert_eq!(store.command_shape("b-2").await.unwrap(), None);
    assert_eq!(store.command_shape("b-3").await.unwrap(), None);
}

/// A store whose command table a build before the commands' shapes made gets the
/// shape column as it opens: its commands stay found, without a shape, and a new
/// one keeps its shape.
#[tokio::test]
async fn a_store_of_the_fourth_schema_takes_the_shape_column() {
    let db = TempDb::new("schema-4");
    {
        let store = SqliteStore::open(db.path()).unwrap();
        MaintenanceStore::set_baseline(
            &store,
            &ChainCommand::new("b-1", 1_000),
            Box::new(|_| b"baseline".to_vec()),
        )
        .await
        .unwrap();
    }
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch("ALTER TABLE command DROP COLUMN shape")
            .unwrap();
    }
    mark_schema(&db.path(), 4, 1);
    let store = SqliteStore::open(db.path()).unwrap();
    assert_eq!(store.command_rows("b-1").await.unwrap().len(), 1);
    assert_eq!(store.command_shape("b-1").await.unwrap(), None);
    MaintenanceStore::set_baseline(
        &store,
        &ChainCommand::new("b-2", 2_000).shaped("baseline"),
        Box::new(|_| b"baseline".to_vec()),
    )
    .await
    .unwrap();
    assert_eq!(
        store.command_shape("b-2").await.unwrap().as_deref(),
        Some("baseline")
    );
    drop(store);
    assert_eq!(schema_marks(&db.path()), (SCHEMA_VERSION, 1));
}

/// A copy without its chain's row 1 hash is refused: the store cannot tell it
/// from a later row of its own chain, as on a disk cloned from the controller
/// before, whose counts the copy holds already. Nothing is written.
#[tokio::test]
async fn a_copy_whose_first_row_is_not_known_is_refused() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .commit_counters(&snapshot(&[("server_starts", 40.0)], &[]))
        .await
        .unwrap();
    for at in [1_000, 2_000, 3_000, 4_000] {
        store
            .append_report(at, Box::new(|_| b"cloned report".to_vec()))
            .await
            .unwrap();
    }
    let refused = MaintenanceStore::restore_counters(
        &store,
        &RestoredFrom::new(5, [5; 32]),
        &snapshot(&[("server_starts", 90.0)], &[]),
        &ChainCommand::new("x-1", 5_000),
        Box::new(|_| b"restored".to_vec()),
    )
    .await;
    assert!(
        matches!(refused, Err(MaintenanceError::Refused(_))),
        "{refused:?}"
    );
    assert_eq!(store.chain_after(0, usize::MAX).await.unwrap().len(), 4);
    assert!(store.command_rows("x-1").await.unwrap().is_empty());
    let counters = store.load_counters().await.unwrap().counters;
    assert!((counters.robot[0].value - 40.0).abs() < f64::EPSILON);
}

/// A restore sets the store's own reports aside, kept and naming the restored row,
/// commits the added values, and goes on from the copy's row; the store then
/// refuses a second copy.
#[tokio::test]
async fn a_restore_sets_the_fresh_chain_aside_and_goes_on_from_the_copy() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .commit_counters(&snapshot(&[("server_starts", 2.0)], &[]))
        .await
        .unwrap();
    for at in [1_000, 2_000] {
        store
            .append_report(at, Box::new(|_| b"own report".to_vec()))
            .await
            .unwrap();
    }
    let from = RestoredFrom::new(40, [9; 32]).first_hash([1; 32]);
    let restored = MaintenanceStore::restore_counters(
        &store,
        &from,
        &snapshot(&[("server_starts", 7.0)], &[]),
        &ChainCommand::new("x-1", 3_000).shaped("restore"),
        Box::new(|_| b"restored".to_vec()),
    )
    .await
    .unwrap();
    assert_eq!((restored.seq, restored.prev_hash), (41, [9; 32]));
    assert_eq!(restored.kind, KIND_RESTORED);
    assert_eq!(
        store.chain_after(0, usize::MAX).await.unwrap(),
        std::slice::from_ref(&restored)
    );
    let set_aside: Vec<(i64, i64)> = {
        let conn = store.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT seq, restored_seq FROM chain_before_restore ORDER BY seq")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert_eq!(set_aside, [(1, 41), (2, 41)]);
    let counters = store.load_counters().await.unwrap().counters;
    assert!((counters.robot[0].value - 7.0).abs() < f64::EPSILON);
    assert_eq!(store.command_rows("x-1").await.unwrap(), [restored]);

    let again = MaintenanceStore::restore_counters(
        &store,
        &RestoredFrom::new(50, [8; 32]).first_hash([1; 32]),
        &snapshot(&[("server_starts", 9.0)], &[]),
        &ChainCommand::new("x-2", 4_000),
        Box::new(|_| b"again".to_vec()),
    )
    .await;
    assert!(
        matches!(again, Err(MaintenanceError::Refused(_))),
        "{again:?}"
    );
}

/// The same request id never writes twice: the second command adds no row and
/// retires no part, so a part is not replaced again by a repeated request.
#[tokio::test]
async fn a_repeated_request_id_writes_nothing() {
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .commit_counters(&snapshot(&[], &[("brake", &[("cycles", 900.0)])]))
        .await
        .unwrap();
    let command = ChainCommand::new("r-1", 2_000);
    MaintenanceStore::replace_part(
        &store,
        "brake",
        None,
        &command,
        Box::new(|_| b"replaced".to_vec()),
    )
    .await
    .unwrap();
    let again = MaintenanceStore::replace_part(
        &store,
        "brake",
        None,
        &command,
        Box::new(|_| b"replaced again".to_vec()),
    )
    .await;
    assert!(
        matches!(again, Err(MaintenanceError::Store(_))),
        "{again:?}"
    );
    assert_eq!(rows_after(&store, 0).await.len(), 1, "no second row");
    let guard = store.conn.lock().unwrap();
    let retired: i64 = guard
        .query_row(
            "SELECT COUNT(*) FROM part WHERE name = 'brake' AND retired_ms IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(retired, 1, "replaced once");
}

async fn rows_after(store: &SqliteStore, seq: u64) -> Vec<ChainRow> {
    store.chain_after(seq, usize::MAX).await.unwrap()
}

/// A body that records the identity its link carries, then its number: the row's
/// identity is its first 16 bytes.
fn identified(link: ChainLink) -> Vec<u8> {
    let mut body = link.chain_id.to_vec();
    body.extend(link.seq.to_be_bytes());
    body
}

fn identity_of(row: &ChainRow) -> [u8; 16] {
    row.body[..16].try_into().unwrap()
}

async fn report(store: &SqliteStore, at_ms: u64) -> ChainRow {
    store
        .append_report(at_ms, Box::new(identified))
        .await
        .unwrap()
}

/// The identity column of each row of `table`, by number.
fn identity_column(store: &SqliteStore, table: &str) -> Vec<(i64, Option<Vec<u8>>)> {
    let conn = store.conn.lock().unwrap();
    let mut stmt = conn
        .prepare(&format!("SELECT seq, chain_id FROM {table} ORDER BY seq"))
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// A chain's identity is picked when it starts, and every row after carries it
/// in its body and its column; another store picks another.
#[tokio::test]
async fn every_row_of_a_chain_carries_the_identity_picked_at_its_start() {
    let store = SqliteStore::open_in_memory().unwrap();
    let rows = [
        report(&store, 1_000).await,
        report(&store, 2_000).await,
        report(&store, 3_000).await,
    ];
    let id = identity_of(&rows[0]);
    assert_ne!(id, [0; 16]);
    assert!(rows.iter().all(|r| identity_of(r) == id));
    assert!(
        identity_column(&store, "chain")
            .iter()
            .all(|(_, c)| c.as_deref() == Some(id.as_slice()))
    );
    let other = SqliteStore::open_in_memory().unwrap();
    assert_ne!(identity_of(&report(&other, 1_000).await), id);
}

/// A store kept before identities takes the column, leaves its rows as they were,
/// and picks one with its next row, which goes on from the last of them; the rows
/// after carry the same.
#[tokio::test]
async fn a_store_of_the_sixth_schema_picks_an_identity_with_its_next_row() {
    let db = TempDb::new("schema-6");
    let kept = {
        let store = SqliteStore::open(db.path()).unwrap();
        [report(&store, 1_000).await, report(&store, 2_000).await]
    };
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch(
            "ALTER TABLE chain DROP COLUMN chain_id; \
             ALTER TABLE chain_before_restore DROP COLUMN chain_id; \
             DROP TABLE chain_start;",
        )
        .unwrap();
    }
    mark_schema(&db.path(), 6, 1);
    let store = SqliteStore::open(db.path()).unwrap();
    assert_eq!(rows_after(&store, 0).await, kept, "rows kept as they were");
    assert!(
        identity_column(&store, "chain")
            .iter()
            .all(|(_, c)| c.is_none())
    );
    let next = report(&store, 3_000).await;
    assert_eq!((next.seq, next.prev_hash), (3, kept[1].hash));
    let id = identity_of(&next);
    assert_ne!(
        id,
        identity_of(&kept[1]),
        "a new identity, not the old body's bytes"
    );
    assert_eq!(identity_of(&report(&store, 4_000).await), id);
    drop(store);
    assert_eq!(schema_marks(&db.path()), (SCHEMA_VERSION, 1));
}

/// A restored row and the rows after it carry the copy's identity; the rows set
/// aside keep their own. With none known, a new one is picked, not the store's own.
#[tokio::test]
async fn a_restore_goes_on_under_the_copys_identity_or_a_new_one() {
    let store = SqliteStore::open_in_memory().unwrap();
    let own = identity_of(&report(&store, 1_000).await);
    let copy_id = [0x5a; 16];
    let restored = MaintenanceStore::restore_counters(
        &store,
        &RestoredFrom::new(40, [9; 32])
            .first_hash([1; 32])
            .chain_id(copy_id),
        &snapshot(&[("server_starts", 7.0)], &[]),
        &ChainCommand::new("x-1", 2_000),
        Box::new(identified),
    )
    .await
    .unwrap();
    assert_eq!(identity_of(&restored), copy_id);
    assert_eq!(identity_of(&report(&store, 3_000).await), copy_id);
    assert_eq!(
        identity_column(&store, "chain_before_restore"),
        [(1, Some(own.to_vec()))]
    );

    let unknown = SqliteStore::open_in_memory().unwrap();
    let own = identity_of(&report(&unknown, 1_000).await);
    let restored = MaintenanceStore::restore_counters(
        &unknown,
        &RestoredFrom::new(40, [9; 32]).first_hash([1; 32]),
        &snapshot(&[("server_starts", 7.0)], &[]),
        &ChainCommand::new("x-1", 2_000),
        Box::new(identified),
    )
    .await
    .unwrap();
    let picked = identity_of(&restored);
    assert!(picked != own && picked != [0; 16]);
    assert_eq!(identity_of(&report(&unknown, 3_000).await), picked);
}

/// A copy of the chain the store holds is told by its identity, row 1 hash or not:
/// refused, nothing written.
#[tokio::test]
async fn a_copy_of_the_chain_the_store_holds_is_refused_by_its_identity() {
    let store = SqliteStore::open_in_memory().unwrap();
    let own = identity_of(&report(&store, 1_000).await);
    report(&store, 2_000).await;
    let refused = MaintenanceStore::restore_counters(
        &store,
        &RestoredFrom::new(40, [9; 32]).chain_id(own),
        &snapshot(&[("server_starts", 7.0)], &[]),
        &ChainCommand::new("x-1", 3_000),
        Box::new(identified),
    )
    .await;
    assert!(
        matches!(refused, Err(MaintenanceError::Refused(_))),
        "{refused:?}"
    );
    assert_eq!(rows_after(&store, 0).await.len(), 2);
    assert!(store.command_rows("x-1").await.unwrap().is_empty());
}

/// A store whose row 1 carries an identity began a chain of its own, so a copy of
/// another identity is taken without its chain's row 1 hash. Row 1 kept before
/// identities still needs that hash.
#[tokio::test]
async fn another_identity_is_taken_without_the_first_row_hash_when_row_1_carries_one() {
    let store = SqliteStore::open_in_memory().unwrap();
    report(&store, 1_000).await;
    let taken = MaintenanceStore::restore_counters(
        &store,
        &RestoredFrom::new(40, [9; 32]).chain_id([0x5a; 16]),
        &snapshot(&[("server_starts", 7.0)], &[]),
        &ChainCommand::new("x-1", 2_000),
        Box::new(identified),
    )
    .await;
    assert!(taken.is_ok(), "{taken:?}");

    let older = SqliteStore::open_in_memory().unwrap();
    report(&older, 1_000).await;
    report(&older, 2_000).await;
    older
        .conn
        .lock()
        .unwrap()
        .execute("UPDATE chain SET chain_id = NULL WHERE seq = 1", [])
        .unwrap();
    let refused = MaintenanceStore::restore_counters(
        &older,
        &RestoredFrom::new(40, [9; 32]).chain_id([0x5a; 16]),
        &snapshot(&[("server_starts", 7.0)], &[]),
        &ChainCommand::new("x-1", 3_000),
        Box::new(identified),
    )
    .await;
    assert!(
        matches!(refused, Err(MaintenanceError::Refused(_))),
        "{refused:?}"
    );
}

/// A store names its chain's identity before its first row, the same after it is
/// opened again, and its first row carries it: a new controller announces the
/// identity its rows will have.
#[tokio::test]
async fn the_chain_identity_is_named_before_the_first_row_and_kept() {
    let db = TempDb::new("chain-start");
    let named = {
        let store = SqliteStore::open(db.path()).unwrap();
        let named = MaintenanceStore::chain_id(&store).await.unwrap();
        assert_eq!(MaintenanceStore::chain_id(&store).await.unwrap(), named);
        assert!(rows_after(&store, 0).await.is_empty());
        named
    };
    assert_ne!(named, [0; 16]);
    let store = SqliteStore::open(db.path()).unwrap();
    assert_eq!(MaintenanceStore::chain_id(&store).await.unwrap(), named);
    assert_eq!(identity_of(&report(&store, 1_000).await), named);
    assert_eq!(MaintenanceStore::chain_id(&store).await.unwrap(), named);
}

/// A restore that names the identity to go on with gives it to the restored row
/// and the rows after it, and the store names it from then on; whether the store
/// holds the copy's chain is still told by the copy's own identity.
#[tokio::test]
async fn a_restore_goes_on_under_the_identity_it_names() {
    let store = SqliteStore::open_in_memory().unwrap();
    let own = identity_of(&report(&store, 1_000).await);
    let (copy_id, go_on) = ([0x5a; 16], [0x77; 16]);
    let restored = MaintenanceStore::restore_counters(
        &store,
        &RestoredFrom::new(40, [9; 32])
            .chain_id(copy_id)
            .continue_chain_id(go_on),
        &snapshot(&[("server_starts", 7.0)], &[]),
        &ChainCommand::new("x-1", 2_000),
        Box::new(identified),
    )
    .await
    .unwrap();
    assert_eq!(identity_of(&restored), go_on);
    assert_eq!(MaintenanceStore::chain_id(&store).await.unwrap(), go_on);
    assert_eq!(identity_of(&report(&store, 3_000).await), go_on);

    let clone = SqliteStore::open_in_memory().unwrap();
    let held = identity_of(&report(&clone, 1_000).await);
    let refused = MaintenanceStore::restore_counters(
        &clone,
        &RestoredFrom::new(40, [9; 32])
            .chain_id(held)
            .continue_chain_id(go_on),
        &snapshot(&[("server_starts", 7.0)], &[]),
        &ChainCommand::new("x-1", 2_000),
        Box::new(identified),
    )
    .await;
    assert!(
        matches!(refused, Err(MaintenanceError::Refused(_))),
        "{refused:?}"
    );
    assert_eq!(MaintenanceStore::chain_id(&clone).await.unwrap(), held);
    assert_ne!(own, held);
}

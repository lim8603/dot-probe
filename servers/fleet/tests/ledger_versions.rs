//! Two fleets of different versions on one ledger (ADR-077): the ledger stays readable one version back, and a fleet that
//! cannot read it says so instead of taking over.
//!
//! Each test gets a database of its own beside `TEST_FLEET_DATABASE_URL`, so a
//! ledger made newer or unreadable here never reaches the shared suites.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use probe_fleet_server::ledger::Ledger;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions as _, Connection as _};
use std::str::FromStr as _;
use uuid::Uuid;

use common::db::database_url;

/// A fresh database next to the test database, dropped when the test ends.
struct Scratch {
    url: String,
    name: String,
    admin: PgConnectOptions,
}

impl Scratch {
    async fn new() -> Option<Self> {
        let url = database_url()?;
        let admin = PgConnectOptions::from_str(&url).unwrap();
        let name = format!("probe_fleet_versions_{}_test", Uuid::new_v4().simple());
        let mut conn = admin.connect().await.unwrap();
        sqlx::query(&format!("CREATE DATABASE {name}"))
            .execute(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();
        let (base, _) = url.rsplit_once('/').unwrap();
        Some(Self {
            url: format!("{base}/{name}"),
            name,
            admin,
        })
    }

    async fn drop_now(self) {
        let mut conn = self.admin.connect().await.unwrap();
        let _ = sqlx::query(&format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            self.name
        ))
        .execute(&mut conn)
        .await;
    }
}

#[tokio::test]
async fn a_fleet_runs_on_a_ledger_a_newer_version_migrated() {
    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    // A newer fleet applied a migration this build does not have.
    sqlx::query(
        "INSERT INTO _sqlx_migrations \
             (version, description, success, checksum, execution_time) \
         VALUES (99999, 'from a newer fleet', true, '\\x00', 0)",
    )
    .execute(ledger.pool())
    .await
    .unwrap();
    ledger.pool().close().await;

    let again = Ledger::connect(&scratch.url).await;
    scratch.drop_now().await;
    assert!(
        again.is_ok(),
        "an older fleet must still reach a ledger one version ahead: {:?}",
        again.err()
    );
}

/// The previous version still runs these statements against a ledger this build migrated:
/// its standby records the promotion when it takes the lease and gives the lease up when it
/// cannot, and its active fleet raises alarms from the rejoin rows. A table this build no
/// longer uses stays until a version that no reader needs has shipped.
#[tokio::test]
async fn the_previous_versions_statements_still_run_on_a_ledger_this_build_migrated() {
    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    let mut failures = Vec::new();
    for statement in [
        "INSERT INTO ledger.db_promotions (timeline, host, epoch, generation)          VALUES (('x' || substr(pg_walfile_name(pg_current_wal_lsn()), 1, 8))::bit(32)::bigint,                  'host-a', gen_random_uuid(), 1)          ON CONFLICT (timeline) DO NOTHING",
        "INSERT INTO ledger.db_rejoins (host, how, timeline_from, timeline_to, discarded_bytes)          VALUES ('host-b', 'rewind', 1, 2, 0)",
        "SELECT id, host, how, discarded_bytes, detail FROM ledger.db_rejoins          WHERE alarmed_at IS NULL ORDER BY id",
        "UPDATE ledger.db_rejoins SET alarmed_at = now() WHERE id = 1",
        "INSERT INTO ledger.robot_payload (robot_id, aboard, order_id, actor_sub, actor_role) \
         VALUES (gen_random_uuid(), true, NULL, NULL, NULL)",
    ] {
        if let Err(e) = sqlx::query(statement).execute(ledger.pool()).await {
            failures.push(format!("{statement}: {e}"));
        }
    }
    ledger.pool().close().await;
    scratch.drop_now().await;
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A ledger may have a later migration and lack an earlier one, which a build that numbered it
/// lower brings: it is applied all the same, and the ledger is whole.
#[tokio::test]
async fn a_migration_numbered_below_the_last_one_applied_is_applied_late() {
    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    for undone in [
        "DROP TABLE ledger.slot_payload",
        "DELETE FROM _sqlx_migrations WHERE version = 28",
    ] {
        sqlx::query(undone).execute(ledger.pool()).await.unwrap();
    }
    let newest: i64 = sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(ledger.pool())
        .await
        .unwrap();
    ledger.pool().close().await;
    let again = Ledger::connect(&scratch.url).await;
    let read = match &again {
        Ok(ledger) => ledger.slot_payloads().await.map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    if let Ok(ledger) = &again {
        ledger.pool().close().await;
    }
    scratch.drop_now().await;
    assert!(newest > 28, "{newest}");
    assert_eq!(read, Ok((Vec::new(), Vec::new())));
}

/// A fleet from before a stop could be one robot's reads the last one alone, and one from
/// before an order's destination could change delivers to the first. Neither may take this
/// ledger over; this build reads it.
#[tokio::test]
async fn a_fleet_that_would_misread_the_stops_or_the_orders_is_kept_off() {
    use probe_fleet_server::ledger::Compat;

    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    let needs: i64 = sqlx::query_scalar("SELECT min_reader FROM ledger.compat")
        .fetch_one(ledger.pool())
        .await
        .unwrap();
    let reads = ledger.compat().await.unwrap();
    ledger.pool().close().await;
    scratch.drop_now().await;
    let knows_both = 26;
    assert!(needs >= knows_both, "{needs}");
    assert_eq!(reads, Compat::Readable);
}

/// Terms short enough for a test: the lease lasts one second.
fn quick_terms() -> probe_fleet_server::lease::LeaseTerms {
    probe_fleet_server::lease::LeaseTerms::for_ttl(std::time::Duration::from_secs(1))
}

#[tokio::test]
async fn a_standby_too_old_for_the_ledger_says_so_and_never_takes_over() {
    use probe_fleet_server::lease::{self, StandbyEvent};
    use probe_fleet_server::ledger::Compat;

    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    // A newer fleet wrote what this build cannot read.
    sqlx::query("UPDATE ledger.compat SET min_reader = 999999")
        .execute(ledger.pool())
        .await
        .unwrap();

    let mut heard = Vec::new();
    let waited = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        lease::wait_for_lease(&ledger, Uuid::new_v4(), "old", quick_terms(), |event| {
            if let StandbyEvent::Compat(compat) = event {
                heard.push(compat);
            }
        }),
    )
    .await;
    let reads = probe_fleet_server::ledger::reads_up_to();
    let taken_while_too_old = waited.is_ok();
    let holder = ledger.lease_holder().await.unwrap();

    // Readable again (the ledger went back, or this build was updated): it takes over.
    sqlx::query("UPDATE ledger.compat SET min_reader = 1")
        .execute(ledger.pool())
        .await
        .unwrap();
    let taken = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        lease::wait_for_lease(&ledger, Uuid::new_v4(), "old", quick_terms(), |_| {}),
    )
    .await;
    ledger.pool().close().await;
    scratch.drop_now().await;

    assert!(
        !taken_while_too_old,
        "a standby that cannot read the ledger took the lease"
    );
    assert_eq!(holder, None, "nothing was written");
    assert_eq!(
        heard,
        [Compat::TooOld {
            needs: 999_999,
            reads
        }],
        "said once"
    );
    assert!(taken.is_ok(), "readable, it takes the free lease");
}

#[tokio::test]
async fn reaching_a_ledger_does_not_migrate_it() {
    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let reached = Ledger::reach(&scratch.url).await.unwrap();
    let blank = reached.is_blank().await.unwrap();
    reached.migrate().await.unwrap();
    let migrated = !reached.is_blank().await.unwrap();
    reached.pool().close().await;
    scratch.drop_now().await;
    assert!(blank, "reaching leaves a new ledger as it was");
    assert!(migrated);
}

/// A ledger from before the lease carried its length (migration 0011 and older)
/// is not one this build can take the lease on: the standby says so once, by name,
/// rather than waiting in silence, and its phase stays `standby_incompatible` on
/// every later ask while the ledger stays that old.
#[tokio::test]
async fn a_standby_on_a_ledger_too_old_for_the_lease_says_so_once() {
    use probe_fleet_server::lease::{self, StandbyEvent};
    use probe_fleet_server::ledger::Compat;
    use probe_fleet_server::wire::BootPhase;

    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    // The lease table as 0011 left it.
    sqlx::query("ALTER TABLE ledger.fleet_lease DROP COLUMN ttl_ms")
        .execute(ledger.pool())
        .await
        .unwrap();

    let mut told = 0;
    let mut phase = BootPhase::Standby;
    let waited = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        lease::wait_for_lease(
            &ledger,
            Uuid::new_v4(),
            "old",
            quick_terms(),
            |event| match event {
                StandbyEvent::Compat(Compat::Readable) => phase = BootPhase::Standby,
                StandbyEvent::Compat(Compat::TooOld { .. }) => {
                    phase = BootPhase::StandbyIncompatible;
                }
                StandbyEvent::LedgerTooOld => {
                    told += 1;
                    phase = BootPhase::StandbyIncompatible;
                }
                StandbyEvent::Holder(_) | StandbyEvent::LedgerReadOnly => {}
            },
        ),
    )
    .await;
    ledger.pool().close().await;
    scratch.drop_now().await;

    assert!(
        waited.is_err(),
        "a standby that cannot ask for the lease waits"
    );
    assert_eq!(told, 1, "said once, not every ask");
    assert_eq!(
        phase,
        BootPhase::StandbyIncompatible,
        "a later ask that reads the ledger does not say the standby is fine"
    );
}

/// A ledger that takes no write goes past what a standby can read and back again: the
/// standby says anew that it cannot take over, rather than show itself as a plain one.
#[tokio::test]
async fn a_standby_that_reads_the_ledger_again_still_says_it_cannot_write_it() {
    use probe_fleet_server::lease::{self, StandbyEvent};
    use probe_fleet_server::ledger::Compat;

    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    let read_only = format!(
        "{}?options=-c%20default_transaction_read_only%3Don",
        scratch.url
    );
    let read_only = Ledger::reach(&read_only).await.unwrap();
    let (say, mut said) = tokio::sync::mpsc::unbounded_channel();
    let waits = tokio::spawn(async move {
        lease::wait_for_lease(&read_only, Uuid::new_v4(), "b", quick_terms(), |event| {
            let _ = say.send(match event {
                StandbyEvent::Compat(Compat::Readable) => "reads it",
                StandbyEvent::Compat(Compat::TooOld { .. }) => "cannot read it",
                StandbyEvent::LedgerReadOnly => "cannot write it",
                StandbyEvent::LedgerTooOld | StandbyEvent::Holder(_) => return,
            });
        })
        .await
    });
    let min_reader = async |version: i64| {
        sqlx::query("UPDATE ledger.compat SET min_reader = $1")
            .bind(version)
            .execute(ledger.pool())
            .await
            .unwrap();
    };
    let mut heard = Vec::new();
    let mut hear = async |many: usize| {
        for _ in 0..many {
            let next = tokio::time::timeout(std::time::Duration::from_secs(3), said.recv());
            heard.push(next.await.ok().flatten().unwrap_or("nothing"));
        }
    };
    hear(2).await;
    min_reader(999_999).await;
    hear(1).await;
    min_reader(1).await;
    hear(2).await;
    waits.abort();
    ledger.pool().close().await;
    scratch.drop_now().await;
    let (reads, not_writes) = ("reads it", "cannot write it");
    assert_eq!(
        heard,
        [reads, not_writes, "cannot read it", reads, not_writes]
    );
}

/// The standby that said the ledger is too old is told the ledger reads again
/// once it is migrated, while another fleet still holds the lease: its phase goes
/// back to a plain standby rather than staying `standby_incompatible`.
#[tokio::test]
async fn a_standby_is_a_plain_one_again_once_the_ledger_is_migrated() {
    use probe_fleet_server::lease::{self, LeaseTerms, StandbyEvent};
    use probe_fleet_server::ledger::Compat;
    use probe_fleet_server::wire::BootPhase;
    use std::cell::Cell;
    use std::time::Duration;

    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    let terms = LeaseTerms {
        ttl: Duration::from_mins(1),
        renew_every: Duration::from_millis(200),
        margin: Duration::from_secs(1),
    };
    ledger
        .try_take_lease(Uuid::new_v4(), "active", terms.ttl, None)
        .await
        .unwrap()
        .expect("the active fleet takes the free lease");
    sqlx::query("ALTER TABLE ledger.fleet_lease DROP COLUMN ttl_ms")
        .execute(ledger.pool())
        .await
        .unwrap();

    let phase = Cell::new(BootPhase::Standby);
    let told_incompatible = Cell::new(false);
    let waiting = tokio::time::timeout(
        Duration::from_secs(4),
        lease::wait_for_lease(&ledger, Uuid::new_v4(), "old", terms, |event| match event {
            StandbyEvent::Compat(Compat::Readable) => phase.set(BootPhase::Standby),
            StandbyEvent::LedgerTooOld => {
                told_incompatible.set(true);
                phase.set(BootPhase::StandbyIncompatible);
            }
            _ => {}
        }),
    );
    let migrate = async {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(told_incompatible.get(), "said so before the migration");
        assert_eq!(
            phase.get(),
            BootPhase::StandbyIncompatible,
            "later asks that still fail do not say the standby is fine"
        );
        sqlx::query("ALTER TABLE ledger.fleet_lease ADD COLUMN ttl_ms bigint")
            .execute(ledger.pool())
            .await
            .unwrap();
    };
    let (waited, ()) = tokio::join!(waiting, migrate);
    ledger.pool().close().await;
    scratch.drop_now().await;

    assert!(waited.is_err(), "the lease is still the other fleet's");
    assert_eq!(
        phase.get(),
        BootPhase::Standby,
        "told the ledger reads again"
    );
}

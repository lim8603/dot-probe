//! Two fleets of different versions on one ledger (ADR-077): the ledger stays readable one version back, and a fleet that
//! cannot read it says so instead of taking over.
//!
//! Each test gets a database of its own beside `TEST_FLEET_DATABASE_URL`, so a
//! ledger made newer or unreadable here never reaches the shared suites.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use probe_fleet_server::ledger::Ledger;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions as _, Connection as _};
use std::str::FromStr as _;
use uuid::Uuid;

/// A fresh database next to the test database, dropped when the test ends.
struct Scratch {
    url: String,
    name: String,
    admin: PgConnectOptions,
}

impl Scratch {
    async fn new() -> Option<Self> {
        let Ok(url) = std::env::var("TEST_FLEET_DATABASE_URL") else {
            assert!(
                std::env::var("PROBE_REQUIRE_DB").is_err(),
                "PROBE_REQUIRE_DB is set but TEST_FLEET_DATABASE_URL is not — this test would \
                 have skipped and reported green"
            );
            eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
            return None;
        };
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
    ] {
        if let Err(e) = sqlx::query(statement).execute(ledger.pool()).await {
            failures.push(format!("{statement}: {e}"));
        }
    }
    ledger.pool().close().await;
    scratch.drop_now().await;
    assert!(failures.is_empty(), "{failures:#?}");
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

/// Applies this build's migrations up to `last` only: a ledger as the previous
/// version left it.
async fn migrate_through(url: &str, last: i64) {
    use sqlx::migrate::Migrate as _;
    let mut conn = sqlx::PgConnection::connect(url).await.unwrap();
    conn.ensure_migrations_table().await.unwrap();
    for migration in probe_fleet_server::ledger::MIGRATOR
        .iter()
        .filter(|m| m.version <= last)
    {
        conn.apply(migration).await.unwrap();
    }
    conn.close().await.unwrap();
}

/// A standby of this build reaches a ledger the previous version migrated, before it
/// may migrate it: the lease statements run on that schema, so it takes the lease,
/// whether no run ever took it or the previous holder let it go, and keeps it after
/// migrating.
#[tokio::test]
async fn a_standby_takes_the_lease_on_the_previous_versions_schema() {
    use probe_fleet_server::lease;
    use probe_fleet_server::ledger::Compat;
    use std::time::Duration;

    for released_by_previous in [false, true] {
        let Some(scratch) = Scratch::new().await else {
            return;
        };
        migrate_through(&scratch.url, 11).await;
        let ledger = Ledger::reach(&scratch.url).await.unwrap();
        if released_by_previous {
            // The previous version's own statements: no `ttl_ms` yet.
            sqlx::query(
                "INSERT INTO ledger.fleet_lease (id, holder, host, generation, expires_at) \
                 VALUES (1, $1, 'old-host', 1, now() + interval '1 second')",
            )
            .bind(Uuid::new_v4())
            .execute(ledger.pool())
            .await
            .unwrap();
            sqlx::query(
                "UPDATE ledger.fleet_lease \
                    SET expires_at = now(), renewals = renewals + 1, released = true \
                  WHERE id = 1",
            )
            .execute(ledger.pool())
            .await
            .unwrap();
        }
        let compat = ledger.compat().await.unwrap();
        let read = ledger.lease_holder().await;
        let me = Uuid::new_v4();
        let taken = tokio::time::timeout(
            Duration::from_secs(3),
            lease::wait_for_lease(&ledger, me, "new-host", quick_terms(), |_| {}),
        )
        .await;
        let migrated = ledger.migrate().await;
        let renewed = ledger.renew_lease(me, Duration::from_secs(1)).await;
        ledger.pool().close().await;
        scratch.drop_now().await;

        assert_eq!(compat, Compat::Readable, "released: {released_by_previous}");
        assert!(read.is_ok(), "lease read on the previous schema: {read:?}");
        assert!(
            taken.is_ok(),
            "taken before migrating (released: {released_by_previous})"
        );
        assert!(migrated.is_ok(), "{migrated:?}");
        assert!(renewed.unwrap(), "renewed after migrating");
    }
}

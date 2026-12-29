//! Shared support for the solution integration suites.
//!
//! Master-data and user routes sit behind the auth gate, so integration tests
//! present a Bearer token. This module seeds an `Administrator` directly
//! (bypassing the gated create endpoint), logs in once per test binary and caches
//! the access token. Callers attach it via `Authorization: Bearer`.
//!
//! It also hosts the fixture and request helpers:
//! [`fixture`] / [`router`] (gated on `TEST_DATABASE_URL`: unset means `None` and
//! the caller skips), [`request`] / [`raw`] returning a full [`Reply`], and the
//! admin-token conveniences [`send`] / [`admin_request`].
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
// Each test binary compiles this module independently and uses its own subset
// of the helpers, so a per-binary dead-code lint is expected noise here.
#![allow(dead_code)]

// One file for the suites and for `solution-serve-test`, which serves it to the
// browser suite.
#[path = "../../src/test_support/stand_in_fleet.rs"]
pub mod stand_in_fleet;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::{AuthConfig, MapConfig, OtaConfig, PoolConfig};
use probe_solution_server::connect_and_migrate_with;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::OnceCell;
use tower::ServiceExt as _;
use uuid::Uuid;

// --- suite namespace ---------------------------------------------------------

/// This test binary's namespace.
///
/// Cargo names an integration-test crate after its file (`tests/auth.rs` →
/// `auth`), and `common/mod.rs` compiles *into* that crate, so every binary
/// gets a distinct value without a single call site passing one in.
pub const SUITE: &str = env!("CARGO_CRATE_NAME");

/// Mint a name inside this suite's namespace — `t-<suite>-<tag>-<random>`.
///
/// Every row a test creates is named through here, and that is the whole point:
/// [`reclaim`] deletes exactly `t-<suite>-%` and nothing else, so a suite can
/// never touch a sibling's live fixtures. Test binaries run concurrently
/// against one database, so a purge matched on anything broader (or a rule like
/// "delete what the seed does not list") would delete rows another suite is
/// still using.
///
/// Adding a test therefore cannot reintroduce the leak by accident: the only
/// convenient way to get a name is one this suite already owns.
#[must_use]
pub fn name(tag: &str) -> String {
    format!(
        "t-{SUITE}-{tag}-{}",
        &Uuid::new_v4().simple().to_string()[..8]
    )
}

/// A *stable* name inside this suite's namespace: `t-<suite>-<tag>`, with no
/// random part.
///
/// For rows that are seeded idempotently (`ON CONFLICT DO UPDATE`) and reused
/// by every test in the binary, such as the suite's administrator. They must
/// keep the same name within a run, but they still belong to the namespace so
/// [`reclaim`] takes them, together with their `audit_log` trail; a seed outside
/// the namespace would let audit rows grow without bound.
#[must_use]
pub fn stable_name(tag: &str) -> String {
    format!("t-{SUITE}-{tag}")
}

/// The `LIKE` pattern covering this suite's namespace.
fn suite_pattern() -> String {
    format!("t-{SUITE}-%")
}

/// Rows stamped with *who did this*. Mirrors `USER_AUTHORSHIP_STAMPS` in
/// `src/test_support.rs` — an authorship stamp is not ownership, so the stamp
/// is nulled and the stamped row survives.
const USER_AUTHORSHIP_STAMPS: [(&str, &str); 7] = [
    ("maps", "created_by"),
    ("map_versions", "created_by"),
    ("map_version_jobs", "created_by"),
    // Who saved each version of the three head-and-snapshot domains.
    ("protocol_versions", "created_by"),
    ("work_instruction_versions", "created_by"),
    ("job_template_versions", "created_by"),
    ("promotion_gates", "approved_by"),
];

/// Tables carrying an organization label, detached before the label is dropped
/// (ADR-030 ④). Mirrors `ORGANIZATION_LABEL_TABLES` in `src/test_support.rs`.
const ORGANIZATION_LABEL_TABLES: [&str; 9] = [
    "users",
    "maps",
    "robot_instances",
    "payload_instances",
    "equipments",
    "work_instruction_packs",
    "job_templates",
    "solutions",
    // Installed software; the only software tier that carries an organization (ADR-046).
    "sw_instances",
];

/// Plain tables whose rows this suite owns outright, with the column carrying
/// the minted name. Instances are identified by serial number, not name.
///
/// **The order is the contract**: deletion walks this array in order.
/// `sw_instances.artifact_id` holds the artifact, the artifact its release and
/// the release its package (`sw_packages`), all RESTRICT, so **installs go
/// first**. Reversed, the reclaim dies on 23503. The two middle tiers (release
/// and artifact) carry no name and cannot be listed here; [`reclaim`] deletes
/// them separately beforehand. Likewise an instance holds its model, and an
/// equipment its type, so each instance precedes its model or type.
const PLAIN_OWNED_TABLES: [(&str, &str); 10] = [
    // Installs first: they hold both a release artifact and a robot instance.
    ("sw_instances", "host_name"),
    // Instances before their model.
    ("robot_instances", "serial_number"),
    ("robot_models", "name"),
    ("payload_instances", "serial_number"),
    ("payload_moves", "serial_number"),
    // Job templates before the payload they name (RESTRICT).
    ("job_templates", "name"),
    ("payloads", "name"),
    ("equipments", "name"),
    // Equipments before their type (ADR-062, RESTRICT).
    ("equipment_types", "name"),
    ("sw_packages", "name"),
];

static RECLAIMED: OnceCell<()> = OnceCell::const_new();

/// Reclaims this suite's namespace once per test binary, **before** the first
/// test runs.
///
/// Cleanup runs on the way *in*, not at teardown, deliberately. Rust has no
/// async `Drop`, so a teardown is an explicit trailing call, and a
/// `#[tokio::test]` that panics never reaches it. Teardown-based purging
/// therefore leaks precisely when a run fails, which is when stray rows are
/// most confusing. Reclaiming on entry is idempotent, survives panics, and
/// needs nothing from the individual test.
///
/// The consequence to expect: the database is **flat, not empty**. After a run
/// it holds exactly one run's worth of rows, and the next run replaces them,
/// so the pass criterion is `delta 0` between runs, not `0 rows`.
///
/// Deletion order follows ownership, children first, mirroring the cascades in
/// `src/test_support.rs`. That module is the sibling implementation: it exists
/// for the browser E2E suite, which is out-of-process and must go over HTTP.
/// These tests hold the pool directly, so they delete directly and stay
/// available without the `test-support` feature.
async fn reclaim(pool: &PgPool) {
    let p = suite_pattern();
    let mut tx = pool.begin().await.expect("begin reclaim");

    // Work instruction packs → their steps.
    sqlx::query(
        "DELETE FROM instruction_steps WHERE pack_id IN
           (SELECT id FROM work_instruction_packs WHERE name LIKE $1)",
    )
    .bind(&p)
    .execute(&mut *tx)
    .await
    .expect("reclaim instruction_steps");

    // Solutions → overlays + promotion gates. Done before maps, because a
    // solution pinning a map blocks that map's removal by design.
    for sql in [
        format!("DELETE FROM overlays WHERE solution_id IN ({SUITE_SOLUTIONS})"),
        format!("DELETE FROM promotion_gates WHERE solution_id IN ({SUITE_SOLUTIONS})"),
        format!("DELETE FROM solutions WHERE id IN ({SUITE_SOLUTIONS})"),
    ] {
        sqlx::query(&sql)
            .bind(&p)
            .execute(&mut *tx)
            .await
            .expect("reclaim solutions");
    }

    // Maps → render jobs, versions, world packs. On-disk assets under
    // `map_storage_root()` live in the OS temp directory and are keyed by UUID
    // or content hash, so they are disposable and not chased here.
    for sql in [
        "DELETE FROM map_version_jobs WHERE map_id IN (SELECT id FROM maps WHERE name LIKE $1)",
        "DELETE FROM map_versions WHERE map_id IN (SELECT id FROM maps WHERE name LIKE $1)",
        "DELETE FROM world_packs WHERE map_id IN (SELECT id FROM maps WHERE name LIKE $1)",
    ] {
        sqlx::query(sql)
            .bind(&p)
            .execute(&mut *tx)
            .await
            .expect("reclaim map children");
    }

    // Users: audit rows are *about* the user and go with them; authorship
    // stamps are about rows that outlive the user and are detached instead.
    sqlx::query(
        "DELETE FROM audit_log WHERE user_id IN (SELECT id FROM users WHERE username LIKE $1)",
    )
    .bind(&p)
    .execute(&mut *tx)
    .await
    .expect("reclaim audit_log");
    for (table, column) in USER_AUTHORSHIP_STAMPS {
        // Table/column names come from the const array above, never from data.
        let sql = format!(
            "UPDATE {table} SET {column} = NULL WHERE {column} IN
               (SELECT id FROM users WHERE username LIKE $1)"
        );
        sqlx::query(&sql)
            .bind(&p)
            .execute(&mut *tx)
            .await
            .expect("detach authorship stamp");
    }

    // Organization labels are RESTRICT, so detach before dropping the label.
    for table in ORGANIZATION_LABEL_TABLES {
        let sql = format!(
            "UPDATE {table} SET organization_id = NULL WHERE organization_id IN
               (SELECT id FROM organizations WHERE name LIKE $1)"
        );
        sqlx::query(&sql)
            .bind(&p)
            .execute(&mut *tx)
            .await
            .expect("detach organization label");
    }

    for sql in [
        "DELETE FROM work_instruction_packs WHERE name LIKE $1",
        "DELETE FROM maps WHERE name LIKE $1",
        "DELETE FROM users WHERE username LIKE $1",
        // Protocols are owned by an organization (ADR-063, RESTRICT), so they go
        // before the label.
        "DELETE FROM protocols WHERE name LIKE $1",
        "DELETE FROM organizations WHERE name LIKE $1",
    ] {
        sqlx::query(sql)
            .bind(&p)
            .execute(&mut *tx)
            .await
            .expect("reclaim owned root rows");
    }
    // Software tiers. Only the package carries a name, so the two tiers below it
    // cannot use the `(table, column)` form: releases and artifacts are nameless.
    // Order: installs, then releases (artifacts go by CASCADE). Packages are taken
    // by `PLAIN_OWNED_TABLES`.
    for sql in [
        // Host names compare without case, so a test may store the suite's in another case.
        // A pair made from the suite's fleet installs holds them (RESTRICT).
        "DELETE FROM fleet_pairs WHERE main_install_id IN
           (SELECT id FROM sw_instances WHERE host_name ILIKE $1)
           OR backup_install_id IN (SELECT id FROM sw_instances WHERE host_name ILIKE $1)",
        "DELETE FROM sw_instances WHERE host_name ILIKE $1",
        "DELETE FROM sw_releases WHERE package_id IN
           (SELECT id FROM sw_packages WHERE name LIKE $1)",
    ] {
        sqlx::query(sql)
            .bind(&p)
            .execute(&mut *tx)
            .await
            .expect("reclaim software tiers");
    }
    for (table, column) in PLAIN_OWNED_TABLES {
        // Table/column names come from the const array above, never from data.
        let sql = format!("DELETE FROM {table} WHERE {column} LIKE $1");
        sqlx::query(&sql)
            .bind(&p)
            .execute(&mut *tx)
            .await
            .expect("reclaim plain owned rows");
    }

    tx.commit().await.expect("commit reclaim");
    retire_dead_live_addresses(pool).await;
}

/// Moves each fleet install of a test's live or running solution off a loopback
/// address nothing listens on any more, to one no fleet can take.
///
/// A stand-in fleet's port goes back to the OS when its binary ends, but the
/// solution a suite left on it stays until that suite runs again: a live one by
/// design, a running one when its test never stopped it. A start guard keeps a
/// solution off every install at the host and port of one that is running, so a
/// later stand-in handed the same port would turn any suite's start away. Only
/// dead addresses move: a stand-in still answering belongs to a binary running
/// now and is that suite's to keep.
pub async fn retire_dead_live_addresses(pool: &PgPool) {
    let installs: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT i.id, i.service_url FROM solutions s
           JOIN sw_instances i
             ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
          WHERE s.name LIKE 't-%'
            AND (s.lifecycle = 'live' OR s.state LIKE 'Running%' OR s.state = 'Stopping')
            AND i.service_url LIKE 'http://127.0.0.1:%'",
    )
    .fetch_all(pool)
    .await
    .expect("read live and running test installs");
    for (id, url) in installs {
        let Some(port) = url
            .strip_prefix("http://127.0.0.1:")
            .and_then(|port| port.parse::<u16>().ok())
        else {
            continue;
        };
        let answers = tokio::time::timeout(
            std::time::Duration::from_millis(500),
            tokio::net::TcpStream::connect(("127.0.0.1", port)),
        )
        .await
        .is_ok_and(|connected| connected.is_ok());
        if answers {
            continue;
        }
        sqlx::query(
            "UPDATE sw_instances SET service_url = 'http://gone-' || id::text || '.invalid:21061'
              WHERE id = $1 AND service_url = $2",
        )
        .bind(id)
        .bind(&url)
        .execute(pool)
        .await
        .expect("retire a dead live address");
    }
}

/// Makes `install_id` the only fleet install of a test solution at its address.
///
/// The test that just bound a stand-in fleet owns that address, whatever an
/// earlier test left on it: a port the OS hands out again still answers, now
/// through the new stand-in, so a TCP probe cannot tell the stale owner from
/// the live one. Every other install of a live, running or stopping test
/// solution at the same address moves to one no fleet can take.
pub async fn claim_address(pool: &PgPool, install_id: Uuid) {
    sqlx::query(
        "UPDATE sw_instances SET service_url = 'http://gone-' || id::text || '.invalid:21061'
          WHERE id <> $1
            AND service_url = (SELECT service_url FROM sw_instances WHERE id = $1)
            AND id IN (
                SELECT i.id FROM solutions s
                  JOIN sw_instances i
                    ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
                 WHERE s.name LIKE 't-%'
                   AND (s.lifecycle = 'live' OR s.state LIKE 'Running%' OR s.state = 'Stopping'))",
    )
    .bind(install_id)
    .execute(pool)
    .await
    .expect("claim a stand-in address");
}

/// [`claim_address`] for each fleet install the solution names.
pub async fn claim_solution_addresses(pool: &PgPool, solution_id: impl AsRef<str>) {
    let installs: Vec<Uuid> = sqlx::query_scalar(
        "SELECT i FROM solutions s, LATERAL (VALUES (s.fleet_sw_instance_id),
                (s.fleet_backup_sw_instance_id)) v(i)
          WHERE s.id = $1::uuid AND i IS NOT NULL",
    )
    .bind(solution_id.as_ref())
    .fetch_all(pool)
    .await
    .expect("read the solution's fleet installs");
    for install in installs {
        claim_address(pool, install).await;
    }
}

/// The suite's solutions: by name, and any naming the suite's simulators or fleet
/// installs — one a panicked test left behind would otherwise hold those installs.
const SUITE_SOLUTIONS: &str = "SELECT id FROM solutions WHERE name LIKE $1 \
    OR sim_order_sw_instance_id IN (SELECT id FROM sw_instances WHERE host_name ILIKE $1) \
    OR sim_robot_sw_instance_id IN (SELECT id FROM sw_instances WHERE host_name ILIKE $1) \
    OR fleet_sw_instance_id IN (SELECT id FROM sw_instances WHERE host_name ILIKE $1) \
    OR fleet_backup_sw_instance_id IN (SELECT id FROM sw_instances WHERE host_name ILIKE $1)";

// --- fixtures ---------------------------------------------------------------

/// Filesystem root for background assets under test (ADR-028). Everything
/// beneath it is keyed by UUID or content hash, so parallel suites sharing the
/// directory cannot collide.
pub fn map_storage_root() -> std::path::PathBuf {
    std::env::temp_dir().join("probe-map-storage-tests")
}

pub struct Fixture {
    pub app: Router,
    pub pool: PgPool,
}

/// Connections one test's pool keeps at most.
///
/// Every fixture opens a pool of its own and a binary runs one test per core, so
/// the server sees about this many times the core count at once, plus whatever a
/// second gate on the same server holds. Three covers the most any test needs: a
/// held row lock, the request racing it, and the query watching the wait.
const TEST_POOL_MAX: u32 = 3;

/// [`probe_solution_server::connect_and_migrate`] with the pool capped at
/// [`TEST_POOL_MAX`].
async fn connect_and_migrate(url: &str) -> anyhow::Result<PgPool> {
    let mut settings = PoolConfig::from_env()?;
    settings.max_connections = settings.max_connections.min(TEST_POOL_MAX);
    connect_and_migrate_with(url, &settings).await
}

/// Standard app + pool fixture. `None` when `TEST_DATABASE_URL` is unset so
/// `cargo test --workspace` stays green without a database.
pub async fn fixture() -> Option<Fixture> {
    fixture_with_ota(OtaConfig::for_tests(std::env::temp_dir())).await
}

/// Same gate, custom OTA config (the OTA/E2E suites pin their own storage
/// roots and signing keys).
pub async fn fixture_with_ota(ota: OtaConfig) -> Option<Fixture> {
    let url = require_database_url()?;
    let pool = connect_and_migrate(&url)
        .await
        .expect("connect + migrate test database");
    RECLAIMED.get_or_init(|| reclaim(&pool)).await;
    let app = app_on(pool.clone(), ota);
    Some(Fixture { app, pool })
}

/// [`fixture`] on a database of the test's own ([`scratch_database`]), for tests
/// that write rows under fixed keys the shared database may already hold, or
/// that leave a solution running (see [`ScratchDb`]).
///
/// The cached tokens are minted against the shared database, so their two users
/// are copied in under the same ids: the routes check only the token's
/// signature, but a save stamps its author, and that stamp is a foreign key.
///
/// The suite's namespace in the shared database is still reclaimed once, so rows
/// it left there before moving to scratch databases do not stay behind for good.
pub async fn scratch_fixture() -> Option<(Fixture, ScratchDb)> {
    let url = require_database_url()?;
    RECLAIMED
        .get_or_init(|| async {
            let shared = connect_and_migrate(&url)
                .await
                .expect("connect + migrate test database");
            reclaim(&shared).await;
            shared.close().await;
        })
        .await;
    let db = scratch_database().await?;
    copy_token_users(&url, &db.pool).await;
    let app = app_on(db.pool.clone(), OtaConfig::for_tests(std::env::temp_dir()));
    let pool = db.pool.clone();
    Some((Fixture { app, pool }, db))
}

/// Copies the users behind [`auth_token`] and [`developer_token`] from the shared
/// database at `shared_url` into `scratch`, minting both tokens first.
async fn copy_token_users(shared_url: &str, scratch: &PgPool) {
    auth_token().await;
    developer_token().await;
    let shared = PgPool::connect(shared_url)
        .await
        .expect("connect test database");
    let users: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, username, password_hash, role FROM users WHERE username = ANY($1)",
    )
    .bind([admin_username(), stable_name("developer")])
    .fetch_all(&shared)
    .await
    .expect("read token users");
    shared.close().await;
    for (id, username, hash, role) in users {
        sqlx::query(
            "INSERT INTO users (id, username, password_hash, role) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(username)
        .bind(hash)
        .bind(role)
        .execute(scratch)
        .await
        .expect("copy token user");
    }
}

fn app_on(pool: PgPool, ota: OtaConfig) -> Router {
    app_with(pool, ota, AuthConfig::for_tests())
}

/// The app on `pool` as a host gives it `auth`; the test tokens are good on it
/// only with the test secret.
pub fn router_with_auth(pool: PgPool, auth: AuthConfig) -> Router {
    app_with(pool, OtaConfig::for_tests(std::env::temp_dir()), auth)
}

fn app_with(pool: PgPool, ota: OtaConfig, auth: AuthConfig) -> Router {
    build_router(AppState {
        pool,
        ota,
        auth,
        maps: MapConfig::for_tests(map_storage_root()),
        agents: probe_solution_server::entities::agent_discovery::CandidateStore::new(),
    })
}

/// The app on a pool the test built itself, for limits the fixtures do not set
/// (a pool of one connection, a short acquire timeout).
pub fn router_on(pool: PgPool) -> Router {
    app_on(pool, OtaConfig::for_tests(std::env::temp_dir()))
}

/// App-only fixture for suites that never touch the pool directly.
pub async fn router() -> Option<Router> {
    Some(fixture().await?.app)
}

/// `TEST_DATABASE_URL`, or `None` to let the caller skip, unless
/// `PROBE_REQUIRE_DB` says the run was supposed to have a database.
///
/// Skipping on an unset variable is what keeps `cargo test --workspace` green
/// without Postgres, but it also means a verification run that simply forgot to
/// export the variable reports every integration suite as passing. Any run that
/// means to exercise the database therefore sets `PROBE_REQUIRE_DB` (any value)
/// and gets a panic instead of a silent green.
///
/// The URL must name a database ending in `_test`. Every suite writes for real
/// (no transactions, cleanup on the way in; see `reclaim`), so a URL aimed at
/// the dev database would leave one run's worth of `t-*` rows in what the UI
/// shows. Refuse it here, where every suite passes, instead of trusting the shell
/// to get it right.
pub fn require_database_url() -> Option<String> {
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        skip_unless_required("TEST_DATABASE_URL is not set");
        return None;
    };
    let database = url
        .rsplit_once('/')
        .map_or("", |(_, tail)| tail.split('?').next().unwrap_or(tail));
    assert!(
        database.ends_with("_test"),
        "TEST_DATABASE_URL names `{database}` — the suites write for real, so the database \
         must end in `_test` (e.g. probe_solution_test), never the dev database"
    );
    Some(url)
}

/// Log that the calling test skips because of `reason`, or panic when
/// `PROBE_REQUIRE_DB` is set: a run that means to exercise the database must
/// not count a skipped test as a pass.
pub fn skip_unless_required(reason: &str) {
    assert!(
        std::env::var("PROBE_REQUIRE_DB").is_err(),
        "PROBE_REQUIRE_DB is set but {reason} — this test would have skipped and reported green"
    );
    eprintln!("skipping: {reason}");
}

// --- scratch databases ------------------------------------------------------

/// A database of the test's own, migrated from zero, dropped when this value
/// goes out of scope.
///
/// For tests whose subject is a state of the **whole** database ("no
/// administrator yet", "this table's row count"). The shared test database is
/// never in such a state: sibling binaries write to it concurrently.
///
/// Also for tests that leave a solution running. Every master-data save in any
/// suite re-syncs every running solution's fleet, one after another, and a
/// stand-in fleet is gone once its test ends. A running solution left in the
/// shared database therefore makes each later save dial a closed port, which
/// Windows takes about two seconds to refuse.
///
/// Every other test stays on the shared database, since each scratch database
/// costs a create plus a full migration run (about 1.4 s).
///
/// The drop runs in `Drop`, so a panicking assertion still removes it.
pub struct ScratchDb {
    pub pool: PgPool,
    name: String,
    maintenance_url: String,
}

/// A fresh, fully migrated database on the `TEST_DATABASE_URL` server, or
/// `None` to let the caller skip (the same gate as [`require_database_url`]).
///
/// It also skips when the server has no `postgres` database to connect to or
/// the role lacks `CREATEDB`, unless `PROBE_REQUIRE_DB` is set.
pub async fn scratch_database() -> Option<ScratchDb> {
    let url = require_database_url()?;
    let (base, tail) = url.rsplit_once('/').expect("database url carries a path");
    let query = tail.split_once('?').map_or("", |(_, q)| q);
    let with_query = |database: &str| {
        if query.is_empty() {
            format!("{base}/{database}")
        } else {
            format!("{base}/{database}?{query}")
        }
    };
    // The creation time in the name is what lets a later run tell an abandoned
    // database from one a concurrent run still uses ([`sweep_abandoned_scratch`]).
    // Postgres truncates identifiers past 63 bytes; the longest suite name keeps
    // this well under it.
    let name = format!(
        "{SCRATCH_PREFIX}{SUITE}_{}_{}",
        unix_now(),
        &Uuid::new_v4().simple().to_string()[..8]
    );
    let maintenance_url = with_query("postgres");

    let maintenance = match PgPool::connect(&maintenance_url).await {
        Ok(pool) => pool,
        Err(e) => {
            skip_unless_required(&format!("there is no maintenance connection ({e})"));
            return None;
        }
    };
    SWEPT
        .get_or_init(|| sweep_abandoned_scratch(&maintenance))
        .await;
    // The name is minted above from the suite name and hex, never from data.
    if let Err(e) = sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&maintenance)
        .await
    {
        skip_unless_required(&format!("a scratch database cannot be created ({e})"));
        return None;
    }
    maintenance.close().await;

    // Owned before migrating (the lazy pool opens nothing), so a failed
    // migration still drops the database.
    let scratch_url = with_query(&name);
    let mut scratch = ScratchDb {
        pool: PgPool::connect_lazy(&scratch_url).expect("scratch url parses"),
        name,
        maintenance_url,
    };
    scratch.pool = connect_and_migrate(&scratch_url)
        .await
        .expect("migrate scratch database");
    Some(scratch)
}

const SCRATCH_PREFIX: &str = "probe_scratch_";

/// How old a scratch database must be before a run may drop it as abandoned.
/// Far longer than any suite runs, so a concurrent run's database is never taken.
const SCRATCH_ABANDONED_AFTER_SECS: u64 = 3600;

static SWEPT: OnceCell<()> = OnceCell::const_new();

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Drops scratch databases earlier runs left behind, once per test binary.
///
/// [`ScratchDb`]'s `Drop` removes its database even when a test panics, but not
/// when the process is killed, and a gate stopped by hand kills it. Each one left
/// behind keeps a fully migrated database on disk until someone notices, so the
/// next run clears them on the way in, like [`reclaim`].
///
/// A database is taken only when its name says it is older than
/// [`SCRATCH_ABANDONED_AFTER_SECS`] and nothing is connected to it: the drop has
/// no `FORCE`, so Postgres itself refuses a database in use. Both guards matter,
/// because another gate may share this server, and the age is what covers the
/// moment between a run's `CREATE DATABASE` and its first connection. A name
/// without a creation time (minted before names carried one) is therefore never
/// taken: nothing tells an abandoned one from one created a moment ago. Drop
/// those by hand. Failures are reported, never raised.
pub async fn sweep_abandoned_scratch(maintenance: &PgPool) {
    let names: Vec<String> =
        match sqlx::query_scalar("SELECT datname FROM pg_database WHERE starts_with(datname, $1)")
            .bind(SCRATCH_PREFIX)
            .fetch_all(maintenance)
            .await
        {
            Ok(names) => names,
            Err(e) => {
                eprintln!("warning: could not list scratch databases ({e})");
                return;
            }
        };
    let now = unix_now();
    for name in names {
        let Some(created) = scratch_created_at(&name) else {
            continue;
        };
        if now.saturating_sub(created) < SCRATCH_ABANDONED_AFTER_SECS {
            continue;
        }
        // The name was read from `pg_database` and starts with the fixed prefix.
        match sqlx::query(&format!("DROP DATABASE IF EXISTS \"{name}\""))
            .execute(maintenance)
            .await
        {
            Ok(_) => eprintln!("dropped abandoned scratch database {name}"),
            Err(e) => eprintln!("warning: kept scratch database {name} ({e})"),
        }
    }
}

/// The creation time (Unix seconds) a scratch database's name carries, or `None`
/// for a name minted before names carried one.
fn scratch_created_at(name: &str) -> Option<u64> {
    let mut tail = name.rsplit('_');
    let random = tail.next()?;
    let created = tail.next()?;
    (random.len() == 8 && created.len() == 10)
        .then(|| created.parse().ok())
        .flatten()
}

impl ScratchDb {
    /// The database's name, for tests that look it up in `pg_database`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for ScratchDb {
    /// `Drop` cannot await, and blocking on the test's own runtime would
    /// deadlock it, so the drop runs on a short-lived runtime of its own thread.
    /// `WITH (FORCE)` ends the pool's connections instead of waiting for them.
    /// A failure is reported, not raised: a panic here during an unwind aborts
    /// the whole test binary.
    fn drop(&mut self) {
        let name = std::mem::take(&mut self.name);
        let url = std::mem::take(&mut self.maintenance_url);
        let outcome = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async {
                let maintenance = PgPool::connect(&url).await?;
                sqlx::query(&format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)"))
                    .execute(&maintenance)
                    .await?;
                maintenance.close().await;
                Ok::<_, anyhow::Error>(())
            })
        })
        .join();
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(e)) => eprintln!("warning: a scratch database was not dropped ({e})"),
            Err(_) => eprintln!("warning: dropping a scratch database panicked"),
        }
    }
}

/// One server package with one release `version` and one build for `os`, seeded
/// straight into the ledger. Returns `(release_id, artifact_id)`: approval picks
/// a build by release, an install points at the artifact.
///
/// The upload path (multipart and Ed25519 signing) belongs to `ota.rs`; suites
/// that only stand on a release skip it.
pub async fn seed_release(pool: &PgPool, os: &str, version: &str) -> (Uuid, Uuid) {
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("rel"))
    .fetch_one(pool)
    .await
    .expect("seed package");
    seed_release_in(pool, package_id, os, version).await
}

/// A release with a build for **this host's OS**; returns the release id.
///
/// Approval picks the build by `(release, OS the candidate reported)`, and a real
/// agent reports `std::env::consts::OS`, so a hard-coded OS would fail on any
/// other OS.
pub async fn seed_host_release(pool: &PgPool) -> Uuid {
    seed_release(pool, std::env::consts::OS, "1.0.0").await.0
}

/// One release `version` with one build for `os` under an existing package.
/// Returns `(release_id, artifact_id)`.
pub async fn seed_release_in(
    pool: &PgPool,
    package_id: Uuid,
    os: &str,
    version: &str,
) -> (Uuid, Uuid) {
    let release_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, $2) RETURNING id",
    )
    .bind(package_id)
    .bind(version)
    .fetch_one(pool)
    .await
    .expect("seed release");
    let artifact_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, $2, $3, 'sig', '/dev/null') RETURNING id",
    )
    .bind(release_id)
    .bind(os)
    // `package_hash` is UNIQUE, so several seeds in one suite must not collide.
    .bind(Uuid::new_v4().simple().to_string())
    .fetch_one(pool)
    .await
    .expect("seed artifact");
    (release_id, artifact_id)
}

/// One robot model with one instance. Returns `(instance_id, serial)`; signals
/// and installs name the robot by serial.
pub async fn seed_robot(pool: &PgPool) -> (Uuid, String) {
    let model_id: Uuid =
        sqlx::query_scalar("INSERT INTO robot_models (name) VALUES ($1) RETURNING id")
            .bind(name("model"))
            .fetch_one(pool)
            .await
            .expect("seed robot model");
    let serial = name("amr");
    let instance_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model_id)
    .bind(&serial)
    .fetch_one(pool)
    .await
    .expect("seed robot instance");
    (instance_id, serial)
}

/// One installed-software row (`sw_instances`), seeded through the four tiers
/// the FKs require: package, release, artifact, install (an install points at an
/// **artifact**).
///
/// A simulation-profile solution must name two of these or it cannot start
/// (ADR-070), so every suite that starts one needs this fixture even when
/// simulators are not what it is testing.
pub async fn seed_sw_instance(pool: &PgPool, label: &str) -> Uuid {
    let (_, artifact_id) = seed_release(pool, "linux", "1.0.0").await;
    sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, state)
         VALUES ($1, $2, '127.0.0.1:1', 'Running') RETURNING id",
    )
    .bind(artifact_id)
    .bind(name(label))
    .fetch_one(pool)
    .await
    .expect("seed instance")
}

/// One robot model with one instance, in the `robot_assignments` shape a
/// solution takes. The gate refuses an empty roster (`robots_assigned`), so every
/// suite that promotes needs one, plus one node to stand it on
/// ([`promotable_overlay`]). The model carries deviation limits, which the gate
/// refuses a driving model without (`deviation_limits_set`).
pub async fn seed_roster(pool: &PgPool) -> Value {
    let model_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_models (name, path_deviation_mm, heading_deviation_deg)
         VALUES ($1, 500, 45) RETURNING id",
    )
    .bind(name("gate-model"))
    .fetch_one(pool)
    .await
    .expect("seed robot model");
    let unit_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model_id)
    .bind(name("gate-amr"))
    .fetch_one(pool)
    .await
    .expect("seed robot instance");
    serde_json::json!([{ "model_id": model_id, "instances": [unit_id] }])
}

/// The smallest overlay that clears every blocking gate check with a one-robot
/// roster: a zone and one node (a lone node is its own route graph).
#[must_use]
pub fn promotable_overlay() -> Value {
    serde_json::json!({
        "zones": [
            { "id": "z1", "name": "work-area", "taxonomy": "work",
              "polygon": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]] }
        ],
        "nodes": [ { "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } } ]
    })
}

/// Lets draft `solution_id` assemble a world pack, which every live solution
/// needs even when its promotion is forced: pins a published background version
/// (seeding one when its map has none) and stores [`promotable_overlay`] unless
/// the test drew an overlay of its own.
#[allow(dead_code, reason = "each test binary uses some of the helpers")]
pub async fn make_assemblable(pool: &PgPool, solution_id: &str) {
    let id = Uuid::parse_str(solution_id).expect("solution id");
    let (map_id, pinned): (Uuid, Option<Uuid>) =
        sqlx::query_as("SELECT map_id, map_version_id FROM solutions WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .expect("solution row");
    if pinned.is_none() {
        let next: i32 = sqlx::query_scalar(
            "SELECT coalesce(max(version_no), 0) + 1 FROM map_versions WHERE map_id = $1",
        )
        .bind(map_id)
        .fetch_one(pool)
        .await
        .expect("next version");
        let version = seed_map_version(pool, map_id, next).await;
        sqlx::query("UPDATE solutions SET map_version_id = $2 WHERE id = $1")
            .bind(id)
            .bind(version)
            .execute(pool)
            .await
            .expect("pin the version");
    }
    sqlx::query(
        "INSERT INTO overlays (solution_id, data) VALUES ($1, $2)
         ON CONFLICT (solution_id) DO NOTHING",
    )
    .bind(id)
    .bind(promotable_overlay())
    .execute(pool)
    .await
    .expect("overlay");
}

/// Names a fleet install of its own as the main of `solution_id`, reached at a
/// [`stand_in_fleet`] so a live start can commission it, unless it names one
/// already: a live solution needs a main install (ADR-082). Returns the main.
pub async fn ensure_live_fleet(pool: &PgPool, solution_id: &str) -> Uuid {
    let named: Option<Uuid> =
        sqlx::query_scalar("SELECT fleet_sw_instance_id FROM solutions WHERE id = $1::uuid")
            .bind(solution_id)
            .fetch_one(pool)
            .await
            .expect("solution row");
    if let Some(main) = named {
        return main;
    }
    let install = seed_sw_instance(pool, "live-fleet").await;
    let (_, url) = stand_in_fleet::spawn_fleet().await;
    sqlx::query("UPDATE sw_instances SET service_url = $2 WHERE id = $1")
        .bind(install)
        .bind(url)
        .execute(pool)
        .await
        .expect("reach the stand-in");
    sqlx::query("UPDATE solutions SET fleet_sw_instance_id = $2 WHERE id = $1::uuid")
        .bind(solution_id)
        .bind(install)
        .execute(pool)
        .await
        .expect("name the main install");
    install
}

/// The two simulators a simulation-profile solution starts (ADR-070).
pub async fn seed_simulators(pool: &PgPool) -> (Uuid, Uuid) {
    (
        seed_sw_instance(pool, "ordersim").await,
        seed_sw_instance(pool, "robotsim").await,
    )
}

/// A published background version seeded straight into `map_versions` (the
/// publish pipeline — import → job → tiles — is its own suite). ADR-067 gate
/// (a) needs one: a solution pins the newest version at creation, and
/// promotion assembles its world pack on top of it.
pub async fn seed_map_version(pool: &PgPool, map_id: Uuid, version_no: i32) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO map_versions
            (map_id, version_no, content_hash, source_format, source_filename,
             source_size_bytes, storage_path, layer_mapping, crs, extent,
             tile_min_zoom, tile_max_zoom, tile_count)
         VALUES ($1, $2, $3, 'dxf', 'site.dxf', 1, $4, '[]',
                 '{\"unit_scale\":1,\"origin_x\":0,\"origin_y\":0,\"y_axis_down\":false}',
                 '{\"min_x\":0,\"min_y\":0,\"max_x\":10,\"max_y\":10}', 0, 0, 0)
         RETURNING id",
    )
    .bind(map_id)
    .bind(version_no)
    .bind(format!("hash-{}", Uuid::new_v4().simple()))
    .bind(format!("t-seed/{map_id}/v{version_no}"))
    .fetch_one(pool)
    .await
    .expect("seed map version")
}

// --- request helpers --------------------------------------------------------

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Reply {
    /// The response `ETag`, owned so tests can thread it into a later
    /// `If-Match`.
    pub fn etag(&self) -> Option<String> {
        self.headers
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    }
}

/// Request knobs beyond method/uri/body; fill what you need and
/// `..Opts::default()` the rest. `token: None` sends unauthenticated.
#[derive(Default)]
pub struct Opts<'a> {
    pub token: Option<&'a str>,
    pub if_match: Option<&'a str>,
    /// `X-Forwarded-For` (exercises the audit `ip_address` path).
    pub forwarded_for: Option<&'a str>,
}

/// Fire one JSON request through the router and collect the full reply.
pub async fn request(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    opts: Opts<'_>,
) -> Reply {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = opts.token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if let Some(tag) = opts.if_match {
        builder = builder.header("if-match", tag);
    }
    if let Some(ip) = opts.forwarded_for {
        builder = builder.header("x-forwarded-for", ip);
    }
    let request = match body {
        Some(v) => builder
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    raw(app, request).await
}

/// Collect a prebuilt request (multipart uploads build their own).
pub async fn raw(app: &Router, request: Request<Body>) -> Reply {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    Reply {
        status,
        headers,
        body,
    }
}

/// Admin-token request with the `(status, body)` shape most suites use.
pub async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let reply = admin_request(app, method, uri, body, None).await;
    (reply.status, reply.body)
}

/// Admin-token request returning the full [`Reply`] (header/`ETag` flows).
pub async fn admin_request(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
) -> Reply {
    let token = auth_token().await;
    request(
        app,
        method,
        uri,
        body,
        Opts {
            token: Some(&token),
            if_match,
            ..Opts::default()
        },
    )
    .await
}

// --- tokens -----------------------------------------------------------------

static TOKEN: OnceCell<String> = OnceCell::const_new();

/// A Bearer access token for a seeded Administrator, cached for the test binary.
/// Requires `TEST_DATABASE_URL` (callers already gate on it before use).
pub async fn auth_token() -> String {
    TOKEN.get_or_init(mint_admin_token).await.clone()
}

/// The administrator this test binary seeds and logs in as.
///
/// Namespaced per suite so [`reclaim`] can remove it: a shared fixed name would
/// be owned by no suite, and the audit trail every test writes under it would
/// accumulate forever.
#[must_use]
pub fn admin_username() -> String {
    stable_name("admin")
}

static DEV_TOKEN: OnceCell<String> = OnceCell::const_new();

/// A Bearer access token for a seeded `Developer`, cached for the test binary.
///
/// Putting an artifact on the catalog shelf (`POST`/`DELETE /sw-packages`) sits
/// at the **top rung** of the role ladder; an Administrator cannot do it.
/// Suites that register software need this identity rather than [`auth_token`].
pub async fn developer_token() -> String {
    DEV_TOKEN
        .get_or_init(|| mint_token("developer", "Developer"))
        .await
        .clone()
}

async fn mint_admin_token() -> String {
    mint_token("admin", "Administrator").await
}

/// Seed `role` under a suite-namespaced name and log in, standing up its own
/// pool and router because this runs before any [`Fixture`] exists.
async fn mint_token(tag: &str, role: &str) -> String {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL set");
    let pool = connect_and_migrate(&url).await.expect("connect + migrate");

    let username = stable_name(tag);
    // Low bcrypt cost keeps the seed fast; `verify` reads the cost from the hash.
    let hash = bcrypt::hash("test-admin-pw", 4).expect("hash seed pw");
    sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         VALUES ($1, $2, $3)
         ON CONFLICT (username) DO UPDATE
           SET password_hash = EXCLUDED.password_hash, role = EXCLUDED.role,
               state = 'Active', failed_login_count = 0, locked_until = NULL",
    )
    .bind(&username)
    .bind(&hash)
    .bind(role)
    .execute(&pool)
    .await
    .expect("seed user");

    let app: Router = build_router(AppState {
        pool,
        ota: OtaConfig::for_tests(std::env::temp_dir()),
        auth: AuthConfig::for_tests(),
        maps: MapConfig::for_tests(map_storage_root()),
        agents: probe_solution_server::entities::agent_discovery::CandidateStore::new(),
    });
    let reply = request(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": "test-admin-pw" })),
        Opts::default(),
    )
    .await;
    reply.body["access_token"]
        .as_str()
        .expect("access_token present")
        .to_owned()
}

/// Seed a user with `role` directly (the gated create endpoint is itself under
/// test in the governance suite) and log in.
///
/// `tag` is a bare label (`"manager"`, `"operator"`): the username is minted
/// with [`stable_name`], so it is unique per suite — the upsert overwrites
/// `role` on conflict and test binaries share one database, so a name two
/// suites could both pick would let one repoint the other's seeded user
/// mid-run. Being inside the namespace also means [`reclaim`] takes it and its
/// audit trail.
pub async fn role_token(fx: &Fixture, tag: &str, role: &str) -> String {
    let username = &stable_name(tag);
    let hash = bcrypt::hash("test-role-pw", 4).expect("hash pw");
    sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         VALUES ($1, $2, $3)
         ON CONFLICT (username) DO UPDATE
           SET password_hash = EXCLUDED.password_hash, role = EXCLUDED.role,
               state = 'Active', failed_login_count = 0, locked_until = NULL",
    )
    .bind(username)
    .bind(&hash)
    .bind(role)
    .execute(&fx.pool)
    .await
    .expect("seed role user");
    let reply = request(
        &fx.app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": "test-role-pw" })),
        Opts::default(),
    )
    .await;
    reply.body["access_token"]
        .as_str()
        .expect("token")
        .to_owned()
}

/// A payload type with a handling code, outer size and weight, which a solution
/// declares it carries — what the gate asks of a declared payload. Returns the
/// id.
pub async fn seed_payload(pool: &PgPool, handling: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO payloads (name, handling, length_mm, width_mm, height_mm, weight_kg)
         VALUES ($1, $2, 1200, 1000, 150, 40) RETURNING id",
    )
    .bind(name("gate-payload"))
    .bind(handling)
    .fetch_one(pool)
    .await
    .expect("seed payload")
}

/// The backend id of the connection `conn` runs on, for [`wait_until_blocked_by`].
pub async fn backend_pid(conn: &mut sqlx::PgConnection) -> i32 {
    sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(conn)
        .await
        .expect("pid")
}

/// Waits until some backend is blocked by a lock `holder` holds, so a test that
/// holds a row lock knows the request it races has reached that lock. Panics after
/// ten seconds: the request never needed the lock.
pub async fn wait_until_blocked_by(pool: &PgPool, holder: i32) {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE wait_event_type = 'Lock' AND $1 = ANY(pg_blocking_pids(pid))",
            )
            .bind(holder)
            .fetch_one(pool)
            .await
            .expect("read waiters");
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the raced request waits for the held lock");
}

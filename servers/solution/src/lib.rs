//! Solution (site) management server.
//!
//! This crate owns the Solution-server `PostgreSQL` schema (`data_model.md` §2) as
//! a set of `sqlx` migrations and serves the REST API over it: baseline-data CRUD,
//! the solution lifecycle, OTA, World Pack generation and users + auth, plus the
//! gRPC surfaces the agents and the Fleet call in on.

use std::str::FromStr as _;

use sqlx::migrate::Migrator;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions as _, Connection as _, PgPool};

use crate::config::PoolConfig;

pub mod agent_client;
pub mod agent_reporting;
pub mod app;
pub mod auth;
pub mod cad;
pub mod clock_watch;
pub mod config;
pub mod enrollment;
pub mod entities;
pub mod error;
pub mod fleet_client;
pub mod fleet_drive;
pub mod fleet_handover;
pub mod fleet_pair_databases;
pub mod fleet_pair_guard;
pub mod fleet_pair_settings;
pub mod fleet_rejoin;
pub mod fleet_robot_settings;
pub mod fleet_session;
pub mod fleet_signal;
pub mod fleet_witness;
pub mod message_codes;
pub mod openapi;
pub mod ordersim_client;
/// Whether the fleet has the live override layer, and the worker that re-sends it.
pub mod override_delivery;
pub mod page;
pub mod payload_moves;
pub mod release_delivery;
/// Each robot's lifetime counters: pulled from the fleets, checked against the
/// robot's chain, and served to the console.
pub mod robot_counters;
pub mod seed;
pub mod serve;
pub mod solution_fleets;
/// The fleet half of stopping a solution: `Stopping` until the fleet lets go.
pub mod solution_stop;
/// Signal-triggered install coordinator: consumes the Fleet→Solution
/// update-ready signals and drives `Stage`+`Install` on the robot's host agent.
pub mod sw_update_installer;
/// Test-only forced deletion. Absent from any build without the
/// `test-support` feature — see the module docs before enabling it.
#[cfg(feature = "test-support")]
pub mod test_support;
pub mod time_roles;

/// Embedded schema migrations (`migrations/`, `data_model.md` §2).
///
/// `sqlx::migrate!` validates the migration directory at compile time, so a
/// malformed or missing file is a build error rather than a runtime surprise.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Connect to `database_url` with the pool settings from the environment
/// ([`PoolConfig::from_env`]) and apply all pending migrations.
///
/// Returns the connected pool so callers can reuse it for follow-up work.
///
/// # Errors
///
/// Returns an error if a pool setting is malformed, the database is unreachable or a
/// migration fails to apply.
pub async fn connect_and_migrate(database_url: &str) -> anyhow::Result<PgPool> {
    connect_and_migrate_with(database_url, &PoolConfig::from_env()?).await
}

/// [`connect_and_migrate`] with explicit pool settings.
///
/// Migrations run first, on a connection of their own without the statement timeout: an
/// in-place upgrade may rewrite a large table for longer than any request should take.
///
/// # Errors
///
/// Returns an error if the database is unreachable or a migration fails to apply.
pub async fn connect_and_migrate_with(
    database_url: &str,
    settings: &PoolConfig,
) -> anyhow::Result<PgPool> {
    let options = PgConnectOptions::from_str(database_url)?;
    let mut migrating = options.connect().await?;
    MIGRATOR.run(&mut migrating).await?;
    migrating.close().await?;

    let options = if settings.statement_timeout.is_zero() {
        options
    } else {
        options.options([(
            "statement_timeout",
            format!("{}ms", settings.statement_timeout.as_millis()),
        )])
    };
    Ok(PgPoolOptions::new()
        .max_connections(settings.max_connections)
        .acquire_timeout(settings.acquire_timeout)
        .idle_timeout(settings.idle_timeout)
        .connect_with(options)
        .await?)
}

/// Default bootstrap credentials, used when the matching `BOOTSTRAP_*` env vars
/// are unset. Both default names are reserved (`auth::RESERVED_USERNAMES`), so
/// the API cannot create a competing account.
pub const DEFAULT_ADMIN_USERNAME: &str = "admin";
const DEFAULT_ADMIN_PASSWORD: &str = "admin";
pub const DEFAULT_DEVELOPER_USERNAME: &str = "developer";
const DEFAULT_DEVELOPER_PASSWORD: &str = "developer";

/// The role whose absence makes the next start seed the bootstrap accounts.
///
/// The user endpoints guard the last active holder of the same role against
/// deletion and role change, so the two conditions cannot drift apart. Developer
/// is not counted: it is the supplier seat that leaves at handover.
pub(crate) const BOOTSTRAP_GUARD_ROLE: &str = auth::MIN_ADMINISTRATOR;

/// Seed the two bootstrap seats — an `Administrator` and a `Developer` — when a
/// database has no active administrator yet. Credentials come from
/// `BOOTSTRAP_ADMIN_*` / `BOOTSTRAP_DEVELOPER_*`, defaulting to `admin`/`admin`
/// and `developer`/`developer`.
///
/// User-management endpoints are admin-gated, so a fresh database has no way to
/// create its first account through the API. Seeding is gated on "no active
/// administrator exists" rather than username conflict alone — otherwise
/// renaming the bootstrap account would free its username and the next restart
/// would silently resurrect a default-credential admin. The user endpoints refuse
/// to delete or re-role the last Administrator against the same
/// `BOOTSTRAP_GUARD_ROLE`, so a running deployment cannot reach that state.
///
/// The developer seat rides that same gate instead of one of its own: a
/// database that already has an administrator is past first boot, and a
/// `no active Developer` gate would hand every such restart a
/// default-credential account nobody asked for. Both seats appear together or
/// not at all.
///
/// # Errors
///
/// Returns an error if the existence check, password hashing, or an insert
/// fails.
pub async fn ensure_bootstrap_accounts(pool: &PgPool) -> anyhow::Result<()> {
    let has_admin: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE role = $1 AND state <> 'Deleted')",
    )
    .bind(BOOTSTRAP_GUARD_ROLE)
    .fetch_one(pool)
    .await?;
    if has_admin {
        return Ok(());
    }
    let seeded_admin = seed_bootstrap_account(
        pool,
        "Administrator",
        "BOOTSTRAP_ADMIN_USERNAME",
        DEFAULT_ADMIN_USERNAME,
        "BOOTSTRAP_ADMIN_PASSWORD",
        DEFAULT_ADMIN_PASSWORD,
    )
    .await?;
    // Lost the race to another instance — that one seeds the developer seat too.
    if !seeded_admin {
        return Ok(());
    }
    seed_bootstrap_account(
        pool,
        "Developer",
        "BOOTSTRAP_DEVELOPER_USERNAME",
        DEFAULT_DEVELOPER_USERNAME,
        "BOOTSTRAP_DEVELOPER_PASSWORD",
        DEFAULT_DEVELOPER_PASSWORD,
    )
    .await?;
    Ok(())
}

/// Insert one bootstrap seat, reporting whether this call is the one that
/// created it.
async fn seed_bootstrap_account(
    pool: &PgPool,
    role: &str,
    username_var: &str,
    default_username: &str,
    password_var: &str,
    default_password: &str,
) -> anyhow::Result<bool> {
    let username = std::env::var(username_var).unwrap_or_else(|_| default_username.to_owned());
    let password = std::env::var(password_var).unwrap_or_else(|_| default_password.to_owned());
    let hash = bcrypt::hash(&password, bcrypt::DEFAULT_COST)?;
    // The NOT EXISTS re-check keeps two racing instances from double-seeding
    // even under a different username; ON CONFLICT covers the same-name race.
    let inserted = sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         SELECT $1, $2, $3
         WHERE NOT EXISTS (
             SELECT 1 FROM users WHERE role = $3 AND state <> 'Deleted'
         )
         ON CONFLICT (username) DO NOTHING",
    )
    .bind(&username)
    .bind(&hash)
    .bind(role)
    .execute(pool)
    .await?;
    let created = inserted.rows_affected() > 0;
    if created {
        tracing::info!(%username, %role, "bootstrap account created");
        if password == default_password {
            tracing::warn!(
                %username,
                %role,
                "bootstrap account uses the default password — change it before production use"
            );
        }
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::MIGRATOR;

    /// Number of embedded migrations (`migrations/0001` onward). Bump when a
    /// migration is added. Guards against an accidentally dropped or duplicated
    /// migration file without needing a live database.
    const MIGRATION_COUNT: usize = 30;

    #[test]
    fn migrator_has_all_schema_migrations() {
        let count = MIGRATOR.iter().count();
        assert_eq!(
            count, MIGRATION_COUNT,
            "expected migrations 0001-{MIGRATION_COUNT:04}, found {count}"
        );
    }

    /// Versions must be strictly increasing and start at 1 — `sqlx` applies them
    /// in this order, so a gap or reorder would change the applied schema.
    #[test]
    fn migration_versions_are_sequential() {
        let versions: Vec<i64> = MIGRATOR.iter().map(|m| m.version).collect();
        let expected: Vec<i64> = (1..=MIGRATION_COUNT)
            .map(|v| i64::try_from(v).expect("migration count fits i64"))
            .collect();
        assert_eq!(versions, expected);
    }

    /// The tests that run the standard protocols read every migration that
    /// writes them, so they run the protocols as they ship.
    #[test]
    fn the_protocol_tests_read_every_migration_that_writes_protocols() {
        for migration in MIGRATOR.iter() {
            if migration.sql.contains("public.protocols") {
                assert!(
                    probe_world::seeded::SOLUTION_MIGRATIONS.contains(&*migration.sql),
                    "{} writes the standard protocols and is not in SOLUTION_MIGRATIONS",
                    migration.description
                );
            }
        }
    }

    /// All migrations are forward-only (no reversible `down` scripts in this set).
    #[test]
    fn migrations_are_not_reversible() {
        assert!(MIGRATOR.iter().all(|m| !m.migration_type.is_reversible()));
    }
}

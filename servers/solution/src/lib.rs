//! Solution (site) management server — MS-003.
//!
//! This crate owns the Solution-server `PostgreSQL` schema (`data_model.md` §2) as a
//! set of `sqlx` migrations and provides the plumbing to apply them. Baseline-data
//! CRUD (TASK-015), solution lifecycle (TASK-016), OTA (TASK-017) and World Pack
//! generation (TASK-018) build on top of this schema in later tasks.

use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;

pub mod app;
pub mod auth;
pub mod cad;
pub mod config;
pub mod entities;
pub mod error;
pub mod fleet_client;
pub mod openapi;
pub mod ordersim_client;
pub mod page;
pub mod serve;
/// Test-only forced deletion (#113). Absent from any build without the
/// `test-support` feature — see the module docs before enabling it.
#[cfg(feature = "test-support")]
pub mod test_support;

/// Embedded schema migrations (`migrations/0001`–`0014`, `data_model.md` §2).
///
/// `sqlx::migrate!` validates the migration directory at compile time, so a
/// malformed or missing file is a build error rather than a runtime surprise.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Connect to `database_url` and apply all pending migrations.
///
/// Returns the connected pool so callers can reuse it for follow-up work.
///
/// # Errors
///
/// Returns an error if the database is unreachable or a migration fails to apply.
pub async fn connect_and_migrate(database_url: &str) -> anyhow::Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(database_url)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// Default bootstrap administrator credentials, used when the
/// `BOOTSTRAP_ADMIN_USERNAME` / `BOOTSTRAP_ADMIN_PASSWORD` env vars are unset
/// (TASK-058B, Master decision #088). `admin` is a reserved username
/// (`auth::RESERVED_USERNAMES`), so the API cannot create a competing account.
pub const DEFAULT_ADMIN_USERNAME: &str = "admin";
const DEFAULT_ADMIN_PASSWORD: &str = "admin";

/// Ensure at least one active `Administrator` exists, seeding one from
/// `BOOTSTRAP_ADMIN_USERNAME` + `BOOTSTRAP_ADMIN_PASSWORD` (default
/// `admin`/`admin` per var) when none does (TASK-136, defaults + guard in
/// TASK-058B).
///
/// User-management endpoints are admin-gated, so a fresh database has no way to
/// create its first account through the API. Seeding is gated on "no active
/// administrator exists" rather than username conflict alone — otherwise
/// renaming the bootstrap account would free its username and the next restart
/// would silently resurrect a default-credential admin. The same gate makes a
/// restart recover a deployment whose last admin was deleted.
///
/// # Errors
///
/// Returns an error if the existence check, password hashing, or the insert
/// fails.
pub async fn ensure_bootstrap_admin(pool: &PgPool) -> anyhow::Result<()> {
    let has_admin: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE role = 'Administrator' AND state <> 'Deleted')",
    )
    .fetch_one(pool)
    .await?;
    if has_admin {
        return Ok(());
    }
    let username = std::env::var("BOOTSTRAP_ADMIN_USERNAME")
        .unwrap_or_else(|_| DEFAULT_ADMIN_USERNAME.to_owned());
    let password = std::env::var("BOOTSTRAP_ADMIN_PASSWORD")
        .unwrap_or_else(|_| DEFAULT_ADMIN_PASSWORD.to_owned());
    let hash = bcrypt::hash(&password, bcrypt::DEFAULT_COST)?;
    // The NOT EXISTS re-check keeps two racing instances from double-seeding
    // even under a different username; ON CONFLICT covers the same-name race.
    let inserted = sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         SELECT $1, $2, 'Administrator'
         WHERE NOT EXISTS (
             SELECT 1 FROM users WHERE role = 'Administrator' AND state <> 'Deleted'
         )
         ON CONFLICT (username) DO NOTHING",
    )
    .bind(&username)
    .bind(&hash)
    .execute(pool)
    .await?;
    if inserted.rows_affected() > 0 {
        tracing::info!(%username, "bootstrap administrator created");
        if password == DEFAULT_ADMIN_PASSWORD {
            tracing::warn!(
                %username,
                "bootstrap administrator uses the default password — change it before production use"
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::MIGRATOR;

    /// Current embedded set = the 14 baseline-data tables of `data_model.md` §2,
    /// the 0015 promotion-axis alteration (ADR-020, TASK-058E), 0016
    /// organizations (TASK-155), 0017 WI-pack family/supersede (TASK-137), 0018
    /// `job_templates` (ADR-021), 0019 `layouts` -> `maps` rename (ADR-024),
    /// 0020 `overlays` (ADR-020 축1, TASK-059A), 0021
    /// `robot_instances.seed_pose` (TASK-154 ②) and 0022 world-pack map
    /// cascade (#102 A7) and 0023 `map_versions` (ADR-028, TASK-059B) and 0026
    /// organization state + label threading (ADR-030) and 0028
    /// `simulation_jobs` + `simulation_reservations` (ADR-043, TASK-158 ①).
    /// Bump when a migration is added. Guards against an accidentally dropped or
    /// duplicated migration file without needing a live database.
    const MIGRATION_COUNT: usize = 28;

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

    /// All migrations are forward-only (no reversible `down` scripts in this set).
    #[test]
    fn migrations_are_not_reversible() {
        assert!(MIGRATOR.iter().all(|m| !m.migration_type.is_reversible()));
    }
}

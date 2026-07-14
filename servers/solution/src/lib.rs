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
pub mod config;
pub mod entities;
pub mod error;
pub mod openapi;
pub mod page;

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

/// Seed a bootstrap `Administrator` from `BOOTSTRAP_ADMIN_USERNAME` +
/// `BOOTSTRAP_ADMIN_PASSWORD` when both are set (TASK-136).
///
/// User-management endpoints are admin-gated, so a fresh database has no way to
/// create its first account through the API. This gives operators an env-driven
/// bootstrap that bakes no secret into the source tree. Idempotent: it does
/// nothing if the username already exists (`ON CONFLICT DO NOTHING`), and it is
/// a no-op when the env vars are unset.
///
/// # Errors
///
/// Returns an error if password hashing or the insert fails.
pub async fn ensure_bootstrap_admin(pool: &PgPool) -> anyhow::Result<()> {
    let (Ok(username), Ok(password)) = (
        std::env::var("BOOTSTRAP_ADMIN_USERNAME"),
        std::env::var("BOOTSTRAP_ADMIN_PASSWORD"),
    ) else {
        return Ok(());
    };
    let hash = bcrypt::hash(&password, bcrypt::DEFAULT_COST)?;
    let inserted = sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         VALUES ($1, $2, 'Administrator')
         ON CONFLICT (username) DO NOTHING",
    )
    .bind(&username)
    .bind(&hash)
    .execute(pool)
    .await?;
    if inserted.rows_affected() > 0 {
        tracing::info!(%username, "bootstrap administrator created");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::MIGRATOR;

    /// The embedded set must match the 14 baseline-data tables of `data_model.md` §2.
    /// This guards against an accidentally dropped or duplicated migration file
    /// without needing a live database.
    #[test]
    fn migrator_has_fourteen_schema_migrations() {
        let count = MIGRATOR.iter().count();
        assert_eq!(count, 14, "expected migrations 0001-0014, found {count}");
    }

    /// Versions must be strictly increasing and start at 1 — `sqlx` applies them
    /// in this order, so a gap or reorder would change the applied schema.
    #[test]
    fn migration_versions_are_sequential() {
        let versions: Vec<i64> = MIGRATOR.iter().map(|m| m.version).collect();
        let expected: Vec<i64> = (1..=14).collect();
        assert_eq!(versions, expected);
    }

    /// All migrations are forward-only (no reversible `down` scripts in this set).
    #[test]
    fn migrations_are_not_reversible() {
        assert!(MIGRATOR.iter().all(|m| !m.migration_type.is_reversible()));
    }
}

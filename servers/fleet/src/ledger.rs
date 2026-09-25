//! The fleet's order ledger: the `ledger` schema of its own `TimescaleDB`.
//!
//! An order is accepted only once it is written here, and it is the only copy
//! of every order the fleet took. The Solution database is never used for it,
//! so a stopped Solution does not stop order intake. See ADR-077.

use std::str::FromStr as _;
use std::time::Duration;

use sqlx::PgPool;
use sqlx::migrate::{MigrateError, Migrator};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

/// Embedded ledger migrations (`migrations/`).
///
/// `sqlx::migrate!` validates the directory at compile time, so a malformed
/// migration is a build error rather than a boot failure. Its bookkeeping table
/// `_sqlx_migrations` lands in the connection's default schema, not `ledger`.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Upper bound on ledger connections.
const MAX_CONNECTIONS: u32 = 5;

/// How long a caller waits for a connection, the first one at boot included.
/// Kept short: a fleet whose ledger is down must say so promptly, not hang.
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

/// Why the ledger could not be opened.
#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    /// The URL does not parse or the database cannot be reached.
    #[error("connect: {0}")]
    Connect(#[from] sqlx::Error),
    /// A migration failed to apply.
    #[error("migrate: {0}")]
    Migrate(#[from] MigrateError),
}

/// A connected, migrated order ledger.
#[derive(Debug, Clone)]
pub struct Ledger {
    pool: PgPool,
}

impl Ledger {
    /// Connects to `url` and applies pending migrations.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Connect`] when the database is unreachable within the
    /// acquire timeout, [`LedgerError::Migrate`] when a migration fails.
    pub async fn connect(url: &str) -> Result<Self, LedgerError> {
        let pool = PgPoolOptions::new()
            .max_connections(MAX_CONNECTIONS)
            .acquire_timeout(ACQUIRE_TIMEOUT)
            .connect(url)
            .await?;
        MIGRATOR.run(&pool).await?;
        Ok(Self { pool })
    }

    /// The connection pool.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

/// `host:port/database` for a banner or log line. The password never appears;
/// an unparseable URL is described as such rather than echoed.
#[must_use]
pub fn describe_url(url: &str) -> String {
    match PgConnectOptions::from_str(url) {
        Ok(options) => format!(
            "{}:{}/{}",
            options.get_host(),
            options.get_port(),
            options.get_database().unwrap_or("<default>")
        ),
        Err(_) => "<unparseable URL>".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::describe_url;

    #[test]
    fn describe_url_omits_the_password() {
        let described = describe_url("postgresql://probe:s3cret@db.local:5433/probe_fleet");
        assert_eq!(described, "db.local:5433/probe_fleet");
        assert!(!described.contains("s3cret"));
    }

    #[test]
    fn describe_url_does_not_echo_an_unparseable_url() {
        assert_eq!(describe_url("not a url s3cret"), "<unparseable URL>");
    }

    #[test]
    fn migrations_are_forward_only() {
        assert!(super::MIGRATOR.iter().count() >= 1);
        assert!(
            super::MIGRATOR
                .iter()
                .all(|m| !m.migration_type.is_reversible())
        );
    }
}

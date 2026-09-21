//! Solution (site) management server — MS-003.
//!
//! This crate owns the Solution-server `PostgreSQL` schema (`data_model.md` §2) as a
//! set of `sqlx` migrations and provides the plumbing to apply them. Baseline-data
//! CRUD (TASK-015), solution lifecycle (TASK-016), OTA (TASK-017) and World Pack
//! generation (TASK-018) build on top of this schema in later tasks.

use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;

pub mod agent_reporting;
pub mod app;
pub mod auth;
pub mod cad;
pub mod config;
pub mod entities;
pub mod error;
pub mod fleet_client;
pub mod fleet_signal;
pub mod openapi;
pub mod ordersim_client;
pub mod page;
pub mod release_delivery;
pub mod serve;
/// Signal-triggered install coordinator (TASK-064 ④-c-②): consumes the
/// Fleet→Solution update-ready signals and drives `Stage`+`Install` on the
/// robot's host agent.
pub mod sw_update_installer;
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

/// Default bootstrap credentials, used when the matching `BOOTSTRAP_*` env vars
/// are unset (TASK-058B, Master decision #088; the developer seat added #140).
/// Both names are reserved (`auth::RESERVED_USERNAMES`), so the API cannot
/// create a competing account.
pub const DEFAULT_ADMIN_USERNAME: &str = "admin";
const DEFAULT_ADMIN_PASSWORD: &str = "admin";
pub const DEFAULT_DEVELOPER_USERNAME: &str = "developer";
const DEFAULT_DEVELOPER_PASSWORD: &str = "developer";

/// Seed the two bootstrap seats — an `Administrator` and a `Developer` — when a
/// database has none yet (TASK-136, defaults + guard in TASK-058B, developer
/// seat #140). Credentials come from `BOOTSTRAP_ADMIN_*` /
/// `BOOTSTRAP_DEVELOPER_*`, defaulting to `admin`/`admin` and
/// `developer`/`developer`.
///
/// User-management endpoints are admin-gated, so a fresh database has no way to
/// create its first account through the API. Seeding is gated on "no active
/// administrator exists" rather than username conflict alone — otherwise
/// renaming the bootstrap account would free its username and the next restart
/// would silently resurrect a default-credential admin. The same gate makes a
/// restart recover a deployment whose last admin was deleted.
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
        "SELECT EXISTS(SELECT 1 FROM users WHERE role = 'Administrator' AND state <> 'Deleted')",
    )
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

    /// Current embedded set = the 14 baseline-data tables of `data_model.md` §2,
    /// the 0015 promotion-axis alteration (ADR-020, TASK-058E), 0016
    /// organizations (TASK-155), 0017 WI-pack family/supersede (TASK-137), 0018
    /// `job_templates` (ADR-021), 0019 `layouts` -> `maps` rename (ADR-024),
    /// 0020 `overlays` (ADR-020 축1, TASK-059A), 0021
    /// `robot_instances.seed_pose` (TASK-154 ②) and 0022 world-pack map
    /// cascade (#102 A7) and 0023 `map_versions` (ADR-028, TASK-059B) and 0026
    /// organization state + label threading (ADR-030) and 0028
    /// `simulation_jobs` + `simulation_reservations` (ADR-043, TASK-158 ①) and
    /// 0029 `sw_instances` + `sw_instances_list` view (ADR-046, TASK-159) and
    /// 0030 machine binding on `sw_instances` (TASK-065 §결정 1) and 0031 the
    /// software three tiers + OS axis — `sw_packages` becomes the series, the old
    /// table becomes `sw_releases`, and per-OS builds move to
    /// `sw_release_artifacts` (TASK-160 슬라이스 0) and 0032 `host_kind` on
    /// `sw_instances` — what the host *is*, decided at approval because a
    /// background service installed by winget/apt has nowhere to ask, and 0033
    /// manufacturer as an organization reference on the catalog tier plus
    /// organization inheritance from the host agent (ADR-030 Amendment 1), and
    /// 0034 the host fingerprint recorded on the supervisor row so a machine
    /// that loses its identity file can still be recognised (TASK-167 ③-b), and
    /// 0035 `sw_update_signals` — the audit of the Fleet→Solution update-ready
    /// signal (TASK-064 ④-c-①), and 0036 the status axis on that table —
    /// `pending`→`installing`→`installed`/`failed` — so the install coordinator
    /// can claim a signal and record how far its install got (TASK-064 ④-c-②).
    /// 0037 payload max exposure, 0038 the `Unresponsive` state on `sw_instances`
    /// (TASK-160 B46-A), and 0039 the equipment reference tier — `equipment_types`
    /// with the seven generic system rows, `equipments.type_id`, and the two read
    /// views (ADR-062, TASK-173 S1), and 0040 the `placements` column on `equipment_rows`
    /// (which overlays place a unit) plus the GIN index that makes that lookup cheap
    /// (TASK-173 S2), and 0041 the `placed` boolean shadow of that column so the list
    /// filter 「미배치」 can bind to it (TASK-173 S3), and 0042 `protocols` +
    /// `protocol_versions` + `solutions.protocol_pins` with the six standard templates
    /// (ADR-063, TASK-174 slice 1), and 0043 the `protocol_rows` reference count that
    /// also sees overlay `direct_comm` references (slice 3).
    /// Bump when a migration is added. Guards against an accidentally dropped or
    /// duplicated migration file without needing a live database.
    const MIGRATION_COUNT: usize = 78;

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

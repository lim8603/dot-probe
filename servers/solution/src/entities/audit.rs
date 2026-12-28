//! `audit_log` writes and per-target reads.
//!
//! A change worth a governance trail appends a row through `record`, inside the
//! same transaction as the change itself; `for_target` reads one target's history
//! back, newest first.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

/// One audit trail entry, as served by history endpoints.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AuditEntry {
    pub id: i64,
    pub user_id: Option<Uuid>,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<Uuid>,
    pub detail: Option<Value>,
    pub created_at: DateTime<Utc>,
}

/// Appends one audit row.
///
/// Generic over the executor so a caller can write inside the same transaction as
/// the state change it records. `ip` is the best-effort client address
/// ([`crate::auth::ClientIp`]); `None` when it is unknown.
pub(crate) async fn record<'e, E>(
    executor: E,
    user_id: impl Into<Option<Uuid>>,
    action: &str,
    target_type: &str,
    target_id: Uuid,
    detail: Value,
    ip: Option<&str>,
) -> Result<(), sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query(
        "INSERT INTO audit_log (user_id, action, target_type, target_id, detail, ip_address)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user_id.into())
    .bind(action)
    .bind(target_type)
    .bind(target_id)
    .bind(detail)
    .bind(ip)
    .execute(executor)
    .await?;
    Ok(())
}

/// The newest audit entries for one target, newest first.
///
/// "Newest" is the record id, the order the entries were written in: `created_at` is the
/// database's wall clock, which can step back, and the limit would then cut the wrong end.
pub(crate) async fn for_target(
    pool: &sqlx::PgPool,
    target_type: &str,
    target_id: Uuid,
    limit: i64,
) -> Result<Vec<AuditEntry>, sqlx::Error> {
    sqlx::query_as::<_, AuditEntry>(
        "SELECT id, user_id, action, target_type, target_id, detail, created_at
         FROM audit_log
         WHERE target_type = $1 AND target_id = $2
         ORDER BY id DESC
         LIMIT $3",
    )
    .bind(target_type)
    .bind(target_id)
    .bind(limit)
    .fetch_all(pool)
    .await
}

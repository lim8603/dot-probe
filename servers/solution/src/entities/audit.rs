//! `audit_log` writes + per-target reads (`data_model.md` §2.14).
//!
//! The table existed since TASK-016 but nothing wrote to it; TASK-058E wires
//! solution lifecycle transitions (start/stop/promote/retire/clone) through
//! [`record`] so the solution detail view has a real history source. Other
//! target types can adopt the same helper later.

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

/// Append one audit row. Generic over the executor so callers can write inside
/// the same transaction as the state change they are recording. `ip` is the
/// best-effort client address ([`crate::auth::ClientIp`]) — the column existed
/// since 0014 but was never written until #101 (B3).
pub(crate) async fn record<'e, E>(
    executor: E,
    user_id: Uuid,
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
    .bind(user_id)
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
         ORDER BY created_at DESC, id DESC
         LIMIT $3",
    )
    .bind(target_type)
    .bind(target_id)
    .bind(limit)
    .fetch_all(pool)
    .await
}

//! The lines about payload instances in the ledger: written with the orders whose work made
//! them, and kept until the Solution has taken them. See ADR-115.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::ledger::{Ledger, text_without_nul};
use crate::payload_moves::PayloadMove;
use crate::persist::payload_id_kept;

/// Lines one answer carries at most; the asker reads the rest by asking again.
pub const MOVES_PAGE: usize = 1_000;

/// A line as the ledger keeps it.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct KeptMove {
    /// The line's own id.
    pub id: Uuid,
    /// The payload's identifier.
    pub payload_id: String,
    /// The payload type its order names.
    pub payload_type: Option<String>,
    /// What came of it: [`MoveKind::as_str`](crate::payload_moves::MoveKind::as_str).
    pub kind: String,
    /// The kind of place: [`MovePlace::kind`](crate::payload_moves::MovePlace::kind).
    pub place_kind: String,
    /// The place's id, or the words a person gave for it.
    pub place_id: Option<String>,
    /// The robot that did it, or had it.
    pub robot_id: Option<Uuid>,
    /// The order whose work it was.
    pub order_id: Uuid,
    /// The solution the fleet served.
    pub solution_id: Option<String>,
    /// When the fleet learned it.
    pub at: DateTime<Utc>,
    /// Whether it is a use of the payload.
    pub counts: bool,
}

impl From<KeptMove> for probe_proto::fleet::PayloadMove {
    fn from(line: KeptMove) -> Self {
        Self {
            id: line.id.to_string(),
            payload_id: payload_id_kept(line.payload_id).unwrap_or_default(),
            payload_type: line.payload_type.unwrap_or_default(),
            kind: line.kind,
            place_kind: line.place_kind,
            place_id: line.place_id.unwrap_or_default(),
            robot_id: line.robot_id.map(|id| id.to_string()).unwrap_or_default(),
            order_id: line.order_id.to_string(),
            solution_id: line.solution_id.unwrap_or_default(),
            at_ms: line.at.timestamp_millis(),
            counts: line.counts,
        }
    }
}

/// Writes the lines `moves` of `order_id`'s work. One the ledger holds already stays as it
/// was first told.
pub(crate) async fn insert(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
    moves: &[PayloadMove],
) -> Result<(), sqlx::Error> {
    for line in moves {
        let at = i64::try_from(line.at_ms)
            .ok()
            .and_then(DateTime::<Utc>::from_timestamp_millis)
            .unwrap_or_else(Utc::now);
        sqlx::query(
            "INSERT INTO ledger.payload_moves \
                 (id, payload_id, payload_type, kind, place_kind, place_id, robot_id, \
                  order_id, solution_id, at, counts) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(line.id)
        .bind(text_without_nul(&line.payload_id))
        .bind(line.payload_type.as_deref().map(text_without_nul))
        .bind(line.kind.as_str())
        .bind(line.place.kind())
        .bind(line.place.id().as_deref().map(text_without_nul))
        .bind(line.robot_id)
        .bind(order_id)
        .bind(line.solution_id.as_deref().map(text_without_nul))
        .bind(at)
        .bind(line.counts)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

impl Ledger {
    /// Deletes the lines the Solution has `taken` (ones not held are ignored), then lists
    /// those it has not, the first written first, at most `limit`. The flag says that more
    /// remain. One transaction, so no line is gone without its taking having been answered.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn take_and_list_payload_moves(
        &self,
        taken: &[Uuid],
        limit: usize,
    ) -> Result<(Vec<KeptMove>, bool), sqlx::Error> {
        let mut tx = self.pool().begin().await?;
        if !taken.is_empty() {
            sqlx::query("DELETE FROM ledger.payload_moves WHERE id = ANY($1)")
                .bind(taken)
                .execute(&mut *tx)
                .await?;
        }
        let ask = i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1);
        let mut lines: Vec<KeptMove> = sqlx::query_as(
            "SELECT id, payload_id, payload_type, kind, place_kind, place_id, robot_id, \
                    order_id, solution_id, at, counts \
               FROM ledger.payload_moves ORDER BY arrival LIMIT $1",
        )
        .bind(ask)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let more = lines.len() > limit;
        lines.truncate(limit);
        Ok((lines, more))
    }

    /// Deletes the lines no Solution has taken for as long as finished orders are kept
    /// ([`Ledger::retention_days`]). Returns how many: each is a move, and maybe a use, the
    /// record of its payload never hears of.
    ///
    /// # Errors
    ///
    /// Any database error, or [`NOT_THE_HOLDER`](crate::ledger::NOT_THE_HOLDER) on a fenced
    /// ledger whose lease is another run's; nothing is deleted then.
    pub async fn prune_payload_moves(&self) -> Result<u64, sqlx::Error> {
        let mut tx = self.begin_fenced().await?;
        let gone = sqlx::query(
            "DELETE FROM ledger.payload_moves \
              WHERE recorded_at < now() - make_interval(days => $1)",
        )
        .bind(self.retention_arg())
        .execute(&mut *tx)
        .await?;
        self.commit_fenced(tx).await?;
        Ok(gone.rows_affected())
    }
}

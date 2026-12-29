//! What the slots of the robots that work by slots hold, in the ledger: a row per change of
//! a slot, written with the robot's own row of `ledger.robot_payload`, which stays the
//! summary a fleet that knows of no slots goes by. See ADR-115.

use uuid::Uuid;

use crate::fleet_core::SlotMark;
use crate::ledger::{Actor, Ledger};
use crate::persist::SlotPayloadRow;

/// Writes what `marks` say of the slots of `robot`, beside its summary `summary_id` of the
/// same change; `None` = a later change wrote the last one already.
pub(crate) async fn insert(
    conn: &mut sqlx::PgConnection,
    robot: Uuid,
    summary_id: Option<i64>,
    marks: &[SlotMark],
    (order_id, actor): (Option<Uuid>, Option<&Actor>),
) -> Result<(), sqlx::Error> {
    for mark in marks {
        sqlx::query(
            "INSERT INTO ledger.slot_payload \
                 (robot_id, slot, aboard, payload_type, payload_id, order_id, actor_sub, \
                  actor_role, summary_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, \
                     COALESCE($9, (SELECT max(id) FROM ledger.robot_payload \
                                    WHERE robot_id = $1), 0))",
        )
        .bind(robot)
        .bind(mark.slot.as_deref())
        .bind(mark.aboard)
        .bind(mark.payload_type.as_deref())
        .bind(mark.payload_id.as_deref())
        .bind(order_id)
        .bind(actor.map(|a| a.sub.as_str()))
        .bind(actor.map(|a| a.role.as_str()))
        .bind(summary_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

impl Ledger {
    /// What the last row of each slot of each robot says, and the robots with a slot left
    /// out: a summary was written since that slot's row with no word of any slot, by a fleet
    /// that knows of none, and where the payload it speaks of went nobody has said.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn slot_payloads(&self) -> Result<(Vec<SlotPayloadRow>, Vec<Uuid>), sqlx::Error> {
        type Row = (
            Uuid,
            Option<String>,
            bool,
            bool,
            Option<String>,
            Option<String>,
            bool,
        );
        let last: Vec<Row> = sqlx::query_as(
            "SELECT l.robot_id, l.slot, l.aboard, l.actor_sub IS NOT NULL, \
                    l.payload_type, l.payload_id, \
                    EXISTS (SELECT 1 FROM ledger.robot_payload p \
                             WHERE p.robot_id = l.robot_id AND p.id > l.summary_id \
                               AND NOT EXISTS (SELECT 1 FROM ledger.slot_payload w \
                                                WHERE w.summary_id = p.id)) \
               FROM (SELECT DISTINCT ON (robot_id, slot) * FROM ledger.slot_payload \
                      ORDER BY robot_id, slot, id DESC) l \
              ORDER BY l.robot_id, l.slot",
        )
        .fetch_all(self.pool())
        .await?;
        let mut rows = Vec::with_capacity(last.len());
        let mut overtaken = Vec::new();
        for (robot_id, slot, aboard, said, payload_type, payload_id, is_overtaken) in last {
            if is_overtaken {
                overtaken.push(robot_id);
                continue;
            }
            rows.push(SlotPayloadRow {
                robot_id,
                slot,
                aboard,
                said,
                payload_type,
                payload_id,
            });
        }
        overtaken.dedup();
        Ok((rows, overtaken))
    }
}

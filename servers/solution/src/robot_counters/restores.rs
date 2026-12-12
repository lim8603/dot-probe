//! Restores asked of a robot's new controller and the rows of the chains they
//! restore.
//!
//! Each restore request is recorded once, with every input it sends fixed:
//! the controller it is meant for, a fresh identity the restored chain goes on
//! under, and the copy. Only the target can carry it out, so its outcome is
//! settled by the target alone: its restored row (applied) or its refusal.
//! Another controller's `WRONG_CONTROLLER` proves only that that one did not.
//!
//! A restored chain's rows name their restore by identity. They stay apart
//! from the held chain (`held`) until their restore's restored row is taken
//! in, and for good when a later restore has taken the chain over: two
//! restores from copies that lacked each other's counts overlap, and what one
//! controller counted is shown as missing. See ADR-091.

use chrono::Utc;
use prost::Message as _;
use serde::Serialize;
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    Chain, Head, KIND_BASELINE, KIND_PART_REPLACED, KIND_RESTORED, Mismatch, Relayed, RelayedRow,
    Values, Verdict, judge, keep_head, keep_row, other_mismatch, values_of,
};

/// A restore request as first recorded: every attempt under its id sends
/// these, never what holds at the moment of the attempt.
#[derive(Debug, Clone)]
pub struct Asked {
    pub request_id: Uuid,
    /// The order Solution made its requests in.
    id: i64,
    restart_id: Option<i64>,
    pub target_chain_id: String,
    pub target_host_id: String,
    pub continue_chain_id: String,
    pub copy_seq: i64,
    pub copy_hash: Vec<u8>,
    pub copy_chain_id: Option<String>,
    pub first_hash: Option<Vec<u8>>,
    /// The earlier requests whose outcome was unknown when this one was made.
    unknown_before: Vec<Uuid>,
    outcome: String,
}

type AskedRow = (
    Uuid,
    i64,
    Option<i64>,
    String,
    String,
    String,
    i64,
    Vec<u8>,
    Option<String>,
    Option<Vec<u8>>,
    Vec<Uuid>,
    String,
);

const ASKED_COLUMNS: &str = "request_id, id, restart_id, target_chain_id, target_host_id, \
     continue_chain_id, copy_seq, copy_hash, copy_chain_id, first_hash, unknown_before, outcome";

const OUTCOME_SENT: &str = "sent";
const OUTCOME_APPLIED: &str = "applied";

impl From<AskedRow> for Asked {
    fn from(row: AskedRow) -> Self {
        let (
            request_id,
            id,
            restart_id,
            target_chain_id,
            target_host_id,
            continue_chain_id,
            copy_seq,
            copy_hash,
            copy_chain_id,
            first_hash,
            unknown_before,
            outcome,
        ) = row;
        Self {
            request_id,
            id,
            restart_id,
            target_chain_id,
            target_host_id,
            continue_chain_id,
            copy_seq,
            copy_hash,
            copy_chain_id,
            first_hash,
            unknown_before,
            outcome,
        }
    }
}

impl Asked {
    /// Whether `body`, of a row of kind `kind` numbered `seq`, is this
    /// restore's restored row: made under its request and going on from its
    /// copy.
    fn restored_by(&self, kind: &str, seq: u64, body: &probe_proto::fleet::CountersBody) -> bool {
        kind == KIND_RESTORED
            && Uuid::parse_str(body.request_id.trim()).ok() == Some(self.request_id)
            && i64::try_from(seq).is_ok_and(|seq| seq == self.copy_seq.saturating_add(1))
            && body.prev_hash == self.copy_hash
    }

    fn applied(&self) -> bool {
        self.outcome == OUTCOME_APPLIED
    }
}

/// The restore recorded under `request_id` on `robot`.
///
/// # Errors
/// The database's.
pub async fn recorded(
    pool: &PgPool,
    robot: Uuid,
    request_id: Uuid,
) -> Result<Option<Asked>, sqlx::Error> {
    let row: Option<AskedRow> = sqlx::query_as(&format!(
        "SELECT {ASKED_COLUMNS} FROM robot_counter_restores
          WHERE robot_instance_id = $1 AND request_id = $2"
    ))
    .bind(robot)
    .bind(request_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(Asked::from))
}

/// The restore whose restored chain goes on under `identity`.
async fn of_identity(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    identity: &str,
) -> Result<Option<Asked>, sqlx::Error> {
    let row: Option<AskedRow> = sqlx::query_as(&format!(
        "SELECT {ASKED_COLUMNS} FROM robot_counter_restores
          WHERE robot_instance_id = $1 AND continue_chain_id = $2"
    ))
    .bind(robot)
    .bind(identity)
    .fetch_optional(tx)
    .await?;
    Ok(row.map(Asked::from))
}

/// The controller a robot is connected with now, by its announce as the fleet
/// last relayed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub connected: bool,
    pub chain_id: String,
    pub host_id: String,
    pub restore_target: bool,
}

/// `robot`'s link as last read; `None` before any read.
///
/// # Errors
/// The database's.
pub async fn link(pool: &PgPool, robot: Uuid) -> Result<Option<Link>, sqlx::Error> {
    let row: Option<(bool, String, String, bool)> = sqlx::query_as(
        "SELECT connected, chain_id, host_id, restore_target FROM robot_counter_links
          WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .fetch_optional(pool)
    .await?;
    Ok(
        row.map(|(connected, chain_id, host_id, restore_target)| Link {
            connected,
            chain_id,
            host_id,
            restore_target,
        }),
    )
}

/// Keeps the links a fleet listed for `robots`: each robot it left out is no
/// longer connected through it.
///
/// # Errors
/// The database's.
pub async fn keep_links(
    pool: &PgPool,
    robots: &[Uuid],
    links: &[probe_proto::fleet::RobotCountersLink],
) -> Result<(), sqlx::Error> {
    for robot in robots {
        let link = links
            .iter()
            .find(|l| Uuid::parse_str(l.robot_id.trim()).ok() == Some(*robot));
        sqlx::query(
            "INSERT INTO robot_counter_links
                    (robot_instance_id, connected, chain_id, host_id, restore_target, seen_at)
             VALUES ($1, $2, $3, $4, $5, now())
             ON CONFLICT (robot_instance_id) DO UPDATE
                SET connected = EXCLUDED.connected, chain_id = EXCLUDED.chain_id,
                    host_id = EXCLUDED.host_id, restore_target = EXCLUDED.restore_target,
                    seen_at = now()",
        )
        .bind(robot)
        .bind(link.is_some())
        .bind(link.map_or("", |l| l.chain_id.trim()).to_ascii_lowercase())
        .bind(link.map_or("", |l| l.host_id.trim()).to_ascii_lowercase())
        .bind(link.is_some_and(|l| l.restore_target))
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Why a new restore cannot be asked now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskRefusal {
    /// The robot's fleet does not list it connected.
    NotConnected,
    /// The connected controller does not carry restores aimed at it.
    NeedsUpdate,
    /// No row of the robot's chain is held.
    NoCopy,
    /// The connected controller is not one waiting for a restore: it keeps the
    /// held chain, its own chain was never seen, or it went two ways.
    NotRestorable,
    /// The robot could not tell the copy from its own chain: neither the held
    /// chain's identity nor its first row is known.
    NoFirstRow,
}

/// The head row held, as a copy: its number, hash and the held chain's
/// identity.
type HeldCopy = (Option<i64>, Option<Vec<u8>>, Option<String>);

/// Records a new restore of `robot` under `request_id`, or returns the one
/// already recorded under it, which is sent as it was first recorded.
///
/// A new one is meant for the controller connected now, goes on under a fresh
/// identity, and copies the newest row held. The earlier restores whose
/// outcome is unknown are recorded with it: this copy lacks whatever their
/// controllers counted.
///
/// # Errors
/// The database's.
pub async fn ask(
    pool: &PgPool,
    robot: Uuid,
    request_id: Uuid,
) -> Result<Result<Asked, AskRefusal>, sqlx::Error> {
    if let Some(asked) = recorded(pool, robot, request_id).await? {
        return Ok(Ok(asked));
    }
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(robot)
        .execute(&mut *tx)
        .await?;
    let held: Option<HeldCopy> = sqlx::query_as(
        "SELECT seq, hash, chain_id FROM robot_counters WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((Some(copy_seq), Some(copy_hash), held_identity)) = held else {
        return Ok(Err(AskRefusal::NoCopy));
    };
    let link: Option<(bool, String, String, bool)> = sqlx::query_as(
        "SELECT connected, chain_id, host_id, restore_target FROM robot_counter_links
          WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((true, target_chain_id, target_host_id, restore_target)) = link else {
        return Ok(Err(AskRefusal::NotConnected));
    };
    if !restore_target || target_chain_id.is_empty() {
        return Ok(Err(AskRefusal::NeedsUpdate));
    }
    if held_identity.as_deref() == Some(target_chain_id.as_str()) {
        return Ok(Err(AskRefusal::NotRestorable));
    }
    let restart: Option<(i64, bool)> = sqlx::query_as(
        "SELECT id, forked FROM robot_counter_restarts
          WHERE robot_instance_id = $1 AND ended_at IS NULL AND new_chain_id = $2",
    )
    .bind(robot)
    .bind(&target_chain_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((restart_id, false)) = restart else {
        return Ok(Err(AskRefusal::NotRestorable));
    };
    let first_hash: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT hash FROM robot_counter_rows
          WHERE robot_instance_id = $1 AND seq = 1 AND verdict NOT IN ('mismatch', 'held')
          ORDER BY id LIMIT 1",
    )
    .bind(robot)
    .fetch_optional(&mut *tx)
    .await?;
    if held_identity.is_none() && first_hash.is_none() {
        return Ok(Err(AskRefusal::NoFirstRow));
    }
    let row: AskedRow = sqlx::query_as(&format!(
        "INSERT INTO robot_counter_restores
                (request_id, robot_instance_id, restart_id, target_chain_id, target_host_id,
                 continue_chain_id, copy_seq, copy_hash, copy_chain_id, first_hash,
                 unknown_before)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
                 ARRAY(SELECT request_id FROM robot_counter_restores
                        WHERE robot_instance_id = $2 AND outcome = '{OUTCOME_SENT}'
                        ORDER BY id))
         RETURNING {ASKED_COLUMNS}"
    ))
    .bind(request_id)
    .bind(robot)
    .bind(restart_id)
    .bind(&target_chain_id)
    .bind(&target_host_id)
    .bind(Uuid::new_v4().to_string())
    .bind(copy_seq)
    .bind(&copy_hash)
    .bind(held_identity.as_deref())
    .bind(first_hash.as_deref())
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Ok(Asked::from(row)))
}

/// The copy `asked` goes on from, as the robot sent it.
///
/// # Errors
/// The database's.
pub async fn copy_row(
    pool: &PgPool,
    robot: Uuid,
    asked: &Asked,
) -> Result<Option<probe_proto::fleet::RobotCountersRow>, sqlx::Error> {
    let row: Option<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT kind, body FROM robot_counter_rows
          WHERE robot_instance_id = $1 AND seq = $2 AND hash = $3
          ORDER BY id LIMIT 1",
    )
    .bind(robot)
    .bind(asked.copy_seq)
    .bind(&asked.copy_hash)
    .fetch_optional(pool)
    .await?;
    Ok(
        row.map(|(kind, body)| probe_proto::fleet::RobotCountersRow {
            robot_id: robot.to_string(),
            seq: u64::try_from(asked.copy_seq).unwrap_or(0),
            kind,
            body,
            hash: asked.copy_hash.clone(),
            fleet_received_at_ms: 0,
        }),
    )
}

/// Records that the target refused `request_id`: the robot will not carry it
/// out as recorded.
///
/// # Errors
/// The database's.
pub async fn refused(pool: &PgPool, request_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE robot_counter_restores SET outcome = 'refused', settled_at = now()
          WHERE request_id = $1 AND outcome = 'sent'",
    )
    .bind(request_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Records that a controller other than the target answered `request_id`. It
/// settles nothing: the target may have carried it out before.
///
/// # Errors
/// The database's.
pub async fn wrong_controller(pool: &PgPool, request_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE robot_counter_restores SET wrong_controller_at = now() WHERE request_id = $1",
    )
    .bind(request_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// When `row` belongs to a restored chain that is not the held one, the
/// restore it names; `None` for any other row, which is judged against the
/// held chain.
pub(super) async fn kept_apart(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    row: &RelayedRow,
) -> Result<Option<Asked>, sqlx::Error> {
    let Some(identity) = super::identity_of(&row.body) else {
        return Ok(None);
    };
    let Some(asked) = of_identity(&mut *tx, robot, &identity).await? else {
        return Ok(None);
    };
    let held: Option<Option<String>> =
        sqlx::query_scalar("SELECT chain_id FROM robot_counters WHERE robot_instance_id = $1")
            .bind(robot)
            .fetch_optional(&mut *tx)
            .await?;
    Ok((held.flatten().as_deref() != Some(identity.as_str())).then_some(asked))
}

/// Takes in `row` of the chain `asked` restored, which is not the held chain,
/// in `tx`, which holds the robot's lock; commits it. Returns the chain's
/// state after it, or `None` when the row was received before.
///
/// Its restored row settles `asked` as applied and ends the restart it was
/// for. The restored chain then becomes the held chain, unless a later
/// restore already took it over, or the chain the copy is of went on past the
/// copy (the copy was stale, and the robot will not restore again). Any other
/// row is kept apart until then.
// One transaction read top to bottom: each way a restored row can end is a
// branch that commits, and splitting them would pass the transaction around.
#[allow(
    clippy::too_many_lines,
    reason = "one transaction whose ways out are each a short branch"
)]
pub(super) async fn take(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    robot: Uuid,
    row: &RelayedRow,
    asked: &Asked,
) -> Result<Option<Chain>, sqlx::Error> {
    let seq = i64::try_from(row.seq).unwrap_or(i64::MAX);
    let received: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM robot_counter_rows
                         WHERE robot_instance_id = $1 AND seq = $2 AND hash = $3)",
    )
    .bind(robot)
    .bind(seq)
    .bind(&row.hash)
    .fetch_one(&mut *tx)
    .await?;
    if received {
        return Ok(None);
    }
    let body = probe_proto::fleet::CountersBody::decode(row.body.as_slice()).ok();
    let restored = body
        .as_ref()
        .is_some_and(|body| asked.restored_by(&row.kind, row.seq, body));
    if !restored || asked.applied() {
        keep_apart(&mut tx, robot, row).await?;
        let state = chain_of(&mut tx, robot).await?;
        tx.commit().await?;
        return Ok(state);
    }
    sqlx::query(
        "UPDATE robot_counter_restores SET outcome = $2, settled_at = now()
          WHERE request_id = $1",
    )
    .bind(asked.request_id)
    .bind(OUTCOME_APPLIED)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE robot_counter_restarts SET ended_at = now()
          WHERE robot_instance_id = $1 AND ended_at IS NULL
            AND (id = $2 OR new_chain_id = $3)",
    )
    .bind(robot)
    .bind(asked.restart_id)
    .bind(&asked.target_chain_id)
    .execute(&mut *tx)
    .await?;
    let later: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM robot_counter_restores
                         WHERE robot_instance_id = $1 AND id > $2 AND outcome = $3)",
    )
    .bind(robot)
    .bind(asked.id)
    .bind(OUTCOME_APPLIED)
    .fetch_one(&mut *tx)
    .await?;
    if later {
        // A later restore took the chain over from a copy that lacked what
        // this one's controller counted.
        keep_apart(&mut tx, robot, row).await?;
        mark_overlapped(&mut tx, robot).await?;
        let state = chain_of(&mut tx, robot).await?;
        tx.commit().await?;
        return Ok(state);
    }
    let held: Option<Option<String>> =
        sqlx::query_scalar("SELECT chain_id FROM robot_counters WHERE robot_instance_id = $1")
            .bind(robot)
            .fetch_optional(&mut *tx)
            .await?;
    let held = held.flatten();
    let takes_over = match held.as_deref() {
        Some(held) => {
            sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM robot_counter_restores
                                 WHERE robot_instance_id = $1 AND continue_chain_id = $2
                                   AND request_id = ANY($3))",
            )
            .bind(robot)
            .bind(held)
            .bind(&asked.unknown_before)
            .fetch_one(&mut *tx)
            .await?
        }
        None => false,
    };
    let identity = super::identity_of(&row.body);
    let host = super::host_of(&row.body);
    if !takes_over && went_past_copy(&mut tx, robot, asked).await? {
        keep_row(
            &mut tx,
            robot,
            row,
            Chain::Mismatch,
            Some(Mismatch::CopyStale),
            identity.as_deref(),
            host.as_deref(),
        )
        .await?;
        let reason: Option<String> = sqlx::query_scalar(
            "SELECT mismatch_reason FROM robot_counters WHERE robot_instance_id = $1",
        )
        .bind(robot)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        let reason = reason
            .filter(|r| r != Mismatch::ChainRestarted.as_str())
            .unwrap_or_else(|| Mismatch::CopyStale.as_str().to_owned());
        keep_head(
            &mut tx,
            robot,
            row,
            &Verdict::Refused(Mismatch::CopyStale),
            Chain::Mismatch,
            Some(&reason),
            None,
        )
        .await?;
        tx.commit().await?;
        return Ok(Some(Chain::Mismatch));
    }
    let copy = copy_head(&mut tx, robot, asked).await?;
    let verdict = judge(
        robot,
        copy.as_ref(),
        &Relayed {
            seq: row.seq,
            kind: &row.kind,
            body: &row.body,
            hash: &row.hash,
        },
    );
    let after = match &verdict {
        Verdict::Taken(taken) => {
            keep_row(
                &mut tx,
                robot,
                row,
                taken.chain,
                None,
                identity.as_deref(),
                host.as_deref(),
            )
            .await?;
            let reason = if takes_over {
                Some(Mismatch::RestoresOverlapped.as_str().to_owned())
            } else if let Some(other) = other_mismatch(&mut tx, robot).await? {
                Some(other)
            } else if another_restart_open(&mut tx, robot).await? {
                Some(Mismatch::ChainRestarted.as_str().to_owned())
            } else {
                None
            };
            let after = if reason.is_some() {
                Chain::Mismatch
            } else {
                Chain::Unverified.max(taken.chain)
            };
            keep_head(
                &mut tx,
                robot,
                row,
                &verdict,
                after,
                reason.as_deref(),
                identity.as_deref(),
            )
            .await?;
            if let Some(identity) = identity.as_deref() {
                promote(&mut tx, robot, identity).await?;
            }
            chain_of(&mut tx, robot).await?.unwrap_or(after)
        }
        Verdict::Refused(mismatch) => {
            keep_row(
                &mut tx,
                robot,
                row,
                Chain::Mismatch,
                Some(*mismatch),
                identity.as_deref(),
                host.as_deref(),
            )
            .await?;
            keep_head(
                &mut tx,
                robot,
                row,
                &verdict,
                Chain::Mismatch,
                Some(mismatch.as_str()),
                None,
            )
            .await?;
            Chain::Mismatch
        }
        Verdict::Seen => return Ok(None),
    };
    tx.commit().await?;
    Ok(Some(after))
}

/// Keeps `row` apart from the held chain.
async fn keep_apart(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    row: &RelayedRow,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO robot_counter_rows
                (robot_instance_id, seq, kind, body, hash, fleet_received_at, verdict, reason,
                 chain_id, host_id)
         VALUES ($1, $2, $3, $4, $5, $6, 'held', NULL, $7, $8)",
    )
    .bind(robot)
    .bind(i64::try_from(row.seq).unwrap_or(i64::MAX))
    .bind(&row.kind)
    .bind(&row.body)
    .bind(&row.hash)
    .bind(row.fleet_received_at)
    .bind(super::identity_of(&row.body))
    .bind(super::host_of(&row.body))
    .execute(tx)
    .await?;
    Ok(())
}

async fn chain_of(tx: &mut sqlx::PgConnection, robot: Uuid) -> Result<Option<Chain>, sqlx::Error> {
    let chain: Option<String> =
        sqlx::query_scalar("SELECT chain FROM robot_counters WHERE robot_instance_id = $1")
            .bind(robot)
            .fetch_optional(tx)
            .await?;
    Ok(chain.map(|c| Chain::parse(&c)))
}

/// Makes the held chain a mismatch for restores that overlapped.
async fn mark_overlapped(tx: &mut sqlx::PgConnection, robot: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE robot_counters
            SET chain = 'mismatch', mismatch_reason = $2, updated_at = now()
          WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .bind(Mismatch::RestoresOverlapped.as_str())
    .execute(tx)
    .await?;
    Ok(())
}

/// Whether the controller connected now is another one still waiting for a
/// restore of its own: a restore ends only the restart it was meant for, so
/// the chain still reads as restarted for that one.
///
/// Only the connected controller counts. A restart of a controller taken out
/// stays open, and counting it would leave the chain restarted for good
/// while the controller in the robot keeps the held chain; should that
/// controller come back, its next row reads as a restart again.
async fn another_restart_open(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM robot_counter_restarts rs
                          JOIN robot_counter_links l
                            ON l.robot_instance_id = rs.robot_instance_id
                           AND l.connected AND l.chain_id = rs.new_chain_id
                         WHERE rs.robot_instance_id = $1 AND rs.ended_at IS NULL)",
    )
    .bind(robot)
    .fetch_one(tx)
    .await
}

/// Whether the chain the copy of `asked` is a row of went on past it: a row of
/// that chain, numbered above the copy, is held.
///
/// A row taken into the held chain is of the copy's chain unless it carries
/// another restore's identity: a copy sent before the held chain's identity
/// was known is followed by rows that carry it. Rows of another restore past
/// the copy are an overlap, not a stale copy.
async fn went_past_copy(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    asked: &Asked,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM robot_counter_rows r
                         WHERE r.robot_instance_id = $1 AND r.seq > $2
                           AND r.verdict NOT IN ('mismatch', 'held')
                           AND (r.chain_id IS NULL
                                OR r.chain_id = $3
                                OR NOT EXISTS (SELECT 1 FROM robot_counter_restores o
                                                WHERE o.robot_instance_id = $1
                                                  AND o.continue_chain_id = r.chain_id)))",
    )
    .bind(robot)
    .bind(asked.copy_seq)
    .bind(asked.copy_chain_id.as_deref())
    .fetch_one(tx)
    .await
}

/// The copy of `asked` as the head its restored row is checked against.
async fn copy_head(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    asked: &Asked,
) -> Result<Option<Head>, sqlx::Error> {
    let body: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT body FROM robot_counter_rows
          WHERE robot_instance_id = $1 AND seq = $2 AND hash = $3
          ORDER BY id LIMIT 1",
    )
    .bind(robot)
    .bind(asked.copy_seq)
    .bind(&asked.copy_hash)
    .fetch_optional(tx)
    .await?;
    Ok(body
        .and_then(|b| probe_proto::fleet::CountersBody::decode(b.as_slice()).ok())
        .map(|body| Head {
            seq: u64::try_from(asked.copy_seq).unwrap_or(0),
            hash: asked.copy_hash.clone(),
            values: values_of(&body),
        }))
}

/// A row kept apart: its id, number, kind, body and hash.
type ApartRow = (i64, i64, String, Vec<u8>, Vec<u8>);

/// Takes the rows kept apart under `identity`, numbered past the head, into
/// the held chain, oldest first, each checked against the row before it.
async fn promote(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    identity: &str,
) -> Result<(), sqlx::Error> {
    let rows: Vec<ApartRow> = sqlx::query_as(
        "SELECT r.id, r.seq, r.kind, r.body, r.hash FROM robot_counter_rows r
           JOIN robot_counters c ON c.robot_instance_id = r.robot_instance_id
          WHERE r.robot_instance_id = $1 AND r.chain_id = $2 AND r.verdict = 'held'
            AND r.seq > c.seq
          ORDER BY r.seq, r.id",
    )
    .bind(robot)
    .bind(identity)
    .fetch_all(&mut *tx)
    .await?;
    for (id, seq, kind, body, hash) in rows {
        let head = held_head(&mut *tx, robot).await?;
        let verdict = judge(
            robot,
            head.as_ref(),
            &Relayed {
                seq: u64::try_from(seq).unwrap_or(0),
                kind: &kind,
                body: &body,
                hash: &hash,
            },
        );
        let (chain, reason) = match &verdict {
            Verdict::Taken(t) => (t.chain, None),
            Verdict::Refused(m) => (Chain::Mismatch, Some(*m)),
            Verdict::Seen => continue,
        };
        sqlx::query("UPDATE robot_counter_rows SET verdict = $2, reason = $3 WHERE id = $1")
            .bind(id)
            .bind(chain.as_str())
            .bind(reason.map(Mismatch::as_str))
            .execute(&mut *tx)
            .await?;
        let before: (String, Option<String>) = sqlx::query_as(
            "SELECT chain, mismatch_reason FROM robot_counters WHERE robot_instance_id = $1",
        )
        .bind(robot)
        .fetch_one(&mut *tx)
        .await?;
        let after = Chain::parse(&before.0).max(chain);
        let reason = match after {
            Chain::Mismatch => before.1.or_else(|| reason.map(|m| m.as_str().to_owned())),
            _ => None,
        };
        let relayed = RelayedRow {
            seq: u64::try_from(seq).unwrap_or(0),
            kind,
            body,
            hash,
            fleet_received_at: Utc::now(),
        };
        keep_head(
            &mut *tx,
            robot,
            &relayed,
            &verdict,
            after,
            reason.as_deref(),
            Some(identity),
        )
        .await?;
        if matches!(verdict, Verdict::Refused(_)) {
            break;
        }
    }
    Ok(())
}

/// The head row as stored: its number, hash and values.
type StoredValues = (
    Option<i64>,
    Option<Vec<u8>>,
    sqlx::types::Json<Vec<super::CounterValue>>,
    sqlx::types::Json<Vec<super::PartCounters>>,
);

/// The held chain's head row, as the next row is checked against it.
async fn held_head(tx: &mut sqlx::PgConnection, robot: Uuid) -> Result<Option<Head>, sqlx::Error> {
    let stored: Option<StoredValues> = sqlx::query_as(
        "SELECT seq, hash, robot, parts FROM robot_counters WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .fetch_optional(tx)
    .await?;
    Ok(stored.and_then(|(seq, hash, own, parts)| {
        Some(Head {
            seq: u64::try_from(seq?).unwrap_or(0),
            hash: hash?,
            values: Values {
                robot: own.0,
                parts: parts.0,
            },
        })
    }))
}

/// One counter's count a restore's controller made that a later restore's
/// copy lacks, by the restore it comes from.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Missing {
    /// The earlier restore whose controller counted it.
    pub request_id: Uuid,
    /// The part the counter is of; `null` for the robot's own.
    pub part: Option<String>,
    pub item: String,
    pub unit: String,
    /// What that controller counted past the copy it went on from: `null`
    /// when it cannot be told (a part replaced on that chain).
    pub value: Option<f64>,
    /// The amount is the least missing: that controller may have counted more
    /// than the rows received show.
    pub at_least: bool,
}

/// What the console shows of a robot's restores besides its counters.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    pub restorable: bool,
    pub restore_blocked: Option<&'static str>,
    pub previous_restore_unknown: bool,
    pub unknown_restores: i64,
    pub overlap_missing: Vec<Missing>,
}

/// What the console shows of `robot`'s restores. `restarted`: the held chain
/// is a mismatch only because another controller began its own chain.
///
/// # Errors
/// The database's.
pub async fn shown(pool: &PgPool, robot: Uuid, restarted: bool) -> Result<Shown, sqlx::Error> {
    let unknown_restores: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM robot_counter_restores
          WHERE robot_instance_id = $1 AND outcome = 'sent'",
    )
    .bind(robot)
    .fetch_one(pool)
    .await?;
    let (restorable, restore_blocked) = if restarted {
        waiting(pool, robot).await?
    } else {
        (false, None)
    };
    Ok(Shown {
        restorable,
        restore_blocked,
        previous_restore_unknown: unknown_restores > 0,
        unknown_restores,
        overlap_missing: overlap_missing(pool, robot).await?,
    })
}

/// Whether a restore can be asked now of `robot`, whose chain waits for one,
/// and why not when it cannot because of the controller connected.
async fn waiting(pool: &PgPool, robot: Uuid) -> Result<(bool, Option<&'static str>), sqlx::Error> {
    let Some(link) = link(pool, robot).await? else {
        return Ok((false, Some("not_connected")));
    };
    if !link.connected {
        return Ok((false, Some("not_connected")));
    }
    if !link.restore_target || link.chain_id.is_empty() {
        return Ok((false, Some("needs_update")));
    }
    let restorable: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM robot_counter_restarts rs
                          JOIN robot_counters c ON c.robot_instance_id = rs.robot_instance_id
                         WHERE rs.robot_instance_id = $1 AND rs.ended_at IS NULL
                           AND rs.new_chain_id = $2 AND NOT rs.forked
                           AND c.seq IS NOT NULL
                           AND c.chain_id IS DISTINCT FROM $2
                           AND (c.chain_id IS NOT NULL
                                OR EXISTS (SELECT 1 FROM robot_counter_rows r
                                            WHERE r.robot_instance_id = $1 AND r.seq = 1
                                              AND r.verdict NOT IN ('mismatch', 'held'))))",
    )
    .bind(robot)
    .bind(&link.chain_id)
    .fetch_one(pool)
    .await?;
    Ok((restorable, None))
}

/// What each restore's controller counted that a later restore's copy lacks:
/// for every applied restore made while an earlier one's outcome was unknown,
/// each of those earlier ones found applied since.
async fn overlap_missing(pool: &PgPool, robot: Uuid) -> Result<Vec<Missing>, sqlx::Error> {
    let overlapped: Vec<(Uuid, String, i64, Vec<u8>)> = sqlx::query_as(
        "SELECT DISTINCT e.request_id, e.continue_chain_id, e.copy_seq, e.copy_hash
           FROM robot_counter_restores l
           JOIN robot_counter_restores e
             ON e.robot_instance_id = l.robot_instance_id
            AND e.request_id = ANY(l.unknown_before)
          WHERE l.robot_instance_id = $1 AND l.outcome = 'applied' AND e.outcome = 'applied'",
    )
    .bind(robot)
    .fetch_all(pool)
    .await?;
    let mut missing = Vec::new();
    for (request_id, identity, copy_seq, copy_hash) in overlapped {
        let copy: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT body FROM robot_counter_rows
              WHERE robot_instance_id = $1 AND seq = $2 AND hash = $3
              ORDER BY id LIMIT 1",
        )
        .bind(robot)
        .bind(copy_seq)
        .bind(&copy_hash)
        .fetch_optional(pool)
        .await?;
        let rows: Vec<(String, Vec<u8>)> = sqlx::query_as(
            "SELECT kind, body FROM robot_counter_rows
              WHERE robot_instance_id = $1 AND chain_id = $2
              ORDER BY seq, id",
        )
        .bind(robot)
        .bind(&identity)
        .fetch_all(pool)
        .await?;
        let decode = |b: &[u8]| probe_proto::fleet::CountersBody::decode(b).ok();
        let (Some(copy), Some(last)) = (
            copy.as_deref().and_then(decode),
            rows.last().and_then(|(_, b)| decode(b)),
        ) else {
            continue;
        };
        let replaced = rows
            .iter()
            .any(|(kind, _)| kind == KIND_PART_REPLACED || kind == KIND_BASELINE);
        missing.extend(lacked(
            request_id,
            &values_of(&copy),
            &values_of(&last),
            replaced,
        ));
    }
    Ok(missing)
}

/// What `last` counted past `copy`, counter by counter. A part's counters
/// cannot be told once a part was replaced on that chain.
fn lacked(request_id: Uuid, copy: &Values, last: &Values, replaced: bool) -> Vec<Missing> {
    let past = |before: Option<f64>, after: f64| {
        before
            .map(|b| after - b)
            .filter(|d| d.is_finite() && *d >= 0.0)
    };
    let mut missing = Vec::new();
    for value in &last.robot {
        let before = copy
            .robot
            .iter()
            .find(|v| v.item == value.item && v.unit == value.unit)
            .map(|v| v.value);
        missing.push(Missing {
            request_id,
            part: None,
            item: value.item.clone(),
            unit: value.unit.clone(),
            value: past(before.or(Some(0.0)), value.value),
            at_least: true,
        });
    }
    for part in &last.parts {
        let fitted = copy
            .parts
            .iter()
            .find(|p| p.name == part.name && p.serial == part.serial);
        for value in &part.values {
            let before = fitted.and_then(|p| {
                p.values
                    .iter()
                    .find(|v| v.item == value.item && v.unit == value.unit)
                    .map(|v| v.value)
            });
            missing.push(Missing {
                request_id,
                part: Some(part.name.clone()),
                item: value.item.clone(),
                unit: value.unit.clone(),
                value: if replaced {
                    None
                } else {
                    past(before.or(Some(0.0)), value.value)
                },
                at_least: true,
            });
        }
    }
    missing
}

/// Restores whose restored row may yet be read from the controller connected
/// now: one whose outcome is unknown while the controller it was meant for is
/// connected, under its own identity or, having carried it out, under the
/// restored chain's. The earliest copy among them is where a fill reads from.
pub(super) async fn awaited_from(pool: &PgPool, robot: Uuid) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT min(r.copy_seq) FROM robot_counter_restores r
           JOIN robot_counter_links l ON l.robot_instance_id = r.robot_instance_id
          WHERE r.robot_instance_id = $1 AND r.outcome = 'sent' AND l.connected
            AND l.chain_id IN (r.target_chain_id, r.continue_chain_id)",
    )
    .bind(robot)
    .fetch_one(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(item: &str, v: f64) -> super::super::CounterValue {
        super::super::CounterValue {
            item: item.to_owned(),
            unit: "m".to_owned(),
            source: "encoder".to_owned(),
            value: v,
        }
    }

    #[test]
    fn what_a_controller_counted_before_and_after_its_restore_is_missing() {
        let copy = Values {
            robot: vec![value("distance", 100.0)],
            parts: Vec::new(),
        };
        let last = Values {
            robot: vec![value("distance", 110.0)],
            parts: Vec::new(),
        };
        let missing = lacked(Uuid::nil(), &copy, &last, false);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].value, Some(10.0));
        assert!(missing[0].at_least);
    }

    #[test]
    fn a_part_replaced_on_the_lost_chain_cannot_be_told() {
        let part = |v: f64| super::super::PartCounters {
            name: "wheel".to_owned(),
            serial: None,
            values: vec![value("turns", v)],
        };
        let copy = Values {
            robot: Vec::new(),
            parts: vec![part(50.0)],
        };
        let last = Values {
            robot: Vec::new(),
            parts: vec![part(3.0)],
        };
        let missing = lacked(Uuid::nil(), &copy, &last, true);
        assert_eq!(missing[0].value, None);
    }
}

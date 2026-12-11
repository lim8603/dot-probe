//! Each robot's lifetime counters as Solution keeps them: read from the fleet's
//! copy, checked against the robot's report chain, and served to the console.
//!
//! The robot counts and keeps the whole chain; its fleet keeps only the newest
//! row of each robot and judges nothing. Solution pulls those rows ([`run`]),
//! checks each against the last row it took in ([`judge`]) and keeps both the
//! row and what checking found. The chain's state only worsens: rows it has not
//! seen leave it `unverified` until they are filled in, and a `mismatch` stays
//! until a person acts on it. See ADR-091.

use std::time::Duration;

use chrono::{DateTime, Utc};
use prost::Message as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Json;
use utoipa::ToSchema;
use uuid::Uuid;

/// How often the fleets are read. A robot sends a new row at most every ten
/// minutes while its values change, so a minute keeps the copy close without
/// asking the fleets for much.
pub const PULL_INTERVAL: Duration = Duration::from_mins(1);

/// What the first row of a chain carries as the hash of the row before it.
const NO_PREV_HASH: [u8; 32] = [0; 32];

/// The row kind under which a part's counters may start again from zero.
const KIND_PART_REPLACED: &str = "part_replaced";

/// The kind of a baseline row, as the fleet spells it.
const KIND_BASELINE: &str = "baseline";

/// The kind of the row a robot's new controller goes on from a copy with,
/// adding the copy to what its new store counted.
const KIND_RESTORED: &str = "restored";

/// How far the received chain can be trusted. Ordered from best to worst, and
/// a robot's state is the worst any row brought it to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Chain {
    /// Every row taken in followed the one before it, from the chain's first.
    Verified,
    /// Rows before one taken in were never seen: nothing contradicts the
    /// chain, but nothing proves it either.
    Unverified,
    /// A row contradicted the chain and was refused.
    Mismatch,
}

impl Chain {
    /// The stored spelling, mirrored by the tables' CHECK.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Unverified => "unverified",
            Self::Mismatch => "mismatch",
        }
    }

    fn parse(stored: &str) -> Self {
        match stored {
            "verified" => Self::Verified,
            "unverified" => Self::Unverified,
            _ => Self::Mismatch,
        }
    }
}

/// Why a row was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mismatch {
    /// `hash` is not the SHA-256 of the body.
    Hash,
    /// The body does not decode as counters.
    BodyUnreadable,
    /// The body's number is not the row's.
    SeqDiffers,
    /// The body names another robot.
    RobotDiffers,
    /// The row follows the last one taken in but names another as its previous.
    PrevHash,
    /// A row numbered at or below the last one taken in, and not that row: the
    /// robot's store began a new chain.
    ChainRestarted,
    /// A value went down between two rows that follow each other, with no part
    /// replacement to explain it.
    Decreased,
    /// A value is not a finite count of zero or more.
    ValueInvalid,
    /// A part counted before is fitted under another serial, with no part
    /// replacement to explain it, or more than one part is.
    PartChanged,
    /// A row of the held chain's own identity numbered like a row held but not
    /// that row: the chain went two ways, as a disk cloned from the controller
    /// makes it. Not a new controller, so no restore answers it.
    Forked,
    /// A restored row going on from the copy a restore sent, after a late row
    /// of the held chain went past that copy: the robot has restored once and
    /// will not again, so a person sees to it.
    CopyStale,
}

impl Mismatch {
    /// The stored spelling, which the console words.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hash => "hash",
            Self::BodyUnreadable => "body_unreadable",
            Self::SeqDiffers => "seq_differs",
            Self::RobotDiffers => "robot_differs",
            Self::PrevHash => "prev_hash",
            Self::ChainRestarted => "chain_restarted",
            Self::Decreased => "decreased",
            Self::ValueInvalid => "value_invalid",
            Self::PartChanged => "part_changed",
            Self::Forked => "forked",
            Self::CopyStale => "copy_stale",
        }
    }
}

/// One counter as the robot names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CounterValue {
    pub item: String,
    pub unit: String,
    /// What produced the value: a distance counted from the commanded speed is
    /// not one an encoder measured.
    pub source: String,
    pub value: f64,
}

/// The counters of one part now fitted, under its configured name and its
/// serial where the device gives one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PartCounters {
    pub name: String,
    pub serial: Option<String>,
    pub values: Vec<CounterValue>,
}

/// The values one chain row carries.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Values {
    pub robot: Vec<CounterValue>,
    pub parts: Vec<PartCounters>,
}

/// The last row taken in for a robot, which the next is checked against.
#[derive(Debug, Clone, PartialEq)]
pub struct Head {
    pub seq: u64,
    pub hash: Vec<u8>,
    pub values: Values,
}

/// A chain row as the fleet relayed it.
#[derive(Debug, Clone, Copy)]
pub struct Relayed<'a> {
    pub seq: u64,
    /// The fleet's spelling: `report`, `part_replaced`, `baseline` or `kind_<n>`.
    pub kind: &'a str,
    pub body: &'a [u8],
    pub hash: &'a [u8],
}

/// A row taken in.
#[derive(Debug, Clone, PartialEq)]
pub struct Taken {
    pub values: Values,
    /// The robot's wall clock when the values were taken, Unix ms; a record only.
    pub taken_ms: i64,
    /// [`Chain::Verified`] when the row follows the last one taken in (or opens
    /// the chain), [`Chain::Unverified`] when rows before it were not seen.
    pub chain: Chain,
}

/// What checking a row came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// The last row taken in, again: nothing to do.
    Seen,
    Taken(Taken),
    /// Refused: the last row taken in stays.
    Refused(Mismatch),
}

/// Checks `row`, relayed for robot instance `robot`, against `head`, the last
/// row taken in for it.
///
/// A row is first checked on its own (its hash, and that its body names the same
/// number and robot), then against the chain. Only a row that directly follows
/// `head` is compared with it: its previous hash and its values, which never go
/// down except for the part a `part_replaced` row starts again from zero. A row
/// past a gap is taken in unchecked against `head` and leaves the chain
/// unverified, since a replacement may sit in the rows between.
#[must_use]
pub fn judge(robot: Uuid, head: Option<&Head>, row: &Relayed<'_>) -> Verdict {
    if head.is_some_and(|h| h.seq == row.seq && h.hash == row.hash) {
        return Verdict::Seen;
    }
    if Sha256::digest(row.body).as_slice() != row.hash {
        return Verdict::Refused(Mismatch::Hash);
    }
    let Ok(body) = probe_proto::fleet::CountersBody::decode(row.body) else {
        return Verdict::Refused(Mismatch::BodyUnreadable);
    };
    if body.seq != row.seq {
        return Verdict::Refused(Mismatch::SeqDiffers);
    }
    if Uuid::parse_str(body.robot_id.trim()).ok() != Some(robot) {
        return Verdict::Refused(Mismatch::RobotDiffers);
    }
    let values = values_of(&body);
    let is_count = |v: &CounterValue| v.value.is_finite() && v.value >= 0.0;
    if !values.robot.iter().all(is_count)
        || !values.parts.iter().all(|p| p.values.iter().all(is_count))
    {
        return Verdict::Refused(Mismatch::ValueInvalid);
    }
    let chain = match head {
        None if row.seq == 1 && body.prev_hash == NO_PREV_HASH => Chain::Verified,
        Some(head) if row.seq <= head.seq => return Verdict::Refused(Mismatch::ChainRestarted),
        Some(head) if row.seq == head.seq + 1 => {
            if body.prev_hash != head.hash {
                return Verdict::Refused(Mismatch::PrevHash);
            }
            if let Some(mismatch) = parts_mismatch(&head.values, &values, row.kind) {
                return Verdict::Refused(mismatch);
            }
            Chain::Verified
        }
        // A first row that is not the chain's first, or a row past a gap.
        None | Some(_) => Chain::Unverified,
    };
    Verdict::Taken(Taken {
        values,
        taken_ms: body.taken_ms,
        chain,
    })
}

fn values_of(body: &probe_proto::fleet::CountersBody) -> Values {
    let counters = |values: &[probe_proto::fleet::CounterValue]| {
        values
            .iter()
            .map(|v| CounterValue {
                item: v.item.clone(),
                unit: v.unit.clone(),
                source: v.source.clone(),
                value: v.value,
            })
            .collect()
    };
    Values {
        robot: counters(&body.robot),
        parts: body
            .parts
            .iter()
            .map(|p| PartCounters {
                name: p.name.clone(),
                serial: p.serial.clone(),
                values: counters(&p.values),
            })
            .collect(),
    }
}

/// Why `after` may not follow `before` in a row of `kind`, if it may not.
///
/// Parts pair by name and serial; a value pairs by its item. A counter missing
/// on either side is not compared, and a part named for the first time is one
/// first counted. A `part_replaced` row may start one part again from zero,
/// every value of it, under the same serial or another; any other lowering is
/// a decrease, and a part counted before turning up under another serial
/// outside that one replacement is a changed part. A `restored` row adds a
/// copy to a new controller's store, whose part under another serial is its
/// own part rather than a change. Every other kind, a
/// baseline and one this server does not know among them, lowers nothing and
/// changes no part.
fn parts_mismatch(before: &Values, after: &Values, kind: &str) -> Option<Mismatch> {
    if lowered(&before.robot, &after.robot) {
        return Some(Mismatch::Decreased);
    }
    let replacing = kind == KIND_PART_REPLACED;
    let restoring = kind == KIND_RESTORED;
    let mut started_again = 0;
    for part in &after.parts {
        let from_zero = part.values.iter().all(|v| v.value == 0.0);
        if let Some(old) = before
            .parts
            .iter()
            .find(|p| p.name == part.name && p.serial == part.serial)
        {
            if !lowered(&old.values, &part.values) {
                continue;
            }
            if !replacing || !from_zero {
                return Some(Mismatch::Decreased);
            }
        } else if before.parts.iter().any(|p| p.name == part.name) {
            if restoring {
                continue;
            }
            if !replacing || !from_zero {
                return Some(Mismatch::PartChanged);
            }
        } else {
            continue;
        }
        started_again += 1;
    }
    (started_again > 1).then_some(Mismatch::Decreased)
}

fn lowered(before: &[CounterValue], after: &[CounterValue]) -> bool {
    after.iter().any(|now| {
        before
            .iter()
            .any(|then| then.item == now.item && now.value < then.value)
    })
}

/// The chain identity a row's body carries, lowercased; `None` when it
/// carries none, as a robot older than identities sends, or does not decode.
fn identity_of(body: &[u8]) -> Option<String> {
    let body = probe_proto::fleet::CountersBody::decode(body).ok()?;
    let id = body.chain_id.trim();
    (!id.is_empty()).then(|| id.to_ascii_lowercase())
}

/// How a row stands to the chain held, by identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lineage {
    /// It carries the held chain's identity.
    Same,
    /// It carries another identity: another controller's chain.
    Other,
    /// The row or the held chain carries none: only number and hash tell.
    Unknown,
}

fn lineage(held: Option<&str>, row: Option<&str>) -> Lineage {
    match (held, row) {
        (Some(held), Some(row)) if held == row => Lineage::Same,
        (Some(_), Some(_)) => Lineage::Other,
        _ => Lineage::Unknown,
    }
}

/// `verdict` read against where the row stands. A row of another chain is
/// that controller's whatever its number: it neither moves the head nor counts
/// as a fork of the held chain. A row numbered like one held is a stale copy's
/// restore when it goes on from the copy a restore sent, and a fork when it
/// carries the held chain's own identity; with no identity to tell, it stays
/// what number and hash make it, a restart. See ADR-091.
fn placed(verdict: Verdict, lineage: Lineage, from_copy: bool) -> Verdict {
    match verdict {
        Verdict::Taken(_)
        | Verdict::Refused(
            Mismatch::PrevHash
            | Mismatch::ChainRestarted
            | Mismatch::Decreased
            | Mismatch::PartChanged,
        ) if lineage == Lineage::Other => Verdict::Refused(Mismatch::ChainRestarted),
        Verdict::Refused(Mismatch::ChainRestarted) if from_copy => {
            Verdict::Refused(Mismatch::CopyStale)
        }
        Verdict::Refused(Mismatch::ChainRestarted) if lineage == Lineage::Same => {
            Verdict::Refused(Mismatch::Forked)
        }
        verdict => verdict,
    }
}

/// A relayed row's storable parts, owned.
#[derive(Debug, Clone)]
pub struct RelayedRow {
    pub seq: u64,
    pub kind: String,
    pub body: Vec<u8>,
    pub hash: Vec<u8>,
    /// When the fleet kept it, by the fleet's clock.
    pub fleet_received_at: DateTime<Utc>,
}

impl From<probe_proto::fleet::RobotCountersRow> for RelayedRow {
    fn from(row: probe_proto::fleet::RobotCountersRow) -> Self {
        Self {
            seq: row.seq,
            kind: row.kind,
            body: row.body,
            hash: row.hash,
            fleet_received_at: DateTime::from_timestamp_millis(row.fleet_received_at_ms)
                .unwrap_or_else(Utc::now),
        }
    }
}

/// The head row as stored: the last row taken in (absent while every row was
/// refused), the chain's state, why it is a mismatch, and the held chain's
/// identity.
type StoredHead = (
    Option<i64>,
    Option<Vec<u8>>,
    Json<Vec<CounterValue>>,
    Json<Vec<PartCounters>>,
    String,
    Option<String>,
    Option<String>,
    bool,
);

/// What is stored of the robot's chain before a row is taken in.
struct Held {
    chain: Option<Chain>,
    reason: Option<String>,
    head: Option<Head>,
    identity: Option<String>,
}

/// Checks `row` for robot instance `robot` and keeps it with what checking
/// found. Returns the robot's chain state after it, or `None` when the row was
/// received before and nothing changed.
///
/// One robot's rows are taken in one at a time, under a lock on the robot, so
/// two pulls cannot both check against the same head.
///
/// A row of another chain's identity is another controller's and refused as a
/// restart, so the head stays the copy a restore goes on from; a row of the
/// held chain's identity is judged as any other, restart or not. Rows that
/// carry no identity are told by number alone: once a restart is held, only a
/// row that follows the head moves it. The restored row going on from the copy
/// recorded for its restore ends the restart, leaving any other mismatch.
///
/// # Errors
/// The database's.
pub async fn take(
    pool: &PgPool,
    robot: Uuid,
    row: &RelayedRow,
) -> Result<Option<Chain>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(robot)
        .execute(&mut *tx)
        .await?;
    take_locked(tx, robot, row).await
}

/// [`take`] in `tx`, which holds the robot's lock; commits it when the row
/// changed the copy.
async fn take_locked(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    robot: Uuid,
    row: &RelayedRow,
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
    let Held {
        chain: mut before,
        reason: mut kept_reason,
        head,
        identity: held_identity,
    } = stored_head(&mut tx, robot).await?;
    let standing = standing(&mut tx, robot, held_identity.as_deref(), row).await?;
    // A row of the held chain numbered below the head goes into the number it
    // names, as a filled one would: whether that number is held decides
    // between a gap filled, a fork and a stale copy.
    if standing.lineage == Lineage::Same && head.as_ref().is_some_and(|h| row.seq < h.seq) {
        return take_older(tx, robot, row).await;
    }
    let restarted = before == Some(Chain::Mismatch)
        && kept_reason.as_deref() == Some(Mismatch::ChainRestarted.as_str());
    let verdict = in_restart(
        placed(
            judge(
                robot,
                head.as_ref(),
                &Relayed {
                    seq: row.seq,
                    kind: &row.kind,
                    body: &row.body,
                    hash: &row.hash,
                },
            ),
            standing.lineage,
            standing.from_copy,
        ),
        restarted,
        &standing,
        head.is_some(),
    );
    match restart_after(&mut tx, robot, row, &verdict, &standing, restarted).await? {
        Some(Restart::Ended) => {
            // The restore joined the new controller to the chain before: the
            // restart is over, and any other mismatch found stays.
            kept_reason = other_mismatch(&mut tx, robot).await?;
            if kept_reason.is_none() {
                before = Some(Chain::Unverified);
            }
        }
        Some(Restart::Stale)
            if kept_reason
                .as_deref()
                .is_none_or(|r| r == Mismatch::ChainRestarted.as_str()) =>
        {
            kept_reason = Some(Mismatch::CopyStale.as_str().to_owned());
        }
        _ => {}
    }
    let identity = standing.identity;
    let (row_chain, reason) = match &verdict {
        Verdict::Seen => return Ok(None),
        Verdict::Taken(taken) => (taken.chain, None),
        Verdict::Refused(mismatch) => (Chain::Mismatch, Some(*mismatch)),
    };
    keep_row(&mut tx, robot, row, row_chain, reason, identity.as_deref()).await?;
    let after = before.map_or(row_chain, |b| b.max(row_chain));
    // The reason a chain became a mismatch is the one kept; later ones are on
    // their rows.
    let mismatch_reason = match after {
        Chain::Mismatch => kept_reason.or_else(|| reason.map(|m| m.as_str().to_owned())),
        _ => None,
    };
    keep_head(
        &mut tx,
        robot,
        row,
        &verdict,
        after,
        mismatch_reason.as_deref(),
        identity.as_deref(),
    )
    .await?;
    tx.commit().await?;
    if before != Some(after) && after != Chain::Verified {
        tracing::warn!(
            robot = %robot,
            seq = row.seq,
            chain = after.as_str(),
            reason = reason.map_or("rows before it were not received", Mismatch::as_str),
            "a robot's counters chain is no longer verified",
        );
    }
    Ok(Some(after))
}

/// What taking a row in did to the open restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Restart {
    /// The restored row it waited on came in: it is over.
    Ended,
    /// That restored row went on from a copy the chain went past: no restore
    /// ends it now, and the stale copy is what the chain reads as.
    Stale,
}

/// Keeps on the restart records what `verdict` on `row` tells: another
/// controller's row is evidence of a restart, and the restored row the open
/// restart waited on ends it, taken in or stale.
async fn restart_after(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    row: &RelayedRow,
    verdict: &Verdict,
    standing: &Standing,
    restarted: bool,
) -> Result<Option<Restart>, sqlx::Error> {
    let outcome = match verdict {
        Verdict::Refused(Mismatch::ChainRestarted) => {
            note_restart(&mut *tx, robot, row, standing).await?;
            None
        }
        Verdict::Refused(Mismatch::CopyStale) => standing.ends.map(|_| Restart::Stale),
        Verdict::Taken(t) if restarted && t.chain == Chain::Verified => {
            standing.ends.map(|_| Restart::Ended)
        }
        _ => None,
    };
    if let (Some(_), Some(restart)) = (outcome, standing.ends) {
        end_restart(tx, restart).await?;
    }
    Ok(outcome)
}

/// Keeps `row` as received, with what checking found and the identity its
/// body carries.
async fn keep_row(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    row: &RelayedRow,
    verdict: Chain,
    reason: Option<Mismatch>,
    identity: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO robot_counter_rows
                (robot_instance_id, seq, kind, body, hash, fleet_received_at, verdict, reason,
                 chain_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(robot)
    .bind(i64::try_from(row.seq).unwrap_or(i64::MAX))
    .bind(&row.kind)
    .bind(&row.body)
    .bind(&row.hash)
    .bind(row.fleet_received_at)
    .bind(verdict.as_str())
    .bind(reason.map(Mismatch::as_str))
    .bind(identity)
    .execute(tx)
    .await?;
    Ok(())
}

/// The robot's stored chain state, the reason it is a mismatch, the last row
/// taken in and the held chain's identity, locked until the transaction ends.
///
/// A chain whose identity was never looked for is read for one once: rows
/// kept before identities were stored still carry theirs in their bodies, and
/// the newest held row that does names the held chain.
async fn stored_head(tx: &mut sqlx::PgConnection, robot: Uuid) -> Result<Held, sqlx::Error> {
    let stored: Option<StoredHead> = sqlx::query_as(
        "SELECT seq, hash, robot, parts, chain, mismatch_reason, chain_id, identity_read
           FROM robot_counters WHERE robot_instance_id = $1 FOR UPDATE",
    )
    .bind(robot)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((seq, hash, own, parts, chain, reason, mut identity, read)) = stored else {
        return Ok(Held {
            chain: None,
            reason: None,
            head: None,
            identity: None,
        });
    };
    if identity.is_none() && !read {
        let bodies: Vec<Vec<u8>> = sqlx::query_scalar(
            "SELECT body FROM robot_counter_rows
              WHERE robot_instance_id = $1 AND verdict <> 'mismatch'
              ORDER BY seq DESC, id DESC",
        )
        .bind(robot)
        .fetch_all(&mut *tx)
        .await?;
        identity = bodies.iter().find_map(|b| identity_of(b));
        sqlx::query(
            "UPDATE robot_counters SET chain_id = COALESCE(chain_id, $2), identity_read = true
              WHERE robot_instance_id = $1",
        )
        .bind(robot)
        .bind(identity.as_deref())
        .execute(&mut *tx)
        .await?;
    }
    let head = match (seq, hash) {
        (Some(seq), Some(hash)) => Some(Head {
            seq: u64::try_from(seq).unwrap_or(0),
            hash,
            values: Values {
                robot: own.0,
                parts: parts.0,
            },
        }),
        _ => None,
    };
    Ok(Held {
        chain: Some(Chain::parse(&chain)),
        reason,
        head,
        identity,
    })
}

/// The restart open on a robot: another controller began its own chain and no
/// restore has joined it to the held chain yet.
#[derive(Debug, Clone)]
struct OpenRestart {
    id: i64,
    new_chain_id: Option<String>,
}

async fn open_restart(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
) -> Result<Option<OpenRestart>, sqlx::Error> {
    let open: Option<(i64, Option<String>)> = sqlx::query_as(
        "SELECT id, new_chain_id FROM robot_counter_restarts
          WHERE robot_instance_id = $1 AND ended_at IS NULL",
    )
    .bind(robot)
    .fetch_optional(tx)
    .await?;
    Ok(open.map(|(id, new_chain_id)| OpenRestart { id, new_chain_id }))
}

/// Records `row`, refused as another controller's, on the restart it is
/// evidence of: the open one, unless the row names another controller than
/// that restart's, which then ends for one of its own.
async fn note_restart(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    row: &RelayedRow,
    standing: &Standing,
) -> Result<(), sqlx::Error> {
    let identity = standing.identity.as_deref();
    let first = row.seq == 1;
    let by_identity = standing.lineage == Lineage::Other;
    let open = open_restart(&mut *tx, robot).await?;
    let same = open.as_ref().filter(|open| {
        open.new_chain_id.is_none()
            || identity.is_none()
            || open.new_chain_id.as_deref() == identity
    });
    if let Some(open) = same {
        sqlx::query(
            "UPDATE robot_counter_restarts
                SET new_chain_id = COALESCE(new_chain_id, $2),
                    first_row_seen = first_row_seen OR $3,
                    first_row_identified = first_row_identified OR ($3 AND $2::text IS NOT NULL),
                    by_identity = by_identity OR $4
              WHERE id = $1",
        )
        .bind(open.id)
        .bind(identity)
        .bind(first)
        .bind(by_identity)
        .execute(&mut *tx)
        .await?;
        return Ok(());
    }
    if let Some(open) = open {
        end_restart(&mut *tx, open.id).await?;
    }
    sqlx::query(
        "INSERT INTO robot_counter_restarts
                (robot_instance_id, new_chain_id, first_row_seen, first_row_identified, by_identity)
         VALUES ($1, $2, $3, $3 AND $2::text IS NOT NULL, $4)",
    )
    .bind(robot)
    .bind(identity)
    .bind(first)
    .bind(by_identity)
    .execute(tx)
    .await?;
    Ok(())
}

async fn end_restart(tx: &mut sqlx::PgConnection, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE robot_counter_restarts SET ended_at = now() WHERE id = $1")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

/// Where a row stands to the held chain.
struct Standing {
    /// The identity its body carries.
    identity: Option<String>,
    lineage: Lineage,
    /// Whether it is the restored row going on from a copy a restore sent.
    from_copy: bool,
    /// The open restart, when the copy it goes on from is a restore asked for
    /// it: only that row ends it.
    ends: Option<i64>,
}

/// Where `row` stands to the chain held under `held`. The restored row going
/// on from a recorded copy is the held chain's whatever identity it carries:
/// the request and the copy name it, and a robot not told the chain's identity
/// picks its own.
async fn standing(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    held: Option<&str>,
    row: &RelayedRow,
) -> Result<Standing, sqlx::Error> {
    let identity = identity_of(&row.body);
    let copy = copy_of_request(&mut *tx, robot, row).await?;
    let ends = match copy {
        Some(restart) => {
            let open = open_restart(&mut *tx, robot).await?;
            open.map(|o| o.id)
                .filter(|id| restart.is_none_or(|r| r == *id))
        }
        None => None,
    };
    let lineage = if copy.is_some() {
        Lineage::Same
    } else {
        lineage(held, identity.as_deref())
    };
    Ok(Standing {
        identity,
        lineage,
        from_copy: copy.is_some(),
        ends,
    })
}

/// When `row` is the restored row of a restore this server asked of `robot`,
/// going on from the copy recorded for that request (numbered one past it and
/// naming its hash as the row before), the restart that restore was asked for,
/// if its record names one. The same test holds however the row arrives, so a
/// row of that request going on from any other row is no restore's.
async fn copy_of_request(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    row: &RelayedRow,
) -> Result<Option<Option<i64>>, sqlx::Error> {
    if row.kind != KIND_RESTORED {
        return Ok(None);
    }
    let Ok(body) = probe_proto::fleet::CountersBody::decode(row.body.as_slice()) else {
        return Ok(None);
    };
    let Ok(request_id) = Uuid::parse_str(body.request_id.trim()) else {
        return Ok(None);
    };
    let copy: Option<(Option<i64>, Option<String>, Option<i64>)> = sqlx::query_as(
        "SELECT (detail ->> 'head_seq')::bigint, detail ->> 'head_hash',
                (detail ->> 'restart')::bigint
           FROM audit_log
          WHERE action = 'robot_counters.restore' AND target_id = $1
            AND detail ->> 'request_id' = $2
          ORDER BY id LIMIT 1",
    )
    .bind(robot)
    .bind(request_id.to_string())
    .fetch_optional(tx)
    .await?;
    let Some((Some(copy_seq), Some(copy_hash), restart)) = copy else {
        return Ok(None);
    };
    let goes_on = i64::try_from(row.seq).is_ok_and(|seq| seq == copy_seq.saturating_add(1))
        && hex::decode(copy_hash).is_ok_and(|hash| hash == body.prev_hash);
    Ok(goes_on.then_some(restart))
}

/// `verdict` while a restart is held, for a row whose identity does not tell:
/// one not shown to follow a row held before it is taken for the new
/// controller's own, so it neither moves the head off the copy a restore goes
/// on from nor teaches the held chain an identity. A row 1 checked against no
/// row (`anchored` false) follows nothing held.
fn in_restart(verdict: Verdict, restarted: bool, standing: &Standing, anchored: bool) -> Verdict {
    let follows = anchored && matches!(&verdict, Verdict::Taken(t) if t.chain == Chain::Verified);
    if restarted
        && standing.lineage == Lineage::Unknown
        && !standing.from_copy
        && !follows
        && matches!(
            verdict,
            Verdict::Taken(_) | Verdict::Refused(Mismatch::PrevHash)
        )
    {
        Verdict::Refused(Mismatch::ChainRestarted)
    } else {
        verdict
    }
}

/// The reason of the first row refused for something other than a new chain
/// starting over, which a restore does not answer.
async fn other_mismatch(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT reason FROM robot_counter_rows
          WHERE robot_instance_id = $1 AND verdict = 'mismatch'
            AND reason <> $2
          ORDER BY id LIMIT 1",
    )
    .bind(robot)
    .bind(Mismatch::ChainRestarted.as_str())
    .fetch_optional(tx)
    .await
}

/// Writes the robot's head after `verdict`: the row, its values and the
/// identity it carries when it was taken in, only the state when it was
/// refused.
async fn keep_head(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    row: &RelayedRow,
    verdict: &Verdict,
    after: Chain,
    mismatch_reason: Option<&str>,
    identity: Option<&str>,
) -> Result<(), sqlx::Error> {
    match verdict {
        Verdict::Taken(taken) => {
            sqlx::query(
                "INSERT INTO robot_counters
                        (robot_instance_id, seq, kind, hash, taken_ms, robot, parts,
                         fleet_received_at, received_at, chain, mismatch_reason, chain_id,
                         updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now(), $9, $10, $11, now())
                 ON CONFLICT (robot_instance_id) DO UPDATE
                    SET seq = EXCLUDED.seq, kind = EXCLUDED.kind, hash = EXCLUDED.hash,
                        taken_ms = EXCLUDED.taken_ms, robot = EXCLUDED.robot,
                        parts = EXCLUDED.parts, fleet_received_at = EXCLUDED.fleet_received_at,
                        received_at = EXCLUDED.received_at, chain = EXCLUDED.chain,
                        mismatch_reason = EXCLUDED.mismatch_reason,
                        chain_id = COALESCE(EXCLUDED.chain_id, robot_counters.chain_id),
                        updated_at = now()",
            )
            .bind(robot)
            .bind(i64::try_from(row.seq).unwrap_or(i64::MAX))
            .bind(&row.kind)
            .bind(&row.hash)
            .bind(taken.taken_ms)
            .bind(Json(&taken.values.robot))
            .bind(Json(&taken.values.parts))
            .bind(row.fleet_received_at)
            .bind(after.as_str())
            .bind(mismatch_reason)
            .bind(identity)
            .execute(tx)
            .await?;
        }
        Verdict::Refused(_) => {
            sqlx::query(
                "INSERT INTO robot_counters (robot_instance_id, chain, mismatch_reason)
                 VALUES ($1, 'mismatch', $2)
                 ON CONFLICT (robot_instance_id) DO UPDATE
                    SET chain = 'mismatch', mismatch_reason = EXCLUDED.mismatch_reason,
                        updated_at = now()",
            )
            .bind(robot)
            .bind(mismatch_reason)
            .execute(tx)
            .await?;
        }
        Verdict::Seen => {}
    }
    Ok(())
}

/// Reads the fleet at `addresses`' rows for `robots` and takes each in.
/// Returns how many changed the copy.
///
/// # Errors
/// The fleet call's message. A row the database does not take is logged and
/// the rest are still taken.
pub async fn pull_fleet(pool: &PgPool, addresses: &str, robots: &[Uuid]) -> Result<usize, String> {
    let rows = crate::fleet_client::list_robot_counters(addresses, robots).await?;
    let mut changed = 0;
    for row in rows {
        // Only the robots asked for: the fleet answers with nothing else, and a
        // row for another would not be this solution's to keep.
        let Some(robot) = Uuid::parse_str(&row.robot_id)
            .ok()
            .filter(|r| robots.contains(r))
        else {
            continue;
        };
        match take(pool, robot, &RelayedRow::from(row)).await {
            Ok(Some(_)) => changed += 1,
            Ok(None) => {}
            Err(e) => {
                tracing::warn!(robot = %robot, error = %e, "could not keep a robot's counters");
            }
        }
    }
    Ok(changed)
}

/// How many replies one fill asks a robot for at most. A reply is as many rows
/// as the robot gives at once, so a long gap is filled over a few pulls.
const FILL_REPLIES: usize = 8;

/// Fills the gap in `robot`'s chain as Solution holds it: asks the fleet at
/// `addresses` for the robot's rows after the last one held with none missing
/// before it, and takes each in checked against the row before it. Once every
/// row from the chain's first to the newest is in and follows the one before
/// it, the chain is verified again; a mismatch stays for a person. Returns how
/// many rows were taken in.
///
/// # Errors
/// The fleet call's message, the robot's reason when it gave no rows (not
/// heard, its software older than the command, its store failing), or the
/// database's.
pub async fn fill_gap(pool: &PgPool, addresses: &str, robot: Uuid) -> Result<usize, String> {
    let mut taken = 0;
    for _ in 0..FILL_REPLIES {
        let Some(after) = gap_start(pool, robot).await.map_err(|e| e.to_string())? else {
            break;
        };
        let answer = crate::fleet_client::robot_counters_after(addresses, robot, after).await?;
        if answer.outcome() != probe_proto::fleet::RobotCountersOutcome::Done {
            return Err(format!(
                "the robot gave no rows: {:?} {}",
                answer.outcome(),
                answer.reason
            ));
        }
        if answer.rows.is_empty() {
            break;
        }
        let more = answer.more;
        let mut new = 0;
        for row in answer.rows {
            // The fleet relays the rows and keeps none: they arrive now.
            let mut row = RelayedRow::from(row);
            row.fleet_received_at = Utc::now();
            if fill_row(pool, robot, &row)
                .await
                .map_err(|e| e.to_string())?
            {
                new += 1;
            }
        }
        taken += new;
        // A page that brought nothing new leaves the same place to ask from:
        // asking again would read the same page.
        if !more || new == 0 {
            break;
        }
    }
    settle_filled(pool, robot)
        .await
        .map_err(|e| e.to_string())?;
    Ok(taken)
}

/// Makes the robot's chain a mismatch for `mismatch`, keeping the reason it
/// first became one. A stale copy of the restore the open restart waited on
/// (`ends_restart`) takes the place of that restart, which no restore can end
/// now.
async fn chain_mismatch(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    mismatch: Mismatch,
    ends_restart: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE robot_counters
            SET chain = 'mismatch',
                mismatch_reason = CASE
                    WHEN $2 = 'copy_stale' AND $3
                         AND (mismatch_reason IS NULL OR mismatch_reason = 'chain_restarted')
                    THEN $2
                    ELSE COALESCE(mismatch_reason, $2)
                END,
                updated_at = now()
          WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .bind(mismatch.as_str())
    .bind(ends_restart)
    .execute(tx)
    .await?;
    Ok(())
}

/// Where a fill asks the robot from: the number of the last row held with
/// none missing before it, while rows after it up to the newest one taken in
/// are missing; `None` when none are.
///
/// Rows before a restored row held are not the robot's to give: its controller
/// began its chain from the copy, so a gap there stays a gap and is not asked
/// for. A chain whose open restart a restore was asked for is asked from the
/// earliest copy those restores sent, so the restored row is found even with
/// every number up to it held.
async fn gap_start(pool: &PgPool, robot: Uuid) -> Result<Option<u64>, sqlx::Error> {
    let stored: Option<(Option<i64>, String, Option<String>)> = sqlx::query_as(
        "SELECT seq, chain, mismatch_reason FROM robot_counters WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .fetch_optional(pool)
    .await?;
    let Some((Some(newest), chain, reason)) = stored else {
        return Ok(None);
    };
    let held: Vec<(i64, bool)> = sqlx::query_as(
        "SELECT seq, bool_or(kind = $2) FROM robot_counter_rows
          WHERE robot_instance_id = $1 AND verdict <> 'mismatch'
          GROUP BY seq ORDER BY seq",
    )
    .bind(robot)
    .bind(KIND_RESTORED)
    .fetch_all(pool)
    .await?;
    let base = held
        .iter()
        .filter(|(_, restored)| *restored)
        .map(|(seq, _)| *seq)
        .max()
        .unwrap_or(0);
    let mut unbroken = base;
    for (seq, _) in held.iter().filter(|(seq, _)| *seq > base) {
        if *seq == unbroken + 1 {
            unbroken = *seq;
        } else {
            break;
        }
    }
    let gap = (unbroken < newest).then_some(unbroken);
    let awaited = if chain == Chain::Mismatch.as_str()
        && reason.as_deref() == Some(Mismatch::ChainRestarted.as_str())
    {
        // The earliest copy among the restores asked for the open restart:
        // a later one the robot refused may name a row past the restored one.
        sqlx::query_scalar::<_, Option<i64>>(
            "SELECT min((a.detail ->> 'head_seq')::bigint)
               FROM audit_log a
               JOIN robot_counter_restarts r
                 ON r.robot_instance_id = a.target_id AND r.ended_at IS NULL
                AND (a.detail ->> 'restart')::bigint = r.id
              WHERE a.action = 'robot_counters.restore' AND a.target_id = $1",
        )
        .bind(robot)
        .fetch_one(pool)
        .await?
    } else {
        None
    };
    let from = match (gap, awaited) {
        (Some(gap), Some(copy)) => Some(gap.min(copy)),
        (gap, copy) => gap.or(copy),
    };
    Ok(from.map(|seq| u64::try_from(seq).unwrap_or(0)))
}

/// The row `seq` as held, not refused, as the head the row after it is
/// checked against.
async fn held_row(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    seq: i64,
) -> Result<Option<Head>, sqlx::Error> {
    let row: Option<(Vec<u8>, Vec<u8>)> = sqlx::query_as(
        "SELECT hash, body FROM robot_counter_rows
          WHERE robot_instance_id = $1 AND seq = $2 AND verdict <> 'mismatch'
          ORDER BY id DESC LIMIT 1",
    )
    .bind(robot)
    .bind(seq)
    .fetch_optional(tx)
    .await?;
    Ok(row.and_then(|(hash, body)| {
        let body = probe_proto::fleet::CountersBody::decode(body.as_slice()).ok()?;
        Some(Head {
            seq: u64::try_from(seq).ok()?,
            hash,
            values: values_of(&body),
        })
    }))
}

/// Takes in `row`, one a fill brought, and returns whether it was taken in:
/// one already held is not.
///
/// A row past the head moves it, as a pulled one would; the robot answers up
/// to its newest row, and without this the copy would stay behind it for good.
/// Any other row is taken in as [`take_older`] has it.
///
/// Which of the two a row is, is read under the lock a pull takes rows under:
/// read before it, a pull could move the head in between and a row the chain
/// left out would be checked as a stale head.
async fn fill_row(pool: &PgPool, robot: Uuid, row: &RelayedRow) -> Result<bool, sqlx::Error> {
    let seq = i64::try_from(row.seq).unwrap_or(i64::MAX);
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(robot)
        .execute(&mut *tx)
        .await?;
    let newest: Option<Option<i64>> =
        sqlx::query_scalar("SELECT seq FROM robot_counters WHERE robot_instance_id = $1")
            .bind(robot)
            .fetch_optional(&mut *tx)
            .await?;
    let taken = if newest.flatten().is_none_or(|newest| seq > newest) {
        take_locked(tx, robot, row).await?
    } else {
        take_older(tx, robot, row).await?
    };
    Ok(taken.is_some())
}

/// Takes in `row`, numbered at or below the head, in `tx`, which holds the
/// robot's lock; commits it when the row changed the copy. Returns the chain's
/// state after it, or `None` when it was held already.
///
/// The row is one the chain held left out, checked against the row before it
/// as held: one that does not follow it makes the chain a mismatch, as does
/// one numbered like a row held but with another hash. A row of another
/// chain's identity is refused as a restart, and the restored row going on
/// from the copy recorded for its restore ends one, as [`take`] has it.
async fn take_older(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    robot: Uuid,
    row: &RelayedRow,
) -> Result<Option<Chain>, sqlx::Error> {
    let seq = i64::try_from(row.seq).unwrap_or(i64::MAX);
    let held: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM robot_counter_rows
                         WHERE robot_instance_id = $1 AND seq = $2 AND hash = $3)",
    )
    .bind(robot)
    .bind(seq)
    .bind(&row.hash)
    .fetch_one(&mut *tx)
    .await?;
    if held {
        return Ok(None);
    }
    let Held {
        chain: state,
        reason: kept_reason,
        identity: held_identity,
        ..
    } = stored_head(&mut tx, robot).await?;
    let standing = standing(&mut tx, robot, held_identity.as_deref(), row).await?;
    // Two rows of one number are a fork in the chain, whichever follows the
    // row before: neither is taken as the robot's.
    let forked: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM robot_counter_rows
                         WHERE robot_instance_id = $1 AND seq = $2 AND verdict <> 'mismatch')",
    )
    .bind(robot)
    .bind(seq)
    .fetch_one(&mut *tx)
    .await?;
    let (verdict, anchored) = if forked {
        (Verdict::Refused(Mismatch::ChainRestarted), false)
    } else {
        let before = held_row(&mut tx, robot, seq - 1).await?;
        let verdict = judge(
            robot,
            before.as_ref(),
            &Relayed {
                seq: row.seq,
                kind: &row.kind,
                body: &row.body,
                hash: &row.hash,
            },
        );
        (verdict, before.is_some())
    };
    let restarted = state == Some(Chain::Mismatch)
        && kept_reason.as_deref() == Some(Mismatch::ChainRestarted.as_str());
    let verdict = in_restart(
        placed(verdict, standing.lineage, standing.from_copy),
        restarted,
        &standing,
        anchored,
    );
    let (row_chain, reason) = match &verdict {
        Verdict::Seen => return Ok(None),
        Verdict::Taken(taken) => (taken.chain, None),
        Verdict::Refused(mismatch) => (Chain::Mismatch, Some(*mismatch)),
    };
    let identity = standing.identity.as_deref();
    keep_row(&mut tx, robot, row, row_chain, reason, identity).await?;
    let outcome = restart_after(&mut tx, robot, row, &verdict, &standing, restarted).await?;
    if let Some(mismatch) = reason {
        chain_mismatch(&mut tx, robot, mismatch, outcome == Some(Restart::Stale)).await?;
        tracing::warn!(robot = %robot, seq = row.seq, reason = mismatch.as_str(), "a row taken into a robot's counters chain below its head does not follow the one before it");
    } else {
        filled_into_chain(&mut tx, robot, identity, outcome == Some(Restart::Ended)).await?;
    }
    let after: String =
        sqlx::query_scalar("SELECT chain FROM robot_counters WHERE robot_instance_id = $1")
            .bind(robot)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(Some(Chain::parse(&after)))
}

/// Keeps what a filled row taken into the held chain tells: the chain's
/// identity when none was known yet, and, for the restored row going on from
/// the copy, the end of the restart it answers, with the identity the chain
/// goes on under. The head past it was taken in meanwhile, so only the chain's
/// state changes, to any other mismatch found.
async fn filled_into_chain(
    tx: &mut sqlx::PgConnection,
    robot: Uuid,
    identity: Option<&str>,
    ends_restart: bool,
) -> Result<(), sqlx::Error> {
    if identity.is_some() {
        sqlx::query(
            "UPDATE robot_counters
                SET chain_id = CASE WHEN $3 THEN $2 ELSE COALESCE(chain_id, $2) END
              WHERE robot_instance_id = $1",
        )
        .bind(robot)
        .bind(identity)
        .bind(ends_restart)
        .execute(&mut *tx)
        .await?;
    }
    if ends_restart {
        let other = other_mismatch(&mut *tx, robot).await?;
        sqlx::query(
            "UPDATE robot_counters
                SET chain = CASE WHEN $2::text IS NULL THEN 'unverified' ELSE 'mismatch' END,
                    mismatch_reason = $2, updated_at = now()
              WHERE robot_instance_id = $1",
        )
        .bind(robot)
        .bind(other)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// A row as held: its id, number, kind, body, hash and verdict.
type HeldRow = (i64, i64, String, Vec<u8>, Vec<u8>, String);

/// Checks again each row held unverified against the row before it, which a
/// fill may have brought in, and makes the chain verified once every row from
/// the first to the newest taken in is held and verified. A row that does not
/// follow the one before it, or two rows of one number, make the chain a
/// mismatch, since every row before them is held and nothing later would
/// settle them. A mismatch stays.
async fn settle_filled(pool: &PgPool, robot: Uuid) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(robot)
        .execute(&mut *tx)
        .await?;
    let newest: Option<(Option<i64>, String)> = sqlx::query_as(
        "SELECT seq, chain FROM robot_counters WHERE robot_instance_id = $1 FOR UPDATE",
    )
    .bind(robot)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((Some(newest), chain)) = newest else {
        return Ok(());
    };
    if chain != Chain::Unverified.as_str() {
        return Ok(());
    }
    let rows: Vec<HeldRow> = sqlx::query_as(
        "SELECT id, seq, kind, body, hash, verdict FROM robot_counter_rows
          WHERE robot_instance_id = $1 AND verdict <> 'mismatch' ORDER BY seq, id",
    )
    .bind(robot)
    .fetch_all(&mut *tx)
    .await?;
    let mut before: Option<Head> = None;
    let mut unbroken = 0;
    let mut all_verified = true;
    for (id, seq, kind, body, hash, verdict) in rows {
        if seq == unbroken && unbroken > 0 {
            chain_mismatch(&mut tx, robot, Mismatch::ChainRestarted, false).await?;
            tracing::warn!(robot = %robot, seq, "a robot's counters chain holds two rows of one number");
            return tx.commit().await;
        }
        if seq != unbroken + 1 {
            break;
        }
        let relayed = Relayed {
            seq: u64::try_from(seq).unwrap_or(0),
            kind: &kind,
            body: &body,
            hash: &hash,
        };
        let verified = match verdict.as_str() {
            "verified" => true,
            _ => match judge(robot, before.as_ref(), &relayed) {
                Verdict::Taken(taken) if taken.chain == Chain::Verified => {
                    sqlx::query("UPDATE robot_counter_rows SET verdict = 'verified' WHERE id = $1")
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    true
                }
                // Every row up to this one is held now, so no later fill
                // would settle it: the row and the chain are a mismatch.
                Verdict::Refused(mismatch) => {
                    sqlx::query(
                        "UPDATE robot_counter_rows SET verdict = 'mismatch', reason = $2
                          WHERE id = $1",
                    )
                    .bind(id)
                    .bind(mismatch.as_str())
                    .execute(&mut *tx)
                    .await?;
                    chain_mismatch(&mut tx, robot, mismatch, false).await?;
                    tracing::warn!(robot = %robot, seq, reason = mismatch.as_str(), "a row held past a gap does not follow the row filled before it");
                    return tx.commit().await;
                }
                _ => false,
            },
        };
        all_verified &= verified;
        let Ok(decoded) = probe_proto::fleet::CountersBody::decode(body.as_slice()) else {
            break;
        };
        before = Some(Head {
            seq: relayed.seq,
            hash,
            values: values_of(&decoded),
        });
        unbroken = seq;
    }
    if all_verified && unbroken >= newest {
        sqlx::query(
            "UPDATE robot_counters SET chain = 'verified', updated_at = now()
              WHERE robot_instance_id = $1 AND chain = 'unverified'",
        )
        .bind(robot)
        .execute(&mut *tx)
        .await?;
        tracing::info!(robot = %robot, "a robot's counters chain is verified again: its gap was filled");
    }
    tx.commit().await
}

/// Reads every running solution's fleet for the counters of the robots the
/// solution owns. One step of [`run`]. Returns the robots whose chains are
/// left unverified, each with its fleet's addresses, for [`fill_gaps`].
pub async fn pull(pool: &PgPool) -> Vec<(String, Uuid)> {
    let mut gaps = Vec::new();
    let solutions: Vec<Uuid> = match sqlx::query_scalar(
        "SELECT id FROM solutions WHERE state LIKE 'Running%'",
    )
    .fetch_all(pool)
    .await
    {
        Ok(ids) => ids,
        Err(e) => {
            tracing::warn!(error = %e, "could not list running solutions to read robot counters for");
            return gaps;
        }
    };
    for solution in solutions {
        let robots = match crate::fleet_client::own_robot_ids(pool, solution).await {
            Ok(robots) if !robots.is_empty() => robots,
            Ok(_) => continue,
            Err(e) => {
                tracing::warn!(solution = %solution, error = %e, "could not read the solution's robots");
                continue;
            }
        };
        let addresses = match crate::fleet_client::fleet_addresses(pool, solution).await {
            Ok(Some(addresses)) => addresses,
            Ok(None) => continue,
            Err(e) => {
                tracing::debug!(solution = %solution, error = %e, "no fleet address to read robot counters from");
                continue;
            }
        };
        // A fleet that is down, has no ledger yet, or is older than the call
        // (UNIMPLEMENTED) is asked again next round; nothing is lost meanwhile,
        // since the robot keeps the chain.
        if let Err(e) = pull_fleet(pool, &addresses, &robots).await {
            tracing::debug!(solution = %solution, error = %e, "robot counters not read this round");
            continue;
        }
        // One not filled now is tried next round.
        let unverified = match robots_to_fill(pool, &robots).await {
            Ok(robots) => robots,
            Err(e) => {
                tracing::warn!(solution = %solution, error = %e, "could not list the robots whose counters chains are left unverified");
                continue;
            }
        };
        gaps.extend(
            unverified
                .into_iter()
                .map(|robot| (addresses.clone(), robot)),
        );
    }
    gaps
}

/// Those of `robots` whose chains are filled from the robot, which keeps the
/// whole chain: one left unverified by rows not seen, and one whose open
/// restart a restore was already asked for, whose restored row may have been
/// missed while rows after it came in.
///
/// # Errors
/// The database's.
pub async fn robots_to_fill(pool: &PgPool, robots: &[Uuid]) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT c.robot_instance_id FROM robot_counters c
          WHERE c.robot_instance_id = ANY($1)
            AND (c.chain = 'unverified'
                 OR (c.chain = 'mismatch' AND c.mismatch_reason = 'chain_restarted'
                     AND EXISTS (SELECT 1 FROM audit_log a
                                  JOIN robot_counter_restarts r
                                    ON r.robot_instance_id = a.target_id AND r.ended_at IS NULL
                                   AND (a.detail ->> 'restart')::bigint = r.id
                                  WHERE a.action = 'robot_counters.restore'
                                    AND a.target_id = c.robot_instance_id)))",
    )
    .bind(robots)
    .fetch_all(pool)
    .await
}

/// How many robots one round of fills asks at once.
const FILLS_AT_ONCE: usize = 4;

/// How long a round of fills runs before it is reported as not finishing: a
/// round asks each robot a few pages, each bounded by the fleet call's and the
/// database's own limits, so one this long is held up somewhere.
const FILL_ROUND_SLOW_AFTER: Duration = Duration::from_mins(10);

/// A robot whose gap keeps failing to fill is reported on its first failure
/// and then once every this many in a row, so a robot that cannot answer is
/// seen without its warning filling the log every round.
const FILL_FAILURES_REPORT_EVERY: u32 = 10;

/// Fills the gaps `pull` found, a few robots at a time, and returns each
/// robot's outcome: how many rows were taken in, or why its gap was not
/// filled. A gap not filled now is found again by a later pull.
pub async fn fill_gaps(
    pool: PgPool,
    gaps: Vec<(String, Uuid)>,
) -> Vec<(Uuid, Result<usize, String>)> {
    use futures_util::StreamExt as _;
    futures_util::stream::iter(gaps)
        .map(|(addresses, robot)| {
            let pool = pool.clone();
            async move { (robot, fill_gap(&pool, &addresses, robot).await) }
        })
        .buffer_unordered(FILLS_AT_ONCE)
        .collect()
        .await
}

/// Each robot's failures in a row to fill its gap.
#[derive(Debug, Default)]
pub struct FillFailures(std::collections::HashMap<Uuid, u32>);

impl FillFailures {
    /// Counts `robot`'s outcome and returns its failures in a row when this
    /// one is to be reported: the first, and every
    /// [`FILL_FAILURES_REPORT_EVERY`] after. A fill that succeeds clears the
    /// count.
    pub fn note(&mut self, robot: Uuid, failed: bool) -> Option<u32> {
        if !failed {
            self.0.remove(&robot);
            return None;
        }
        let failures = self.0.entry(robot).or_default();
        *failures += 1;
        (*failures == 1 || (*failures).is_multiple_of(FILL_FAILURES_REPORT_EVERY))
            .then_some(*failures)
    }
}

/// Makes a mismatch every chain that holds two rows of one number, neither
/// refused, and returns the robots it did. A fill refuses such a row as it
/// comes; a chain verified with one already held was not, and nothing later
/// looks at it again.
///
/// # Errors
/// The database's.
pub async fn refuse_forked_chains(pool: &PgPool) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE robot_counters c
            SET chain = 'mismatch',
                mismatch_reason = COALESCE(c.mismatch_reason, $1),
                updated_at = now()
          WHERE c.chain <> 'mismatch'
            AND EXISTS (SELECT 1 FROM robot_counter_rows r
                         WHERE r.robot_instance_id = c.robot_instance_id
                           AND r.verdict <> 'mismatch'
                         GROUP BY r.seq HAVING count(*) > 1)
         RETURNING c.robot_instance_id",
    )
    .bind(Mismatch::ChainRestarted.as_str())
    .fetch_all(pool)
    .await
}

/// A round of fills under way.
struct FillRound {
    task: tokio::task::JoinHandle<Vec<(Uuid, Result<usize, String>)>>,
    started: tokio::time::Instant,
    reported_slow: bool,
}

/// The worker: refuses forked chains once, then reads the fleets at once and
/// every [`PULL_INTERVAL`].
///
/// Gaps are filled off the reading: asking robots one by one may take longer
/// than a round, and the newest rows of every robot must not wait on it. One
/// round of fills runs at a time; a round still running when the next pull
/// finds gaps leaves them to the pull after. A robot whose gap keeps failing,
/// a round that does not finish and one that ends without finishing are
/// reported: a gap left unfilled leaves the chain unverified with nothing else
/// to say why.
pub async fn run(pool: PgPool) {
    match refuse_forked_chains(&pool).await {
        Ok(robots) => {
            for robot in robots {
                tracing::warn!(robot = %robot, "a robot's counters chain holds two rows of one number: it is a mismatch");
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not look for counters chains holding two rows of one number");
        }
    }
    let mut ticker = tokio::time::interval(PULL_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut round: Option<FillRound> = None;
    let mut failures = FillFailures::default();
    loop {
        ticker.tick().await;
        let gaps = pull(&pool).await;
        if let Some(running) = round.as_mut()
            && !running.task.is_finished()
        {
            if !running.reported_slow && running.started.elapsed() >= FILL_ROUND_SLOW_AFTER {
                running.reported_slow = true;
                tracing::warn!(
                    running_s = running.started.elapsed().as_secs(),
                    "a round of counters gap fills has not finished; later gaps wait for it",
                );
            }
            continue;
        }
        if let Some(done) = round.take() {
            match done.task.await {
                Ok(outcomes) => {
                    for (robot, outcome) in outcomes {
                        if let Some(in_a_row) = failures.note(robot, outcome.is_err())
                            && let Err(e) = outcome
                        {
                            tracing::warn!(robot = %robot, failures_in_a_row = in_a_row, error = %e, "a robot's counters gap was not filled");
                        }
                    }
                }
                Err(e) => {
                    tracing::error!(error = %e, "a round of counters gap fills ended without finishing");
                }
            }
        }
        if !gaps.is_empty() {
            round = Some(FillRound {
                task: tokio::spawn(fill_gaps(pool.clone(), gaps)),
                started: tokio::time::Instant::now(),
                reported_slow: false,
            });
        }
    }
}

/// Why a counters write people asked for was not carried out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// No running solution holds the robot, so no fleet can reach it.
    NoFleet,
    /// The fleet could not be reached or refused the call.
    Fleet(String),
    /// The robot is not heard, or did not answer in time: ask again.
    NotConnected(String),
    /// The robot's software does not carry the write.
    Unsupported(String),
    /// The robot's store failed: asking again may do.
    Failed(String),
    /// The robot will not carry it out as given; the same again will not do.
    Refused(String),
    /// The robot answered done with rows that are not this write's: none, or a
    /// last row of another kind, request or part.
    AnswerMismatch(String),
    /// The robot restored from the copy sent, but the chain held went past
    /// that copy meanwhile: the restored row is refused, and the robot will not
    /// restore again.
    CopyStale(String),
    /// The database's.
    Database(String),
}

/// The fleet that reaches `robot`: that of the running solution holding it.
async fn fleet_of(pool: &PgPool, robot: Uuid) -> Result<Option<String>, String> {
    let solutions: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM solutions WHERE state LIKE 'Running%'")
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
    for solution in solutions {
        if crate::fleet_client::own_robot_ids(pool, solution)
            .await?
            .contains(&robot)
        {
            return crate::fleet_client::fleet_addresses(pool, solution).await;
        }
    }
    Ok(None)
}

/// Has `robot` carry `write` out under `request_id` through its fleet, and
/// takes the rows it made in at once rather than waiting for the next pull.
/// Returns the numbers of the rows it made; a repeat of a write the robot
/// carried out returns the same, taking nothing twice. See ADR-091.
///
/// The answer is trusted only when its last row is this write's: of its kind,
/// under this request, naming the part and serial asked, or going on from the
/// copy a restore sent. The rows are taken in as a fill's are, since a pull may
/// have taken the newest of them first and left the one before it a gap; the
/// restored row ends the restart as it is taken in, under the same lock, so a
/// pull that takes it first ends it as well.
///
/// # Errors
/// [`WriteError`]: the robot's answer when it is not done, or why it could not
/// be asked.
pub async fn write(
    pool: &PgPool,
    robot: Uuid,
    request_id: Uuid,
    write: &crate::fleet_client::CountersWrite,
) -> Result<Vec<u64>, WriteError> {
    use probe_proto::fleet::RobotCountersOutcome as Outcome;
    let addresses = fleet_of(pool, robot)
        .await
        .map_err(WriteError::Fleet)?
        .ok_or(WriteError::NoFleet)?;
    let answer = crate::fleet_client::robot_counters_write(&addresses, robot, request_id, write)
        .await
        .map_err(WriteError::Fleet)?;
    let reason = answer.reason.clone();
    match answer.outcome() {
        Outcome::Done => {}
        Outcome::Refused => return Err(WriteError::Refused(reason)),
        Outcome::Unsupported => return Err(WriteError::Unsupported(reason)),
        Outcome::NotConnected => return Err(WriteError::NotConnected(reason)),
        Outcome::Failed | Outcome::Unspecified => return Err(WriteError::Failed(reason)),
    }
    answered_for(&answer.rows, request_id, write).map_err(WriteError::AnswerMismatch)?;
    let mut made = Vec::with_capacity(answer.rows.len());
    let mut last = None;
    for row in answer.rows {
        let mut row = RelayedRow::from(row);
        row.fleet_received_at = Utc::now();
        fill_row(pool, robot, &row)
            .await
            .map_err(|e| WriteError::Database(e.to_string()))?;
        made.push(row.seq);
        last = Some(row);
    }
    settle_filled(pool, robot)
        .await
        .map_err(|e| WriteError::Database(e.to_string()))?;
    // The write's own row as kept, however it came in: a retry finds what
    // the first attempt's row was judged.
    if let Some(last) = last {
        let reason: Option<String> = sqlx::query_scalar(
            "SELECT reason FROM robot_counter_rows
              WHERE robot_instance_id = $1 AND seq = $2 AND hash = $3
              ORDER BY id LIMIT 1",
        )
        .bind(robot)
        .bind(i64::try_from(last.seq).unwrap_or(i64::MAX))
        .bind(&last.hash)
        .fetch_optional(pool)
        .await
        .map_err(|e| WriteError::Database(e.to_string()))?
        .flatten();
        if reason.as_deref() == Some(Mismatch::CopyStale.as_str()) {
            return Err(WriteError::CopyStale(format!(
                "the robot's restored row {} goes on from a copy the chain held went past",
                last.seq
            )));
        }
        // The robot carried the write out, but its row did not go on the chain
        // held: not done, whatever the robot answered.
        if let Some(reason) = reason {
            return Err(WriteError::AnswerMismatch(format!(
                "the robot's row {} was refused: {reason}",
                last.seq
            )));
        }
    }
    Ok(made)
}

/// What tells a copy from the robot's own rows, as stored: the held chain's
/// first row's hash, its identity, whether the open restart's controller tells
/// by identity, and that restart.
type CopyFacts = (Option<Vec<u8>>, Option<String>, bool, Option<i64>);

/// What a restore gives a robot's new controller, and what the robot tells
/// the copy from its own rows by.
#[derive(Debug, Clone)]
pub struct RestoreCopy {
    /// The newest row held of the chain before.
    pub head: probe_proto::fleet::RobotCountersRow,
    /// That chain's first row's hash, when held.
    pub first_hash: Option<Vec<u8>>,
    /// That chain's identity, when known: the restored row carries it on.
    pub chain_id: Option<String>,
    /// Whether the open restart's controller was seen with a first row of its
    /// own carrying another identity than the held chain's. The robot then
    /// tells the copy from its own rows by identity, and needs no first row.
    pub told_by_identity: bool,
    /// The open restart, which a restore asked now is for.
    pub restart: Option<i64>,
}

/// What a restore gives `robot`'s new controller: the newest row held of its
/// chain with what tells it from the robot's own; `None` with no row held.
///
/// `sent` is the copy a restore under the same request already sent, by number
/// and hash: a retry sends it again, so the robot reads the same command even
/// when a pull has since moved the head onto the row the restore made.
///
/// # Errors
/// The database's.
pub async fn restore_copy(
    pool: &PgPool,
    robot: Uuid,
    sent: Option<(i64, Vec<u8>)>,
) -> Result<Option<RestoreCopy>, sqlx::Error> {
    let head: Option<(i64, String, Vec<u8>, Vec<u8>)> = match sent {
        Some((seq, hash)) => {
            sqlx::query_as(
                "SELECT seq, kind, body, hash FROM robot_counter_rows
                  WHERE robot_instance_id = $1 AND seq = $2 AND hash = $3
                  ORDER BY id LIMIT 1",
            )
            .bind(robot)
            .bind(seq)
            .bind(hash)
            .fetch_optional(pool)
            .await?
        }
        None => {
            sqlx::query_as(
                "SELECT r.seq, r.kind, r.body, r.hash FROM robot_counters c
                   JOIN robot_counter_rows r
                     ON r.robot_instance_id = c.robot_instance_id
                    AND r.seq = c.seq AND r.hash = c.hash
                  WHERE c.robot_instance_id = $1",
            )
            .bind(robot)
            .fetch_optional(pool)
            .await?
        }
    };
    let Some((seq, kind, body, hash)) = head else {
        return Ok(None);
    };
    let (first_hash, chain_id, told_by_identity, restart): CopyFacts = sqlx::query_as(
        "SELECT (SELECT hash FROM robot_counter_rows
                  WHERE robot_instance_id = c.robot_instance_id AND seq = 1
                    AND verdict <> 'mismatch'
                  ORDER BY id LIMIT 1),
                c.chain_id,
                COALESCE(c.chain_id IS NOT NULL AND r.first_row_identified
                         AND r.new_chain_id IS DISTINCT FROM c.chain_id, false),
                r.id
           FROM robot_counters c
           LEFT JOIN robot_counter_restarts r
             ON r.robot_instance_id = c.robot_instance_id AND r.ended_at IS NULL
          WHERE c.robot_instance_id = $1",
    )
    .bind(robot)
    .fetch_optional(pool)
    .await?
    .unwrap_or_default();
    Ok(Some(RestoreCopy {
        head: probe_proto::fleet::RobotCountersRow {
            robot_id: robot.to_string(),
            seq: u64::try_from(seq).unwrap_or(0),
            kind,
            body,
            hash,
            fleet_received_at_ms: 0,
        },
        first_hash,
        chain_id,
        told_by_identity,
        restart,
    }))
}

/// Whether `rows`, a robot's answer done to `write` under `request_id`, end in
/// the row that write makes; why not, when they do not.
fn answered_for(
    rows: &[probe_proto::fleet::RobotCountersRow],
    request_id: Uuid,
    write: &crate::fleet_client::CountersWrite,
) -> Result<(), String> {
    use crate::fleet_client::CountersWrite;
    let last = rows.last().ok_or("the robot answered done with no rows")?;
    let kind = match write {
        CountersWrite::ReplacePart { .. } => KIND_PART_REPLACED,
        CountersWrite::Baseline => KIND_BASELINE,
        CountersWrite::Restore { .. } => KIND_RESTORED,
    };
    if last.kind != kind {
        return Err(format!(
            "the robot's last row is a {}, not a {kind}",
            last.kind
        ));
    }
    let body = probe_proto::fleet::CountersBody::decode(last.body.as_slice())
        .map_err(|_| "the robot's last row does not decode".to_owned())?;
    if Uuid::parse_str(body.request_id.trim()).ok() != Some(request_id) {
        return Err(format!(
            "the robot's last row was made for request {:?}",
            body.request_id
        ));
    }
    if let CountersWrite::Restore { head, .. } = write
        && (body.seq != head.seq.saturating_add(1) || body.prev_hash != head.hash)
    {
        return Err(format!(
            "the robot's restored row {} does not go on from the copy sent, row {}",
            body.seq, head.seq
        ));
    }
    if let CountersWrite::ReplacePart { part, serial } = write {
        let fitted = body.parts.iter().any(|p| {
            &p.name == part
                && (serial.is_none() || &p.serial == serial)
                && p.values.iter().all(|v| v.value == 0.0)
        });
        if !fitted {
            return Err(format!(
                "the robot's replacement row does not start {part} again from zero"
            ));
        }
    }
    Ok(())
}

/// The last row Solution took in for a robot.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReportedRow {
    /// The row's number in the robot's chain.
    pub seq: i64,
    /// `report`, `part_replaced`, `baseline`, or `kind_<n>` for a kind this
    /// server does not know.
    pub kind: String,
    /// The robot's wall clock when the values were taken, Unix ms. A record
    /// only: the robot's clock is not this server's.
    pub taken_ms: i64,
    /// When the fleet kept the row, by the fleet's clock.
    pub fleet_received_at: DateTime<Utc>,
    /// When this server took it in.
    pub received_at: DateTime<Utc>,
}

/// Whether a robot's counters have been received.
#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum Reported {
    /// Always `false`: no row has been taken in. Not the same as zero.
    Never(bool),
    Row(ReportedRow),
}

/// One robot's lifetime counters as this server holds them.
#[derive(Debug, Serialize, ToSchema)]
pub struct RobotCountersView {
    pub robot_instance_id: Uuid,
    pub serial_number: String,
    /// `false` until a row is taken in. A robot that never reported has no
    /// counters, which is not the same as counting zero.
    pub reported: Reported,
    /// `verified`, `unverified` or `mismatch`; `null` while nothing has been
    /// received.
    pub chain: Option<String>,
    /// Why the chain is a mismatch, while it is: `hash`, `body_unreadable`,
    /// `seq_differs`, `robot_differs`, `prev_hash`, `chain_restarted`,
    /// `decreased`, `value_invalid`, `part_changed`, `forked` (the chain went
    /// two ways, as a cloned disk makes it) or `copy_stale` (a restore went on
    /// from a copy the chain held went past, and the robot will not restore
    /// again).
    pub mismatch_reason: Option<String>,
    /// The robot's own counters, as of the reported row.
    pub robot: Vec<CounterValue>,
    /// The counters of each part fitted, as of the reported row.
    pub parts: Vec<PartCounters>,
    /// Whether the chain is a mismatch only because another controller began
    /// its own chain: what a replaced controller looks like, waiting for its
    /// counters to be restored. That controller is told by a chain identity
    /// other than the held chain's, or, from a robot older than identities, by
    /// a new row 1. `false` too when the robot could not tell the copy from
    /// rows of its own cloned disk: neither the held chain's first row is held
    /// nor the new controller's first row carries an identity.
    pub restorable: bool,
}

type StoredView = (
    String,
    Option<i64>,
    Option<String>,
    Option<i64>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
    Option<String>,
    Option<String>,
    Option<Json<Vec<CounterValue>>>,
    Option<Json<Vec<PartCounters>>>,
    bool,
);

/// Robot instance `robot`'s counters, or `None` when there is no such robot.
///
/// # Errors
/// The database's.
pub async fn view(pool: &PgPool, robot: Uuid) -> Result<Option<RobotCountersView>, sqlx::Error> {
    let stored: Option<StoredView> = sqlx::query_as(
        "SELECT ri.serial_number, c.seq, c.kind, c.taken_ms, c.fleet_received_at, c.received_at,
                c.chain, c.mismatch_reason, c.robot, c.parts,
                COALESCE(c.chain = 'mismatch' AND c.mismatch_reason = 'chain_restarted'
                  AND (
                    -- By identity: the open restart's controller carried another
                    -- identity, and the held chain's first row or its own
                    -- identified first row tells the copy from its rows.
                    (rs.by_identity
                     AND (EXISTS (SELECT 1 FROM robot_counter_rows r
                                   WHERE r.robot_instance_id = ri.id AND r.seq = 1
                                     AND r.verdict <> 'mismatch')
                          OR (c.chain_id IS NOT NULL AND rs.first_row_identified)))
                    -- By number alone: its row 1 seen, and the held one.
                    OR (rs.first_row_seen
                        AND EXISTS (SELECT 1 FROM robot_counter_rows r
                                     WHERE r.robot_instance_id = ri.id AND r.seq = 1
                                       AND r.verdict <> 'mismatch'))),
                  false)
           FROM robot_instances ri
           LEFT JOIN robot_counters c ON c.robot_instance_id = ri.id
           LEFT JOIN robot_counter_restarts rs
             ON rs.robot_instance_id = ri.id AND rs.ended_at IS NULL
          WHERE ri.id = $1",
    )
    .bind(robot)
    .fetch_optional(pool)
    .await?;
    Ok(stored.map(
        |(
            serial_number,
            seq,
            kind,
            taken_ms,
            fleet_at,
            received_at,
            chain,
            reason,
            values,
            parts,
            restorable,
        )| {
            let reported = match (seq, kind, taken_ms, fleet_at, received_at) {
                (
                    Some(seq),
                    Some(kind),
                    Some(taken_ms),
                    Some(fleet_received_at),
                    Some(received_at),
                ) => Reported::Row(ReportedRow {
                    seq,
                    kind,
                    taken_ms,
                    fleet_received_at,
                    received_at,
                }),
                _ => Reported::Never(false),
            };
            let taken = matches!(reported, Reported::Row(_));
            RobotCountersView {
                robot_instance_id: robot,
                serial_number,
                reported,
                chain,
                mismatch_reason: reason,
                robot: values.filter(|_| taken).map(|v| v.0).unwrap_or_default(),
                parts: parts.filter(|_| taken).map(|p| p.0).unwrap_or_default(),
                restorable,
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_proto::fleet as pb;

    const ROBOT: Uuid = Uuid::from_u128(0x0b6c_1a52_0000_4000_8000_0000_0000_0001);

    fn counter(item: &str, value: f64) -> pb::CounterValue {
        pb::CounterValue {
            item: item.to_owned(),
            value,
            unit: "u".to_owned(),
            source: "robot".to_owned(),
        }
    }

    fn part(name: &str, values: Vec<pb::CounterValue>) -> pb::PartCounters {
        pb::PartCounters {
            name: name.to_owned(),
            serial: None,
            values,
        }
    }

    fn part_serial(name: &str, serial: &str, values: Vec<pb::CounterValue>) -> pb::PartCounters {
        pb::PartCounters {
            serial: Some(serial.to_owned()),
            ..part(name, values)
        }
    }

    /// A part under another serial is a replacement's alone: one part, from
    /// zero. Two parts changed in one replacement, a new serial counting from
    /// more than zero, or a serial changed by a baseline or a report are
    /// refused; a part first counted is not a change.
    #[test]
    fn a_part_fitted_under_another_serial_is_one_replacement_from_zero() {
        let first = row(
            1,
            "report",
            &NO_PREV_HASH,
            vec![counter("odometer", 10.0)],
            vec![
                part_serial("lift", "L-1", vec![counter("strokes", 5.0)]),
                part_serial("brake", "B-1", vec![counter("engages", 3.0)]),
            ],
        );
        let head = head_of(&first);
        let next = |kind: &'static str, parts| {
            row(2, kind, &first.hash, vec![counter("odometer", 10.0)], parts)
        };
        let judged = |r: &Row| judge(ROBOT, Some(&head), &r.relayed());

        let replaced = next(
            "part_replaced",
            vec![
                part_serial("lift", "L-2", vec![counter("strokes", 0.0)]),
                part_serial("brake", "B-1", vec![counter("engages", 3.0)]),
                part("door", vec![counter("cycles", 1.0)]),
            ],
        );
        assert_eq!(chain_of(&judged(&replaced)), Chain::Verified);
        let two_changed = next(
            "part_replaced",
            vec![
                part_serial("lift", "L-2", vec![counter("strokes", 0.0)]),
                part_serial("brake", "B-2", vec![counter("engages", 0.0)]),
            ],
        );
        assert_eq!(judged(&two_changed), Verdict::Refused(Mismatch::Decreased));
        let new_not_from_zero = next(
            "part_replaced",
            vec![part_serial("lift", "L-2", vec![counter("strokes", 1.0)])],
        );
        assert_eq!(
            judged(&new_not_from_zero),
            Verdict::Refused(Mismatch::PartChanged)
        );
        for kind in ["baseline", "report"] {
            let changed = next(
                kind,
                vec![part_serial("lift", "L-2", vec![counter("strokes", 5.0)])],
            );
            assert_eq!(
                judged(&changed),
                Verdict::Refused(Mismatch::PartChanged),
                "{kind}"
            );
        }
    }

    /// A chain row the way a robot builds one: its body, and the SHA-256 of it.
    #[derive(Clone)]
    struct Row {
        seq: u64,
        kind: &'static str,
        body: Vec<u8>,
        hash: Vec<u8>,
    }

    impl Row {
        fn relayed(&self) -> Relayed<'_> {
            Relayed {
                seq: self.seq,
                kind: self.kind,
                body: &self.body,
                hash: &self.hash,
            }
        }
    }

    fn row(
        seq: u64,
        kind: &'static str,
        prev_hash: &[u8],
        robot: Vec<pb::CounterValue>,
        parts: Vec<pb::PartCounters>,
    ) -> Row {
        let body = pb::CountersBody {
            seq,
            prev_hash: prev_hash.to_vec(),
            robot_id: ROBOT.to_string(),
            taken_ms: 1_000 + i64::try_from(seq).unwrap(),
            robot,
            parts,
            request_id: String::new(),
            chain_id: String::new(),
        }
        .encode_to_vec();
        let hash = Sha256::digest(&body).to_vec();
        Row {
            seq,
            kind,
            body,
            hash,
        }
    }

    fn first() -> Row {
        row(
            1,
            "report",
            &NO_PREV_HASH,
            vec![counter("odometer", 10.0)],
            vec![part("lift", vec![counter("strokes", 5.0)])],
        )
    }

    /// The head a taken row leaves.
    fn head_of(row: &Row) -> Head {
        let Verdict::Taken(taken) = judge(ROBOT, None, &row.relayed()) else {
            panic!("the row is taken on its own");
        };
        Head {
            seq: row.seq,
            hash: row.hash.clone(),
            values: taken.values,
        }
    }

    fn chain_of(verdict: &Verdict) -> Chain {
        match verdict {
            Verdict::Taken(taken) => taken.chain,
            other => panic!("not taken: {other:?}"),
        }
    }

    #[test]
    fn the_chains_first_row_is_verified() {
        let verdict = judge(ROBOT, None, &first().relayed());
        assert_eq!(chain_of(&verdict), Chain::Verified);
        let Verdict::Taken(taken) = verdict else {
            unreachable!()
        };
        assert_eq!(taken.taken_ms, 1_001);
        assert!((taken.values.robot[0].value - 10.0).abs() < f64::EPSILON);
        assert_eq!(taken.values.parts[0].name, "lift");
    }

    /// A hash proves the bytes came as the robot sent them, not that the values
    /// in them are counts. A value that is not a finite number of zero or more
    /// refuses the row, first or next, robot or part: stored, it would come back
    /// as JSON null and the copy could no longer be read.
    #[test]
    fn a_value_that_is_no_count_refuses_the_row() {
        let head = head_of(&first());
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            let as_first = row(
                1,
                "report",
                &NO_PREV_HASH,
                vec![counter("odometer", bad)],
                vec![],
            );
            assert!(
                matches!(
                    judge(ROBOT, None, &as_first.relayed()),
                    Verdict::Refused(Mismatch::ValueInvalid)
                ),
                "first row with {bad}"
            );
            let in_a_part = row(
                2,
                "part_replaced",
                &head.hash,
                vec![counter("odometer", 10.0)],
                vec![part("lift", vec![counter("strokes", bad)])],
            );
            assert!(
                matches!(
                    judge(ROBOT, Some(&head), &in_a_part.relayed()),
                    Verdict::Refused(Mismatch::ValueInvalid)
                ),
                "part value {bad}"
            );
        }
    }

    #[test]
    fn a_first_row_that_is_not_the_chains_first_is_unverified() {
        let later = row(
            4,
            "report",
            &[7; 32],
            vec![counter("odometer", 10.0)],
            vec![],
        );
        assert_eq!(
            chain_of(&judge(ROBOT, None, &later.relayed())),
            Chain::Unverified
        );
        let numbered_one_but_linked = row(1, "report", &[7; 32], vec![], vec![]);
        assert_eq!(
            chain_of(&judge(ROBOT, None, &numbered_one_but_linked.relayed())),
            Chain::Unverified
        );
    }

    #[test]
    fn the_next_row_must_name_the_last_one() {
        let first = first();
        let head = head_of(&first);
        let next = row(
            2,
            "report",
            &first.hash,
            vec![counter("odometer", 11.0)],
            vec![],
        );
        assert_eq!(
            chain_of(&judge(ROBOT, Some(&head), &next.relayed())),
            Chain::Verified
        );
        let forged = row(
            2,
            "report",
            &[9; 32],
            vec![counter("odometer", 11.0)],
            vec![],
        );
        assert_eq!(
            judge(ROBOT, Some(&head), &forged.relayed()),
            Verdict::Refused(Mismatch::PrevHash)
        );
    }

    #[test]
    fn a_row_past_a_gap_is_taken_unverified_and_not_compared() {
        let head = head_of(&first());
        // Lower than the head: a replacement may sit in the rows not seen.
        let past = row(
            5,
            "report",
            &[3; 32],
            vec![counter("odometer", 1.0)],
            vec![],
        );
        assert_eq!(
            chain_of(&judge(ROBOT, Some(&head), &past.relayed())),
            Chain::Unverified
        );
    }

    #[test]
    fn a_lower_or_equal_number_with_another_hash_is_a_restarted_chain() {
        let head = head_of(&first());
        let again = row(
            1,
            "report",
            &NO_PREV_HASH,
            vec![counter("odometer", 0.0)],
            vec![],
        );
        assert_eq!(
            judge(ROBOT, Some(&head), &again.relayed()),
            Verdict::Refused(Mismatch::ChainRestarted)
        );
    }

    #[test]
    fn the_same_row_again_is_seen() {
        let first = first();
        assert_eq!(
            judge(ROBOT, Some(&head_of(&first)), &first.relayed()),
            Verdict::Seen
        );
    }

    #[test]
    fn a_hash_that_is_not_the_bodys_is_refused() {
        let mut tampered = first();
        tampered.hash[0] ^= 1;
        assert_eq!(
            judge(ROBOT, None, &tampered.relayed()),
            Verdict::Refused(Mismatch::Hash)
        );
    }

    #[test]
    fn a_body_that_disagrees_with_its_row_is_refused() {
        let mut renumbered = first();
        renumbered.seq = 2;
        assert_eq!(
            judge(ROBOT, None, &renumbered.relayed()),
            Verdict::Refused(Mismatch::SeqDiffers)
        );
        assert_eq!(
            judge(Uuid::nil(), None, &first().relayed()),
            Verdict::Refused(Mismatch::RobotDiffers)
        );
        let garbage = [0xff_u8; 3];
        let hash = Sha256::digest(garbage).to_vec();
        let unreadable = Relayed {
            seq: 1,
            kind: "report",
            body: &garbage,
            hash: &hash,
        };
        assert_eq!(
            judge(ROBOT, None, &unreadable),
            Verdict::Refused(Mismatch::BodyUnreadable)
        );
    }

    #[test]
    fn a_report_that_lowers_a_value_is_refused() {
        let first = first();
        let head = head_of(&first);
        let robot_down = row(
            2,
            "report",
            &first.hash,
            vec![counter("odometer", 9.0)],
            vec![],
        );
        assert_eq!(
            judge(ROBOT, Some(&head), &robot_down.relayed()),
            Verdict::Refused(Mismatch::Decreased)
        );
        let part_down = row(
            2,
            "report",
            &first.hash,
            vec![counter("odometer", 10.0)],
            vec![part("lift", vec![counter("strokes", 0.0)])],
        );
        assert_eq!(
            judge(ROBOT, Some(&head), &part_down.relayed()),
            Verdict::Refused(Mismatch::Decreased)
        );
        let baseline_down = row(
            2,
            "baseline",
            &first.hash,
            vec![counter("odometer", 0.0)],
            vec![],
        );
        assert_eq!(
            judge(ROBOT, Some(&head), &baseline_down.relayed()),
            Verdict::Refused(Mismatch::Decreased),
            "a baseline keeps the values"
        );
    }

    #[test]
    fn a_replacement_starts_only_that_part_again_from_zero() {
        let first = row(
            1,
            "report",
            &NO_PREV_HASH,
            vec![counter("odometer", 10.0)],
            vec![
                part("lift", vec![counter("strokes", 5.0)]),
                part("battery", vec![counter("charge", 7.0)]),
            ],
        );
        let head = head_of(&first);
        let replaced = row(
            2,
            "part_replaced",
            &first.hash,
            vec![counter("odometer", 10.0)],
            vec![
                part("lift", vec![counter("strokes", 0.0)]),
                part("battery", vec![counter("charge", 7.5)]),
            ],
        );
        assert_eq!(
            chain_of(&judge(ROBOT, Some(&head), &replaced.relayed())),
            Chain::Verified
        );

        let two_parts = row(
            2,
            "part_replaced",
            &first.hash,
            vec![counter("odometer", 10.0)],
            vec![
                part("lift", vec![counter("strokes", 0.0)]),
                part("battery", vec![counter("charge", 0.0)]),
            ],
        );
        assert_eq!(
            judge(ROBOT, Some(&head), &two_parts.relayed()),
            Verdict::Refused(Mismatch::Decreased),
            "one replacement restarts one part"
        );
        let not_from_zero = row(
            2,
            "part_replaced",
            &first.hash,
            vec![counter("odometer", 10.0)],
            vec![part("lift", vec![counter("strokes", 2.0)])],
        );
        assert_eq!(
            judge(ROBOT, Some(&head), &not_from_zero.relayed()),
            Verdict::Refused(Mismatch::Decreased)
        );
        let robot_down = row(
            2,
            "part_replaced",
            &first.hash,
            vec![counter("odometer", 3.0)],
            vec![part("lift", vec![counter("strokes", 0.0)])],
        );
        assert_eq!(
            judge(ROBOT, Some(&head), &robot_down.relayed()),
            Verdict::Refused(Mismatch::Decreased),
            "the robot's own counters never restart"
        );
    }

    #[test]
    fn the_chain_only_worsens() {
        assert!(Chain::Verified < Chain::Unverified && Chain::Unverified < Chain::Mismatch);
        assert_eq!(Chain::Mismatch.max(Chain::Verified), Chain::Mismatch);
    }

    /// A robot whose gap keeps failing is reported on its first failure and
    /// then every tenth in a row; a fill that succeeds starts the count over.
    #[test]
    fn a_gap_that_keeps_failing_is_reported_first_and_then_every_tenth() {
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        let mut failures = FillFailures::default();
        let reported: Vec<u32> = (0..20).filter_map(|_| failures.note(robot, true)).collect();
        assert_eq!(reported, vec![1, 10, 20]);
        assert_eq!(failures.note(other, true), Some(1), "counted per robot");
        assert_eq!(failures.note(robot, false), None);
        assert_eq!(failures.note(robot, true), Some(1), "counted again");
    }
}

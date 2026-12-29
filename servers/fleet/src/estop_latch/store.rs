//! The emergency stops in the fleet database: read back once, then every change kept.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use uuid::Uuid;

use super::{
    Deed, EstopLatch, LatchCause, LatchWrite, Person, StopActorKind, StopScope, StoppedBy, Stored,
    StoredStop,
};
use crate::ledger::{Intake, Ledger, not_the_holder};

/// Marks `latch` unread when `intake` has a database to read it from. Called
/// before the fleet starts work, so no tick runs on a latch it has not read.
pub fn await_stored(intake: &Intake, latch: &EstopLatch) {
    if matches!(intake, Intake::Ledger(_) | Intake::Connecting(_)) {
        latch.await_stored();
    }
}

/// How long a read or write that failed waits before trying again.
const RETRY: Duration = Duration::from_secs(5);

/// Once the fleet database is reached: reads the stored stops back, then
/// writes every change this run makes, retrying until each is kept. A fleet
/// without a database holds its stops for this run only. A run of a pair whose
/// lease passed to the other keeps no more: the stops are the new holder's.
pub fn spawn_keeper(intake: &Intake, latch: Arc<EstopLatch>) {
    let mut reached = match intake {
        Intake::Ledger(ledger) => watch::channel(Some(ledger.clone())).1,
        Intake::Connecting(reached) => reached.clone(),
        Intake::Volatile | Intake::Unavailable => return,
    };
    tokio::spawn(async move {
        let held = reached.borrow().clone();
        let ledger = match held {
            Some(ledger) => ledger,
            None => match reached.wait_for(Option::is_some).await {
                Ok(ready) => match ready.clone() {
                    Some(ledger) => ledger,
                    None => return,
                },
                Err(_) => return,
            },
        };
        let mut changes = latch.subscribe();
        loop {
            match load(&ledger).await {
                Ok(stored) => {
                    latch.restore(stored);
                    latch.mark_read();
                    break;
                }
                Err(e) => {
                    tracing::warn!("emergency stops unread ({e}); trying again");
                    tokio::time::sleep(RETRY).await;
                }
            }
        }
        loop {
            while let Some((number, write)) = latch.next_unkept() {
                if let Err(e) = save(&ledger, &write).await {
                    if not_the_holder(&e) {
                        tracing::error!(
                            "emergency stop change not kept: {e}; the fleet that holds it goes by its own"
                        );
                        latch.note_saved(false);
                        return;
                    }
                    tracing::error!(
                        "emergency stop change not kept ({e}); a restart would not see it yet"
                    );
                    latch.note_saved(false);
                    tokio::time::sleep(RETRY).await;
                    continue;
                }
                latch.note_saved(true);
                latch.kept(number);
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    });
}

#[derive(sqlx::FromRow)]
struct Row {
    stop_id: Uuid,
    robot_id: Option<Uuid>,
    cause: Option<serde_json::Value>,
    actor_kind: Option<String>,
    actor_sub: Option<String>,
    actor_role: Option<String>,
    at_ms: i64,
    released_sub: Option<String>,
    released_role: Option<String>,
    released_ms: Option<i64>,
    robots: Vec<Uuid>,
}

impl From<Row> for StoredStop {
    fn from(row: Row) -> Self {
        let kind = row.actor_kind.as_deref();
        Self {
            id: row.stop_id,
            scope: row.robot_id.map_or(StopScope::Fleet, StopScope::Robot),
            by: StoppedBy {
                kind: kind.map_or(StopActorKind::Unknown, StopActorKind::from_name),
                sub: row.actor_sub,
                role: row.actor_role,
            },
            cause: row
                .cause
                .and_then(|c| serde_json::from_value(c).ok())
                .unwrap_or(LatchCause::Unknown),
            since_ms: unsigned(row.at_ms),
            released: deed((row.released_sub, row.released_role, row.released_ms)),
            robots: row.robots.into_iter().collect(),
        }
    }
}

type DeedRow = (Option<String>, Option<String>, Option<i64>);

fn deed((sub, role, at_ms): DeedRow) -> Option<Deed> {
    Some(Deed {
        by: Person {
            sub: sub?,
            role: role.unwrap_or_default(),
        },
        at_ms: unsigned(at_ms?),
    })
}

fn unsigned(ms: i64) -> u64 {
    u64::try_from(ms).unwrap_or(0)
}

async fn load(ledger: &Ledger) -> Result<Stored, sqlx::Error> {
    let pool = ledger.pool();
    // A release an earlier build kept as a row of its own ended all before it.
    let stops: Vec<Row> = sqlx::query_as(
        "SELECT stop_id, robot_id, cause, actor_kind, actor_sub, actor_role,
                (extract(epoch FROM at) * 1000)::bigint AS at_ms,
                released_sub, released_role,
                (extract(epoch FROM released_at) * 1000)::bigint AS released_ms, robots
         FROM ledger.estop_latch
         WHERE engaged AND id > COALESCE(
             (SELECT max(id) FROM ledger.estop_latch WHERE NOT engaged AND cause IS NULL), 0)
         ORDER BY id",
    )
    .fetch_all(pool)
    .await?;
    let owed: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT unnest(owed) FROM ledger.estop_latch WHERE owed <> '{}' ORDER BY 1",
    )
    .fetch_all(pool)
    .await?;
    let released: Option<DeedRow> = sqlx::query_as(
        "SELECT released_sub, released_role, (extract(epoch FROM released_at) * 1000)::bigint
         FROM ledger.estop_latch WHERE released_at IS NOT NULL
         ORDER BY released_seq DESC NULLS LAST, released_at DESC, id DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    let resumed: Option<DeedRow> = sqlx::query_as(
        "SELECT resumed_sub, resumed_role, (extract(epoch FROM resumed_at) * 1000)::bigint
         FROM ledger.estop_latch WHERE resumed_at IS NOT NULL
         ORDER BY resumed_seq DESC NULLS LAST, resumed_at DESC, id DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(Stored {
        stops: stops.into_iter().map(Into::into).collect(),
        owed,
        released: released.and_then(deed),
        resumed: resumed.and_then(deed),
    })
}

/// Writes one change. Written twice, as after an answer that got lost, it changes nothing.
async fn save(ledger: &Ledger, write: &LatchWrite) -> Result<(), sqlx::Error> {
    let mut tx = ledger.begin_fenced().await?;
    match write {
        LatchWrite::Stopped(stop) => {
            let cause =
                serde_json::to_value(&stop.cause).map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
            let robot = stop.scope.robot();
            sqlx::query(
                "INSERT INTO ledger.estop_latch
                     (engaged, stop_id, robot_id, cause, actor_kind, actor_sub, actor_role, at,
                      robots)
                 VALUES (true, $1, $2, $3, $4, $5, $6,
                         to_timestamp(($7::bigint / 1000.0)::float8), $8)
                 ON CONFLICT (stop_id) DO NOTHING",
            )
            .bind(stop.id)
            .bind(robot)
            .bind(cause)
            .bind(stop.by.kind.name())
            .bind(&stop.by.sub)
            .bind(&stop.by.role)
            .bind(signed(stop.since_ms))
            .bind(stop.robots.iter().copied().collect::<Vec<_>>())
            .execute(&mut *tx)
            .await?;
            // The robots it stops have not gone on: it is what they wait for now.
            sqlx::query(
                "UPDATE ledger.estop_latch
                 SET owed = CASE WHEN $1::uuid IS NULL THEN '{}'::uuid[]
                                 ELSE array_remove(owed, $1::uuid) END
                 WHERE owed <> '{}'",
            )
            .bind(robot)
            .execute(&mut *tx)
            .await?;
        }
        LatchWrite::Reached { stops, robots } => {
            sqlx::query(
                "UPDATE ledger.estop_latch
                 SET robots = ARRAY(SELECT DISTINCT unnest(robots || $2))
                 WHERE stop_id = ANY($1)",
            )
            .bind(stops)
            .bind(robots)
            .execute(&mut *tx)
            .await?;
        }
        LatchWrite::Released { stops, by } => {
            sqlx::query(
                "UPDATE ledger.estop_latch
                 SET released_sub = $2, released_role = $3,
                     released_at = to_timestamp(($4::bigint / 1000.0)::float8),
                     released_seq = nextval('ledger.estop_deeds')
                 WHERE stop_id = ANY($1)",
            )
            .bind(stops)
            .bind(&by.by.sub)
            .bind(&by.by.role)
            .bind(signed(by.at_ms))
            .execute(&mut *tx)
            .await?;
        }
        LatchWrite::Resumed { stops, by, owed } => {
            sqlx::query(
                "UPDATE ledger.estop_latch
                 SET engaged = false, resumed_sub = $2, resumed_role = $3,
                     resumed_at = to_timestamp(($4::bigint / 1000.0)::float8), owed = $5,
                     resumed_seq = nextval('ledger.estop_deeds')
                 WHERE stop_id = ANY($1)",
            )
            .bind(stops)
            .bind(&by.by.sub)
            .bind(&by.by.role)
            .bind(signed(by.at_ms))
            .bind(owed)
            .execute(&mut *tx)
            .await?;
        }
        LatchWrite::WentOn(robot) => {
            sqlx::query(
                "UPDATE ledger.estop_latch SET owed = array_remove(owed, $1)
                 WHERE $1 = ANY(owed)",
            )
            .bind(robot)
            .execute(&mut *tx)
            .await?;
        }
    }
    ledger.commit_fenced(tx).await
}

fn signed(ms: u64) -> i64 {
    i64::try_from(ms).unwrap_or(i64::MAX)
}

//! The record of payload instances kept up by the fleets: where each one is and how
//! often it was used. See ADR-115.
//!
//! A fleet keeps a line for every payload whose identity is known when it comes to be
//! somewhere, until Solution has taken it. Solution reads the lines on a timer
//! ([`run`]), keeps each one's id, and acts on an id once: a line may come again after
//! an answer was lost or the fleet restarted.

use std::time::Duration;

use chrono::{DateTime, Utc};
use probe_proto::fleet::PayloadMove;
use sqlx::PgPool;
use uuid::Uuid;

/// How often the fleets are read.
pub const PULL_INTERVAL: Duration = Duration::from_mins(1);

/// How long after it stopped a solution's fleet is still read: a few rounds, as one may find
/// the fleet not answering.
const READ_AFTER_STOP: Duration = PULL_INTERVAL.saturating_mul(5);

/// Pages read from one fleet in one round at most.
const PULL_PAGES: usize = 20;

/// The kinds of place an instance may be at, as `payload_instances.place_kind` keeps
/// them.
pub const PLACE_KINDS: [&str; 4] = ["port", "node", "robot", "unknown"];

/// The kind of a line that says where a payload was not, though its order said so. It takes
/// back that place and no other: one known to be somewhere else since is still there.
const MISSING: &str = "missing";

/// What taking a line in came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    /// It was taken before: nothing was done.
    Before,
    /// Kept, with no instance registered under its serial number.
    NoInstance,
    /// Kept, and recorded on its instance.
    Recorded {
        /// The instance.
        instance: Uuid,
        /// This use was the one that brought it to its highest number of uses.
        used_up: bool,
    },
}

/// Takes `line`, read from the fleet of `solution`, in: keeps it, and the first time
/// records it on the instance its payload's identifier is the serial number of.
///
/// A use is counted whatever order lines come in. The place changes only by a line newer
/// than what it is known by, so neither a line that comes late nor one from before a
/// person's correction moves it back. A time still to come, by the database's clock, is no
/// time the unit was anywhere: a line that says one is of now, as from a fleet whose clock is
/// ahead, and a place known by one gives way to any line. The payload type is not compared
/// with the instance's: what was read is a fact all the same. `updated_at` stays, as it is
/// what an edit of the registration is checked against, and no edit touches what changes here.
///
/// # Errors
/// The database's; nothing is kept then. A line whose id or time is unreadable is
/// [`sqlx::Error::Protocol`].
pub async fn take(pool: &PgPool, solution: Uuid, line: &PayloadMove) -> Result<Taken, sqlx::Error> {
    let unreadable =
        |what: &str| sqlx::Error::Protocol(format!("{what} of the line is unreadable"));
    let id = Uuid::parse_str(&line.id).map_err(|_| unreadable("the id"))?;
    let at: DateTime<Utc> =
        DateTime::from_timestamp_millis(line.at_ms).ok_or_else(|| unreadable("the time"))?;
    let kind = line.place_kind.as_str();
    let kind = if PLACE_KINDS.contains(&kind) {
        kind
    } else {
        "unknown"
    };
    let place = Some(line.place_id.as_str()).filter(|id| !id.is_empty());
    // One told before the fleet served a solution is of the one it serves now.
    let solution = Uuid::parse_str(&line.solution_id).unwrap_or(solution);
    let robot = Uuid::parse_str(&line.robot_id).ok();
    let missing = line.kind == MISSING;

    let mut tx = pool.begin().await?;
    let first = sqlx::query(
        "INSERT INTO payload_moves
            (id, serial_number, payload_type, kind, place_kind, place_id, solution_id,
             robot_id, order_id, at, counts)
         VALUES ($1, $2, NULLIF($3, ''), $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(id)
    .bind(&line.payload_id)
    .bind(&line.payload_type)
    .bind(&line.kind)
    .bind(kind)
    .bind(place)
    .bind(solution)
    .bind(robot)
    .bind(Uuid::parse_str(&line.order_id).ok())
    .bind(at)
    .bind(line.counts)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if !first {
        return Ok(Taken::Before);
    }
    // The clock, not the start of the transaction: a correction made while this waited for the
    // row would read as still to come.
    let recorded: Option<(Uuid, i32, Option<i32>)> = sqlx::query_as(
        "UPDATE payload_instances i
            SET usage_count = i.usage_count + $2,
                place_kind = CASE WHEN n.newer AND $8 THEN 'unknown'
                                  WHEN n.newer THEN $3 ELSE i.place_kind END,
                place_id = CASE WHEN n.newer AND $8 THEN NULL
                                WHEN n.newer THEN $4 ELSE i.place_id END,
                place_solution_id = CASE WHEN n.newer THEN $5 ELSE i.place_solution_id END,
                last_robot_id = CASE WHEN n.newer THEN COALESCE($6, i.last_robot_id)
                                     ELSE i.last_robot_id END,
                last_tracked_at = CASE WHEN n.newer THEN LEAST($7, clock_timestamp())
                                       ELSE i.last_tracked_at END
           FROM (SELECT id, (last_tracked_at IS NULL OR last_tracked_at > clock_timestamp()
                             OR last_tracked_at < LEAST($7, clock_timestamp()))
                            AND (NOT $8 OR (place_kind, place_id, place_solution_id)
                                           IS NOT DISTINCT FROM ($3, $4, $5)) AS newer
                   FROM payload_instances WHERE serial_number = $1 FOR UPDATE) AS n
          WHERE i.id = n.id
         RETURNING i.id, i.usage_count, i.max_usage",
    )
    .bind(&line.payload_id)
    .bind(i32::from(line.counts))
    .bind(kind)
    .bind(place)
    .bind(solution)
    // The robot that did not find it had another payload.
    .bind(robot.filter(|_| !missing))
    .bind(at)
    .bind(missing)
    .fetch_optional(&mut *tx)
    .await?;
    let taken = if let Some((instance, uses, highest)) = recorded {
        sqlx::query("UPDATE payload_moves SET payload_instance_id = $2 WHERE id = $1")
            .bind(id)
            .bind(instance)
            .execute(&mut *tx)
            .await?;
        Taken::Recorded {
            instance,
            used_up: line.counts && highest == Some(uses),
        }
    } else {
        Taken::NoInstance
    };
    tx.commit().await?;
    Ok(taken)
}

/// What one read of a fleet did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Pulled {
    /// How many lines were taken in for the first time.
    pub new: usize,
    /// The ids of the lines of the last page read that are kept, which the fleet is not
    /// told of yet: the next pull names them, and the fleet lets them go.
    pub kept: Vec<String>,
}

/// Reads the lines the fleet at `addresses` holds and takes each in, naming `taken`, the
/// lines kept from an earlier pull.
///
/// Reads on while the fleet says that it holds more, up to [`PULL_PAGES`], naming the
/// lines of each page in the request for the next. A line the database does not take is not
/// named, so the fleet lists it again.
///
/// # Errors
/// The fleet call's message for the first page. A later page that fails ends the pull with
/// what was read.
pub async fn pull_fleet(
    pool: &PgPool,
    addresses: &str,
    solution: Uuid,
    taken: &[String],
) -> Result<Pulled, String> {
    let mut pulled = Pulled {
        new: 0,
        kept: taken.to_vec(),
    };
    for page in 0..PULL_PAGES {
        let listed = match crate::fleet_client::list_payload_moves(addresses, &pulled.kept).await {
            Ok(listed) => listed,
            Err(e) if page == 0 => return Err(e),
            Err(e) => {
                tracing::debug!(error = %e, "a later page of payload moves was not read");
                break;
            }
        };
        pulled.kept.clear();
        // A fleet lists its lines as it wrote them. Where its clock is ahead each is taken to
        // be of now, so the one taken in last says where the unit is.
        let mut lines = listed.moves;
        lines.sort_by_key(|line| line.at_ms);
        for line in lines {
            match take(pool, solution, &line).await {
                Ok(done) => {
                    if let Taken::Recorded { used_up: true, .. } = done {
                        tracing::warn!(payload = %line.payload_id, "a payload instance has come to its highest number of uses; orders still move it");
                    }
                    pulled.new += usize::from(done != Taken::Before);
                    pulled.kept.push(line.id);
                }
                Err(e) => {
                    tracing::warn!(line = %line.id, payload = %line.payload_id, error = %e, "could not keep where a payload came to be; it is read again");
                }
            }
        }
        if !listed.more || pulled.kept.is_empty() {
            break;
        }
    }
    Ok(pulled)
}

/// The lines kept from each solution's fleet's last answer, not yet named to it.
type Named = std::collections::HashMap<Uuid, Vec<String>>;

/// The solutions whose fleets are read: each that runs or is stopping, and each that stopped
/// a few rounds ago at most. The last work of one that stops is written as it goes, after the
/// last read that finds it stopping. A stop itself waits for no read.
///
/// # Errors
/// The database's.
pub async fn solutions_to_read(pool: &PgPool) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM solutions
          WHERE state LIKE 'Running%' OR state = 'Stopping'
             OR (state = 'Stopped' AND updated_at > now() - $1 * interval '1 second')",
    )
    .bind(READ_AFTER_STOP.as_secs_f64())
    .fetch_all(pool)
    .await
}

/// Reads the fleet of each of [`solutions_to_read`].
async fn pull(pool: &PgPool, named: &mut Named) {
    let solutions = match solutions_to_read(pool).await {
        Ok(ids) => ids,
        Err(e) => {
            tracing::warn!(error = %e, "could not list running solutions to read payload moves for");
            return;
        }
    };
    named.retain(|solution, _| solutions.contains(solution));
    for solution in solutions {
        let addresses = match crate::fleet_client::fleet_addresses(pool, solution).await {
            Ok(Some(addresses)) => addresses,
            Ok(None) => continue,
            Err(e) => {
                tracing::debug!(%solution, error = %e, "no fleet address to read payload moves from");
                continue;
            }
        };
        let taken = named.get(&solution).map_or(&[][..], Vec::as_slice);
        // A fleet that is down, has no ledger yet or is older than the call is asked again
        // next round: it keeps its lines meanwhile.
        match pull_fleet(pool, &addresses, solution, taken).await {
            Ok(pulled) => {
                named.insert(solution, pulled.kept);
            }
            Err(e) => {
                tracing::debug!(%solution, error = %e, "payload moves not read this round");
            }
        }
    }
}

/// The worker: reads the fleets at once and every [`PULL_INTERVAL`].
pub async fn run(pool: PgPool) {
    let mut ticker = tokio::time::interval(PULL_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut named = Named::new();
    loop {
        ticker.tick().await;
        pull(&pool, &mut named).await;
    }
}

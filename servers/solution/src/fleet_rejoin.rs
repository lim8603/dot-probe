//! Carrying out an old primary's rejoin the witness decided. See ADR-081 D9 and ADR-083.
//!
//! The witness records a `rejoin` event (`how = running`) and hands its id here. This finds
//! the host's fleet install and the agent of that host, has the agent run the install's own
//! executable as `db-rejoin --local <this host's database> --peer <the other's> --from
//! <the timeline judged>`, reads the outcome from the last line printed and writes it on the
//! event. The active fleet raises the finished event as an alarm from its next renewal.
//!
//! An event can outlive the task carrying it out: this server may stop before the outcome is
//! written. A `running` event this process did not start is picked up again by the witness
//! from the holder's renewals ([`resume`]), because a rejoin that finished unheard leaves a
//! standby that no later report points at, and what it dropped would never be raised.
//!
//! The agent only runs the command; what to run, when, and what the outcome means is
//! decided here. When the agent cannot be reached or refuses before running, the event is
//! removed and the host is paused for [`RETRY_PAUSE`]: the witness judges again on later
//! reports instead of hammering an agent that is down.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use probe_proto::agent as pb;
use serde::Deserialize;
use sqlx::PgPool;
use tokio::time::Instant;
use uuid::Uuid;

use crate::entities::sw_operations::{connect_to, resolve};
use crate::fleet_pair_databases::parse_database;

/// How long a host is left alone after its agent could not run the rejoin.
pub const RETRY_PAUSE: Duration = Duration::from_mins(1);

/// Time limit the agent gives the command: a fresh copy of a large ledger may take long.
const EXEC_TIMEOUT_SECS: u32 = 2 * 60 * 60;

/// Output kept from the command.
const OUTPUT_CAP: usize = 64 * 1024;

/// Hosts paused after a rejoin that could not start, keyed by pair and lower-case host.
static PAUSED: Mutex<Option<HashMap<(Uuid, String), Instant>>> = Mutex::new(None);

/// Events a task of this process is carrying out.
static IN_FLIGHT: Mutex<Option<HashSet<i64>>> = Mutex::new(None);

fn in_flight() -> std::sync::MutexGuard<'static, Option<HashSet<i64>>> {
    IN_FLIGHT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether `host` of `pair` is paused (see [`RETRY_PAUSE`]).
#[must_use]
pub fn paused(pair: Uuid, host: &str) -> bool {
    let mut guard = PAUSED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let map = guard.get_or_insert_with(HashMap::new);
    let key = (pair, host.to_lowercase());
    match map.get(&key) {
        Some(until) if Instant::now() < *until => true,
        Some(_) => {
            map.remove(&key);
            false
        }
        None => false,
    }
}

fn pause(pair: Uuid, host: &str) {
    let mut guard = PAUSED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .get_or_insert_with(HashMap::new)
        .insert((pair, host.to_lowercase()), Instant::now() + RETRY_PAUSE);
}

/// The outcome line `fleet-serve db-rejoin` prints.
#[derive(Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Outcome {
    pub how: String,
    pub timeline: u32,
    pub diverged_lsn: Option<String>,
    pub old_end_lsn: Option<String>,
    pub discarded_bytes: Option<u64>,
    pub detail: String,
}

/// Reads the outcome from the command's output: the last line that is one, else a failure
/// carrying what the command said.
#[must_use]
pub fn outcome_of(stdout: &str, stderr: &str, exit_code: Option<i32>, error: &str) -> Outcome {
    let parsed = stdout
        .lines()
        .rev()
        .map(str::trim)
        .filter(|l| l.starts_with('{'))
        .find_map(|l| serde_json::from_str::<Outcome>(l).ok())
        .filter(|o| !o.how.is_empty());
    if let Some(outcome) = parsed {
        return outcome;
    }
    let said = if error.is_empty() {
        let tail: String = stderr
            .trim()
            .chars()
            .rev()
            .take(500)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        format!("the rejoin printed no outcome (exit {exit_code:?}): {tail}")
    } else {
        error.to_owned()
    };
    Outcome {
        how: "failed".to_owned(),
        detail: said,
        ..Outcome::default()
    }
}

/// Hands event `event_id`, just recorded, to a background task.
pub fn spawn(pool: PgPool, event_id: i64) {
    start(pool, event_id, false);
}

/// Picks up event `event_id`, still `running` but carried out by no task of this process:
/// its task ended before writing the outcome, most likely with a server that stopped.
///
/// Running the rejoin again is safe: a database already a standby is left alone. That
/// answer then means the rejoin finished unheard, which is raised as a failure for a
/// person, since what it dropped is not known. When the agent does not run it, the event
/// stays for the next pick-up, as the rejoin may still be running there.
pub fn resume(pool: PgPool, event_id: i64) {
    start(pool, event_id, true);
}

/// Whether a task of this process carries out event `event_id`.
#[must_use]
pub fn carried(event_id: i64) -> bool {
    in_flight()
        .as_ref()
        .is_some_and(|set| set.contains(&event_id))
}

fn start(pool: PgPool, event_id: i64, resumed: bool) {
    if !in_flight()
        .get_or_insert_with(HashSet::new)
        .insert(event_id)
    {
        return;
    }
    tokio::spawn(async move {
        if let Err(e) = carry_out(&pool, event_id, resumed).await {
            tracing::error!(
                event_id,
                "fleet pair rejoin: could not record the outcome: {e}"
            );
        }
        if let Some(set) = in_flight().as_mut() {
            set.remove(&event_id);
        }
    });
}

#[derive(sqlx::FromRow)]
struct EventRow {
    pair_id: Uuid,
    host: String,
    main_host: String,
    main_install_id: Option<Uuid>,
    backup_install_id: Option<Uuid>,
    main_db: Option<serde_json::Value>,
    backup_db: Option<serde_json::Value>,
    timeline_from: Option<i64>,
}

/// Why the command did not run; the event is removed and the host paused.
struct NotRun(String);

async fn carry_out(pool: &PgPool, event_id: i64, resumed: bool) -> Result<(), sqlx::Error> {
    let row: Option<EventRow> = sqlx::query_as(
        "SELECT e.pair_id, e.host, p.main_host, p.main_install_id, p.backup_install_id,
                p.main_db, p.backup_db, e.timeline_from
           FROM fleet_pair_events e JOIN fleet_pairs p ON p.id = e.pair_id
          WHERE e.id = $1 AND e.how = 'running'",
    )
    .bind(event_id)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(());
    };
    let is_main = row.host.eq_ignore_ascii_case(&row.main_host);
    let (install, own, other) = if is_main {
        (row.main_install_id, &row.main_db, &row.backup_db)
    } else {
        (row.backup_install_id, &row.backup_db, &row.main_db)
    };
    let own = parse_database(own.as_ref());
    let other = parse_database(other.as_ref());

    let from = row.timeline_from.and_then(|t| u32::try_from(t).ok());
    let outcome = match (install, own, other, from) {
        (None, ..) => Ok(Outcome {
            how: "failed".to_owned(),
            detail: format!(
                "host {} has no fleet install in this pair — a person rejoins its database",
                row.host
            ),
            ..Outcome::default()
        }),
        (_, None, ..) | (_, _, None, _) => Ok(Outcome {
            how: "failed".to_owned(),
            detail: "the pair's databases are not set — a person rejoins it".to_owned(),
            ..Outcome::default()
        }),
        (.., None) => Ok(Outcome {
            how: "failed".to_owned(),
            detail: "the event names no timeline to rejoin from — a person rejoins it".to_owned(),
            ..Outcome::default()
        }),
        (Some(install), Some(own), Some(other), Some(from)) => {
            run(pool, install, &own.url, &other.url, from).await
        }
    };
    match outcome {
        Ok(outcome) if resumed && outcome.how == "none" => {
            let unheard = Outcome {
                how: "failed".to_owned(),
                detail: "the rejoin finished while this server was not there to hear how; \
                         the database is a standby now and what it dropped is not known — \
                         a person checks"
                    .to_owned(),
                ..Outcome::default()
            };
            finish(pool, event_id, &unheard).await
        }
        Ok(outcome) => finish(pool, event_id, &outcome).await,
        Err(NotRun(why)) => {
            tracing::warn!(pair = %row.pair_id, host = %row.host,
                           "fleet pair rejoin: the agent did not run it, retrying later: {why}");
            pause(row.pair_id, &row.host);
            // A picked-up event stays: its first run may still be going on at the agent,
            // and only this event would remember it.
            if !resumed {
                sqlx::query("DELETE FROM fleet_pair_events WHERE id = $1 AND how = 'running'")
                    .bind(event_id)
                    .execute(pool)
                    .await?;
            }
            Ok(())
        }
    }
}

/// Has the install's agent run the rejoin and reads the outcome.
async fn run(
    pool: &PgPool,
    install: Uuid,
    local: &str,
    peer: &str,
    from: u32,
) -> Result<Outcome, NotRun> {
    let target = resolve(pool, install)
        .await
        .map_err(|e| NotRun(format!("{e:?}")))?;
    let mut client = connect_to(&target.agent_address, target.agent_owner_token.as_deref())
        .await
        .ok_or_else(|| NotRun("the agent cannot be reached".to_owned()))?;
    let command = pb::ExecCommand {
        envelope: None,
        package_name: target.package_name.clone(),
        // The install's own executable: `fleet-serve` under whatever name its OS gives it.
        path: String::new(),
        args: [
            "db-rejoin",
            "--local",
            local,
            "--peer",
            peer,
            "--from",
            &from.to_string(),
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        timeout_secs: EXEC_TIMEOUT_SECS,
        // The rejoin starts the database again as its last step; that must outlive it.
        descendants: pb::ExecDescendants::Keep as i32,
    };
    let mut stream = client
        .exec(command)
        .await
        .map_err(|status| NotRun(status.message().to_owned()))?
        .into_inner();
    tracing::warn!(install = %install, host = %target.agent_host_name,
                   "fleet pair rejoin: the agent is rejoining the old primary database");

    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let mut end = None;
    let limit = Duration::from_secs(u64::from(EXEC_TIMEOUT_SECS)) + Duration::from_mins(5);
    let read = async {
        while let Some(frame) = stream.message().await.transpose() {
            match frame {
                Ok(frame) => {
                    keep(&mut stdout, &frame.stdout);
                    keep(&mut stderr, &frame.stderr);
                    if frame.end.is_some() {
                        end = frame.end;
                    }
                }
                Err(status) => {
                    end = Some(pb::ExecEnd {
                        error: format!("the stream broke: {}", status.message()),
                        ..pb::ExecEnd::default()
                    });
                    break;
                }
            }
        }
    };
    if tokio::time::timeout(limit, read).await.is_err() {
        end = Some(pb::ExecEnd {
            error: "no end heard from the agent".to_owned(),
            ..pb::ExecEnd::default()
        });
    }
    let end = end.unwrap_or_default();
    Ok(outcome_of(
        &String::from_utf8_lossy(&stdout),
        &String::from_utf8_lossy(&stderr),
        end.exit_code,
        &end.error,
    ))
}

fn keep(into: &mut Vec<u8>, chunk: &[u8]) {
    let room = OUTPUT_CAP.saturating_sub(into.len());
    into.extend_from_slice(&chunk[..chunk.len().min(room)]);
}

async fn finish(pool: &PgPool, event_id: i64, outcome: &Outcome) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE fleet_pair_events
            SET how = $2, diverged_lsn = $3, old_end_lsn = $4, discarded_bytes = $5,
                detail = $6, finished_at = now()
          WHERE id = $1",
    )
    .bind(event_id)
    .bind(if outcome.how.is_empty() {
        "failed"
    } else {
        outcome.how.as_str()
    })
    .bind(&outcome.diverged_lsn)
    .bind(&outcome.old_end_lsn)
    .bind(
        outcome
            .discarded_bytes
            .map(|b| i64::try_from(b).unwrap_or(i64::MAX)),
    )
    .bind(&outcome.detail)
    .execute(pool)
    .await?;
    tracing::warn!(event_id, how = %outcome.how, discarded_bytes = ?outcome.discarded_bytes,
                   "fleet pair rejoin finished");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outcome_is_the_last_json_line_the_command_printed() {
        let stdout = "INFO starting\n{\"how\":\"rewind\",\"timeline\":1,\"discarded_bytes\":256}\n";
        let outcome = outcome_of(stdout, "", Some(0), "");
        assert_eq!(outcome.how, "rewind");
        assert_eq!(outcome.discarded_bytes, Some(256));
    }

    #[test]
    fn a_command_that_printed_no_outcome_is_a_failure_with_what_it_said() {
        let outcome = outcome_of("", "boom: no such file", Some(2), "");
        assert_eq!(outcome.how, "failed");
        assert!(outcome.detail.contains("boom"), "{}", outcome.detail);
        let killed = outcome_of("", "", None, "no end within 7200s");
        assert_eq!(killed.detail, "no end within 7200s");
    }

    #[test]
    fn a_paused_host_is_left_alone_until_the_pause_ends() {
        let pair = Uuid::new_v4();
        assert!(!paused(pair, "Host-A"));
        pause(pair, "Host-A");
        assert!(paused(pair, "host-a"), "host names compare without case");
        assert!(!paused(Uuid::new_v4(), "host-a"));
    }
}

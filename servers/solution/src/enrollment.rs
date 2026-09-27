//! Telling an approved agent which server it belongs to (ADR-047 Amendment 2).
//!
//! Approval enrolls the host with this server. The agent keeps the enrollment and refuses
//! another server unless a person asked to take the host over, so two servers never command
//! one host without someone having chosen that. The same call says whether the agent runs on
//! this server's own machine: that one serves time to the rest (ADR-080).
//!
//! Hosts approved before enrollment existed, or unreachable at approval, are enrolled by
//! [`enroll_pending`] on the next round.

use futures_util::StreamExt as _;
use probe_proto::agent as pb;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::entities::settings::server_identity;
use crate::entities::sw_operations::connect_to;

/// Agents enrolled at once.
const PARALLEL: usize = 16;

/// What an enrollment came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Now this server's. `same_host` = the agent runs on this server's machine; `token` =
    /// the owner token it handed over, `None` when this server already held one.
    Enrolled {
        same_host: bool,
        token: Option<String>,
    },
    /// Another server holds the host.
    HeldBy {
        server_id: String,
        server_name: String,
    },
}

/// Where and who to enroll: agent `agent_id` at `address`, proving an earlier enrollment
/// with `token`.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    pub address: &'a str,
    pub agent_id: &'a str,
    pub token: Option<&'a str>,
}

/// Enrolls `target`; `None` when it cannot be reached, refuses to say, or another agent
/// answers at its address.
pub async fn enroll(
    target: Target<'_>,
    server_id: &str,
    server_name: &str,
    take_over: bool,
) -> Option<Outcome> {
    let Target {
        address,
        agent_id,
        token,
    } = target;
    let mut client = connect_to(address, token).await?;
    let reply = client
        .enroll(pb::EnrollRequest {
            envelope: None,
            server_id: server_id.to_owned(),
            server_name: server_name.to_owned(),
            take_over,
            agent_id: agent_id.to_owned(),
        })
        .await
        .map_err(|e| tracing::warn!(%address, error = %e, "agent did not take the enrollment"))
        .ok()?
        .into_inner();
    Some(if reply.enrolled {
        Outcome::Enrolled {
            same_host: reply.same_host,
            token: Some(reply.owner_token).filter(|t| !t.is_empty()),
        }
    } else {
        Outcome::HeldBy {
            server_id: reply.owner_server_id,
            server_name: reply.owner_server_name,
        }
    })
}

/// Writes an outcome onto the agent's ledger row and says whether anything changed.
///
/// # Errors
///
/// Database errors only.
pub async fn record(
    conn: &mut PgConnection,
    instance_id: Uuid,
    outcome: &Outcome,
) -> Result<bool, sqlx::Error> {
    let (enrolled, same_host, held_by, token) = match outcome {
        Outcome::Enrolled { same_host, token } => (true, *same_host, None, token.as_deref()),
        Outcome::HeldBy { server_name, .. } => (false, false, Some(server_name.as_str()), None),
    };
    // A host held elsewhere voids the token this server had.
    let changed = sqlx::query(
        "UPDATE sw_instances
            SET enrolled_at       = CASE WHEN $2 THEN COALESCE(enrolled_at, now()) END,
                solution_host     = $3,
                held_by_server    = $4,
                agent_owner_token = CASE WHEN $2 THEN COALESCE($5, agent_owner_token) END,
                updated_at        = now()
          WHERE id = $1
            AND (enrolled_at IS NOT NULL, solution_host, held_by_server, agent_owner_token)
                IS DISTINCT FROM ($2::boolean, $3::boolean, $4::varchar,
                                  CASE WHEN $2 THEN COALESCE($5, agent_owner_token) END)",
    )
    .bind(instance_id)
    .bind(enrolled)
    .bind(same_host)
    .bind(held_by)
    .bind(token)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    // The server runs on one machine: a newly found one (a replaced PC) takes the mark.
    if same_host {
        sqlx::query(
            "UPDATE sw_instances SET solution_host = false, updated_at = now()
              WHERE solution_host AND id <> $1",
        )
        .bind(instance_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(changed > 0)
}

/// Enrolls every approved agent not enrolled yet and returns how many took it.
///
/// # Errors
///
/// Database errors only; an agent that cannot be reached is tried again next round.
pub async fn enroll_pending(pool: &PgPool) -> Result<usize, sqlx::Error> {
    let (server_id, server_name) = server_identity(pool).await?;
    let pending: Vec<(Uuid, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, host_name, host_address, agent_id, agent_owner_token FROM sw_instances
          WHERE agent_id IS NOT NULL AND host_address IS NOT NULL AND enrolled_at IS NULL",
    )
    .fetch_all(pool)
    .await?;
    // At once, as the clock watch reads hosts: an unreachable host holds its slot for the
    // connect timeout, and one after another they would push the next round back.
    let (server_id, server_name) = (&server_id, &server_name);
    let outcomes: Vec<_> = futures_util::stream::iter(pending)
        .map(|(id, host, address, agent_id, token)| async move {
            let target = Target {
                address: &address,
                agent_id: &agent_id,
                token: token.as_deref(),
            };
            let outcome = enroll(target, server_id, server_name, false).await;
            (id, host, outcome)
        })
        .buffer_unordered(PARALLEL)
        .collect()
        .await;
    let mut enrolled = 0;
    for (id, host, outcome) in outcomes {
        let Some(outcome) = outcome else {
            continue;
        };
        let changed = record(&mut *pool.acquire().await?, id, &outcome).await?;
        match &outcome {
            Outcome::Enrolled { .. } => enrolled += 1,
            Outcome::HeldBy { server_name, .. } if changed => {
                tracing::warn!(%host, owner = %server_name, "host is enrolled with another server; approve it again with take-over to move it here");
            }
            Outcome::HeldBy { .. } => {}
        }
    }
    Ok(enrolled)
}

/// Lets the agent at `address` go with the owner `token`; best effort, as the ledger row is
/// already gone.
pub async fn leave(address: &str, server_id: &str, token: Option<&str>) {
    let Some(mut client) = connect_to(address, token).await else {
        return;
    };
    if let Err(e) = client
        .leave(pb::LeaveRequest {
            envelope: None,
            server_id: server_id.to_owned(),
        })
        .await
    {
        tracing::warn!(%address, error = %e, "agent did not take the release");
    }
}

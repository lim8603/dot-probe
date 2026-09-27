//! Only the server a host is enrolled with commands it (ADR-047 Amendment 2). Its id is no
//! proof: every scan shows it. The proof is the token the agent handed that server when it
//! enrolled.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::path::Path;
use std::sync::Arc;

use probe_agent_server::control::AgentControl;
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::supervise::{Registry, Supervisor};
use probe_agent_server::timesvc::{Backend, Role, Status, TimeError};
use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use tonic::{Code, Request};
use uuid::Uuid;

/// A time service that takes everything and is always synchronised to what it follows.
struct Service;

impl Backend for Service {
    fn apply(&self, _role: &Role) -> Result<(), TimeError> {
        Ok(())
    }
    fn resync(&self) -> Result<(), TimeError> {
        Ok(())
    }
    fn status(&self) -> Result<Status, TimeError> {
        Ok(Status {
            synced: true,
            source: "10.0.0.2".to_owned(),
            stratum: Some(3),
            offset_ms: None,
        })
    }
    fn settle_within(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

fn agent() -> AgentControl {
    let registry = Registry::from_entries(Vec::new(), Path::new("test")).unwrap();
    let data_dir = std::env::temp_dir().join(format!("probe-ownership-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    AgentControl::new(
        AgentIdentity::new(Uuid::new_v4(), "h".to_owned(), 0),
        Supervisor::new(registry, &data_dir),
    )
    .with_time_backend(Arc::new(Service) as Arc<dyn Backend>)
}

/// `request` with `headers` set.
fn with<T>(message: T, headers: &[(&'static str, &str)]) -> Request<T> {
    let mut request = Request::new(message);
    for (name, value) in headers {
        request.metadata_mut().insert(*name, value.parse().unwrap());
    }
    request
}

async fn enroll(agent: &AgentControl, server_id: &str, take_over: bool) -> pb::EnrollReply {
    agent
        .enroll(Request::new(pb::EnrollRequest {
            envelope: None,
            server_id: server_id.to_owned(),
            server_name: format!("server {server_id}"),
            take_over,
            agent_id: String::new(),
        }))
        .await
        .unwrap()
        .into_inner()
}

fn follow() -> pb::TimeRoleRequest {
    pb::TimeRoleRequest {
        envelope: None,
        serve: false,
        upstream: Vec::new(),
        server: "10.0.0.2".to_owned(),
    }
}

#[tokio::test]
async fn the_owners_public_id_does_not_pass_for_the_owner() {
    let agent = agent();
    assert!(enroll(&agent, "a", false).await.enrolled);

    let spoofed = agent
        .set_time_role(with(follow(), &[("probe-server-id", "a")]))
        .await;
    assert_eq!(
        spoofed.map(|_| ()).unwrap_err().code(),
        Code::PermissionDenied,
        "the id every scan shows is not the owner's proof"
    );
    let left = agent
        .leave(with(
            pb::LeaveRequest {
                envelope: None,
                server_id: "a".to_owned(),
            },
            &[("probe-server-id", "a")],
        ))
        .await
        .unwrap()
        .into_inner();
    assert!(!left.accepted, "nor lets the host go");
    assert!(
        !enroll(&agent, "a", false).await.enrolled,
        "nor enrols again under that id to be handed a new token"
    );
}

#[tokio::test]
async fn another_agent_at_the_address_refuses_the_enrollment() {
    let first = agent();
    let refused = first
        .enroll(Request::new(pb::EnrollRequest {
            envelope: None,
            server_id: "a".to_owned(),
            server_name: "server a".to_owned(),
            take_over: false,
            agent_id: Uuid::new_v4().to_string(),
        }))
        .await
        .map(|_| ())
        .unwrap_err();
    assert_eq!(refused.code(), Code::FailedPrecondition, "{refused:?}");
    assert!(
        enroll(&first, "b", false).await.enrolled,
        "the refusal enrolled nobody"
    );

    let fresh = agent();
    let me = fresh.identity().agent_id.to_string().to_uppercase();
    let expected = fresh
        .enroll(Request::new(pb::EnrollRequest {
            envelope: None,
            server_id: "b".to_owned(),
            server_name: "server b".to_owned(),
            take_over: false,
            agent_id: me,
        }))
        .await
        .unwrap()
        .into_inner();
    assert!(expected.enrolled, "its own id, in any case, passes");
}

#[tokio::test]
async fn the_owner_commands_with_the_token_it_was_handed() {
    let agent = agent();
    let token = enroll(&agent, "a", false).await.owner_token;
    assert!(!token.is_empty(), "enrolment hands the owner its token");

    let reply = agent
        .set_time_role(with(follow(), &[("probe-owner-token", &token)]))
        .await
        .unwrap()
        .into_inner();
    assert!(reply.ok, "{reply:?}");

    // Enrolling again with it keeps it; no new token is handed out.
    let again = agent
        .enroll(with(
            pb::EnrollRequest {
                envelope: None,
                server_id: "a".to_owned(),
                server_name: "server a".to_owned(),
                take_over: false,
                agent_id: String::new(),
            },
            &[("probe-owner-token", &token)],
        ))
        .await
        .unwrap()
        .into_inner();
    assert!(again.enrolled && again.owner_token.is_empty(), "{again:?}");

    // A take-over (a person chose it) hands the new server a new token; the old one is void.
    let handed_to_b = enroll(&agent, "b", true).await.owner_token;
    assert!(!handed_to_b.is_empty() && handed_to_b != token);
    let stale = agent
        .set_time_role(with(follow(), &[("probe-owner-token", &token)]))
        .await;
    assert_eq!(
        stale.map(|_| ()).unwrap_err().code(),
        Code::PermissionDenied
    );

    let left = agent
        .leave(with(
            pb::LeaveRequest {
                envelope: None,
                server_id: "b".to_owned(),
            },
            &[("probe-owner-token", &handed_to_b)],
        ))
        .await
        .unwrap()
        .into_inner();
    assert!(left.accepted, "the owner lets go with its token");
}

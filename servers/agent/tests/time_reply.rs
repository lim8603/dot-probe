//! A time change succeeds only when the host's time service ends up synchronised to the
//! source it was pointed at: the tools answer 0 on failures, so their state is the judge.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::path::Path;
use std::sync::{Arc, Mutex};

use probe_agent_server::control::AgentControl;
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::supervise::{Registry, Supervisor};
use probe_agent_server::timesvc::{Backend, Role, Status, TimeError};
use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use tonic::Request;
use uuid::Uuid;

/// A time service that takes every change and reports what it is told to.
struct Service(Mutex<Status>);

impl Service {
    fn reporting(synced: bool, source: &str) -> Arc<Self> {
        Arc::new(Self(Mutex::new(Status {
            synced,
            source: source.to_owned(),
            stratum: Some(3),
            offset_ms: None,
        })))
    }
}

impl Backend for Service {
    fn apply(&self, _role: &Role) -> Result<(), TimeError> {
        Ok(())
    }
    fn resync(&self) -> Result<(), TimeError> {
        Ok(())
    }
    fn status(&self) -> Result<Status, TimeError> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn settle_within(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

fn agent(time: Arc<Service>) -> AgentControl {
    let registry = Registry::from_entries(Vec::new(), Path::new("test")).unwrap();
    let data_dir = std::env::temp_dir().join(format!("probe-time-reply-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    AgentControl::new(
        AgentIdentity::new(Uuid::new_v4(), "h".to_owned(), 0),
        Supervisor::new(registry, &data_dir),
    )
    .with_time_backend(time as Arc<dyn Backend>)
}

async fn follow(agent: &AgentControl, server: &str) -> pb::TimeReply {
    agent
        .set_time_role(Request::new(pb::TimeRoleRequest {
            envelope: None,
            serve: false,
            upstream: Vec::new(),
            server: server.to_owned(),
        }))
        .await
        .unwrap()
        .into_inner()
}

#[tokio::test]
async fn a_follower_that_is_not_synchronised_did_not_take_its_role() {
    let reply = follow(&agent(Service::reporting(false, "10.0.0.2")), "10.0.0.2").await;
    assert!(!reply.ok, "{reply:?}");
    assert!(
        reply.reason.contains("not synchronised"),
        "{}",
        reply.reason
    );
}

#[tokio::test]
async fn a_follower_synchronised_to_another_source_did_not_take_its_role() {
    let reply = follow(&agent(Service::reporting(true, "10.9.9.9")), "10.0.0.2").await;
    assert!(!reply.ok, "{reply:?}");
    assert!(reply.reason.contains("10.9.9.9"), "{}", reply.reason);
}

#[tokio::test]
async fn a_follower_synchronised_to_its_server_took_its_role() {
    // w32time names the peer with its mode flags.
    let reply = follow(&agent(Service::reporting(true, "10.0.0.2,0x8")), "10.0.0.2").await;
    assert!(reply.ok, "{reply:?}");
    let reply = follow(&agent(Service::reporting(true, "127.0.0.1")), "localhost").await;
    assert!(
        reply.ok,
        "a name reads as the addresses it resolves to: {reply:?}"
    );
}

#[tokio::test]
async fn a_resync_that_leaves_the_host_unsynchronised_failed() {
    let reply = agent(Service::reporting(false, "10.0.0.2"))
        .resync_time(Request::new(pb::ResyncTimeRequest { envelope: None }))
        .await
        .unwrap()
        .into_inner();
    assert!(!reply.ok, "{reply:?}");
}

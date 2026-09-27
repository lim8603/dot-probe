//! The database role the server sets is kept on disk before it is answered, so a
//! restarted agent still knows which databases to watch; a role that is not two
//! different `postgres://` URLs is refused, and an empty one ends it. See ADR-081 D9.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::path::Path;
use std::sync::Arc;

use probe_agent_server::control::AgentControl;
use probe_agent_server::dbwatch::RoleCell;
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::supervise::{Registry, Supervisor};
use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use tonic::Request;
use uuid::Uuid;

fn agent(data_dir: &Path) -> AgentControl {
    let registry = Registry::from_entries(Vec::new(), Path::new("test")).unwrap();
    AgentControl::new(
        AgentIdentity::new(Uuid::new_v4(), "h".to_owned(), 0),
        Supervisor::new(registry, data_dir),
    )
    .with_database_role(Arc::new(RoleCell::on_disk(data_dir)))
}

async fn set(agent: &AgentControl, local: &str, peer: &str) -> pb::DatabaseRoleReply {
    agent
        .set_database_role(Request::new(pb::DatabaseRoleRequest {
            envelope: None,
            local_url: local.to_owned(),
            peer_url: peer.to_owned(),
            control: Some(pb::DatabaseControl {
                data_dir: "/var/lib/postgresql/data".to_owned(),
                ..pb::DatabaseControl::default()
            }),
        }))
        .await
        .unwrap()
        .into_inner()
}

#[tokio::test]
async fn a_role_is_kept_across_a_restart_until_it_is_ended() {
    let data_dir = std::env::temp_dir().join(format!("probe-db-role-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();

    let reply = set(
        &agent(&data_dir),
        "postgres://a:5432/ledger",
        "postgres://b:5432/ledger",
    )
    .await;
    assert!(reply.ok, "{reply:?}");

    let restarted = RoleCell::on_disk(&data_dir).get().expect("kept on disk");
    assert_eq!(restarted.local_url, "postgres://a:5432/ledger");
    assert_eq!(restarted.peer_url, "postgres://b:5432/ledger");
    assert_eq!(restarted.control.data_dir, "/var/lib/postgresql/data");

    let refused = set(&agent(&data_dir), "mysql://a/ledger", "postgres://b/ledger").await;
    assert!(!refused.ok);
    assert!(refused.reason.contains("local_url"), "{}", refused.reason);
    assert!(
        RoleCell::on_disk(&data_dir).get().is_some(),
        "a refused role leaves the one in force"
    );

    assert!(set(&agent(&data_dir), "", "").await.ok);
    assert_eq!(RoleCell::on_disk(&data_dir).get(), None, "ended");
    std::fs::remove_dir_all(&data_dir).unwrap();
}

//! Only a Solution server's certificate enrolls or commands a host over mutual TLS. See
//! ADR-047.
//!
//! Every site service holds a certificate from the site's CA, and neither a take-over nor a
//! host waiting for approval asks for a token, so the CA signature alone would let a robot or
//! a fleet move a host to a server of its choosing, or install and run on it. A plaintext suite cannot see the certificate, which is why this one stands up the
//! control surface the way the agent binary does over TLS.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::path::Path;
use std::sync::Arc;

use probe_agent_server::control::AgentControl;
use probe_agent_server::enrollment::{Enrollment, Owner};
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::supervise::{Registry, Supervisor};
use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_client::AgentControlServiceClient;
use probe_proto::agent::agent_control_service_server::AgentControlServiceServer;
use probe_tls::issue::{Issued, LeafKind, new_ca, new_leaf, new_robot_leaf};
use tonic::transport::{
    Certificate, Channel, ClientTlsConfig, Endpoint, Identity, Server, ServerTlsConfig,
};
use uuid::Uuid;

struct Site {
    ca: Issued,
    port: u16,
    enrollment: Arc<Enrollment>,
}

async fn serve_agent() -> Site {
    let ca = new_ca("enroll-test", 30).expect("CA");
    let server = new_leaf(
        &ca.cert_pem,
        &ca.key_pem,
        LeafKind::Server,
        &["localhost".to_owned()],
        7,
    )
    .expect("server leaf");
    let tls = ServerTlsConfig::new()
        .identity(Identity::from_pem(&server.cert_pem, &server.key_pem))
        .client_ca_root(Certificate::from_pem(&ca.cert_pem));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let identity = AgentIdentity::new(Uuid::new_v4(), "enroll-host".to_owned(), port);
    let data_dir = std::env::temp_dir().join(format!("probe-enroll-tls-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("temp dir");
    let registry = Registry::from_entries(Vec::new(), Path::new("test")).expect("registry");
    let enrollment = Arc::new(Enrollment::in_memory());
    let surface = AgentControl::new(identity, Supervisor::new(registry, &data_dir))
        .with_enrollment(Arc::clone(&enrollment));
    tokio::spawn(async move {
        let _ = Server::builder()
            .tls_config(tls)
            .expect("server tls")
            .add_service(AgentControlServiceServer::new(surface))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    Site {
        ca,
        port,
        enrollment,
    }
}

async fn client(site: &Site, kind: LeafKind) -> AgentControlServiceClient<Channel> {
    let leaf = new_leaf(&site.ca.cert_pem, &site.ca.key_pem, kind, &[], 7).expect("client leaf");
    client_with(site, &leaf).await
}

async fn client_with(site: &Site, leaf: &Issued) -> AgentControlServiceClient<Channel> {
    let tls = ClientTlsConfig::new()
        .ca_certificate(Certificate::from_pem(&site.ca.cert_pem))
        .identity(Identity::from_pem(&leaf.cert_pem, &leaf.key_pem))
        .domain_name("localhost");
    let channel = Endpoint::from_shared(format!("https://127.0.0.1:{}", site.port))
        .expect("endpoint")
        .tls_config(tls)
        .expect("client tls")
        .connect()
        .await
        .expect("connect");
    AgentControlServiceClient::new(channel)
}

fn take_over(server_id: &str) -> pb::EnrollRequest {
    pb::EnrollRequest {
        envelope: None,
        server_id: server_id.to_owned(),
        server_name: format!("server {server_id}"),
        take_over: true,
        agent_id: String::new(),
    }
}

#[tokio::test]
async fn a_service_certificate_without_the_solution_role_cannot_take_a_host_over() {
    let site = serve_agent().await;
    let held = Owner {
        server_id: "a".to_owned(),
        server_name: "server a".to_owned(),
    };
    site.enrollment.enroll(held.clone(), false, None).unwrap();

    let refused = client(&site, LeafKind::Client)
        .await
        .enroll(take_over("b"))
        .await
        .expect_err("a robot's or a fleet's certificate enrolls nothing");
    assert_eq!(refused.code(), tonic::Code::PermissionDenied, "{refused}");
    assert_eq!(site.enrollment.owner(), Some(held));

    let reply = client(&site, LeafKind::SolutionClient)
        .await
        .enroll(take_over("b"))
        .await
        .expect("a Solution server may take it over")
        .into_inner();
    assert!(reply.enrolled);
    assert!(!reply.owner_token.is_empty());
    assert_eq!(
        site.enrollment.owner().map(|o| o.server_id),
        Some("b".to_owned())
    );
}

#[tokio::test]
async fn a_host_waiting_for_approval_takes_commands_only_from_a_solution_server() {
    let site = serve_agent().await;
    assert_eq!(site.enrollment.owner(), None);
    let robot = new_robot_leaf(
        &site.ca.cert_pem,
        &site.ca.key_pem,
        &Uuid::new_v4().to_string(),
        7,
    )
    .expect("robot leaf");
    let issue =
        |kind| new_leaf(&site.ca.cert_pem, &site.ca.key_pem, kind, &[], 7).expect("service leaf");
    let others = [
        ("a robot", robot),
        ("a certificate without a role", issue(LeafKind::Client)),
        ("a fleet", issue(LeafKind::FleetClient)),
        ("an agent", issue(LeafKind::AgentClient)),
        ("an order source", issue(LeafKind::OrderClient)),
    ];
    for (who, leaf) in &others {
        let refused = client_with(&site, leaf)
            .await
            .resync_time(pb::ResyncTimeRequest { envelope: None })
            .await
            .expect_err(who);
        assert_eq!(
            refused.code(),
            tonic::Code::PermissionDenied,
            "{who}: {refused}"
        );
    }

    let solution = client(&site, LeafKind::SolutionClient)
        .await
        .resync_time(pb::ResyncTimeRequest { envelope: None })
        .await;
    assert!(
        solution
            .as_ref()
            .err()
            .is_none_or(|e| e.code() != tonic::Code::PermissionDenied),
        "a Solution server passes the certificate check: {solution:?}"
    );
}

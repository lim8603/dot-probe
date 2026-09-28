//! Each host of a fleet pair told where its ledger database and the other host's are.
//! See ADR-081 D9.
//!
//! Fake agents on free ports record the roles they are sent, through a pair made and
//! set over the REST API.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@127.0.0.1:5432/probe_solution_test
//! cargo test -p probe-solution-server --test fleet_pair_databases
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::pin::Pin;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::{
    AgentControlService, AgentControlServiceServer,
};
use probe_solution_server::fleet_pair_databases;
use serde_json::{Value, json};
use sqlx::PgPool;
use tonic::{Request, Response, Status};
use uuid::Uuid;

mod common;
use common::{Opts, fixture, name, request, role_token, send};

type Progress<T> = Pin<Box<dyn tokio_stream::Stream<Item = Result<T, Status>> + Send>>;

/// An agent that only answers `SetDatabaseRole`: records each request and takes it,
/// or refuses with `refusal` when set.
#[derive(Clone, Default)]
struct FakeAgent {
    roles: Arc<Mutex<Vec<pb::DatabaseRoleRequest>>>,
    refusal: Arc<Mutex<Option<String>>>,
}

#[tonic::async_trait]
impl AgentControlService for FakeAgent {
    type StageStream = Progress<pb::TransferProgress>;
    type InstallStream = Progress<pb::InstallProgress>;
    type RollbackStream = Progress<pb::InstallProgress>;
    type ExecStream = Progress<pb::ExecOutput>;

    async fn set_database_role(
        &self,
        request: Request<pb::DatabaseRoleRequest>,
    ) -> Result<Response<pb::DatabaseRoleReply>, Status> {
        self.roles.lock().unwrap().push(request.into_inner());
        let refusal = self.refusal.lock().unwrap().clone();
        Ok(Response::new(pb::DatabaseRoleReply {
            envelope: None,
            ok: refusal.is_none(),
            reason: refusal.unwrap_or_default(),
        }))
    }

    async fn get_status(
        &self,
        _: Request<pb::GetStatusRequest>,
    ) -> Result<Response<pb::AgentStatus>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn get_host_info(
        &self,
        _: Request<pb::GetHostInfoRequest>,
    ) -> Result<Response<pb::HostInfo>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn stage(
        &self,
        _: Request<pb::StageCommand>,
    ) -> Result<Response<Self::StageStream>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn install(
        &self,
        _: Request<pb::InstallCommand>,
    ) -> Result<Response<Self::InstallStream>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn control(
        &self,
        _: Request<pb::ControlCommand>,
    ) -> Result<Response<pb::ControlAck>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn rollback(
        &self,
        _: Request<pb::RollbackCommand>,
    ) -> Result<Response<Self::RollbackStream>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn exec(
        &self,
        _: Request<pb::ExecCommand>,
    ) -> Result<Response<Self::ExecStream>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn configure(
        &self,
        _: Request<pb::ConfigureCommand>,
    ) -> Result<Response<pb::ControlAck>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn read_clock(
        &self,
        _: Request<pb::ReadClockRequest>,
    ) -> Result<Response<pb::ClockReading>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn enroll(
        &self,
        _: Request<pb::EnrollRequest>,
    ) -> Result<Response<pb::EnrollReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn leave(
        &self,
        _: Request<pb::LeaveRequest>,
    ) -> Result<Response<pb::ControlAck>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn set_time_role(
        &self,
        _: Request<pb::TimeRoleRequest>,
    ) -> Result<Response<pb::TimeReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn resync_time(
        &self,
        _: Request<pb::ResyncTimeRequest>,
    ) -> Result<Response<pb::TimeReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn get_time_status(
        &self,
        _: Request<pb::GetTimeStatusRequest>,
    ) -> Result<Response<pb::TimeReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
}

struct Agent {
    address: String,
    fake: FakeAgent,
}

impl Agent {
    fn sent(&self) -> usize {
        self.fake.roles.lock().unwrap().len()
    }
    fn last(&self) -> pb::DatabaseRoleRequest {
        self.fake
            .roles
            .lock()
            .unwrap()
            .last()
            .cloned()
            .expect("a role was sent")
    }
    fn refuse(&self, reason: Option<&str>) {
        *self.fake.refusal.lock().unwrap() = reason.map(str::to_owned);
    }
}

async fn spawn_agent() -> Agent {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let fake = FakeAgent::default();
    let service = AgentControlServiceServer::new(fake.clone());
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(service)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    Agent {
        address: format!("127.0.0.1:{port}"),
        fake,
    }
}

/// A kept agent row for `host`, as approval leaves it.
async fn keep_agent(pool: &PgPool, host: &str, address: &str) {
    let package: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("probe-agent"))
    .fetch_one(pool)
    .await
    .unwrap();
    let release: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.0.0') RETURNING id",
    )
    .bind(package)
    .fetch_one(pool)
    .await
    .unwrap();
    let artifact: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null') RETURNING id",
    )
    .bind(release)
    .bind(Uuid::new_v4().simple().to_string())
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id, host_address)
         VALUES ($1, $2, 'Server', $3, $4)",
    )
    .bind(artifact)
    .bind(host)
    .bind(Uuid::new_v4().to_string())
    .bind(address)
    .execute(pool)
    .await
    .unwrap();
}

async fn new_pair(app: &axum::Router, main_host: &str, backup_host: &str) -> String {
    let (status, pair) = send(
        app,
        "POST",
        "/api/v1/fleet-pairs",
        Some(json!({ "name": name("pair"), "main_host": main_host, "backup_host": backup_host })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{pair}");
    pair["id"].as_str().unwrap().to_owned()
}

const MAIN_URL: &str = "postgres://probe:secret-a@db-a:5432/fleet";
const BACKUP_URL: &str = "postgresql://probe:secret-b@db-b:5432/fleet";

fn both(control_b: &Value) -> Value {
    json!({
        "main": { "url": MAIN_URL, "control": { "data_dir": "/data/a", "stop": ["docker", "stop", "db-a"] } },
        "backup": { "url": BACKUP_URL, "control": control_b },
    })
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn each_host_is_sent_its_own_database_as_local_and_the_other_as_peer() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let (main_host, backup_host) = (name("db-host-a"), name("db-host-b"));
    let (a, b) = (spawn_agent().await, spawn_agent().await);
    keep_agent(&fx.pool, &main_host, &a.address).await;
    keep_agent(&fx.pool, &backup_host, &b.address).await;
    // A fleet may name its host in another case than the agent does.
    let id = new_pair(&fx.app, &main_host.to_uppercase(), &backup_host).await;
    let uri = format!("/api/v1/fleet-pairs/{id}/databases");

    let (status, pair) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(both(&json!({ "data_dir": "/data/b" }))),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{pair}");

    let ra = a.last();
    assert_eq!(
        (ra.local_url.as_str(), ra.peer_url.as_str()),
        (MAIN_URL, BACKUP_URL)
    );
    let control_a = ra.control.expect("host A's control");
    assert_eq!(control_a.data_dir, "/data/a");
    assert_eq!(control_a.stop, ["docker", "stop", "db-a"]);
    let rb = b.last();
    assert_eq!(
        (rb.local_url.as_str(), rb.peer_url.as_str()),
        (BACKUP_URL, MAIN_URL)
    );
    assert_eq!(rb.control.expect("host B's control").data_dir, "/data/b");

    // Reads mask the password and say each role is held.
    let (status, read) = send(&fx.app, "GET", &format!("/api/v1/fleet-pairs/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!read.to_string().contains("secret"), "{read}");
    assert_eq!(
        read["main_db"]["database"]["url"],
        "postgres://probe:***@db-a:5432/fleet"
    );
    assert_eq!(read["main_db"]["taken"], true, "{read}");
    assert_eq!(read["backup_db"]["taken"], true, "{read}");
    assert!(read["main_db"]["error"].is_null(), "{read}");
    let (_, list) = send(&fx.app, "GET", "/api/v1/fleet-pairs", None).await;
    assert!(!list.to_string().contains("secret"), "the list masks too");

    // A role already taken is not sent again.
    let sent = (a.sent(), b.sent());
    fleet_pair_databases::push_all(&fx.pool).await.unwrap();
    assert_eq!((a.sent(), b.sent()), sent, "nothing changed, nothing sent");

    // A read sent back keeps the stored password.
    let (status, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(
            json!({ "main": read["main_db"]["database"], "backup": read["backup_db"]["database"] }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let stored: Value = sqlx::query_scalar("SELECT main_db FROM fleet_pairs WHERE id = $1::uuid")
        .bind(&id)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(stored["url"], MAIN_URL);
    assert_eq!((a.sent(), b.sent()), sent, "the same role, not sent again");

    // A refusal stays on the pair and the role is sent again until it is taken.
    b.refuse(Some("cannot keep the role on disk"));
    let (_, refused) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(both(&json!({ "data_dir": "/data/b2" }))),
    )
    .await;
    assert_eq!(
        refused["backup_db"]["error"],
        "cannot keep the role on disk"
    );
    assert_eq!(refused["backup_db"]["taken"], false);
    assert_eq!(refused["main_db"]["taken"], true, "A's role did not change");
    b.refuse(None);
    fleet_pair_databases::push_all(&fx.pool).await.unwrap();
    assert_eq!(b.last().control.unwrap().data_dir, "/data/b2");
    let (_, retried) = send(&fx.app, "GET", &format!("/api/v1/fleet-pairs/{id}"), None).await;
    assert!(retried["backup_db"]["error"].is_null(), "{retried}");
    assert_eq!(retried["backup_db"]["taken"], true);

    // One host alone: nothing sent, the reason on both.
    let before = (a.sent(), b.sent());
    let (_, half) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "main": { "url": MAIN_URL } })),
    )
    .await;
    assert_eq!(
        (a.sent(), b.sent()),
        before,
        "no role without the other database"
    );
    assert_eq!(
        half["main_db"]["error"],
        "the other host's database is not set"
    );
    assert_eq!(
        half["backup_db"]["error"],
        "this host's database is not set"
    );

    // Neither: the agents that held a role are told to stop watching.
    let (_, cleared) = send(&fx.app, "PUT", &uri, Some(json!({}))).await;
    assert!(a.last().local_url.is_empty() && b.last().local_url.is_empty());
    assert!(cleared["main_db"]["error"].is_null(), "{cleared}");
    let taken: Option<Value> =
        sqlx::query_scalar("SELECT main_db_taken FROM fleet_pairs WHERE id = $1::uuid")
            .bind(&id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!(taken, None);
}

#[tokio::test]
async fn a_host_without_a_kept_agent_is_named_in_the_error() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (main_host, backup_host) = (name("lone-host-a"), name("lone-host-b"));
    let a = spawn_agent().await;
    keep_agent(&fx.pool, &main_host, &a.address).await;
    let id = new_pair(&fx.app, &main_host, &backup_host).await;
    let (status, pair) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/fleet-pairs/{id}/databases"),
        Some(both(&json!({}))),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pair["main_db"]["taken"], true);
    assert!(
        pair["backup_db"]["error"]
            .as_str()
            .unwrap()
            .contains(backup_host.as_str()),
        "{pair}"
    );
}

#[tokio::test]
async fn only_postgres_urls_and_administrators_may_set_the_databases() {
    let Some(fx) = fixture().await else {
        return;
    };
    let id = new_pair(&fx.app, &name("gate-a"), &name("gate-b")).await;
    let uri = format!("/api/v1/fleet-pairs/{id}/databases");

    let (status, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(
            json!({ "main": { "url": "host=db-a dbname=fleet" }, "backup": { "url": BACKUP_URL } }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/fleet-pairs/{}/databases", Uuid::new_v4()),
        Some(both(&json!({}))),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let manager = role_token(&fx, "pair-db-manager", "Manager").await;
    let reply = request(
        &fx.app,
        "PUT",
        &uri,
        Some(both(&json!({}))),
        Opts {
            token: Some(&manager),
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let stored: Option<Value> =
        sqlx::query_scalar("SELECT main_db FROM fleet_pairs WHERE id = $1::uuid")
            .bind(&id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!(stored, None, "a refused request stores nothing");
}

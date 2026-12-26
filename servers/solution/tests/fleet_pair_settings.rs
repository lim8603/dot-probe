//! The settings of a redundant pair, from the save to the command each host's agent is sent.
//!
//! What the agent does with them, down to the program's environment, is its own suite's
//! (`install_phase`); what a fleet does on them is the fleet's.
//!
//! Skips without `TEST_DATABASE_URL` (the same gate as `crud.rs`).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use probe_proto::agent as agent_pb;
use probe_proto::agent::agent_control_service_server::{
    AgentControlService, AgentControlServiceServer,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tonic::{Request, Response, Status};
use uuid::Uuid;

mod common;
use common::{Fixture, fixture, name, send};

type Progress<T> = Pin<Box<dyn tokio_stream::Stream<Item = Result<T, Status>> + Send>>;

/// An agent that carries out every install, or fails it, and records its command.
#[derive(Clone, Default)]
struct FakeAgent {
    installs: Arc<Mutex<Vec<agent_pb::InstallCommand>>>,
    fails: Arc<Mutex<bool>>,
}

#[tonic::async_trait]
impl AgentControlService for FakeAgent {
    type StageStream = Progress<agent_pb::TransferProgress>;
    type InstallStream = Progress<agent_pb::InstallProgress>;
    type RollbackStream = Progress<agent_pb::InstallProgress>;
    type ExecStream = Progress<agent_pb::ExecOutput>;

    async fn stage(
        &self,
        _: Request<agent_pb::StageCommand>,
    ) -> Result<Response<Self::StageStream>, Status> {
        Ok(Response::new(Box::pin(tokio_stream::iter(Vec::new()))))
    }
    async fn install(
        &self,
        request: Request<agent_pb::InstallCommand>,
    ) -> Result<Response<Self::InstallStream>, Status> {
        self.installs.lock().unwrap().push(request.into_inner());
        let state = if *self.fails.lock().unwrap() {
            agent_pb::InstallState::InstallFailed
        } else {
            agent_pb::InstallState::InstallCompleted
        };
        let frames = vec![Ok(agent_pb::InstallProgress {
            state: state as i32,
            ..Default::default()
        })];
        Ok(Response::new(Box::pin(tokio_stream::iter(frames))))
    }
    async fn exec(
        &self,
        _: Request<agent_pb::ExecCommand>,
    ) -> Result<Response<Self::ExecStream>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn get_status(
        &self,
        _: Request<agent_pb::GetStatusRequest>,
    ) -> Result<Response<agent_pb::AgentStatus>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn get_host_info(
        &self,
        _: Request<agent_pb::GetHostInfoRequest>,
    ) -> Result<Response<agent_pb::HostInfo>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn control(
        &self,
        _: Request<agent_pb::ControlCommand>,
    ) -> Result<Response<agent_pb::ControlAck>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn rollback(
        &self,
        _: Request<agent_pb::RollbackCommand>,
    ) -> Result<Response<Self::RollbackStream>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn configure(
        &self,
        _: Request<agent_pb::ConfigureCommand>,
    ) -> Result<Response<agent_pb::ControlAck>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn read_clock(
        &self,
        _: Request<agent_pb::ReadClockRequest>,
    ) -> Result<Response<agent_pb::ClockReading>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn enroll(
        &self,
        _: Request<agent_pb::EnrollRequest>,
    ) -> Result<Response<agent_pb::EnrollReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn leave(
        &self,
        _: Request<agent_pb::LeaveRequest>,
    ) -> Result<Response<agent_pb::ControlAck>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn set_time_role(
        &self,
        _: Request<agent_pb::TimeRoleRequest>,
    ) -> Result<Response<agent_pb::TimeReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn resync_time(
        &self,
        _: Request<agent_pb::ResyncTimeRequest>,
    ) -> Result<Response<agent_pb::TimeReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn get_time_status(
        &self,
        _: Request<agent_pb::GetTimeStatusRequest>,
    ) -> Result<Response<agent_pb::TimeReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
}

/// The fake agent on a free port, and its address.
async fn spawn_agent() -> (FakeAgent, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let fake = FakeAgent::default();
    let service = AgentControlServiceServer::new(fake.clone());
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(service)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    (fake, address)
}

/// Two fleet installs of one family, each on a host of its own whose agent is the fake one,
/// and the pair they make.
struct Paired {
    fx: Fixture,
    agent: FakeAgent,
    package: Uuid,
    main: Uuid,
    backup: Uuid,
    pair: Uuid,
}

async fn build(pool: &PgPool, package: Uuid, version: &str) -> Uuid {
    let release: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, $2) RETURNING id",
    )
    .bind(package)
    .bind(version)
    .fetch_one(pool)
    .await
    .expect("release");
    sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null') RETURNING id",
    )
    .bind(release)
    .bind(Uuid::new_v4().simple().to_string())
    .fetch_one(pool)
    .await
    .expect("build")
}

async fn family(pool: &PgPool, tag: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name(tag))
    .fetch_one(pool)
    .await
    .expect("package")
}

/// A host with its agent at `address`: the agent's install and the fleet's.
async fn fleet_on_a_host(pool: &PgPool, address: &str, agent: Uuid, fleet: Uuid) -> Uuid {
    let host = name("pair-host");
    let supervisor: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_id, state)
         VALUES ($1, $2, $3, $4, 'Running') RETURNING id",
    )
    .bind(agent)
    .bind(&host)
    .bind(address)
    .bind(name("agt"))
    .fetch_one(pool)
    .await
    .expect("agent install");
    sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_instance_id, state)
         VALUES ($1, $2, $3, $4, 'Running') RETURNING id",
    )
    .bind(fleet)
    .bind(&host)
    .bind(address)
    .bind(supervisor)
    .fetch_one(pool)
    .await
    .expect("fleet install")
}

async fn paired() -> Option<Paired> {
    let fx = fixture().await?;
    let (agent, address) = spawn_agent().await;
    let agents = family(&fx.pool, "agent").await;
    let agents = build(&fx.pool, agents, "1.0.0").await;
    let package = family(&fx.pool, "fleet").await;
    let v1 = build(&fx.pool, package, "1.0.0").await;
    build(&fx.pool, package, "2.0.0").await;
    let main = fleet_on_a_host(&fx.pool, &address, agents, v1).await;
    let backup = fleet_on_a_host(&fx.pool, &address, agents, v1).await;
    let pair = sqlx::query_scalar(
        "INSERT INTO fleet_pairs (name, main_host, backup_host, main_install_id, backup_install_id)
         SELECT $1, m.host_name, b.host_name, m.id, b.id
           FROM sw_instances m, sw_instances b WHERE m.id = $2 AND b.id = $3
         RETURNING id",
    )
    .bind(name("pair"))
    .bind(main)
    .bind(backup)
    .fetch_one(&fx.pool)
    .await
    .expect("pair");
    Some(Paired {
        fx,
        agent,
        package,
        main,
        backup,
        pair,
    })
}

impl Paired {
    async fn save(&self, body: Value) -> (StatusCode, Value) {
        let uri = format!("/api/v1/fleet-pairs/{}/settings", self.pair);
        send(&self.fx.app, "PUT", &uri, Some(body)).await
    }

    async fn read(&self) -> Value {
        let uri = format!("/api/v1/fleet-pairs/{}", self.pair);
        let (status, body) = send(&self.fx.app, "GET", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    /// Installs v2 of `package` on the host of `install`, and returns the command its agent
    /// was sent.
    async fn install(&self, install: Uuid, package: Uuid) -> agent_pb::InstallCommand {
        let (status, body) = send(
            &self.fx.app,
            "POST",
            &format!("/api/v1/sw-instances/{install}/install"),
            Some(json!({ "package_id": package, "version": "2.0.0" })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        self.agent
            .installs
            .lock()
            .unwrap()
            .pop()
            .expect("an install")
    }
}

fn overrides(of: &[(&str, &str)]) -> HashMap<String, String> {
    of.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// What is saved once goes to both fleets with their installs, the same to each, and the
/// pair says which of the two still awaits it.
#[tokio::test]
async fn saved_settings_go_to_both_fleets_with_their_installs() {
    let Some(pair) = paired().await else {
        return;
    };
    let before = pair.read().await;
    assert_eq!(before["settings"], Value::Null, "never saved");
    assert_eq!(before["main_awaits_install"], false);
    let command = pair.install(pair.main, pair.package).await;
    assert!(command.instance_overrides.is_empty(), "nothing was saved");
    assert!(command.instance_config.is_empty());

    let settings = json!({ "ha": "builtin", "ha_db": "shared", "lease_ttl_secs": 15 });
    let (status, saved) = pair.save(settings.clone()).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["settings"], settings);
    assert_eq!(saved["main_sent"], Value::Null);
    assert_eq!(saved["min_lease_ttl_secs"], 5);
    assert_eq!(
        (
            &saved["main_awaits_install"],
            &saved["backup_awaits_install"]
        ),
        (&json!(true), &json!(true))
    );

    let expected = overrides(&[
        ("FLEET_HA", "builtin"),
        ("FLEET_HA_DB", "shared"),
        ("FLEET_LEASE_TTL_SECS", "15"),
    ]);
    let command = pair.install(pair.main, pair.package).await;
    assert_eq!(command.instance_overrides, expected);
    assert!(
        command.instance_config.is_empty(),
        "the host keeps its other values"
    );
    let half = pair.read().await;
    assert_eq!(half["main_sent"], settings);
    assert_eq!(
        (&half["main_awaits_install"], &half["backup_awaits_install"]),
        (&json!(false), &json!(true)),
        "one host has it, the other does not"
    );
    let command = pair.install(pair.backup, pair.package).await;
    assert_eq!(command.instance_overrides, expected, "the same to both");
    assert_eq!(pair.read().await["backup_awaits_install"], false);

    // Off is a value like any other: left out, the host would keep the pair's.
    let off = json!({ "ha": "off", "ha_db": "shared", "lease_ttl_secs": 15 });
    let (status, body) = pair.save(off).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let command = pair.install(pair.main, pair.package).await;
    assert_eq!(command.instance_overrides["FLEET_HA"], "off");

    let history: Vec<(Value,)> = sqlx::query_as(
        "SELECT detail FROM audit_log WHERE target_id = $1 AND action = 'fleet_pair.settings'
          ORDER BY id",
    )
    .bind(pair.pair)
    .fetch_all(&pair.fx.pool)
    .await
    .unwrap();
    assert_eq!(history.len(), 2, "each save leaves a trail");
    assert_eq!(history[0].0["before"], Value::Null);
    assert_eq!(history[1].0["before"], settings);
}

/// Only an install of the fleet itself carries them: other software on the same host does
/// not, whichever install of the host it was asked through.
#[tokio::test]
async fn only_the_fleets_own_install_carries_the_settings() {
    let Some(pair) = paired().await else {
        return;
    };
    let body = json!({ "ha": "builtin", "ha_db": "shared", "lease_ttl_secs": 10 });
    assert_eq!(pair.save(body).await.0, StatusCode::OK);
    let other = family(&pair.fx.pool, "other").await;
    build(&pair.fx.pool, other, "2.0.0").await;
    let command = pair.install(pair.main, other).await;
    assert!(command.instance_overrides.is_empty(), "not the fleet");
    assert_eq!(pair.read().await["main_awaits_install"], true);

    let host: Uuid = sqlx::query_scalar("SELECT agent_instance_id FROM sw_instances WHERE id = $1")
        .bind(pair.main)
        .fetch_one(&pair.fx.pool)
        .await
        .unwrap();
    let command = pair.install(host, pair.package).await;
    assert_eq!(command.instance_overrides["FLEET_HA"], "builtin");
    assert_eq!(pair.read().await["main_awaits_install"], false);
}

/// An install that failed took nothing with it.
#[tokio::test]
async fn a_failed_install_leaves_the_host_awaiting_the_settings() {
    let Some(pair) = paired().await else {
        return;
    };
    let body = json!({ "ha": "builtin", "ha_db": "shared", "lease_ttl_secs": 10 });
    assert_eq!(pair.save(body).await.0, StatusCode::OK);
    *pair.agent.fails.lock().unwrap() = true;
    let uri = format!("/api/v1/sw-instances/{}/install", pair.main);
    let body = json!({ "package_id": pair.package, "version": "2.0.0" });
    let (status, body) = send(&pair.fx.app, "POST", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let read = pair.read().await;
    assert_eq!(read["main_sent"], Value::Null);
    assert_eq!(read["main_awaits_install"], true);
}

/// A fleet that was given a pair's settings and has left its pair is told with its next
/// install that it is a single fleet again, once.
#[tokio::test]
async fn a_fleet_that_left_its_pair_is_set_to_run_alone_again() {
    let Some(pair) = paired().await else {
        return;
    };
    let body = json!({ "ha": "builtin", "ha_db": "shared", "lease_ttl_secs": 10 });
    assert_eq!(pair.save(body).await.0, StatusCode::OK);
    pair.install(pair.main, pair.package).await;
    sqlx::query("DELETE FROM fleet_pairs WHERE id = $1")
        .bind(pair.pair)
        .execute(&pair.fx.pool)
        .await
        .unwrap();
    let command = pair.install(pair.main, pair.package).await;
    assert_eq!(
        command.instance_overrides,
        overrides(&[("FLEET_HA", "off")])
    );
    let command = pair.install(pair.main, pair.package).await;
    assert!(command.instance_overrides.is_empty());
    let command = pair.install(pair.backup, pair.package).await;
    assert!(
        command.instance_overrides.is_empty(),
        "it was never sent any"
    );
}

/// A save is judged by the rule a fleet boots by, and one that could reach no fleet is
/// refused.
#[tokio::test]
async fn settings_no_fleet_starts_on_are_not_saved() {
    let Some(pair) = paired().await else {
        return;
    };
    for refused in [
        json!({ "ha": "builtin", "ha_db": "shared", "lease_ttl_secs": 4 }),
        json!({ "ha": "off", "ha_db": "shared", "lease_ttl_secs": 4 }),
        json!({ "ha": "builtin", "ha_db": "shared", "lease_ttl_secs": 301 }),
    ] {
        let (status, body) = pair.save(refused.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{refused}: {body}"
        );
        assert_eq!(body["reason_code"], "fleet_pair.settings_refused", "{body}");
        assert_eq!(body["reason_params"]["min"], "5");
    }
    for unknown in [
        json!({ "ha": "on", "ha_db": "shared", "lease_ttl_secs": 10 }),
        json!({ "ha": "builtin", "ha_db": "two", "lease_ttl_secs": 10 }),
        json!({ "ha": "builtin", "lease_ttl_secs": 10 }),
    ] {
        let (status, body) = pair.save(unknown.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{unknown}: {body}"
        );
    }
    assert_eq!(pair.read().await["settings"], Value::Null);

    let (_, made) = send(
        &pair.fx.app,
        "POST",
        "/api/v1/fleet-pairs",
        Some(json!({ "name": name("by-hand"), "main_host": name("a"), "backup_host": name("b") })),
    )
    .await;
    let uri = format!(
        "/api/v1/fleet-pairs/{}/settings",
        made["id"].as_str().unwrap()
    );
    let body = json!({ "ha": "builtin", "ha_db": "shared", "lease_ttl_secs": 10 });
    let (status, body) = send(&pair.fx.app, "PUT", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["reason_code"], "fleet_pair.no_installs", "{body}");
}

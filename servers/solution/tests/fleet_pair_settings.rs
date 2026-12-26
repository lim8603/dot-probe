//! The settings of a redundant pair, from the save to the command each host's agent is sent,
//! and what is refused while the two hosts are not on the same ones.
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
use probe_proto::fleetsignal as witness_pb;
use probe_proto::fleetsignal::fleet_witness_service_client::FleetWitnessServiceClient;
use probe_proto::fleetsignal::fleet_witness_service_server::FleetWitnessServiceServer;
use probe_solution_server::fleet_witness::FleetWitness;
use serde_json::{Value, json};
use sqlx::PgPool;
use tonic::{Request, Response, Status};
use uuid::Uuid;

mod common;
use common::{Fixture, fixture, name, send};

type Progress<T> = Pin<Box<dyn tokio_stream::Stream<Item = Result<T, Status>> + Send>>;

/// The agent of one host, with one program: it carries out every install, or fails it, and
/// records its command.
#[derive(Clone)]
struct FakeAgent {
    agent_id: String,
    package: String,
    installs: Arc<Mutex<Vec<agent_pb::InstallCommand>>>,
    fails: Arc<Mutex<bool>>,
    /// What it says of its program; `None` = it does not answer for its status.
    program: Arc<Mutex<Option<agent_pb::ManagedSoftware>>>,
    /// An install waits while this is held.
    gate: Arc<tokio::sync::Mutex<()>>,
}

impl FakeAgent {
    fn sees(&self, state: agent_pb::SoftwareState) {
        self.busy(state, "");
    }

    fn busy(&self, state: agent_pb::SoftwareState, with: &str) {
        *self.program.lock().unwrap() = Some(agent_pb::ManagedSoftware {
            package_name: self.package.clone(),
            version: "1.0.0".to_owned(),
            state: state as i32,
            busy_with: with.to_owned(),
            ..Default::default()
        });
    }

    fn silent(&self) {
        *self.program.lock().unwrap() = None;
    }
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
        let _open = self.gate.lock().await;
        let state = if *self.fails.lock().unwrap() {
            agent_pb::InstallState::InstallFailed
        } else {
            self.sees(agent_pb::SoftwareState::SoftwareRunning);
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
        let program = self.program.lock().unwrap().clone();
        let program = program.ok_or_else(|| Status::unavailable("silent"))?;
        Ok(Response::new(agent_pb::AgentStatus {
            identity: Some(agent_pb::AgentAnnouncement {
                agent_id: self.agent_id.clone(),
                ..Default::default()
            }),
            managed: vec![program],
            ..Default::default()
        }))
    }
    async fn get_host_info(
        &self,
        _: Request<agent_pb::GetHostInfoRequest>,
    ) -> Result<Response<agent_pb::HostInfo>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn control(
        &self,
        request: Request<agent_pb::ControlCommand>,
    ) -> Result<Response<agent_pb::ControlAck>, Status> {
        self.sees(match request.into_inner().verb() {
            agent_pb::ControlVerb::ControlStop => agent_pb::SoftwareState::SoftwareStopped,
            _ => agent_pb::SoftwareState::SoftwareRunning,
        });
        Ok(Response::new(agent_pb::ControlAck {
            accepted: true,
            ..Default::default()
        }))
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

/// A fake agent whose program runs, on a free port, and its address.
async fn spawn_agent(package: &str) -> (FakeAgent, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let fake = FakeAgent {
        agent_id: name("agt"),
        package: package.to_owned(),
        installs: Arc::default(),
        fails: Arc::default(),
        program: Arc::default(),
        gate: Arc::default(),
    };
    fake.sees(agent_pb::SoftwareState::SoftwareRunning);
    let service = AgentControlServiceServer::new(fake.clone());
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(service)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    (fake, address)
}

/// A fleet install with the agent of its host.
struct Host {
    install: Uuid,
    agent: FakeAgent,
}

impl Host {
    fn stop(&self) {
        self.agent.sees(agent_pb::SoftwareState::SoftwareStopped);
    }
}

/// Two fleet installs of one family, each on a host of its own, and the pair they make.
struct Paired {
    fx: Fixture,
    package: Uuid,
    main: Host,
    backup: Host,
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

/// A host with an agent of its own: the agent's install and the fleet's.
async fn fleet_on_a_host(pool: &PgPool, agents: Uuid, package: Uuid, fleet: Uuid) -> Host {
    let package: String = sqlx::query_scalar("SELECT name FROM sw_packages WHERE id = $1")
        .bind(package)
        .fetch_one(pool)
        .await
        .expect("package");
    let (agent, address) = spawn_agent(&package).await;
    let host = name("pair-host");
    let supervisor: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_id, state)
         VALUES ($1, $2, $3, $4, 'Running') RETURNING id",
    )
    .bind(agents)
    .bind(&host)
    .bind(&address)
    .bind(&agent.agent_id)
    .fetch_one(pool)
    .await
    .expect("agent install");
    let install = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_instance_id, state)
         VALUES ($1, $2, $3, $4, 'Running') RETURNING id",
    )
    .bind(fleet)
    .bind(&host)
    .bind(&address)
    .bind(supervisor)
    .fetch_one(pool)
    .await
    .expect("fleet install");
    Host { install, agent }
}

async fn paired() -> Option<Paired> {
    let fx = fixture().await?;
    let agents = family(&fx.pool, "agent").await;
    let agents = build(&fx.pool, agents, "1.0.0").await;
    let package = family(&fx.pool, "fleet").await;
    let v1 = build(&fx.pool, package, "1.0.0").await;
    build(&fx.pool, package, "2.0.0").await;
    let main = fleet_on_a_host(&fx.pool, agents, package, v1).await;
    let backup = fleet_on_a_host(&fx.pool, agents, package, v1).await;
    let pair = sqlx::query_scalar(
        "INSERT INTO fleet_pairs (name, main_host, backup_host, main_install_id, backup_install_id)
         SELECT $1, m.host_name, b.host_name, m.id, b.id
           FROM sw_instances m, sw_instances b WHERE m.id = $2 AND b.id = $3
         RETURNING id",
    )
    .bind(name("pair"))
    .bind(main.install)
    .bind(backup.install)
    .fetch_one(&fx.pool)
    .await
    .expect("pair");
    Some(Paired {
        fx,
        package,
        main,
        backup,
        pair,
    })
}

fn settings(ha: &str, ha_db: &str, lease_ttl_secs: u32) -> Value {
    json!({ "ha": ha, "ha_db": ha_db, "lease_ttl_secs": lease_ttl_secs })
}

impl Paired {
    /// A pair both of whose fleets run on `settings`, given from the console.
    async fn on(settings: Value) -> Option<Self> {
        let pair = paired().await?;
        assert_eq!(pair.save(settings).await.0, StatusCode::OK);
        pair.backup.stop();
        pair.install(&pair.main, pair.package).await;
        pair.install(&pair.backup, pair.package).await;
        Some(pair)
    }

    async fn unpair(&self) {
        sqlx::query("DELETE FROM fleet_pairs WHERE id = $1")
            .bind(self.pair)
            .execute(&self.fx.pool)
            .await
            .unwrap();
    }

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

    /// Asks for v2 of `package` on the host of `install`.
    async fn ask(&self, install: Uuid, package: Uuid) -> (StatusCode, Value) {
        send(
            &self.fx.app,
            "POST",
            &format!("/api/v1/sw-instances/{install}/install"),
            Some(json!({ "package_id": package, "version": "2.0.0" })),
        )
        .await
    }

    /// Installs v2 of `package` on `host`, and returns the command its agent was sent.
    async fn install(&self, host: &Host, package: Uuid) -> agent_pb::InstallCommand {
        let (status, body) = self.ask(host.install, package).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let sent = host.agent.installs.lock().unwrap().pop();
        sent.expect("an install")
    }

    /// Installs the fleet on `host`, whose agent is then sent nothing: refused with `code`.
    async fn refuses(&self, host: &Host, code: &str) {
        let sent = host.agent.installs.lock().unwrap().len();
        let before = self.read().await;
        let (status, body) = self.ask(host.install, self.package).await;
        refused(status, &body, code);
        assert_eq!(host.agent.installs.lock().unwrap().len(), sent, "{code}");
        assert_eq!(self.read().await, before, "nothing is noted as sent");
    }

    async fn control(&self, host: &Host, verb: &str) -> (StatusCode, Value) {
        let uri = format!("/api/v1/sw-instances/{}/control", host.install);
        send(&self.fx.app, "POST", &uri, Some(json!({ "verb": verb }))).await
    }
}

fn refused(status: StatusCode, body: &Value, code: &str) {
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["reason_code"], code, "{body}");
}

const RUNNING: &str = "fleet_pair.other_running";
const UNKNOWN: &str = "fleet_pair.other_unknown";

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
    let command = pair.install(&pair.main, pair.package).await;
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

    let id = pair.pair.to_string();
    let expected = overrides(&[
        ("FLEET_HA", "builtin"),
        ("FLEET_HA_DB", "shared"),
        ("FLEET_LEASE_TTL_SECS", "15"),
        ("FLEET_PAIR_ID", &id),
    ]);
    pair.backup.stop();
    let command = pair.install(&pair.main, pair.package).await;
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
    let command = pair.install(&pair.backup, pair.package).await;
    assert_eq!(command.instance_overrides, expected, "the same to both");
    assert_eq!(pair.read().await["backup_awaits_install"], false);

    // Off is a value like any other: left out, the host would keep the pair's.
    let off = json!({ "ha": "off", "ha_db": "shared", "lease_ttl_secs": 15 });
    let (status, body) = pair.save(off).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    pair.backup.stop();
    let command = pair.install(&pair.main, pair.package).await;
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
    let command = pair.install(&pair.main, other).await;
    assert!(command.instance_overrides.is_empty(), "not the fleet");
    assert_eq!(pair.read().await["main_awaits_install"], true);

    let host: Uuid = sqlx::query_scalar("SELECT agent_instance_id FROM sw_instances WHERE id = $1")
        .bind(pair.main.install)
        .fetch_one(&pair.fx.pool)
        .await
        .unwrap();
    pair.backup.stop();
    let (status, body) = pair.ask(host, pair.package).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let command = pair.main.agent.installs.lock().unwrap().pop().unwrap();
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
    pair.backup.stop();
    *pair.main.agent.fails.lock().unwrap() = true;
    let (status, body) = pair.ask(pair.main.install, pair.package).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let read = pair.read().await;
    assert_eq!(read["main_sent"], Value::Null);
    assert_eq!(read["main_awaits_install"], true);
}

/// A fleet whose pair was given settings is told with the first install after it left the
/// pair that it is a single fleet again, once; also one its pair's settings never went to,
/// which may be set to wait for the other on its host.
#[tokio::test]
async fn a_fleet_that_left_its_pair_is_set_to_run_alone_again() {
    let Some(pair) = paired().await else {
        return;
    };
    let body = settings("builtin", "shared", 10);
    assert_eq!(pair.save(body).await.0, StatusCode::OK);
    pair.backup.stop();
    pair.install(&pair.main, pair.package).await;
    pair.unpair().await;
    for host in [&pair.main, &pair.backup] {
        let command = pair.install(host, pair.package).await;
        assert_eq!(
            command.instance_overrides,
            overrides(&[("FLEET_HA", "off"), ("FLEET_PAIR_ID", "")])
        );
        let command = pair.install(host, pair.package).await;
        assert!(command.instance_overrides.is_empty());
    }
}

/// While the other fleet is not known to be stopped, failover is turned neither on nor off,
/// nor is the pair's database laid out anew: neither fleet would wait for the other.
#[tokio::test]
async fn a_change_that_would_have_both_drive_waits_until_the_other_fleet_is_stopped() {
    let Some(fresh) = paired().await else {
        return;
    };
    let body = settings("builtin", "shared", 10);
    assert_eq!(fresh.save(body.clone()).await.0, StatusCode::OK);
    let off = Paired::on(body.clone()).await.unwrap();
    assert_eq!(
        off.save(settings("off", "shared", 10)).await.0,
        StatusCode::OK
    );
    let layout = Paired::on(body.clone()).await.unwrap();
    assert_eq!(
        layout.save(settings("builtin", "replicated", 10)).await.0,
        StatusCode::OK
    );
    let left = Paired::on(body).await.unwrap();

    for (what, pair) in [
        ("on", &fresh),
        ("off", &off),
        ("layout", &layout),
        ("left", &left),
    ] {
        println!("{what}");
        // The backup is changed first, but in the one that turns failover off.
        let (first, other) = if what == "off" {
            (&pair.main, &pair.backup)
        } else {
            (&pair.backup, &pair.main)
        };
        let ask = |code| async move {
            if what == "left" {
                let (status, body) = pair.ask(first.install, pair.package).await;
                refused(status, &body, code);
            } else {
                pair.refuses(first, code).await;
            }
        };
        if what == "left" {
            pair.unpair().await;
        }
        ask(RUNNING).await;
        other
            .agent
            .busy(agent_pb::SoftwareState::SoftwareStopped, "a restart");
        ask(RUNNING).await;
        other
            .agent
            .sees(agent_pb::SoftwareState::SoftwareUnreachable);
        ask(UNKNOWN).await;
        other.agent.silent();
        ask(UNKNOWN).await;
        other.stop();
        let command = pair.install(first, pair.package).await;
        assert!(!command.instance_overrides.is_empty(), "{what}");
    }
}

/// A pair turned off runs one of its fleets: the settings are the same on both hosts then,
/// and neither would wait for the other.
#[tokio::test]
async fn both_fleets_of_a_pair_turned_off_do_not_run_together() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    assert_eq!(
        pair.save(settings("off", "shared", 10)).await.0,
        StatusCode::OK
    );
    pair.backup.stop();
    pair.install(&pair.main, pair.package).await;
    pair.refuses(&pair.backup, RUNNING).await;
    let (status, body) = pair.control(&pair.backup, "Start").await;
    refused(status, &body, RUNNING);
    pair.main.stop();
    pair.install(&pair.backup, pair.package).await;
    let (status, body) = pair.control(&pair.main, "Start").await;
    refused(status, &body, RUNNING);
}

/// Another lease length, another kind of failover and the settings the other fleet has go to
/// a host while the other fleet runs: one lease still decides between the two.
#[tokio::test]
async fn a_change_the_lease_outlasts_goes_out_while_the_other_fleet_runs() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    for next in [
        settings("builtin", "shared", 20),
        settings("external", "shared", 20),
    ] {
        assert_eq!(pair.save(next).await.0, StatusCode::OK);
        // Nobody has to answer for the other fleet either.
        pair.backup.agent.silent();
        pair.install(&pair.main, pair.package).await;
        pair.main.agent.silent();
        pair.install(&pair.backup, pair.package).await;
        let read = pair.read().await;
        assert_eq!(read["main_awaits_install"], false);
        assert_eq!(read["backup_awaits_install"], false);
    }
}

/// A start and a restart are held to the same rule, on the settings the host has; a stop is
/// not. A pair set on its hosts, which no install gave anything, is left alone.
#[tokio::test]
async fn a_start_beside_a_fleet_on_other_settings_is_refused() {
    let Some(pair) = paired().await else {
        return;
    };
    let body = settings("builtin", "shared", 10);
    for saved in [false, true] {
        if saved {
            assert_eq!(pair.save(body.clone()).await.0, StatusCode::OK);
        }
        for verb in ["Start", "Restart"] {
            let (status, body) = pair.control(&pair.backup, verb).await;
            assert_eq!(status, StatusCode::OK, "{verb}: {body}");
        }
    }
    pair.backup.stop();
    pair.install(&pair.main, pair.package).await;
    for verb in ["Start", "Restart"] {
        let (status, body) = pair.control(&pair.backup, verb).await;
        refused(status, &body, RUNNING);
        let host: String = sqlx::query_scalar("SELECT main_host FROM fleet_pairs WHERE id = $1")
            .bind(pair.pair)
            .fetch_one(&pair.fx.pool)
            .await
            .unwrap();
        assert_eq!(body["reason_params"]["other"], host, "the host to stop");
    }
    let (status, body) = pair.control(&pair.backup, "Stop").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    pair.install(&pair.backup, pair.package).await;
    pair.backup.stop();
    let (status, body) = pair.control(&pair.backup, "Start").await;
    assert_eq!(status, StatusCode::OK, "both have the same: {body}");
}

/// Of two installs of one pair at once one goes on, however far the first has come.
#[tokio::test]
async fn two_installs_of_a_pair_do_not_go_on_at_once() {
    let Some(pair) = paired().await else {
        return;
    };
    let body = settings("builtin", "shared", 10);
    assert_eq!(pair.save(body).await.0, StatusCode::OK);
    pair.main.stop();
    pair.backup.stop();
    let held = pair.main.agent.gate.clone().lock_owned().await;
    let first = pair.ask(pair.main.install, pair.package);
    let second = async {
        while pair.main.agent.installs.lock().unwrap().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let read = pair.read().await;
        assert_eq!(read["main_sent"], Value::Null, "not known to have landed");
        let (status, body) = pair.ask(pair.backup.install, pair.package).await;
        refused(status, &body, "fleet_pair.under_way");
        let (status, body) = pair.control(&pair.backup, "Start").await;
        refused(status, &body, "fleet_pair.under_way");
        drop(held);
    };
    let ((status, body), ()) = tokio::join!(first, second);
    assert_eq!(status, StatusCode::OK, "{body}");
    pair.install(&pair.backup, pair.package).await;
}

/// What the caller of an install that went away had asked for is noted all the same.
#[tokio::test]
async fn an_install_is_noted_when_its_caller_went_away() {
    let Some(pair) = paired().await else {
        return;
    };
    let body = settings("builtin", "shared", 10);
    assert_eq!(pair.save(body).await.0, StatusCode::OK);
    pair.backup.stop();
    let held = pair.main.agent.gate.clone().lock_owned().await;
    tokio::select! {
        _ = pair.ask(pair.main.install, pair.package) => panic!("it waits at the gate"),
        () = async {
            while pair.main.agent.installs.lock().unwrap().is_empty() {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        } => {}
    }
    drop(held);
    for _ in 0..200 {
        if pair.read().await["main_awaits_install"] == false {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("the ledger still awaits the install");
}

/// The witness and its client for `pair`, asked by hand for the two hosts.
struct Lease<'a> {
    pair: &'a Paired,
    client: FleetWitnessServiceClient<tonic::transport::Channel>,
}

impl<'a> Lease<'a> {
    const TTL_MS: u32 = 200;

    async fn of(pair: &'a Paired) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let witness = FleetWitness::new(pair.fx.pool.clone());
        tokio::spawn(async move {
            let _ = tonic::transport::Server::builder()
                .add_service(FleetWitnessServiceServer::new(witness))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await;
        });
        let client = FleetWitnessServiceClient::connect(format!("http://{address}"))
            .await
            .unwrap();
        Self { pair, client }
    }

    /// The reason a claim of `host` is refused for; empty when it is granted.
    async fn claim(&mut self, host: &Host, epoch: Uuid) -> String {
        let name: String = sqlx::query_scalar("SELECT host_name FROM sw_instances WHERE id = $1")
            .bind(host.install)
            .fetch_one(&self.pair.fx.pool)
            .await
            .unwrap();
        let request = witness_pb::ClaimLeaseRequest {
            pair_id: self.pair.pair.to_string(),
            fleet_epoch: epoch.to_string(),
            host: name,
            ttl_ms: Self::TTL_MS,
            ..Default::default()
        };
        self.client
            .claim_lease(request)
            .await
            .unwrap()
            .into_inner()
            .reason
    }

    /// The holder falls silent, having called the other host's database synchronous.
    async fn lapse(&self) {
        sqlx::query("UPDATE fleet_pairs SET standby_db = 'synchronous' WHERE id = $1")
            .bind(self.pair.pair)
            .execute(&self.pair.fx.pool)
            .await
            .unwrap();
        self.main_stays_silent().await;
    }

    /// Longer than a pair's first lease waits for its main.
    async fn main_stays_silent(&self) {
        let wait = std::time::Duration::from_millis(u64::from(Self::TTL_MS) * 4);
        tokio::time::sleep(wait).await;
    }
}

const SET_DIFFERENTLY: &str = "other_host_set_differently";

/// The backup moved to a database of its own, and the main did not: the backup is given no
/// lease however long the main is silent, as the main drives on the shared one.
#[tokio::test]
async fn a_backup_alone_on_its_own_database_is_not_given_the_first_lease() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    assert_eq!(
        pair.save(settings("builtin", "replicated", 10)).await.0,
        StatusCode::OK
    );
    pair.main.stop();
    pair.install(&pair.backup, pair.package).await;
    let mut lease = Lease::of(&pair).await;
    let backup = Uuid::new_v4();
    assert_eq!(lease.claim(&pair.backup, backup).await, "waiting_for_main");
    lease.main_stays_silent().await;
    assert_eq!(lease.claim(&pair.backup, backup).await, SET_DIFFERENTLY);

    pair.install(&pair.main, pair.package).await;
    assert_eq!(lease.claim(&pair.backup, backup).await, "");
}

/// The main moved to the shared database, and the backup did not: the backup does not take
/// the lease over. The main's host may take back what it held.
#[tokio::test]
async fn a_backup_does_not_take_over_from_a_main_set_to_share_its_database() {
    let Some(pair) = Paired::on(settings("builtin", "replicated", 10)).await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    // Saved and not yet installed, the hosts are as they were.
    assert_eq!(
        pair.save(settings("builtin", "shared", 10)).await.0,
        StatusCode::OK
    );
    lease.lapse().await;
    assert_eq!(lease.claim(&pair.backup, Uuid::new_v4()).await, "");
    lease.lapse().await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");

    pair.backup.stop();
    pair.install(&pair.main, pair.package).await;
    lease.lapse().await;
    assert_eq!(
        lease.claim(&pair.backup, Uuid::new_v4()).await,
        SET_DIFFERENTLY
    );
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
}

/// A pair set on its hosts passes its lease as before, settings saved for it or not.
#[tokio::test]
async fn a_pair_no_install_gave_anything_passes_its_lease_as_before() {
    let Some(pair) = paired().await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    lease.lapse().await;
    assert_eq!(lease.claim(&pair.backup, Uuid::new_v4()).await, "");
    let body = settings("builtin", "replicated", 10);
    assert_eq!(pair.save(body).await.0, StatusCode::OK);
    lease.lapse().await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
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

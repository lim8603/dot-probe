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
use probe_solution_server::agent_reporting::{apply_frame, start_awaiting};
use probe_solution_server::fleet_witness::FleetWitness;
use probe_solution_server::solution_fleets;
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
    /// A download to it waits while this is held.
    staging: Arc<tokio::sync::Mutex<()>>,
    /// The downloads asked for.
    stages: Arc<Mutex<usize>>,
    /// It ends an install without saying how.
    unheard: Arc<Mutex<bool>>,
    /// An answer for its status waits while this is held.
    answers: Arc<tokio::sync::Mutex<()>>,
    /// How often its status was asked for.
    asked: Arc<Mutex<usize>>,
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
        *self.stages.lock().unwrap() += 1;
        let _open = self.staging.lock().await;
        Ok(Response::new(Box::pin(tokio_stream::iter(Vec::new()))))
    }
    async fn install(
        &self,
        request: Request<agent_pb::InstallCommand>,
    ) -> Result<Response<Self::InstallStream>, Status> {
        self.installs.lock().unwrap().push(request.into_inner());
        let _open = self.gate.lock().await;
        if *self.unheard.lock().unwrap() {
            return Ok(Response::new(Box::pin(tokio_stream::iter(Vec::new()))));
        }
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
        *self.asked.lock().unwrap() += 1;
        let _open = self.answers.lock().await;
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
        staging: Arc::default(),
        stages: Arc::default(),
        unheard: Arc::default(),
        answers: Arc::default(),
        asked: Arc::default(),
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
    Some(paired_in(fixture().await?).await)
}

async fn paired_in(fx: Fixture) -> Paired {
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
    Paired {
        fx,
        package,
        main,
        backup,
        pair,
    }
}

fn settings(ha: &str, ha_db: &str, lease_ttl_secs: u32) -> Value {
    json!({ "ha": ha, "ha_db": ha_db, "lease_ttl_secs": lease_ttl_secs })
}

impl Paired {
    /// A pair both of whose fleets run on `settings`, given from the console.
    async fn on(settings: Value) -> Option<Self> {
        let pair = paired().await?;
        pair.set(settings).await;
        Some(pair)
    }

    /// Saves `settings` and installs them on both.
    async fn set(&self, settings: Value) {
        assert_eq!(self.save(settings).await.0, StatusCode::OK);
        self.backup.stop();
        self.install(&self.main, self.package).await;
        self.install(&self.backup, self.package).await;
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
        // The two were on one database.
        host.stop();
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
        pair.a_while_later().await;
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

    /// A claim of run `epoch` on `host`.
    async fn request(&self, host: &Host, epoch: Uuid) -> witness_pb::ClaimLeaseRequest {
        let name: String = sqlx::query_scalar("SELECT host_name FROM sw_instances WHERE id = $1")
            .bind(host.install)
            .fetch_one(&self.pair.fx.pool)
            .await
            .unwrap();
        witness_pb::ClaimLeaseRequest {
            pair_id: self.pair.pair.to_string(),
            fleet_epoch: epoch.to_string(),
            host: name,
            ttl_ms: Self::TTL_MS,
            ..Default::default()
        }
    }

    /// The reason a claim of `host` is refused for; empty when it is granted.
    async fn claim(&mut self, host: &Host, epoch: Uuid) -> String {
        let request = self.request(host, epoch).await;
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

/// The main's host held the lease last, and the backup was set to drive without it since:
/// the main does not take it back, whether the lease lapsed or was given up. A backup that
/// may be on either of two settings that both have it wait does not keep the main from it.
#[tokio::test]
async fn the_last_holder_does_not_take_the_lease_back_beside_a_host_set_to_drive_without_it() {
    for ha_db in ["replicated", "shared"] {
        let Some(pair) = Paired::on(settings("builtin", "replicated", 10)).await else {
            return;
        };
        let mut lease = Lease::of(&pair).await;
        assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");

        let longer = settings("builtin", "replicated", 20);
        assert_eq!(pair.save(longer).await.0, StatusCode::OK);
        pair.main.stop();
        *pair.backup.agent.unheard.lock().unwrap() = true;
        let (status, body) = pair.ask(pair.backup.install, pair.package).await;
        assert_eq!(status, StatusCode::CONFLICT, "nobody heard its end: {body}");
        assert_eq!(pair.read().await["backup_awaits_install"], true);
        lease.lapse().await;
        assert_eq!(
            lease.claim(&pair.main, Uuid::new_v4()).await,
            "",
            "the backup waits here on the old settings and on the new"
        );
        *pair.backup.agent.unheard.lock().unwrap() = false;

        let ha = if ha_db == "shared" { "builtin" } else { "off" };
        let away = settings(ha, ha_db, 20);
        assert_eq!(pair.save(away).await.0, StatusCode::OK);
        pair.main.stop();
        if ha == "off" {
            // No install from here has the host that stood by run without the lease.
            sqlx::query(
                "UPDATE sw_instances
                    SET fleet_pair_sent = (fleet_pair_sent - 'or')
                                          || '{\"ha\": \"off\", \"landed\": true}'
                  WHERE id = $1",
            )
            .bind(pair.backup.install)
            .execute(&pair.fx.pool)
            .await
            .unwrap();
            assert_eq!(pair.read().await["backup_sent"]["ha"], "off");
        } else {
            pair.install(&pair.backup, pair.package).await;
        }
        lease.lapse().await;
        assert_eq!(
            lease.claim(&pair.main, Uuid::new_v4()).await,
            SET_DIFFERENTLY,
            "{ha} {ha_db}"
        );
    }
}

/// A third fleet install of the same family, on a host of its own.
async fn third_host(pair: &Paired) -> Host {
    let agents = family(&pair.fx.pool, "agent").await;
    let agents = build(&pair.fx.pool, agents, "1.0.0").await;
    let v1: Uuid = sqlx::query_scalar(
        "SELECT a.id FROM sw_release_artifacts a JOIN sw_releases r ON r.id = a.release_id
          WHERE r.package_id = $1 AND r.version = '1.0.0'",
    )
    .bind(pair.package)
    .fetch_one(&pair.fx.pool)
    .await
    .unwrap();
    fleet_on_a_host(&pair.fx.pool, agents, pair.package, v1).await
}

/// A fleet still on the settings of a pair that is no more is judged against its partner
/// there also once that one has joined another pair, and the other way round.
#[tokio::test]
async fn a_partner_that_joined_another_pair_is_still_judged() {
    let Some(old) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    old.unpair().await;
    let third = third_host(&old).await;
    third.stop();
    old.backup.stop();
    let next: Uuid = sqlx::query_scalar(
        "INSERT INTO fleet_pairs (name, main_host, backup_host, main_install_id, backup_install_id,
                                  ha, ha_db, lease_ttl_secs)
         SELECT $1, m.host_name, b.host_name, m.id, b.id, 'builtin', 'replicated', 10
           FROM sw_instances m, sw_instances b WHERE m.id = $2 AND b.id = $3
         RETURNING id",
    )
    .bind(name("pair"))
    .bind(old.main.install)
    .bind(third.install)
    .fetch_one(&old.fx.pool)
    .await
    .unwrap();
    let command = old.install(&old.main, old.package).await;
    assert_eq!(
        command.instance_overrides["FLEET_PAIR_ID"],
        next.to_string()
    );

    for verb in ["Start", "Restart"] {
        let (status, body) = old.control(&old.backup, verb).await;
        refused(status, &body, RUNNING);
    }
    let (status, body) = old.ask(old.backup.install, old.package).await;
    refused(status, &body, RUNNING);

    old.main.stop();
    let (status, body) = old.control(&old.backup, "Start").await;
    assert_eq!(status, StatusCode::OK, "nothing else runs: {body}");
    let (status, body) = old.control(&old.main, "Start").await;
    refused(status, &body, RUNNING);
}

/// Two fleets that shared a database still do once they are no pair: each told to run alone,
/// they are not started together. Two that kept a database each are.
#[tokio::test]
async fn two_fleets_that_shared_a_database_do_not_run_together_once_parted() {
    for (ha_db, together) in [("shared", false), ("replicated", true)] {
        let Some(pair) = Paired::on(settings("builtin", ha_db, 10)).await else {
            return;
        };
        pair.unpair().await;
        pair.backup.stop();
        pair.install(&pair.main, pair.package).await;
        let (status, body) = pair.ask(pair.backup.install, pair.package).await;
        if together {
            assert_eq!(status, StatusCode::OK, "{body}");
        } else {
            refused(status, &body, RUNNING);
            assert_eq!(body["reason_params"]["former"], "true", "{body}");
            pair.main.stop();
            pair.install(&pair.backup, pair.package).await;
            pair.backup.stop();
            let (status, body) = pair.control(&pair.main, "Start").await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }
        let (status, body) = pair.control(&pair.backup, "Start").await;
        if together {
            assert_eq!(status, StatusCode::OK, "{body}");
        } else {
            refused(status, &body, RUNNING);
        }
    }
}

impl Paired {
    /// Asks for `verb` on `host`, saying that the fleets of `stopped` were seen stopped.
    async fn control_saying(
        &self,
        host: &Host,
        verb: &str,
        stopped: &[&Host],
    ) -> (StatusCode, Value) {
        let stopped: Vec<Uuid> = stopped.iter().map(|h| h.install).collect();
        let uri = format!("/api/v1/sw-instances/{}/control", host.install);
        let body = json!({ "verb": verb, "confirmed_stopped": stopped });
        send(&self.fx.app, "POST", &uri, Some(body)).await
    }

    async fn install_saying(&self, host: &Host, stopped: &[&Host]) -> (StatusCode, Value) {
        let stopped: Vec<Uuid> = stopped.iter().map(|h| h.install).collect();
        let uri = format!("/api/v1/sw-instances/{}/install", host.install);
        let body = json!({
            "package_id": self.package, "version": "2.0.0", "confirmed_stopped": stopped
        });
        send(&self.fx.app, "POST", &uri, Some(body)).await
    }

    /// What was put on record of a person's word on `host`.
    async fn said(&self, host: &Host) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT detail FROM audit_log
              WHERE target_type = 'sw_instance' AND target_id = $1 AND user_id IS NOT NULL
                AND action = 'sw_instance.other_seen_stopped' ORDER BY id",
        )
        .bind(host.install)
        .fetch_all(&self.fx.pool)
        .await
        .unwrap()
    }
}

/// With automatic failover off nothing takes over from a host that is gone. A person who has
/// seen its fleet stopped starts the other one, and that is on record. It is asked for first,
/// holds for a start alone, and does not outweigh an agent that says the fleet runs.
#[tokio::test]
async fn a_person_who_saw_a_silent_partner_stopped_starts_the_fleet_that_is_left() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    assert_eq!(
        pair.save(settings("off", "shared", 10)).await.0,
        StatusCode::OK
    );
    pair.backup.stop();
    pair.install(&pair.main, pair.package).await;
    pair.main.stop();
    pair.install(&pair.backup, pair.package).await;
    // The main drove, and its host is gone.
    pair.backup.stop();
    pair.main.agent.silent();

    let (status, body) = pair.control(&pair.backup, "Start").await;
    refused(status, &body, UNKNOWN);
    assert_eq!(body["reason_params"]["confirmable"], "true", "{body}");
    assert_eq!(
        body["reason_params"]["other_install"],
        pair.main.install.to_string()
    );
    let (status, body) = pair
        .control_saying(&pair.backup, "Start", &[&pair.backup])
        .await;
    refused(status, &body, UNKNOWN);
    let (status, body) = pair
        .control_saying(&pair.backup, "Restart", &[&pair.main])
        .await;
    refused(status, &body, UNKNOWN);
    assert_eq!(body["reason_params"]["confirmable"], "false", "{body}");
    let (status, body) = pair.install_saying(&pair.backup, &[&pair.main]).await;
    refused(status, &body, UNKNOWN);
    assert_eq!(body["reason_params"]["confirmable"], "false", "{body}");
    pair.main
        .agent
        .sees(agent_pb::SoftwareState::SoftwareRunning);
    let (status, body) = pair
        .control_saying(&pair.backup, "Start", &[&pair.main])
        .await;
    refused(status, &body, RUNNING);
    assert!(pair.said(&pair.backup).await.is_empty(), "nothing started");

    pair.main.agent.silent();
    pair.a_while_later().await;
    let (status, body) = pair
        .control_saying(&pair.backup, "Start", &[&pair.main])
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let said = pair.said(&pair.backup).await;
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0]["action"], "start");
    assert_eq!(said[0]["other_install"], pair.main.install.to_string());
    assert!(said[0]["other"].is_string(), "the host by name: {said:?}");
}

/// A pair with automatic failover on is not started on a person's word while its settings
/// are changing: it is parted first.
#[tokio::test]
async fn a_pair_that_fails_over_on_its_own_takes_nobodys_word() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    assert_eq!(
        pair.save(settings("builtin", "replicated", 10)).await.0,
        StatusCode::OK
    );
    pair.backup.stop();
    pair.install(&pair.main, pair.package).await;
    pair.main.stop();
    pair.backup.agent.silent();
    let (status, body) = pair
        .control_saying(&pair.main, "Start", &[&pair.backup])
        .await;
    refused(status, &body, UNKNOWN);
    assert_eq!(body["reason_params"]["confirmable"], "false", "{body}");

    pair.unpair().await;
    let (status, body) = pair
        .control_saying(&pair.main, "Start", &[&pair.backup])
        .await;
    assert_eq!(status, StatusCode::OK, "no pair any more: {body}");
}

/// The fleet left after its pair was undone because the other host is gone is set to run
/// alone, once a person has said that the other one is stopped.
#[tokio::test]
async fn a_fleet_whose_partner_is_gone_is_set_to_run_alone_on_a_persons_word() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    pair.unpair().await;
    pair.main.agent.silent();
    pair.a_while_later().await;
    let (status, body) = pair.ask(pair.backup.install, pair.package).await;
    refused(status, &body, UNKNOWN);
    assert_eq!(body["reason_params"]["confirmable"], "true", "{body}");
    assert_eq!(body["reason_params"]["former"], "true", "{body}");
    pair.backup.agent.installs.lock().unwrap().clear();
    let (status, body) = pair.install_saying(&pair.backup, &[&pair.main]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let command = pair.backup.agent.installs.lock().unwrap().pop().unwrap();
    assert_eq!(command.instance_overrides["FLEET_HA"], "off");
    let said = pair.said(&pair.backup).await;
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0]["action"], "install");

    pair.backup.stop();
    let (status, body) = pair
        .control_saying(&pair.backup, "Start", &[&pair.main])
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// While a build is still on its way to a host, the settings its fleet has are known: only
/// from the install itself on may they be either.
#[tokio::test]
async fn settings_are_not_in_doubt_before_the_install_is_asked_for() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    assert_eq!(
        pair.save(settings("builtin", "shared", 20)).await.0,
        StatusCode::OK
    );
    let staging = pair.main.agent.staging.clone().lock_owned().await;
    let staged = pair.main.agent.stages.clone();
    let before = *staged.lock().unwrap();
    let install = pair.ask(pair.main.install, pair.package);
    let meanwhile = async {
        while *staged.lock().unwrap() == before {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let read = pair.read().await;
        drop(staging);
        read
    };
    let ((status, body), read) = tokio::join!(install, meanwhile);
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(read["main_sent"], settings("builtin", "shared", 10));
}

impl Paired {
    /// The pair in a database of its own, both fleets on `settings`: undoing pairs nobody
    /// names undoes those of the other tests too.
    async fn alone_on(settings: Value) -> Option<(Self, common::ScratchDb)> {
        let (fx, db) = common::scratch_fixture().await?;
        let pair = paired_in(fx).await;
        pair.set(settings).await;
        Some((pair, db))
    }

    /// Turns redundancy off in the solution, its fleets stopped and the lease given up.
    async fn undo(&self) {
        sqlx::query("UPDATE fleet_pairs SET holder_epoch = NULL WHERE id = $1")
            .bind(self.pair)
            .execute(&self.fx.pool)
            .await
            .unwrap();
        let mut tx = self.fx.pool.begin().await.unwrap();
        // No solution of this fixture names the two, so the pair goes.
        solution_fleets::prune(&mut tx).await.unwrap();
        tx.commit().await.unwrap();
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM fleet_pairs WHERE id = $1")
            .bind(self.pair)
            .fetch_one(&self.fx.pool)
            .await
            .unwrap();
        assert_eq!(left, 0, "undone");
    }

    /// Turns redundancy on again with the same two, the backup as the main when `swapped`.
    async fn make_again(&mut self, swapped: bool) {
        let (mut main, mut backup) = (self.main.install, self.backup.install);
        if swapped {
            std::mem::swap(&mut main, &mut backup);
        }
        let mut tx = self.fx.pool.begin().await.unwrap();
        solution_fleets::settle(&mut tx, Uuid::new_v4(), Some(main), Some(backup))
            .await
            .unwrap();
        self.pair = sqlx::query_scalar("SELECT id FROM fleet_pairs WHERE main_install_id = $1")
            .bind(main)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    /// The holder reports the other host's database so.
    async fn standby_is(&self, state: &str) {
        sqlx::query("UPDATE fleet_pairs SET standby_db = $2 WHERE id = $1")
            .bind(self.pair)
            .bind(state)
            .execute(&self.fx.pool)
            .await
            .unwrap();
    }
}

const BEHIND: &str = "standby_behind";

/// Redundancy turned off in the solution and on again makes the pair both hosts were set
/// for: its number and its settings go on, so neither fleet asks for the lease of a pair
/// nobody knows, and so does its lease, whichever of the two is the main now.
#[tokio::test]
async fn a_pair_made_again_goes_on_as_the_one_its_hosts_know() {
    let on = settings("builtin", "replicated", 10);
    let Some((mut pair, _db)) = Paired::alone_on(on.clone()).await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    let witness = lease.client;
    let old = pair.pair;
    pair.undo().await;
    // The other way round this time.
    pair.make_again(true).await;
    assert_eq!(pair.pair, old, "the number both hosts were given");
    let read = pair.read().await;
    assert_eq!(read["settings"], on);
    assert_eq!(read["main_awaits_install"], false);
    assert_eq!(read["backup_awaits_install"], false);
    assert_eq!(read["generation"], 1, "its lease goes on");
    let mut lease = Lease {
        pair: &pair,
        client: witness,
    };
    assert_eq!(
        lease.claim(&pair.backup, Uuid::new_v4()).await,
        BEHIND,
        "the main now, on a database nobody called synchronous"
    );
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    // Once its database is, the lease passes to it as in any pair.
    lease.lapse().await;
    assert_eq!(lease.claim(&pair.backup, Uuid::new_v4()).await, "");
}

/// A pair made again gives its lease to the host that held it last, whose database has what
/// was written since the other one fell behind: not to the main because the pair looks new.
#[tokio::test]
async fn a_pair_made_again_is_not_given_to_the_host_that_fell_behind() {
    let mut outcomes = Vec::new();
    for (backup_held, swapped) in [(false, false), (false, true), (true, false), (true, true)] {
        let on = settings("builtin", "replicated", 10);
        let Some((mut pair, _db)) = Paired::alone_on(on).await else {
            return;
        };
        let mut lease = Lease::of(&pair).await;
        assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
        if backup_held {
            lease.lapse().await;
            assert_eq!(lease.claim(&pair.backup, Uuid::new_v4()).await, "");
        }
        pair.standby_is("behind").await;
        pair.undo().await;
        pair.make_again(swapped).await;

        let (last, behind) = if backup_held {
            (&pair.backup, &pair.main)
        } else {
            (&pair.main, &pair.backup)
        };
        let mut lease = Lease::of(&pair).await;
        let at_once = lease.claim(behind, Uuid::new_v4()).await;
        lease.main_stays_silent().await;
        let later = lease.claim(behind, Uuid::new_v4()).await;
        let last = lease.claim(last, Uuid::new_v4()).await;
        outcomes.push((backup_held, swapped, at_once, later, last));
    }
    let expected: Vec<_> = [(false, false), (false, true), (true, false), (true, true)]
        .into_iter()
        .map(|(held, swapped)| {
            let behind = BEHIND.to_owned();
            (held, swapped, behind.clone(), behind, String::new())
        })
        .collect();
    assert_eq!(
        outcomes, expected,
        "(the backup held it last, made the other way round, \
         the one behind at once, it later, the last holder)"
    );
}

/// While the pair was undone one of its fleets ran alone: that one has the later records,
/// whoever held the lease before. When both did, nobody can tell, and the main goes first.
#[tokio::test]
async fn a_fleet_that_ran_alone_meanwhile_is_the_one_the_pair_goes_on_with() {
    for both in [false, true] {
        let on = settings("builtin", "replicated", 10);
        let Some((mut pair, _db)) = Paired::alone_on(on.clone()).await else {
            return;
        };
        let mut lease = Lease::of(&pair).await;
        assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
        pair.standby_is("synchronous").await;
        pair.undo().await;
        pair.main.stop();
        // Each of the two lacks what the other one has: a person says that it is to go on.
        let hosts = [(&pair.backup, &pair.main), (&pair.main, &pair.backup)];
        for (host, other) in hosts.into_iter().take(if both { 2 } else { 1 }) {
            let (status, body) = pair.install_saying(host, &[other]).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let command = host.agent.installs.lock().unwrap().pop().unwrap();
            assert_eq!(command.instance_overrides["FLEET_HA"], "off");
            host.stop();
        }

        pair.make_again(false).await;
        let (status, body) = pair.save(on).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        pair.install(&pair.backup, pair.package).await;
        pair.backup.stop();
        pair.install(&pair.main, pair.package).await;
        let mut lease = Lease::of(&pair).await;
        if both {
            assert_eq!(
                lease.claim(&pair.backup, Uuid::new_v4()).await,
                "waiting_for_main"
            );
            assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
        } else {
            assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, BEHIND);
            assert_eq!(lease.claim(&pair.backup, Uuid::new_v4()).await, "");
        }
    }
}

/// What each action on one fleet comes to, by how the two are set and by what the other
/// one's agent says: nothing that lets both drive, and always a way to have one of them run.
///
/// `ok`, `running` and `unknown` as the refusals have it, `word` = unknown, and it goes on
/// once a person says that the other one is stopped.
#[tokio::test]
async fn what_an_action_on_one_fleet_comes_to_beside_the_other() {
    /// The two are a pair on `on` settings, or on ones the main was given and the backup not.
    const PAIR: [(&str, &str, [[&str; 3]; 3]); 3] = [
        // An action on the main (start, restart, install), beside a backup that runs, is
        // stopped, is silent.
        ("builtin", "builtin", [["ok"; 3]; 3]),
        (
            "off",
            "off",
            [
                ["running", "ok", "word"],
                ["running", "ok", "unknown"],
                ["running", "ok", "unknown"],
            ],
        ),
        (
            "builtin",
            "off",
            [
                ["running", "ok", "word"],
                ["running", "ok", "unknown"],
                ["running", "ok", "unknown"],
            ],
        ),
    ];
    for ha_db in ["shared", "replicated"] {
        for (before, now, expected) in PAIR {
            let Some(pair) = paired().await else {
                return;
            };
            // Both on `before`, then the main on `now`. Of two that are off with a database each
            // only the one that drove is given anything.
            pair.save(settings(before, ha_db, 10)).await;
            pair.backup.stop();
            pair.install(&pair.main, pair.package).await;
            pair.main.stop();
            if before == "off" && ha_db == "replicated" {
                pair.refuses(&pair.backup, HELD_LAST).await;
            } else {
                pair.install(&pair.backup, pair.package).await;
            }
            pair.save(settings(now, ha_db, 10)).await;
            pair.backup.stop();
            pair.install(&pair.main, pair.package).await;
            let got = pair.outcomes().await;
            assert_eq!(got, expected, "a pair, {before} then {now}, {ha_db}");
        }
        // No pair any more: both still on its settings; the main told that it runs alone;
        // both told. An install tells it, so it is asked of a pair of its own.
        let apart: [[&str; 3]; 3] = if ha_db == "shared" {
            [
                ["running", "ok", "word"],
                ["running", "ok", "unknown"],
                ["running", "ok", "word"],
            ]
        } else {
            [["ok"; 3]; 3]
        };
        let half = [
            ["running", "ok", "word"],
            ["running", "ok", "unknown"],
            ["running", "ok", "word"],
        ];
        let still = [["ok"; 3], ["ok"; 3], ["running", "ok", "word"]];
        for (told, expected) in [(0, still), (1, half), (2, apart)] {
            let Some(pair) = Paired::on(settings("builtin", ha_db, 10)).await else {
                return;
            };
            pair.unpair().await;
            for host in [&pair.main, &pair.backup].into_iter().take(told) {
                pair.main.stop();
                pair.backup.stop();
                pair.install(host, pair.package).await;
            }
            let got = pair.outcomes().await;
            assert_eq!(got, expected, "parted, {told} told, {ha_db}");
        }
    }
}

impl Paired {
    /// What a start, a restart and an install of the main come to beside a backup that runs,
    /// is stopped and is silent, nothing being left of one for the next.
    async fn outcomes(&self) -> [[&'static str; 3]; 3] {
        let record = async || -> Option<Value> {
            sqlx::query_scalar("SELECT fleet_pair_sent FROM sw_instances WHERE id = $1")
                .bind(self.main.install)
                .fetch_one(&self.fx.pool)
                .await
                .unwrap()
        };
        let held = record().await;
        let mut table = [[""; 3]; 3];
        for (action, row) in ["Start", "Restart", "Install"].into_iter().zip(&mut table) {
            for (other, cell) in ["runs", "stopped", "silent"].into_iter().zip(row) {
                match other {
                    "runs" => self
                        .backup
                        .agent
                        .sees(agent_pb::SoftwareState::SoftwareRunning),
                    "stopped" => self.backup.stop(),
                    _ => self.backup.agent.silent(),
                }
                let ask = async |stopped: &[&Host]| {
                    if action == "Install" {
                        self.install_saying(&self.main, stopped).await
                    } else {
                        self.control_saying(&self.main, action, stopped).await
                    }
                };
                let (status, body) = ask(&[]).await;
                let (said, _) = ask(&[&self.backup]).await;
                let confirmable = body["reason_params"]["confirmable"] == "true";
                assert_eq!(
                    said == StatusCode::OK,
                    status == StatusCode::OK || confirmable,
                    "{action} beside one that {other}: {body}"
                );
                *cell = match body["reason_code"].as_str() {
                    None => "ok",
                    Some(RUNNING) => "running",
                    Some(UNKNOWN) if confirmable => "word",
                    Some(UNKNOWN) => "unknown",
                    Some(_) => panic!("{body}"),
                };
                sqlx::query("UPDATE sw_instances SET fleet_pair_sent = $2 WHERE id = $1")
                    .bind(self.main.install)
                    .bind(&held)
                    .execute(&self.fx.pool)
                    .await
                    .unwrap();
            }
        }
        table
    }
}

/// While a pair that was set on its hosts is given its settings from here for the first time,
/// one host after the other, the active one takes its lease back when it starts again: of the
/// other nothing is known that would have it drive.
#[tokio::test]
async fn the_active_fleet_goes_on_while_the_other_host_still_awaits_its_first_settings() {
    let Some(pair) = paired().await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    assert_eq!(
        pair.save(settings("builtin", "replicated", 10)).await.0,
        StatusCode::OK
    );
    pair.backup.stop();
    pair.install(&pair.main, pair.package).await;
    lease.lapse().await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    lease.lapse().await;
    assert_eq!(
        lease.claim(&pair.backup, Uuid::new_v4()).await,
        "",
        "the main waits here"
    );
    lease.lapse().await;
    assert_eq!(
        lease.claim(&pair.main, Uuid::new_v4()).await,
        SET_DIFFERENTLY,
        "it does not pass to the main from one nobody knows the settings of"
    );
}

/// A frame of `host`'s agent after its host booted: its fleet does not run, and its agent
/// leaves the start to this server.
fn booted(host: &Host) -> agent_pb::HealthReport {
    host.stop();
    let mut program = host.agent.program.lock().unwrap().clone().unwrap();
    program.awaits_start = true;
    *host.agent.program.lock().unwrap() = Some(program.clone());
    agent_pb::HealthReport {
        agent_id: host.agent.agent_id.clone(),
        host_name: "booted".to_owned(),
        managed: vec![program],
        ..Default::default()
    }
}

impl Paired {
    /// `host` boots and its agent reports; whether its fleet runs after that.
    async fn runs_after_a_boot(&self, host: &Host) -> bool {
        let frame = booted(host);
        apply_frame(&self.fx.pool, &frame).await.unwrap();
        start_awaiting(&self.fx.pool, &frame).await;
        let program = host.agent.program.lock().unwrap().clone().unwrap();
        program.state() == agent_pb::SoftwareState::SoftwareRunning
    }

    async fn starts_on_its_own(&self, host: &Host, enabled: bool) {
        let uri = format!("/api/v1/sw-instances/{}/autostart", host.install);
        let (status, body) = send(
            &self.fx.app,
            "PUT",
            &uri,
            Some(json!({ "enabled": enabled })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}

/// With automatic failover off, a host that comes back after a person started the other fleet
/// does not start its own beside it, whatever it was last told.
#[tokio::test]
async fn a_host_that_comes_back_does_not_start_its_fleet_beside_the_one_started_in_its_place() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    assert_eq!(
        pair.save(settings("off", "shared", 10)).await.0,
        StatusCode::OK
    );
    pair.backup.stop();
    pair.install(&pair.main, pair.package).await;
    pair.main.stop();
    pair.install(&pair.backup, pair.package).await;
    pair.backup.stop();
    pair.starts_on_its_own(&pair.main, true).await;
    pair.starts_on_its_own(&pair.backup, true).await;
    assert!(
        pair.runs_after_a_boot(&pair.main).await,
        "alone, as before its host went down"
    );

    // The main's host is gone, and a person starts the backup in its place.
    pair.main.agent.silent();
    pair.a_while_later().await;
    let (status, body) = pair
        .control_saying(&pair.backup, "Start", &[&pair.main])
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        !pair.runs_after_a_boot(&pair.main).await,
        "beside the backup"
    );

    // The backup cannot be asked: it ran when it was last heard of.
    pair.backup.agent.silent();
    assert!(
        !pair.runs_after_a_boot(&pair.main).await,
        "beside a silent one"
    );

    // The main is gone again. The person's word of it stands for the backup's own boot.
    pair.main.agent.silent();
    assert!(pair.runs_after_a_boot(&pair.backup).await, "it is the one");

    // Stopped by a person, the backup does not hold the main back, heard or not.
    pair.main
        .agent
        .sees(agent_pb::SoftwareState::SoftwareStopped);
    assert_eq!(pair.control(&pair.backup, "Stop").await.0, StatusCode::OK);
    pair.backup.agent.silent();
    assert!(pair.runs_after_a_boot(&pair.main).await, "the spare is off");
}

/// When both hosts boot at once only one of the two fleets starts; and one whose start was
/// turned off while its host was away does not start on what that host still holds.
#[tokio::test]
async fn of_two_hosts_that_boot_at_once_one_fleet_starts() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    assert_eq!(
        pair.save(settings("off", "shared", 10)).await.0,
        StatusCode::OK
    );
    pair.backup.stop();
    pair.install(&pair.main, pair.package).await;
    pair.main.stop();
    pair.install(&pair.backup, pair.package).await;
    pair.starts_on_its_own(&pair.main, true).await;
    pair.starts_on_its_own(&pair.backup, true).await;
    let (main, backup) = (booted(&pair.main), booted(&pair.backup));
    let pool = &pair.fx.pool;
    tokio::join!(start_awaiting(pool, &main), start_awaiting(pool, &backup));
    // Two that ask at the same moment may both be sent away; the next frames settle it.
    start_awaiting(pool, &main).await;
    start_awaiting(pool, &backup).await;
    let runs = |host: &Host| {
        let program = host.agent.program.lock().unwrap().clone().unwrap();
        program.state() == agent_pb::SoftwareState::SoftwareRunning
    };
    assert!(runs(&pair.main) != runs(&pair.backup), "one of the two");

    pair.main.stop();
    pair.backup.stop();
    pair.starts_on_its_own(&pair.main, false).await;
    assert!(!pair.runs_after_a_boot(&pair.main).await, "turned off here");
}

/// Two that wait for one lease both start after a boot: the lease keeps them apart.
#[tokio::test]
async fn both_fleets_of_a_pair_that_fails_over_start_after_a_boot() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    pair.starts_on_its_own(&pair.main, true).await;
    pair.starts_on_its_own(&pair.backup, true).await;
    assert!(pair.runs_after_a_boot(&pair.main).await);
    assert!(pair.runs_after_a_boot(&pair.backup).await);
}

/// Every fleet of a pair is told to ask first, and one no pair knows is not.
#[tokio::test]
async fn a_fleet_of_a_pair_is_told_to_ask_before_it_starts() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    let knows = |install: Uuid| {
        sqlx::query_scalar::<_, bool>("SELECT fleet_knows_a_pair($1)")
            .bind(install)
            .fetch_one(&pair.fx.pool)
    };
    assert!(knows(pair.main.install).await.unwrap());
    pair.unpair().await;
    assert!(knows(pair.backup.install).await.unwrap(), "it was in one");
    let third = third_host(&pair).await;
    assert!(!knows(third.install).await.unwrap());
}

impl Paired {
    /// `host`'s agent, up for `uptime_secs`, reports what it holds now; whether its fleet still
    /// waits to be started after that, and whether it runs.
    async fn reports(&self, host: &Host, uptime_secs: u64) -> (bool, bool) {
        let now = || host.agent.program.lock().unwrap().clone().unwrap();
        let frame = agent_pb::HealthReport {
            agent_id: host.agent.agent_id.clone(),
            host_name: "booted".to_owned(),
            managed: vec![now()],
            agent_uptime_secs: uptime_secs,
            ..Default::default()
        };
        start_awaiting(&self.fx.pool, &frame).await;
        let after = now();
        let runs = after.state() == agent_pb::SoftwareState::SoftwareRunning;
        (after.awaits_start, runs)
    }
}

/// A fleet that was not started after its host booted does not start by itself later, when a
/// person stops the one that ran in its place or turns its own start on.
#[tokio::test]
async fn a_fleet_not_started_after_a_boot_is_left_to_a_person() {
    let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
        return;
    };
    assert_eq!(
        pair.save(settings("off", "shared", 10)).await.0,
        StatusCode::OK
    );
    pair.main.stop();
    pair.install(&pair.backup, pair.package).await;
    pair.backup
        .agent
        .sees(agent_pb::SoftwareState::SoftwareRunning);
    pair.starts_on_its_own(&pair.main, true).await;

    booted(&pair.main);
    assert_eq!(pair.reports(&pair.main, 5).await, (false, false), "over");
    assert_eq!(pair.control(&pair.backup, "Stop").await.0, StatusCode::OK);
    assert_eq!(pair.reports(&pair.main, 9).await, (false, false));

    // A partner nobody answers for, last known to run: for a while, not for good.
    assert_eq!(pair.control(&pair.backup, "Start").await.0, StatusCode::OK);
    pair.backup.agent.silent();
    booted(&pair.main);
    assert_eq!(pair.reports(&pair.main, 599).await, (true, false), "waits");
    assert_eq!(pair.reports(&pair.main, 600).await, (false, false), "over");

    pair.backup.stop();
    pair.starts_on_its_own(&pair.main, false).await;
    booted(&pair.main);
    assert_eq!(pair.reports(&pair.main, 5).await, (false, false));
    pair.starts_on_its_own(&pair.main, true).await;
    assert_eq!(pair.reports(&pair.main, 9).await, (false, false));
}

impl Host {
    /// What its agent reports now.
    fn report(&self) -> agent_pb::HealthReport {
        let program = self.agent.program.lock().unwrap().clone();
        agent_pb::HealthReport {
            agent_id: self.agent.agent_id.clone(),
            host_name: "reporting".to_owned(),
            managed: program.into_iter().collect(),
            ..Default::default()
        }
    }

    fn runs(&self) -> bool {
        let program = self.agent.program.lock().unwrap();
        program
            .as_ref()
            .is_some_and(|p| p.state() == agent_pb::SoftwareState::SoftwareRunning)
    }
}

impl Paired {
    /// A pair with automatic failover off on one database, both fleets stopped by a person
    /// and both set to start on their own.
    async fn off_and_stopped() -> Option<Self> {
        let pair = Self::on(settings("builtin", "shared", 10)).await?;
        let (status, body) = pair.save(settings("off", "shared", 10)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        pair.backup.stop();
        for host in [&pair.main, &pair.backup] {
            pair.install(host, pair.package).await;
            assert_eq!(pair.control(host, "Stop").await.0, StatusCode::OK);
            pair.starts_on_its_own(host, true).await;
        }
        Some(pair)
    }

    /// Lets the time pass in which what was last heard of the two fleets is news.
    async fn a_while_later(&self) {
        sqlx::query(
            "UPDATE sw_instances SET heard_running_at = heard_running_at - interval '5 minutes',
                                     last_ran_at = last_ran_at - interval '5 minutes'
              WHERE id = ANY($1)",
        )
        .bind([self.main.install, self.backup.install])
        .execute(&self.fx.pool)
        .await
        .unwrap();
    }
}

/// A start after a boot is sent only to a fleet that still waits for it: a report from before
/// its wait ended does not start it once the other fleet is stopped.
#[tokio::test]
async fn a_report_from_before_a_wait_ended_starts_nothing() {
    let Some(pair) = Paired::off_and_stopped().await else {
        return;
    };
    assert_eq!(pair.control(&pair.backup, "Start").await.0, StatusCode::OK);
    let stale = booted(&pair.main);
    assert_eq!(pair.reports(&pair.main, 5).await, (false, false), "over");
    assert_eq!(pair.control(&pair.backup, "Stop").await.0, StatusCode::OK);
    start_awaiting(&pair.fx.pool, &stale).await;
    assert!(!pair.main.runs(), "nobody asked for it");
    assert_eq!(pair.control(&pair.main, "Start").await.0, StatusCode::OK);
}

/// A person stops a fleet while its start after a boot is still being judged: it stays down.
#[tokio::test]
async fn a_stop_during_the_judgement_of_a_start_after_a_boot_holds() {
    let Some(pair) = Paired::off_and_stopped().await else {
        return;
    };
    let frame = booted(&pair.main);
    let held = pair.backup.agent.answers.clone().lock_owned().await;
    let before = *pair.backup.agent.asked.lock().unwrap();
    let stop = async {
        while *pair.backup.agent.asked.lock().unwrap() == before {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let (status, body) = pair.control(&pair.main, "Stop").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        drop(held);
    };
    tokio::join!(start_awaiting(&pair.fx.pool, &frame), stop);
    assert!(!pair.main.runs(), "stopped by a person");
}

/// A report made before a fleet was started and applied after it does not make the fleet one
/// that was last known to be stopped: the other one is not started beside it.
#[tokio::test]
async fn a_late_report_of_a_stop_does_not_outweigh_a_later_start() {
    let Some(pair) = Paired::off_and_stopped().await else {
        return;
    };
    let late = pair.main.report();
    assert_eq!(pair.control(&pair.main, "Start").await.0, StatusCode::OK);
    apply_frame(&pair.fx.pool, &late).await.unwrap();
    pair.main.agent.silent();
    assert!(!pair.runs_after_a_boot(&pair.backup).await, "beside it");
}

/// A fleet whose agent reports that it runs, but is not reached from here, runs: nobody's word
/// starts the other one beside it. Once it has not been heard for a while a person's does.
#[tokio::test]
async fn a_fleet_just_reported_running_is_not_taken_for_stopped_on_a_persons_word() {
    let Some(pair) = Paired::off_and_stopped().await else {
        return;
    };
    assert_eq!(pair.control(&pair.main, "Start").await.0, StatusCode::OK);
    apply_frame(&pair.fx.pool, &pair.main.report())
        .await
        .unwrap();
    pair.main.agent.silent();
    let (status, body) = pair
        .control_saying(&pair.backup, "Start", &[&pair.main])
        .await;
    refused(status, &body, RUNNING);
    assert_eq!(body["reason_params"]["by_report"], "true", "{body}");
    assert_eq!(body["reason_params"]["confirmable"], "false", "{body}");
    assert!(pair.said(&pair.backup).await.is_empty());

    // Its host is gone.
    pair.a_while_later().await;
    let (status, body) = pair.control(&pair.backup, "Start").await;
    refused(status, &body, UNKNOWN);
    assert_eq!(body["reason_params"]["confirmable"], "true", "{body}");
    let (status, body) = pair
        .control_saying(&pair.backup, "Start", &[&pair.main])
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// Both hosts come back after a power cut, automatic failover off: the fleet that ran is
/// started, whichever host reports first, and the other one is left to a person, also when
/// the one that ran does not come or is not to start on its own.
#[tokio::test]
async fn after_a_power_cut_the_fleet_that_ran_is_the_one_that_starts() {
    for backup_ran in [false, true] {
        for then in ["comes back", "comes back and stays down", "stays away"] {
            println!("the backup ran: {backup_ran}, and {then}");
            let Some(pair) = Paired::off_and_stopped().await else {
                return;
            };
            let (ran, other) = if backup_ran {
                (&pair.backup, &pair.main)
            } else {
                (&pair.main, &pair.backup)
            };
            assert_eq!(pair.control(ran, "Start").await.0, StatusCode::OK);
            pair.a_while_later().await;
            booted(other);
            let mut first = booted(ran);
            if then == "comes back and stays down" {
                pair.starts_on_its_own(ran, false).await;
                ran.stop();
                first = ran.report();
            }
            // Its first report does not hide that it ran.
            apply_frame(&pair.fx.pool, &first).await.unwrap();
            if then == "stays away" {
                ran.agent.silent();
                assert_eq!(pair.reports(other, 5).await, (true, false), "it may come");
                assert_eq!(pair.reports(other, 600).await, (false, false));
            } else {
                assert_eq!(pair.reports(other, 5).await, (false, false), "a person's");
                let starts = then == "comes back";
                assert_eq!(pair.reports(ran, 5).await, (false, starts));
            }
            assert!(!other.runs());
        }
    }
}

/// With automatic failover on the fleet that did not run waits for the one that did, but no
/// longer than a while: the line must not stand for a host that does not come back.
#[tokio::test]
async fn after_a_power_cut_a_pair_that_fails_over_waits_a_while_for_the_fleet_that_ran() {
    for comes_back in [true, false] {
        let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
            return;
        };
        pair.starts_on_its_own(&pair.main, true).await;
        pair.starts_on_its_own(&pair.backup, true).await;
        assert_eq!(pair.control(&pair.backup, "Stop").await.0, StatusCode::OK);
        booted(&pair.backup);
        booted(&pair.main);
        if comes_back {
            assert_eq!(pair.reports(&pair.backup, 5).await, (true, false));
            assert_eq!(pair.reports(&pair.main, 5).await, (false, true));
            assert_eq!(pair.reports(&pair.backup, 20).await, (false, true));
        } else {
            pair.main.agent.silent();
            assert_eq!(pair.reports(&pair.backup, 599).await, (true, false));
            assert_eq!(pair.reports(&pair.backup, 600).await, (false, true));
        }
    }
}

/// What two hosts that were down come to, by which of the two fleets ran last, which hosts come
/// back and in which order, and what a person does then: with automatic failover off never two
/// fleets, and none only where a person is to say so.
///
/// `ran` and `other` = the two fleets; `none known` = this server does not know which one ran,
/// `ran` being then just the first of the two.
#[tokio::test]
async fn what_two_hosts_that_were_down_come_to() {
    // How the two are set, what is known; then which run after ten minutes with both back, the
    // one that ran reporting first, then the other one first, only that one back, only the
    // other one back.
    const BY_THEMSELVES: [(&str, &str, [&str; 4]); 4] = [
        ("off", "ran", ["ran", "ran", "ran", "none"]),
        ("off", "none known", ["ran", "other", "none", "none"]),
        ("builtin", "ran", ["both", "both", "ran", "other"]),
        ("builtin", "none known", ["both", "both", "ran", "other"]),
    ];
    for (ha, known, expected) in BY_THEMSELVES {
        for (back, expected) in ["both", "both, other first", "ran", "other"]
            .into_iter()
            .zip(expected)
        {
            let case = format!("failover {ha}, known: {known}, back: {back}");
            println!("{case}");
            let Some(pair) = Paired::on(settings("builtin", "shared", 10)).await else {
                return;
            };
            if ha == "off" {
                pair.save(settings("off", "shared", 10)).await;
                pair.backup.stop();
                pair.install(&pair.main, pair.package).await;
                pair.main.stop();
                pair.install(&pair.backup, pair.package).await;
            }
            let (ran, other) = (&pair.main, &pair.backup);
            for host in [ran, other] {
                assert_eq!(pair.control(host, "Stop").await.0, StatusCode::OK);
                pair.starts_on_its_own(host, true).await;
            }
            if known == "ran" {
                assert_eq!(pair.control(ran, "Start").await.0, StatusCode::OK);
                pair.a_while_later().await;
            } else {
                sqlx::query("UPDATE sw_instances SET heard_running = NULL WHERE id = ANY($1)")
                    .bind([ran.install, other.install])
                    .execute(&pair.fx.pool)
                    .await
                    .unwrap();
            }
            booted(ran);
            booted(other);
            let come: &[&Host] = match back {
                "both" => &[ran, other],
                "both, other first" => &[other, ran],
                "ran" => {
                    other.agent.silent();
                    &[ran]
                }
                _ => {
                    ran.agent.silent();
                    &[other]
                }
            };
            let time_passes = async || {
                for uptime_secs in [5, 20, 600, 615] {
                    for host in come {
                        pair.reports(host, uptime_secs).await;
                    }
                }
            };
            let run = || match (ran.runs(), other.runs()) {
                (true, true) => "both",
                (true, false) => "ran",
                (false, true) => "other",
                (false, false) => "none",
            };
            time_passes().await;
            assert_eq!(run(), expected, "{case}");
            if ha != "off" {
                continue;
            }

            // A person starts the fleet that is down: beside one that runs nobody can, and where
            // none does it is all it takes.
            for host in [ran, other] {
                let absent = [ran, other]
                    .into_iter()
                    .find(|h| h.agent.program.lock().unwrap().is_none());
                let absent: Vec<&Host> = absent.into_iter().collect();
                if absent.iter().any(|h| h.install == host.install) {
                    continue;
                }
                let one_runs = run() != "none";
                let (status, body) = pair.control_saying(host, "Start", &absent).await;
                let started = status == StatusCode::OK;
                assert_eq!(started, !one_runs || host.runs(), "{case}: {body}");
            }
            assert!(["ran", "other"].contains(&run()), "{case}: {}", run());
            // And stops it: the other one does not start by itself then.
            time_passes().await;
            let up = if ran.runs() { ran } else { other };
            assert_eq!(pair.control(up, "Stop").await.0, StatusCode::OK);
            time_passes().await;
            assert_eq!(run(), "none", "{case}: stopped by a person");
        }
    }
}

const TAKES_OVER: &str = "fleet_pair.takes_over";
const HELD_LAST: &str = "fleet_pair.other_held_last";

impl Paired {
    /// The main held the lease of a pair with a database each, automatic failover was turned
    /// off, and the main drives alone since; the backup is stopped, on the settings from before.
    async fn turned_off() -> Option<Self> {
        let pair = Self::on(settings("builtin", "replicated", 10)).await?;
        pair.turn_off().await;
        Some(pair)
    }

    async fn turn_off(&self) {
        let mut lease = Lease::of(self).await;
        assert_eq!(lease.claim(&self.main, Uuid::new_v4()).await, "");
        lease.lapse().await;
        self.save_ok(settings("off", "replicated", 10)).await;
        self.backup.stop();
        self.install(&self.main, self.package).await;
        self.a_while_later().await;
    }

    async fn save_ok(&self, settings: Value) {
        let (status, body) = self.save(settings).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    /// A person starts the backup, having seen the main stopped.
    async fn start_the_backup_instead(&self) {
        let (status, body) = self
            .control_saying(&self.backup, "Start", &[&self.main])
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    /// The fleet the pair says a person had go on alone.
    async fn alone(&self) -> Value {
        self.read().await["alone_install_id"].clone()
    }

    /// The main's host is gone, the backup was started in its place and has the lease.
    async fn backup_took_over() -> Option<Self> {
        let pair = Self::turned_off().await?;
        pair.main.agent.silent();
        pair.start_the_backup_instead().await;
        let mut lease = Lease::of(&pair).await;
        lease.main_stays_silent().await;
        assert_eq!(lease.claim_unheard(&pair.backup).await, "");
        Some(pair)
    }
}

impl Lease<'_> {
    /// A new run of the fleet on `host`, which has heard no beat of the other one, claims.
    async fn claim_unheard(&mut self, host: &Host) -> String {
        let mut request = self.request(host, Uuid::new_v4()).await;
        request.peer_unheard = true;
        let answer = self.client.claim_lease(request).await;
        answer.unwrap().into_inner().reason
    }

    /// Run `epoch` on `host` renews, its own database a primary on `timeline`.
    async fn renew(&mut self, host: &Host, epoch: Uuid, timeline: u32, promoted: bool) {
        let claim = self.request(host, epoch).await;
        let request = witness_pb::RenewLeaseRequest {
            pair_id: claim.pair_id,
            fleet_epoch: claim.fleet_epoch,
            host: claim.host,
            ttl_ms: claim.ttl_ms,
            standby_db: witness_pb::StandbyDb::Behind as i32,
            own_db: Some(primary(timeline, promoted)),
            ..Default::default()
        };
        let answer = self.client.renew_lease(request).await.unwrap().into_inner();
        assert!(answer.granted, "{}", answer.reason);
    }
}

fn primary(timeline: u32, promoted: bool) -> witness_pb::OwnDb {
    witness_pb::OwnDb {
        role: witness_pb::DbRole::Primary as i32,
        timeline,
        promoted,
    }
}

/// With automatic failover off and a database each, the fleet a person starts in the place of
/// the one that drove is given the lease, whatever was last heard of its database. The person
/// is told that it takes over, and says that the other one is stopped.
#[tokio::test]
async fn the_fleet_a_person_starts_in_place_of_one_turned_off_is_given_the_lease() {
    for standby in ["synchronous", "behind"] {
        let Some(pair) = Paired::turned_off().await else {
            return;
        };
        pair.standby_is(standby).await;
        pair.main.agent.silent();
        let (status, body) = pair.control(&pair.backup, "Start").await;
        refused(status, &body, UNKNOWN);
        assert_eq!(body["reason_params"]["confirmable"], "true", "{body}");
        assert_eq!(body["reason_params"]["takes_over"], "true", "{body}");
        assert_eq!(pair.alone().await, Value::Null, "nothing started");

        pair.start_the_backup_instead().await;
        let said = pair.said(&pair.backup).await;
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0]["takes_over"], true, "{said:?}");
        let mut lease = Lease::of(&pair).await;
        lease.main_stays_silent().await;
        assert_eq!(lease.claim_unheard(&pair.backup).await, "", "{standby}");
        assert_eq!(pair.alone().await, json!(pair.backup.install));
    }
}

/// The fleet that took over dies and starts again, by its agent, after its host boots or by a
/// person: it goes on each time.
#[tokio::test]
async fn it_is_given_the_lease_again_after_it_dies() {
    let Some(pair) = Paired::backup_took_over().await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    lease.main_stays_silent().await;
    assert_eq!(lease.claim_unheard(&pair.backup).await, "", "its agent");
    pair.starts_on_its_own(&pair.backup, true).await;
    assert!(pair.runs_after_a_boot(&pair.backup).await);
    lease.main_stays_silent().await;
    assert_eq!(lease.claim_unheard(&pair.backup).await, "", "a boot");

    assert_eq!(pair.control(&pair.backup, "Stop").await.0, StatusCode::OK);
    let (status, body) = pair.control(&pair.backup, "Start").await;
    refused(status, &body, UNKNOWN);
    assert_eq!(
        body["reason_params"]["takes_over"], "false",
        "the last records are its own: {body}"
    );
    pair.start_the_backup_instead().await;
    lease.main_stays_silent().await;
    assert_eq!(lease.claim_unheard(&pair.backup).await, "", "a person");
}

/// An agent that says the fleet that drove is stopped does not say that its records are here:
/// the person is asked all the same.
#[tokio::test]
async fn a_start_that_takes_over_from_a_stopped_fleet_asks_first() {
    let Some(pair) = Paired::turned_off().await else {
        return;
    };
    pair.main.stop();
    let (status, body) = pair.control(&pair.backup, "Start").await;
    refused(status, &body, TAKES_OVER);
    for (param, value) in [
        ("confirmable", "true"),
        ("takes_over", "true"),
        ("by_report", "false"),
        ("former", "false"),
    ] {
        assert_eq!(body["reason_params"][param], value, "{param}: {body}");
    }
    assert_eq!(
        body["reason_params"]["other_install"],
        pair.main.install.to_string()
    );
    pair.start_the_backup_instead().await;
    let said = pair.said(&pair.backup).await;
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0]["takes_over"], true, "{said:?}");
}

/// A pair that fails over on its own left its standby to a person, as its database was behind.
/// Once failover is saved off the person starts it, the settings not having gone to either
/// host. One that still renews its lease keeps it.
#[tokio::test]
async fn a_standby_left_to_a_person_goes_on_once_failover_is_turned_off() {
    let Some(pair) = Paired::on(settings("builtin", "replicated", 10)).await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    let main = Uuid::new_v4();
    assert_eq!(lease.claim(&pair.main, main).await, "");
    pair.standby_is("behind").await;
    lease.main_stays_silent().await;
    assert_eq!(lease.claim_unheard(&pair.backup).await, BEHIND);

    pair.save_ok(settings("off", "replicated", 10)).await;
    pair.backup.stop();
    let (status, body) = pair
        .control_saying(&pair.backup, "Start", &[&pair.main])
        .await;
    refused(status, &body, RUNNING);
    assert_eq!(pair.alone().await, Value::Null);
    pair.main.agent.silent();
    pair.a_while_later().await;
    let (status, body) = pair.control(&pair.backup, "Start").await;
    refused(status, &body, UNKNOWN);
    assert_eq!(body["reason_params"]["takes_over"], "true", "{body}");

    pair.start_the_backup_instead().await;
    lease.renew(&pair.main, main, 1, false).await;
    assert_eq!(lease.claim_unheard(&pair.backup).await, "held");
    assert_eq!(pair.alone().await, Value::Null, "the main was not stopped");
    lease.main_stays_silent().await;
    assert_eq!(lease.claim_unheard(&pair.backup).await, BEHIND);

    pair.start_the_backup_instead().await;
    lease.main_stays_silent().await;
    assert_eq!(lease.claim_unheard(&pair.backup).await, "");
}

/// A backup nobody had go on is refused the lease beside a main turned off, as before, and is
/// not started after its host booted.
#[tokio::test]
async fn a_fleet_no_person_started_is_refused_as_before() {
    let Some(pair) = Paired::turned_off().await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    lease.main_stays_silent().await;
    assert_eq!(lease.claim_unheard(&pair.backup).await, SET_DIFFERENTLY);
    assert_eq!(pair.control(&pair.main, "Stop").await.0, StatusCode::OK);
    pair.starts_on_its_own(&pair.backup, true).await;
    assert!(!pair.runs_after_a_boot(&pair.backup).await);
    assert_eq!(pair.alone().await, Value::Null);
    assert_eq!(lease.claim_unheard(&pair.backup).await, SET_DIFFERENTLY);
}

/// What a person said of a pair's fleets does not outlast the other one driving again, by the
/// lease or without it: it would have the backup go on later without anybody being asked.
#[tokio::test]
async fn a_word_ends_when_the_other_host_drives_again() {
    // Neither host has the settings that turn failover off yet: the main takes its lease back.
    let Some(pair) = Paired::on(settings("builtin", "replicated", 10)).await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    pair.standby_is("behind").await;
    pair.save_ok(settings("off", "replicated", 10)).await;
    pair.backup.stop();
    pair.main.stop();
    pair.start_the_backup_instead().await;
    assert_eq!(pair.alone().await, json!(pair.backup.install));
    lease.main_stays_silent().await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    assert_eq!(pair.alone().await, Value::Null, "by the lease");
    pair.standby_is("behind").await;
    lease.main_stays_silent().await;
    assert_eq!(lease.claim_unheard(&pair.backup).await, BEHIND);

    // The backup was started but had no lease yet, and the main goes on after all.
    for by in ["a start", "an install", "a boot"] {
        let Some(pair) = Paired::turned_off().await else {
            return;
        };
        pair.main.stop();
        pair.start_the_backup_instead().await;
        assert_eq!(pair.control(&pair.backup, "Stop").await.0, StatusCode::OK);
        match by {
            "a start" => assert_eq!(pair.control(&pair.main, "Start").await.0, StatusCode::OK),
            "an install" => {
                pair.install(&pair.main, pair.package).await;
            }
            _ => {
                pair.starts_on_its_own(&pair.main, true).await;
                assert!(pair.runs_after_a_boot(&pair.main).await);
            }
        }
        assert_eq!(pair.alone().await, Value::Null, "{by}");
        let mut lease = Lease::of(&pair).await;
        lease.main_stays_silent().await;
        assert_eq!(
            lease.claim_unheard(&pair.backup).await,
            SET_DIFFERENTLY,
            "{by}"
        );
    }
}

/// A fleet that drives without the lease goes on only where the lease was last: the backup took
/// over and answered orders the main's database does not have. Once refused after a boot, the
/// main does not start by itself later either.
#[tokio::test]
async fn a_fleet_without_a_lease_starts_only_where_the_lease_was_last() {
    let Some(pair) = Paired::backup_took_over().await else {
        return;
    };
    pair.starts_on_its_own(&pair.main, true).await;
    assert_eq!(pair.control(&pair.backup, "Stop").await.0, StatusCode::OK);
    pair.main.stop();
    let (status, body) = pair
        .control_saying(&pair.main, "Restart", &[&pair.backup])
        .await;
    refused(status, &body, HELD_LAST);
    assert_eq!(body["reason_params"]["confirmable"], "false", "{body}");
    assert_eq!(
        body["reason_params"]["other_install"],
        pair.backup.install.to_string()
    );
    pair.refuses(&pair.main, HELD_LAST).await;
    booted(&pair.main);
    assert_eq!(pair.reports(&pair.main, 5).await, (false, false), "over");
    assert_eq!(pair.reports(&pair.main, 9).await, (false, false));
    let (status, body) = pair.control(&pair.backup, "Start").await;
    assert_eq!(status, StatusCode::OK, "the one to go on: {body}");
    booted(&pair.main);
    assert_eq!(pair.reports(&pair.main, 5).await, (false, false));
    assert_eq!(pair.control(&pair.backup, "Stop").await.0, StatusCode::OK);
    assert_eq!(pair.reports(&pair.main, 9).await, (false, false), "over");
    assert!(!pair.main.runs());

    // Turning failover off on the host that stood by has the same gap.
    let Some(pair) = Paired::on(settings("builtin", "replicated", 10)).await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    pair.save_ok(settings("off", "replicated", 10)).await;
    pair.main.stop();
    pair.backup.stop();
    pair.refuses(&pair.backup, HELD_LAST).await;
    pair.install(&pair.main, pair.package).await;
}

/// Failover is turned on again while the fleet that took over drives on: the old main is
/// installed beside it, stands by, and its database is rejoined.
#[tokio::test]
async fn turned_on_again_the_old_main_comes_back_as_the_standby() {
    let Some(pair) = Paired::backup_took_over().await else {
        return;
    };
    pair.main.stop();
    pair.save_ok(settings("builtin", "replicated", 10)).await;
    pair.install(&pair.main, pair.package).await;
    let mut lease = Lease::of(&pair).await;
    lease.main_stays_silent().await;
    let backup = Uuid::new_v4();
    assert_eq!(lease.claim(&pair.backup, backup).await, "");
    // Its promotion is judged by its first renewals.
    sqlx::query("UPDATE fleet_pairs SET lease_db = 'pending' WHERE id = $1")
        .bind(pair.pair)
        .execute(&pair.fx.pool)
        .await
        .unwrap();
    lease.renew(&pair.backup, backup, 2, true).await;
    for _ in 0..2 {
        let mut request = lease.request(&pair.main, Uuid::new_v4()).await;
        request.own_db = Some(primary(1, false));
        lease.renew(&pair.backup, backup, 2, false).await;
        let answer = lease.client.claim_lease(request).await;
        assert_eq!(answer.unwrap().into_inner().reason, "held");
    }
    let rejoins: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT timeline_from, timeline_to FROM fleet_pair_events
          WHERE pair_id = $1 AND kind = 'rejoin'",
    )
    .bind(pair.pair)
    .fetch_all(&pair.fx.pool)
    .await
    .unwrap();
    assert_eq!(rejoins, [(1, 2)]);
}

/// A pair turned off, undone and made again goes on from the host that held its lease last.
/// The word that had that one go on is not carried over: it was stopped to undo the pair, and
/// a person starts it again. When just the other fleet drove meanwhile, it is the one to go on.
#[tokio::test]
async fn a_pair_turned_off_and_made_again_goes_on_where_its_lease_was_last() {
    for main_ran in [false, true] {
        let on = settings("builtin", "replicated", 10);
        let Some((mut pair, _db)) = Paired::alone_on(on).await else {
            return;
        };
        pair.turn_off().await;
        pair.main.stop();
        pair.start_the_backup_instead().await;
        let mut lease = Lease::of(&pair).await;
        lease.main_stays_silent().await;
        assert_eq!(lease.claim_unheard(&pair.backup).await, "");
        pair.backup.stop();
        pair.undo().await;
        if main_ran {
            pair.start_instead_of(&pair.main, &pair.backup).await;
            pair.main.stop();
        }
        pair.make_again(false).await;
        assert_eq!(pair.alone().await, Value::Null);
        // It is on the settings the backup still has.
        pair.save_ok(settings("off", "replicated", 10)).await;
        let (status, body) = pair.control(&pair.main, "Start").await;
        if main_ran {
            assert_eq!(status, StatusCode::OK, "it is the last that drove: {body}");
            continue;
        }
        refused(status, &body, TAKES_OVER);
        let (status, body) = pair.control(&pair.backup, "Start").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let mut lease = Lease::of(&pair).await;
        assert_eq!(lease.claim_unheard(&pair.backup).await, "");
    }
}

fn param(body: &Value, name: &str) -> String {
    body["reason_params"][name]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Asserts a refusal with `code` that says where the last records are, and whether a person's
/// word lets it through.
fn asks(answer: &(StatusCode, Value), code: &str, last_records: &str, confirmable: bool) {
    let (status, body) = answer;
    refused(*status, body, code);
    assert_eq!(param(body, "last_records"), last_records, "{body}");
    assert_eq!(param(body, "takes_over"), "true", "{body}");
    assert_eq!(
        param(body, "confirmable"),
        confirmable.to_string(),
        "{body}"
    );
}

impl Paired {
    /// A pair in a database of its own whose backup took over from the main and holds the
    /// lease; the main is stopped, and was last told to run without a lease.
    async fn took_over_alone() -> Option<(Self, common::ScratchDb)> {
        let (pair, db) = Self::alone_on(settings("builtin", "replicated", 10)).await?;
        pair.turn_off().await;
        pair.main.stop();
        pair.start_the_backup_instead().await;
        let mut lease = Lease::of(&pair).await;
        lease.main_stays_silent().await;
        assert_eq!(lease.claim_unheard(&pair.backup).await, "");
        Some((pair, db))
    }

    async fn host_of(&self, host: &Host) -> String {
        sqlx::query_scalar("SELECT host_name FROM sw_instances WHERE id = $1")
            .bind(host.install)
            .fetch_one(&self.fx.pool)
            .await
            .unwrap()
    }

    async fn holder(&self) -> String {
        let read = self.read().await;
        read["holder_host"].as_str().unwrap_or_default().to_owned()
    }

    async fn start(&self, host: &Host) -> (StatusCode, Value) {
        self.control(host, "Start").await
    }

    /// Starts `host`, the other one having been seen stopped.
    async fn start_instead_of(&self, host: &Host, other: &Host) {
        let (status, body) = self.control_saying(host, "Start", &[other]).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    /// `host`'s agent reports what it holds.
    async fn heard(&self, host: &Host) {
        apply_frame(&self.fx.pool, &host.report()).await.unwrap();
    }
}

/// Failover was saved on again after the backup took over, and the pair undone and made again
/// before the main had it installed. That the main was told to run without a lease is from when
/// it drove: it has not run since, and the backup has the last records.
#[tokio::test]
async fn a_pair_made_again_goes_on_from_the_fleet_that_drove_last_whatever_the_other_was_told() {
    for swapped in [false, true] {
        let Some((mut pair, _db)) = Paired::took_over_alone().await else {
            return;
        };
        pair.save_ok(settings("builtin", "replicated", 10)).await;
        pair.backup.stop();
        pair.undo().await;
        pair.make_again(swapped).await;
        assert_eq!(
            pair.holder().await,
            pair.host_of(&pair.backup).await,
            "{swapped}"
        );
        asks(&pair.start(&pair.main).await, TAKES_OVER, "other", true);
        pair.install(&pair.main, pair.package).await;
        let mut lease = Lease::of(&pair).await;
        assert_eq!(lease.claim_unheard(&pair.main).await, BEHIND);
        assert_eq!(lease.claim_unheard(&pair.backup).await, "");
    }
}

/// The host of the fleet that took over is lost for good: the old main is started on a person's
/// word, whatever is saved and whatever the lost one was given. From then on the last records
/// are its own, and the other one, back again, is the one to be asked about.
#[tokio::test]
async fn the_old_main_goes_on_once_the_fleet_that_took_over_is_lost() {
    for (installed_off, saved) in [
        (true, settings("off", "replicated", 10)),
        (true, settings("off", "shared", 10)),
        (true, settings("builtin", "replicated", 10)),
        (false, settings("off", "replicated", 10)),
    ] {
        println!("installed: {installed_off}, saved: {saved}");
        let Some(pair) = Paired::backup_took_over().await else {
            return;
        };
        pair.main.stop();
        let mut lease = Lease::of(&pair).await;
        let last = Uuid::new_v4();
        lease.main_stays_silent().await;
        assert_eq!(lease.claim(&pair.backup, last).await, "");
        if installed_off {
            pair.install(&pair.backup, pair.package).await;
        }
        pair.save_ok(saved).await;
        pair.backup.agent.silent();
        pair.a_while_later().await;
        lease.main_stays_silent().await;

        asks(&pair.start(&pair.main).await, UNKNOWN, "other", true);
        let said = pair.said(&pair.main).await.len();
        pair.start_instead_of(&pair.main, &pair.backup).await;
        assert_eq!(pair.said(&pair.main).await.len(), said + 1);
        let read = pair.read().await;
        assert_eq!(read["holder_host"], pair.host_of(&pair.main).await);
        assert_eq!(read["held"], false, "the lost run is let go");
        let claim = lease.request(&pair.backup, last).await;
        let renewal = witness_pb::RenewLeaseRequest {
            pair_id: claim.pair_id,
            fleet_epoch: claim.fleet_epoch,
            host: claim.host,
            ttl_ms: claim.ttl_ms,
            ..Default::default()
        };
        let answer = lease.client.renew_lease(renewal).await.unwrap();
        assert_eq!(answer.into_inner().reason, "not_holder");

        // The main goes on by itself now, and the other one does not.
        pair.starts_on_its_own(&pair.main, true).await;
        assert!(pair.runs_after_a_boot(&pair.main).await);
        pair.save_ok(settings("off", "replicated", 10)).await;
        pair.starts_on_its_own(&pair.backup, true).await;
        pair.main.stop();
        assert!(!pair.runs_after_a_boot(&pair.backup).await);
        let restart = pair.control(&pair.backup, "Restart").await;
        asks(&restart, HELD_LAST, "other", false);
        asks(&pair.start(&pair.backup).await, TAKES_OVER, "other", true);
    }
}

/// A holder that still renews its lease runs, also when its agent does not answer: nobody's word
/// starts the other one beside it.
#[tokio::test]
async fn a_holder_that_renews_is_not_replaced_on_a_persons_word() {
    let Some(pair) = Paired::backup_took_over().await else {
        return;
    };
    pair.main.stop();
    pair.backup.agent.silent();
    pair.a_while_later().await;
    let mut lease = Lease::of(&pair).await;
    lease.main_stays_silent().await;
    assert_eq!(lease.claim(&pair.backup, Uuid::new_v4()).await, "");
    let (status, body) = pair
        .control_saying(&pair.main, "Start", &[&pair.backup])
        .await;
    refused(status, &body, RUNNING);
    assert_eq!(param(&body, "by_report"), "true", "{body}");
    assert_eq!(pair.holder().await, pair.host_of(&pair.backup).await);
}

/// The pair is undone after the backup took over. The main is still started on a person's word
/// only, and once. Two that go their own ways are not asked about for good.
#[tokio::test]
async fn once_undone_a_fleet_without_the_last_records_asks_once() {
    let Some((pair, _db)) = Paired::took_over_alone().await else {
        return;
    };
    pair.backup.stop();
    pair.undo().await;
    pair.starts_on_its_own(&pair.main, true).await;
    assert!(!pair.runs_after_a_boot(&pair.main).await);
    let restart = pair.control(&pair.main, "Restart").await;
    asks(&restart, HELD_LAST, "other", false);
    let install = pair.ask(pair.main.install, pair.package).await;
    asks(&install, TAKES_OVER, "other", true);
    asks(&pair.start(&pair.main).await, TAKES_OVER, "other", true);
    pair.start_instead_of(&pair.main, &pair.backup).await;
    let said = pair.said(&pair.main).await;
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0]["takes_over"], true, "{said:?}");
    pair.main.stop();
    assert_eq!(pair.start(&pair.main).await.0, StatusCode::OK, "its own");

    // The backup is told to run alone as well: the main has the last records now.
    pair.main.stop();
    let install = pair.ask(pair.backup.install, pair.package).await;
    asks(&install, TAKES_OVER, "other", true);
    let (status, body) = pair.install_saying(&pair.backup, &[&pair.main]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for _ in 0..2 {
        for host in [&pair.main, &pair.backup] {
            assert_eq!(pair.start(host).await.0, StatusCode::OK, "side by side");
        }
    }
}

/// Both fleets drove while the pair was undone, so nobody can tell whose records are the later
/// ones: made again and turned off, the pair asks whichever is started, until one was.
#[tokio::test]
async fn a_pair_made_again_after_both_drove_asks_whichever_is_started() {
    for first in ["main", "backup"] {
        let Some((mut pair, _db)) = Paired::took_over_alone().await else {
            return;
        };
        pair.backup.stop();
        pair.undo().await;
        pair.start_instead_of(&pair.main, &pair.backup).await;
        pair.main.stop();
        let (status, body) = pair.install_saying(&pair.backup, &[&pair.main]).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        pair.backup.stop();
        pair.make_again(false).await;
        assert_eq!(pair.holder().await, "", "nobody can tell");
        pair.save_ok(settings("off", "replicated", 10)).await;
        for host in [&pair.main, &pair.backup] {
            asks(&pair.start(host).await, TAKES_OVER, "unknown", true);
            let restart = pair.control(host, "Restart").await;
            asks(&restart, HELD_LAST, "unknown", false);
        }
        let (one, other) = if first == "main" {
            (&pair.main, &pair.backup)
        } else {
            (&pair.backup, &pair.main)
        };
        pair.start_instead_of(one, other).await;
        assert_eq!(pair.holder().await, pair.host_of(one).await);
        one.stop();
        assert_eq!(pair.start(one).await.0, StatusCode::OK, "known now");
        one.stop();
        asks(&pair.start(other).await, TAKES_OVER, "other", true);
    }
}

/// A pair made of two fleets that each ran alone before, and turned off from the start: nobody
/// can tell which of them has the records that matter, and a person says so once. Where the
/// other one was never heard of there is nothing to ask.
#[tokio::test]
async fn a_new_pair_turned_off_asks_only_when_the_other_fleet_ran_last() {
    for ran in [false, true] {
        let Some(pair) = paired().await else {
            return;
        };
        if ran {
            pair.backup
                .agent
                .sees(agent_pb::SoftwareState::SoftwareRunning);
            pair.heard(&pair.backup).await;
        }
        pair.backup.stop();
        pair.heard(&pair.backup).await;
        pair.save_ok(settings("off", "replicated", 10)).await;
        if ran {
            let install = pair.ask(pair.main.install, pair.package).await;
            asks(&install, HELD_LAST, "other", false);
            asks(&pair.start(&pair.main).await, TAKES_OVER, "other", true);
            pair.start_instead_of(&pair.main, &pair.backup).await;
        }
        pair.install(&pair.main, pair.package).await;
        assert_eq!(pair.holder().await, pair.host_of(&pair.main).await);
        // The one that drives alone vouches for its own database.
        pair.main.stop();
        asks(&pair.start(&pair.backup).await, TAKES_OVER, "other", true);
        pair.install(&pair.main, pair.package).await;
    }
}

/// A main that drives by itself is made one of a pair turned off from the start. Saving that
/// changes nothing for it: it is started again, after a power cut too, and takes its install.
/// That the other fleet once ran, or is known to be stopped, does not make its records the last.
#[tokio::test]
async fn a_main_that_drives_when_its_pair_is_saved_off_goes_on_unasked() {
    for ran_once in [false, true] {
        let Some(pair) = paired().await else {
            return;
        };
        if ran_once {
            pair.backup
                .agent
                .sees(agent_pb::SoftwareState::SoftwareRunning);
            pair.heard(&pair.backup).await;
            pair.a_while_later().await;
        }
        pair.backup.stop();
        pair.heard(&pair.backup).await;
        pair.main
            .agent
            .sees(agent_pb::SoftwareState::SoftwareRunning);
        pair.heard(&pair.main).await;
        pair.save_ok(settings("off", "replicated", 10)).await;
        let (status, body) = pair.control(&pair.main, "Restart").await;
        assert_eq!(status, StatusCode::OK, "{ran_once}: {body}");
        pair.starts_on_its_own(&pair.main, true).await;
        assert!(pair.runs_after_a_boot(&pair.main).await, "{ran_once}");
        // Its host was off for a while, and the other fleet runs, as it did before the pair.
        pair.a_while_later().await;
        pair.backup
            .agent
            .sees(agent_pb::SoftwareState::SoftwareRunning);
        pair.heard(&pair.backup).await;
        assert!(pair.runs_after_a_boot(&pair.main).await, "{ran_once}");
        pair.backup.stop();
        pair.heard(&pair.main).await;
        pair.install(&pair.main, pair.package).await;
        assert_eq!(pair.holder().await, pair.host_of(&pair.main).await);
    }
}

/// The main drove all along and the pair is undone. Its old backup is given to something else
/// while the main runs: nothing is to be stopped for it, and both start after a power cut.
#[tokio::test]
async fn once_undone_the_backup_goes_its_own_way_beside_the_running_main() {
    let on = settings("builtin", "replicated", 10);
    let Some((pair, _db)) = Paired::alone_on(on).await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
    lease.lapse().await;
    pair.main.stop();
    pair.backup.stop();
    pair.undo().await;
    pair.install(&pair.main, pair.package).await;
    pair.heard(&pair.main).await;
    pair.main.agent.silent();
    let install = pair.ask(pair.backup.install, pair.package).await;
    asks(&install, RUNNING, "other", false);
    pair.main
        .agent
        .sees(agent_pb::SoftwareState::SoftwareRunning);
    pair.install(&pair.backup, pair.package).await;
    assert_eq!(pair.said(&pair.backup).await.len(), 0, "nobody was asked");
    pair.a_while_later().await;
    for host in [&pair.backup, &pair.main] {
        pair.starts_on_its_own(host, true).await;
        assert!(pair.runs_after_a_boot(host).await);
    }
}

/// The backup has the lease on a person's word, and keeps it over a start of its own whatever is
/// heard of the main: a failed install that was to bring it back, one nobody heard the end of, or
/// that it came back driving and was stopped as the alarm says. The two installs raise no alarm,
/// as the main never drove.
#[tokio::test]
async fn a_backup_that_has_the_lease_keeps_it_whatever_is_heard_of_the_main() {
    for how in ["install fails", "install unheard", "came back"] {
        let Some(pair) = Paired::backup_took_over().await else {
            return;
        };
        let mut lease = Lease::of(&pair).await;
        lease.main_stays_silent().await;
        let run = Uuid::new_v4();
        assert_eq!(lease.claim(&pair.backup, run).await, "", "{how}");
        if how == "came back" {
            pair.main
                .agent
                .sees(agent_pb::SoftwareState::SoftwareRunning);
            pair.heard(&pair.main).await;
            assert_eq!(lease.told(&pair.backup, run, &[]).await[0].1, "active");
            assert_eq!(pair.control(&pair.main, "Stop").await.0, StatusCode::OK);
            assert_eq!(lease.told(&pair.backup, run, &[]).await[0].1, "over");
            pair.save_ok(settings("builtin", "replicated", 10)).await;
            *pair.main.agent.fails.lock().unwrap() = true;
            let (status, _) = pair.ask(pair.main.install, pair.package).await;
            assert_ne!(status, StatusCode::OK, "{how}");
            assert_eq!(lease.told(&pair.backup, run, &[]).await[0].1, "over");
        } else {
            pair.main.stop();
            pair.save_ok(settings("builtin", "replicated", 10)).await;
            *pair.main.agent.fails.lock().unwrap() = how == "install fails";
            *pair.main.agent.unheard.lock().unwrap() = how == "install unheard";
            let (status, _) = pair.ask(pair.main.install, pair.package).await;
            assert_ne!(status, StatusCode::OK, "{how}");
            assert_eq!(lease.told(&pair.backup, run, &[]).await, [], "{how}");
            if how == "install unheard" {
                // It went through, and the main waits as the standby.
                pair.main
                    .agent
                    .sees(agent_pb::SoftwareState::SoftwareRunning);
            }
            for _ in 0..2 {
                pair.heard(&pair.main).await;
                assert_eq!(lease.told(&pair.backup, run, &[]).await, [], "{how}");
                pair.a_while_later().await;
            }
        }
        lease.main_stays_silent().await;
        assert_eq!(lease.claim_unheard(&pair.backup).await, "", "{how}");
    }
}

/// Both fleets drove while the pair was undone, and it is made again with failover on: the main
/// goes first, and nothing is rewound onto its database, as the other one may have later records.
#[tokio::test]
async fn the_first_holder_of_a_pair_made_again_after_both_drove_vouches_for_no_database() {
    let Some(pair) = Paired::on(settings("builtin", "replicated", 10)).await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    for (generation, stands) in [(2, "pending"), (0, "pending_retaken")] {
        sqlx::query(
            "UPDATE fleet_pairs SET holder_host = NULL, holder_epoch = NULL, generation = $2
              WHERE id = $1",
        )
        .bind(pair.pair)
        .bind(i64::from(generation))
        .execute(&pair.fx.pool)
        .await
        .unwrap();
        assert_eq!(lease.claim(&pair.main, Uuid::new_v4()).await, "");
        let lease_db: String = sqlx::query_scalar("SELECT lease_db FROM fleet_pairs WHERE id = $1")
            .bind(pair.pair)
            .fetch_one(&pair.fx.pool)
            .await
            .unwrap();
        assert_eq!(lease_db, stands, "{generation}");
    }
}

/// The fleet a person said was stopped is reported to run: what was said is over, and does not
/// have the backup go on later without a question.
#[tokio::test]
async fn a_word_ends_when_the_other_fleet_is_heard_to_run() {
    let Some(pair) = Paired::turned_off().await else {
        return;
    };
    pair.main.agent.silent();
    pair.start_the_backup_instead().await;
    assert_eq!(pair.control(&pair.backup, "Stop").await.0, StatusCode::OK);
    pair.main
        .agent
        .sees(agent_pb::SoftwareState::SoftwareRunning);
    pair.heard(&pair.main).await;
    assert_eq!(pair.alone().await, Value::Null);
    assert_eq!(pair.control(&pair.main, "Stop").await.0, StatusCode::OK);
    let restart = pair.control(&pair.backup, "Restart").await;
    asks(&restart, HELD_LAST, "other", false);
    asks(&pair.start(&pair.backup).await, TAKES_OVER, "other", true);
}

impl Lease<'_> {
    /// Run `epoch` on `host` renews, having raised `acked`; what it is told of the other fleet:
    /// the number of the notice, its state and the two hosts.
    async fn told(
        &mut self,
        host: &Host,
        epoch: Uuid,
        acked: &[i64],
    ) -> Vec<(i64, String, String, String)> {
        let claim = self.request(host, epoch).await;
        let request = witness_pb::RenewLeaseRequest {
            pair_id: claim.pair_id,
            fleet_epoch: claim.fleet_epoch,
            host: claim.host,
            ttl_ms: claim.ttl_ms,
            acked_notices: acked.to_vec(),
            ..Default::default()
        };
        let answer = self.client.renew_lease(request).await.unwrap().into_inner();
        assert!(answer.granted, "{}", answer.reason);
        answer
            .notices
            .into_iter()
            .filter(|n| n.code == "fleet_pair_both_drive")
            .map(|n| {
                let of = |name: &str| n.params[name].clone();
                (n.id, of("state"), of("host"), of("other_host"))
            })
            .collect()
    }
}

/// The main was cut off and not stopped, as was said: back again it drives beside the backup.
/// The holder is told, once, and told when it is over: when the main is heard to have stopped,
/// not when it is not heard any more.
#[tokio::test]
async fn the_holder_is_told_that_the_other_fleet_drives_beside_it() {
    let Some(pair) = Paired::backup_took_over().await else {
        return;
    };
    let (main, backup) = (
        pair.host_of(&pair.main).await,
        pair.host_of(&pair.backup).await,
    );
    let mut lease = Lease::of(&pair).await;
    lease.main_stays_silent().await;
    let run = Uuid::new_v4();
    assert_eq!(lease.claim(&pair.backup, run).await, "");
    assert_eq!(lease.told(&pair.backup, run, &[]).await, []);

    let mut last = 0;
    for again in [false, true] {
        pair.main
            .agent
            .sees(agent_pb::SoftwareState::SoftwareRunning);
        pair.heard(&pair.main).await;
        let told = lease.told(&pair.backup, run, &[]).await;
        let [(id, state, host, other)] = told.as_slice() else {
            panic!("{again}: {told:?}");
        };
        assert_eq!((state.as_str(), host, other), ("active", &backup, &main));
        assert!(*id > last, "a notice is handed on once by its number");
        assert_eq!(lease.told(&pair.backup, run, &[*id]).await, [], "raised");

        pair.a_while_later().await;
        assert_eq!(lease.told(&pair.backup, run, &[]).await, [], "not heard");
        assert_eq!(pair.control(&pair.main, "Stop").await.0, StatusCode::OK);
        let told = lease.told(&pair.backup, run, &[]).await;
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].1, "over");
        last = told[0].0;
        assert_eq!(lease.told(&pair.backup, run, &[last]).await, []);
    }

    // As the standby of a pair that fails over again it may run beside the holder.
    pair.save_ok(settings("builtin", "replicated", 10)).await;
    pair.install(&pair.main, pair.package).await;
    pair.heard(&pair.main).await;
    assert_eq!(lease.told(&pair.backup, run, &[]).await, []);
}

/// The alarm ends with the run of the holder that raised it. The holder's next run is told of the
/// other fleet anew, also when that one is not heard any more.
#[tokio::test]
async fn a_holder_that_starts_again_is_told_again_that_the_other_fleet_drives() {
    let Some(pair) = Paired::backup_took_over().await else {
        return;
    };
    let mut lease = Lease::of(&pair).await;
    lease.main_stays_silent().await;
    let run = Uuid::new_v4();
    assert_eq!(lease.claim(&pair.backup, run).await, "");
    pair.main
        .agent
        .sees(agent_pb::SoftwareState::SoftwareRunning);
    pair.heard(&pair.main).await;
    let told = lease.told(&pair.backup, run, &[]).await;
    assert_eq!(told.len(), 1, "{told:?}");
    let first = told[0].0;
    assert_eq!(lease.told(&pair.backup, run, &[first]).await, [], "raised");

    pair.a_while_later().await;
    // The holder's run ends, and its agent starts it again.
    lease.main_stays_silent().await;
    let next = Uuid::new_v4();
    assert_eq!(lease.claim(&pair.backup, next).await, "");
    let told = lease.told(&pair.backup, next, &[]).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].1, "active");
    assert!(told[0].0 > first, "a notice of its own");
    assert_eq!(lease.told(&pair.backup, next, &[told[0].0]).await, []);
}

/// The stopped main is given the settings of a pair that fails over again, which is how it comes
/// back as the standby. While that is under way it counts as running, and drives nothing.
#[tokio::test]
async fn an_install_that_brings_the_other_fleet_back_is_not_taken_for_it_driving() {
    let Some(pair) = Paired::backup_took_over().await else {
        return;
    };
    pair.main.stop();
    let mut lease = Lease::of(&pair).await;
    lease.main_stays_silent().await;
    let run = Uuid::new_v4();
    assert_eq!(lease.claim(&pair.backup, run).await, "");
    pair.save_ok(settings("builtin", "replicated", 10)).await;

    let gate = pair.main.agent.gate.clone().lock_owned().await;
    let installs = pair.main.agent.installs.clone();
    let before = installs.lock().unwrap().len();
    let install = pair.ask(pair.main.install, pair.package);
    let meanwhile = async {
        while installs.lock().unwrap().len() == before {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let told = lease.told(&pair.backup, run, &[]).await;
        drop(gate);
        told
    };
    let ((status, body), told) = tokio::join!(install, meanwhile);
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(told, []);
    assert_eq!(lease.told(&pair.backup, run, &[]).await, []);
}

/// How the main comes to be asked about, in the table below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stand {
    /// Turned off, and the main told so.
    Off,
    /// Saved off, neither host told yet.
    SavedOff,
    /// Undone, both told to run alone.
    Undone,
    /// Undone and made again, and turned off.
    MadeAgain,
}

impl Paired {
    /// Puts the pair into `stand` with the last records where `last` says: `here` = with the
    /// main; `new` = the backup never drove. Both fleets are stopped.
    async fn put(&mut self, stand: Stand, last: &str) {
        let pool = self.fx.pool.clone();
        let (main, backup) = (self.main.install, self.backup.install);
        let hosts = [
            self.host_of(&self.main).await,
            self.host_of(&self.backup).await,
        ];
        let sent = |ha: &str, other: Uuid| {
            json!({ "ha": ha, "ha_db": "replicated", "lease_ttl_secs": 10,
                    "pair_id": self.pair, "other": other, "landed": true })
        };
        let (of_main, of_backup) = match stand {
            Stand::Off | Stand::MadeAgain => ("off", "builtin"),
            Stand::SavedOff => ("builtin", "builtin"),
            Stand::Undone => ("off", "off"),
        };
        let holder = match last {
            "here" => Some(main),
            "other" => Some(backup),
            _ => None,
        };
        let generation = if last == "new" { 0 } else { 2 };
        let left = json!({
            "pair_id": self.pair, "ha": "off", "ha_db": "replicated", "holder": holder,
            "generation": generation, "standby_db": "unknown", "lease_db": "pending",
            "lease_timeline": null, "started": stand == Stand::MadeAgain && last == "unknown",
        });
        for (install, ha, other) in [(main, of_main, backup), (backup, of_backup, main)] {
            sqlx::query(
                "UPDATE sw_instances
                    SET fleet_pair_sent = $2, fleet_pair_left = $3, heard_running = false,
                        heard_running_at = NULL, last_ran_at = NULL
                  WHERE id = $1",
            )
            .bind(install)
            .bind(sent(ha, other))
            .bind(matches!(stand, Stand::Undone | Stand::MadeAgain).then_some(&left))
            .execute(&pool)
            .await
            .unwrap();
        }
        sqlx::query("DELETE FROM fleet_pairs WHERE main_install_id = $1")
            .bind(main)
            .execute(&pool)
            .await
            .unwrap();
        match stand {
            Stand::Undone => {}
            Stand::MadeAgain => {
                self.make_again(false).await;
                self.save_ok(settings("off", "replicated", 10)).await;
            }
            Stand::Off | Stand::SavedOff => {
                sqlx::query(
                    "INSERT INTO fleet_pairs
                        (id, name, main_host, backup_host, main_install_id, backup_install_id,
                         ha, ha_db, lease_ttl_secs, holder_host, generation)
                     VALUES ($1, $2, $3, $4, $5, $6, 'off', 'replicated', 10, $7, $8)",
                )
                .bind(self.pair)
                .bind(name("pair"))
                .bind(&hosts[0])
                .bind(&hosts[1])
                .bind(main)
                .bind(backup)
                .bind(holder.map(|h| &hosts[usize::from(h == backup)]))
                .bind(generation)
                .execute(&pool)
                .await
                .unwrap();
            }
        }
        self.main.stop();
        self.backup.stop();
    }
}

/// One rule for every way a fleet with a database of its own comes to be started, beside one
/// that drove without a lease or may have: it goes on without a question only where the last
/// records are known to be its own or the other one never drove. Otherwise a person is asked,
/// and where nobody is there to ask it is not started.
#[tokio::test]
async fn a_fleet_not_known_to_have_the_last_records_is_started_on_a_persons_word_only() {
    let on = settings("builtin", "replicated", 10);
    let Some((mut pair, _db)) = Paired::alone_on(on).await else {
        return;
    };
    pair.starts_on_its_own(&pair.main, true).await;
    for stand in [Stand::Off, Stand::SavedOff, Stand::Undone, Stand::MadeAgain] {
        for last in ["here", "other", "unknown", "new"] {
            for other in ["stopped", "silent", "runs"] {
                for action in ["Start", "Restart", "Install", "Boot"] {
                    let case = format!("{stand:?}, {last}, the other {other}: {action}");
                    pair.put(stand, last).await;
                    match other {
                        "stopped" => {}
                        "silent" => pair.backup.agent.silent(),
                        _ => pair
                            .backup
                            .agent
                            .sees(agent_pb::SoftwareState::SoftwareRunning),
                    }
                    let known = ["here", "new"].contains(&last);
                    if action == "Boot" {
                        booted(&pair.main);
                        let (waits, runs) = pair.reports(&pair.main, 5).await;
                        if known {
                            assert!(runs || other != "stopped", "{case}");
                        } else {
                            assert!(!runs && !waits, "{case}");
                        }
                        continue;
                    }
                    let ask = async |stopped: &[&Host]| match action {
                        "Install" => pair.install_saying(&pair.main, stopped).await,
                        verb => pair.control_saying(&pair.main, verb, stopped).await,
                    };
                    let (status, body) = ask(&[]).await;
                    if known {
                        assert!(status == StatusCode::OK || other != "stopped", "{case}");
                        if status != StatusCode::OK {
                            assert_eq!(param(&body, "last_records"), "here", "{case}: {body}");
                        }
                        continue;
                    }
                    let person = action == "Start" || action == "Install" && stand == Stand::Undone;
                    let code = match other {
                        _ if !person => HELD_LAST,
                        "stopped" => TAKES_OVER,
                        "silent" => UNKNOWN,
                        _ => RUNNING,
                    };
                    println!("{case}: {}", body["reason_code"]);
                    asks(&(status, body), code, last, person && other != "runs");
                    let (status, body) = ask(&[&pair.backup]).await;
                    assert_eq!(
                        status == StatusCode::OK,
                        person && other != "runs",
                        "{case}, on a word: {body}"
                    );
                    if status == StatusCode::OK && action == "Start" {
                        // The last records are its own from now on.
                        pair.main.stop();
                        pair.backup.stop();
                        let (status, body) = pair.control(&pair.main, "Restart").await;
                        assert_eq!(status, StatusCode::OK, "{case}, again: {body}");
                    }
                }
            }
        }
    }
}

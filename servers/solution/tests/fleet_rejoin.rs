//! The witness settles a pair's databases: it judges the old primary from the fleets'
//! reports and has that host's agent rejoin it, and it leaves to a person what it cannot
//! place. See ADR-081 D9 and ADR-083.
//!
//! A real witness on a free port and a fake agent that answers `Exec` with the outcome
//! line `fleet-serve db-rejoin` prints; the pair is stored as saving a solution's two
//! fleet installs leaves it.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@127.0.0.1:5432/probe_solution_test
//! cargo test -p probe-solution-server --test fleet_rejoin
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use probe_proto::agent as agent_pb;
use probe_proto::agent::agent_control_service_server::{
    AgentControlService, AgentControlServiceServer,
};
use probe_proto::fleetsignal as pb;
use probe_proto::fleetsignal::fleet_witness_service_client::FleetWitnessServiceClient;
use probe_proto::fleetsignal::fleet_witness_service_server::FleetWitnessServiceServer;
use probe_solution_server::fleet_witness::FleetWitness;
use sqlx::PgPool;
use tonic::transport::Channel;
use tonic::{Request, Response, Status};
use uuid::Uuid;

mod common;
use common::{fixture, name};

type Progress<T> = Pin<Box<dyn tokio_stream::Stream<Item = Result<T, Status>> + Send>>;

/// Short, so a lapse takes a moment.
const TTL: Duration = Duration::from_millis(400);

/// What the fake agent prints for a rejoin.
const OUTCOME: &str = r#"{"how":"rewind","timeline":1,"discarded_bytes":256}"#;

/// An agent that answers `Exec` with [`OUTCOME`] and records each command.
#[derive(Clone, Default)]
struct FakeAgent {
    runs: Arc<Mutex<Vec<agent_pb::ExecCommand>>>,
}

#[tonic::async_trait]
impl AgentControlService for FakeAgent {
    type StageStream = Progress<agent_pb::TransferProgress>;
    type InstallStream = Progress<agent_pb::InstallProgress>;
    type RollbackStream = Progress<agent_pb::InstallProgress>;
    type ExecStream = Progress<agent_pb::ExecOutput>;

    async fn exec(
        &self,
        request: Request<agent_pb::ExecCommand>,
    ) -> Result<Response<Self::ExecStream>, Status> {
        self.runs.lock().unwrap().push(request.into_inner());
        let frames = vec![
            Ok(agent_pb::ExecOutput {
                stdout: format!("rewinding\n{OUTCOME}\n").into_bytes(),
                ..Default::default()
            }),
            Ok(agent_pb::ExecOutput {
                end: Some(agent_pb::ExecEnd {
                    exit_code: Some(0),
                    ..Default::default()
                }),
                ..Default::default()
            }),
        ];
        Ok(Response::new(Box::pin(tokio_stream::iter(frames))))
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
    async fn stage(
        &self,
        _: Request<agent_pb::StageCommand>,
    ) -> Result<Response<Self::StageStream>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn install(
        &self,
        _: Request<agent_pb::InstallCommand>,
    ) -> Result<Response<Self::InstallStream>, Status> {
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

async fn spawn_witness(pool: PgPool) -> FleetWitnessServiceClient<Channel> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(FleetWitnessServiceServer::new(FleetWitness::new(pool)))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    FleetWitnessServiceClient::connect(format!("http://{addr}"))
        .await
        .unwrap()
}

/// A fleet install whose host's agent listens at `agent`: the row stands for its own
/// agent, as an agent row does. Its host name and package name.
async fn fleet_install(pool: &PgPool, agent: &str) -> (Uuid, String, String) {
    let id = common::seed_sw_instance(pool, "fleet").await;
    let (host, package): (String, String) = sqlx::query_as(
        "UPDATE sw_instances si SET host_address = $2, agent_id = $3
           FROM sw_release_artifacts a, sw_releases r, sw_packages p
          WHERE si.id = $1 AND a.id = si.artifact_id AND r.id = a.release_id AND p.id = r.package_id
         RETURNING si.host_name, p.name",
    )
    .bind(id)
    .bind(agent)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap();
    (id, host, package)
}

struct Pair {
    client: FleetWitnessServiceClient<Channel>,
    id: String,
    main: String,
    backup: String,
}

fn own(role: pb::DbRole, timeline: u32, promoted: bool) -> pb::OwnDb {
    pb::OwnDb {
        role: role as i32,
        timeline,
        promoted,
    }
}

impl Pair {
    async fn claim(&mut self, epoch: Uuid, host: &str) -> pb::LeaseAnswer {
        self.client
            .claim_lease(pb::ClaimLeaseRequest {
                envelope: None,
                pair_id: self.id.clone(),
                fleet_epoch: epoch.to_string(),
                host: host.to_owned(),
                ttl_ms: u32::try_from(TTL.as_millis()).unwrap(),
                own_db: Some(own(pb::DbRole::Standby, 0, false)),
            })
            .await
            .unwrap()
            .into_inner()
    }

    async fn renew(
        &mut self,
        epoch: Uuid,
        host: &str,
        own_db: pb::OwnDb,
        acked: Vec<i64>,
    ) -> pb::LeaseAnswer {
        self.client
            .renew_lease(pb::RenewLeaseRequest {
                envelope: None,
                pair_id: self.id.clone(),
                fleet_epoch: epoch.to_string(),
                host: host.to_owned(),
                ttl_ms: u32::try_from(TTL.as_millis()).unwrap(),
                standby_db: pb::StandbyDb::Synchronous as i32,
                own_db: Some(own_db),
                acked_notices: acked,
            })
            .await
            .unwrap()
            .into_inner()
    }

    async fn report(&mut self, epoch: Uuid, host: &str, own_db: pb::OwnDb) {
        self.client
            .report_database(pb::ReportDatabaseRequest {
                envelope: None,
                pair_id: self.id.clone(),
                fleet_epoch: epoch.to_string(),
                host: host.to_owned(),
                own_db: Some(own_db),
            })
            .await
            .unwrap();
    }

    /// Main held the lease on timeline 1 and fell silent; backup took it, reporting
    /// `promoted` about its database on timeline 2. The backup's run.
    async fn fail_over(&mut self, promoted: bool) -> Uuid {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let main = self.main.clone();
        let backup = self.backup.clone();
        assert!(self.claim(a, &main).await.granted);
        assert!(
            self.renew(a, &main, own(pb::DbRole::Primary, 1, false), vec![])
                .await
                .granted
        );
        tokio::time::sleep(TTL * 2).await;
        let taken = self.claim(b, &backup).await;
        assert!(taken.granted, "{taken:?}");
        assert!(
            self.renew(b, &backup, own(pb::DbRole::Primary, 2, promoted), vec![])
                .await
                .granted
        );
        b
    }
}

/// A pair of two fleet installs; main's agent is `agent`.
async fn pair(pool: &PgPool, agent: &str) -> (Pair, String) {
    let (main_install, main, package) = fleet_install(pool, agent).await;
    let (backup_install, backup, _) = fleet_install(pool, "127.0.0.1:1").await;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO fleet_pairs (name, main_host, backup_host, main_install_id, backup_install_id,
                                  main_db, backup_db)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(name("pair"))
    .bind(&main)
    .bind(&backup)
    .bind(main_install)
    .bind(backup_install)
    .bind(serde_json::json!({ "url": "postgres://a/ledger" }))
    .bind(serde_json::json!({ "url": "postgres://b/ledger" }))
    .fetch_one(pool)
    .await
    .unwrap();
    let client = spawn_witness(pool.clone()).await;
    (
        Pair {
            client,
            id: id.to_string(),
            main,
            backup,
        },
        package,
    )
}

/// The pair's events as (kind, how), once none is still running.
async fn events(pool: &PgPool, pair: &str) -> Vec<(String, String)> {
    let id = Uuid::parse_str(pair).unwrap();
    for _ in 0..50 {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT kind, how FROM fleet_pair_events WHERE pair_id = $1 ORDER BY id",
        )
        .bind(id)
        .fetch_all(pool)
        .await
        .unwrap();
        if rows.iter().all(|(_, how)| how != "running") {
            return rows;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("an event stayed running");
}

#[tokio::test]
async fn an_old_primary_is_rejoined_by_its_agent_and_the_active_fleet_raises_it() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let (agent, address) = spawn_agent().await;
    let (mut pair, package) = pair(&fx.pool, &address).await;
    let b = pair.fail_over(true).await;
    let main = pair.main.clone();
    let backup = pair.backup.clone();

    // The main comes back as a standby run with its old primary: one report is not
    // enough, two are.
    let a2 = Uuid::new_v4();
    pair.report(a2, &main, own(pb::DbRole::Primary, 1, false))
        .await;
    assert!(
        agent.runs.lock().unwrap().is_empty(),
        "one report acts on nothing"
    );
    pair.report(a2, &main, own(pb::DbRole::Primary, 1, false))
        .await;
    assert_eq!(
        events(&fx.pool, &pair.id).await,
        [("rejoin".to_owned(), "rewind".to_owned())]
    );

    let runs = agent.runs.lock().unwrap().clone();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].package_name, package);
    assert_eq!(runs[0].path, "", "the install's own executable");
    assert_eq!(
        runs[0].args,
        [
            "db-rejoin",
            "--local",
            "postgres://a/ledger",
            "--peer",
            "postgres://b/ledger"
        ]
    );

    // The holder's next renewal carries it; once acknowledged it is not sent again.
    let answer = pair
        .renew(b, &backup, own(pb::DbRole::Primary, 2, true), vec![])
        .await;
    assert_eq!(answer.notices.len(), 1, "{answer:?}");
    let notice = &answer.notices[0];
    assert_eq!(notice.code, "fleet_db_rejoined");
    assert_eq!(notice.params["how"], "rewind");
    assert_eq!(notice.params["bytes"], "256");
    let answer = pair
        .renew(
            b,
            &backup,
            own(pb::DbRole::Primary, 2, true),
            vec![notice.id],
        )
        .await;
    assert!(answer.notices.is_empty(), "{answer:?}");

    // The same old primary reported again in this generation is not rejoined twice.
    pair.report(a2, &main, own(pb::DbRole::Primary, 1, false))
        .await;
    pair.report(a2, &main, own(pb::DbRole::Primary, 1, false))
        .await;
    assert_eq!(agent.runs.lock().unwrap().len(), 1);
}

/// A holder whose database was already a primary it had not held was promoted by
/// something else: the old primary may still hold writes someone was told were committed,
/// so nothing is rewound and a person is told.
#[tokio::test]
async fn nothing_is_rewound_onto_a_primary_the_lease_did_not_promote() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let (agent, address) = spawn_agent().await;
    let (mut pair, _) = pair(&fx.pool, &address).await;
    let b = pair.fail_over(false).await;
    let main = pair.main.clone();
    let backup = pair.backup.clone();

    let a2 = Uuid::new_v4();
    for _ in 0..3 {
        pair.report(a2, &main, own(pb::DbRole::Primary, 1, false))
            .await;
    }
    assert!(agent.runs.lock().unwrap().is_empty(), "never rewound");
    assert_eq!(
        events(&fx.pool, &pair.id).await,
        [
            ("unexplained".to_owned(), "failed".to_owned()),
            ("diverged".to_owned(), "failed".to_owned())
        ]
    );
    let answer = pair
        .renew(b, &backup, own(pb::DbRole::Primary, 2, false), vec![])
        .await;
    assert_eq!(answer.notices.len(), 2, "{answer:?}");
    assert!(
        answer
            .notices
            .iter()
            .all(|n| n.params["variant"] == "failed")
    );
}

/// Until the holder says which timeline it writes on, no other database is judged: a
/// promotion takes a moment, and a migration after it may take longer.
#[tokio::test]
async fn a_returning_primary_waits_for_the_holders_report() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let (agent, address) = spawn_agent().await;
    let (mut pair, _) = pair(&fx.pool, &address).await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let main = pair.main.clone();
    let backup = pair.backup.clone();
    assert!(pair.claim(a, &main).await.granted);
    assert!(
        pair.renew(a, &main, own(pb::DbRole::Primary, 1, false), vec![])
            .await
            .granted
    );
    tokio::time::sleep(TTL * 2).await;
    assert!(pair.claim(b, &backup).await.granted);

    let a2 = Uuid::new_v4();
    for _ in 0..5 {
        pair.report(a2, &main, own(pb::DbRole::Primary, 1, false))
            .await;
    }
    assert!(agent.runs.lock().unwrap().is_empty());
    assert!(events(&fx.pool, &pair.id).await.is_empty());
}

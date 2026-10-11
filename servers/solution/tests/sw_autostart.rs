//! The start options of managed programs: a package-wide value, an install's overrides field by
//! field, and what the host agent gets. A fake agent stands in where a send is checked.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test sw_autostart
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::{fixture, seed_sw_instance, send};
use probe_proto::agent as agent_pb;
use probe_proto::agent::agent_control_service_server::{
    AgentControlService, AgentControlServiceServer,
};
use serde_json::json;
use tonic::{Request, Response, Status};

type Progress<T> = Pin<Box<dyn tokio_stream::Stream<Item = Result<T, Status>> + Send>>;

/// An agent that takes `Configure` and answers it, except for the next `hold` calls, which it
/// takes and never answers. Every call is recorded as it arrives.
#[derive(Clone, Default)]
struct FakeAgent {
    hold: Arc<AtomicUsize>,
    configured: Arc<Mutex<Vec<agent_pb::ConfigureCommand>>>,
}

#[tonic::async_trait]
impl AgentControlService for FakeAgent {
    type StageStream = Progress<agent_pb::TransferProgress>;
    type InstallStream = Progress<agent_pb::InstallProgress>;
    type RollbackStream = Progress<agent_pb::InstallProgress>;
    type ExecStream = Progress<agent_pb::ExecOutput>;

    async fn configure(
        &self,
        request: Request<agent_pb::ConfigureCommand>,
    ) -> Result<Response<agent_pb::ControlAck>, Status> {
        self.configured.lock().unwrap().push(request.into_inner());
        let held = self
            .hold
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok();
        if held {
            std::future::pending::<()>().await;
        }
        Ok(Response::new(agent_pb::ControlAck {
            accepted: true,
            ..Default::default()
        }))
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

/// Serves `fake` on a free port and returns its address.
async fn serve_agent(fake: FakeAgent) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(AgentControlServiceServer::new(fake))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    address
}

/// The family install `id` belongs to.
async fn package_of(pool: &sqlx::PgPool, id: uuid::Uuid) -> uuid::Uuid {
    sqlx::query_scalar(
        "SELECT r.package_id FROM sw_instances si
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
          WHERE si.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// One host: an agent row and two installs of their own packages under it.
async fn seed_host(pool: &sqlx::PgPool) -> (uuid::Uuid, [uuid::Uuid; 2]) {
    let agent = seed_sw_instance(pool, "autostart-agent").await;
    sqlx::query("UPDATE sw_instances SET agent_id = $2 WHERE id = $1")
        .bind(agent)
        .bind(uuid::Uuid::new_v4().to_string())
        .execute(pool)
        .await
        .unwrap();
    let mut installs = [uuid::Uuid::nil(); 2];
    for (slot, label) in installs
        .iter_mut()
        .zip(["autostart-drive", "autostart-fleet"])
    {
        *slot = seed_sw_instance(pool, label).await;
        sqlx::query("UPDATE sw_instances SET agent_instance_id = $2 WHERE id = $1")
            .bind(*slot)
            .bind(agent)
            .execute(pool)
            .await
            .unwrap();
    }
    (agent, installs)
}

/// The package-wide value reaches the install; an override wins only for its own fields, and
/// clearing it goes back to the package value. Nothing set means nothing starts.
#[tokio::test]
async fn an_install_follows_its_package_except_where_it_overrides() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let install = seed_sw_instance(&fx.pool, "autostart").await;
    let package = package_of(&fx.pool, install).await;
    let install_uri = format!("/api/v1/sw-instances/{install}/autostart");
    let package_uri = format!("/api/v1/sw-packages/{package}/autostart");
    let off = json!({
        "enabled": false, "start_delay_secs": 0, "start_order": 0, "after_agent_restart": false
    });

    let (status, body) = send(&fx.app, "GET", &install_uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["effective"], off, "nothing recorded starts nothing");

    let wide = json!({
        "enabled": true, "start_delay_secs": 5, "start_order": 10, "after_agent_restart": false
    });
    let (status, body) = send(&fx.app, "PUT", &package_uri, Some(wide.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, body) = send(&fx.app, "GET", &package_uri, None).await;
    assert_eq!(body, wide);
    let (_, body) = send(&fx.app, "GET", &install_uri, None).await;
    assert_eq!(body["effective"], wide);

    let (status, body) = send(
        &fx.app,
        "PUT",
        &install_uri,
        Some(json!({ "start_delay_secs": 30, "after_agent_restart": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["effective"],
        json!({
            "enabled": true, "start_delay_secs": 30, "start_order": 10, "after_agent_restart": true
        })
    );
    assert_eq!(body["overrides"]["start_order"], serde_json::Value::Null);

    let (_, body) = send(&fx.app, "PUT", &install_uri, Some(json!({}))).await;
    assert_eq!(
        body["effective"], wide,
        "cleared overrides go back to the package value"
    );

    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log
          WHERE target_id = ANY($1) AND action LIKE '%autostart_set'",
    )
    .bind(vec![install, package])
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    assert_eq!(audited, 3);
}

/// The lists carry the values the console reads many rows at a time: the package-wide value on
/// the package row, and on an install row what its agent gets with the fields it overrides. A row
/// no agent starts carries none, and the agent filter lists one host's installs.
#[tokio::test]
async fn the_lists_carry_the_values_and_the_overridden_fields() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (agent, installs) = seed_host(&fx.pool).await;
    let package = package_of(&fx.pool, installs[0]).await;
    let wide = json!({
        "enabled": true, "start_delay_secs": 5, "start_order": 10, "after_agent_restart": false
    });
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/sw-packages/{package}/autostart"),
        Some(wide.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/sw-instances/{}/autostart", installs[0]),
        Some(json!({ "start_order": 20 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, row) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-packages/{package}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{row}");
    assert_eq!(row["autostart"], wide);

    let (status, page) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances?filter[agent_instance_id]={agent}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(
        page["total"], 2,
        "the host's installs, not the agent row: {page}"
    );
    let row_of = |id: uuid::Uuid| {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id.to_string())
            .cloned()
            .unwrap()
    };
    let drive = row_of(installs[0]);
    assert_eq!(
        drive["autostart"],
        json!({
            "enabled": true, "start_delay_secs": 5, "start_order": 20, "after_agent_restart": false
        })
    );
    assert_eq!(drive["autostart_overridden"], json!(["start_order"]));
    let fleet = row_of(installs[1]);
    assert_eq!(
        fleet["autostart"],
        json!({
            "enabled": false, "start_delay_secs": 0, "start_order": 0, "after_agent_restart": false
        })
    );
    assert_eq!(fleet["autostart_overridden"], json!([]));

    let (_, row) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances/{agent}"),
        None,
    )
    .await;
    assert_eq!(
        row["autostart"],
        serde_json::Value::Null,
        "no agent starts the agent: {row}"
    );
}

/// An agent that takes `Configure` and never answers holds neither an install's save nor, when a
/// package value goes out, the other hosts that run the package.
#[tokio::test]
async fn an_agent_that_never_answers_holds_neither_the_save_nor_the_other_hosts() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let fake = FakeAgent::default();
    let (agent, installs) = seed_host(&fx.pool).await;
    // A second host runs the same build of the same package.
    let other_agent = seed_sw_instance(&fx.pool, "autostart-agent-b").await;
    for (row, address) in [
        (agent, serve_agent(fake.clone()).await),
        (other_agent, serve_agent(fake.clone()).await),
    ] {
        sqlx::query("UPDATE sw_instances SET agent_id = $2, host_address = $3 WHERE id = $1")
            .bind(row)
            .bind(uuid::Uuid::new_v4().to_string())
            .bind(address)
            .execute(&fx.pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, state, agent_instance_id)
         SELECT artifact_id, $3, '127.0.0.1:1', 'Running', $2
           FROM sw_instances WHERE id = $1",
    )
    .bind(installs[0])
    .bind(other_agent)
    // The suite's own name, so the next run's reclaim removes it with the agent row it points at.
    .bind(common::name("autostart-host-b"))
    .execute(&fx.pool)
    .await
    .unwrap();

    fake.hold.store(1, Ordering::SeqCst);
    let started = Instant::now();
    let (status, body) = tokio::time::timeout(
        Duration::from_secs(20),
        send(
            &fx.app,
            "PUT",
            &format!("/api/v1/sw-instances/{}/autostart", installs[0]),
            Some(json!({ "start_order": 20 })),
        ),
    )
    .await
    .expect("the save answers although its agent does not");
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        fake.configured.lock().unwrap().len(),
        1,
        "the agent took the call"
    );

    // The package value goes to both hosts; whichever is asked first does not answer.
    fake.configured.lock().unwrap().clear();
    fake.hold.store(1, Ordering::SeqCst);
    let package = package_of(&fx.pool, installs[0]).await;
    let wide = json!({
        "enabled": true, "start_delay_secs": 0, "start_order": 10, "after_agent_restart": false
    });
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/sw-packages/{package}/autostart"),
        Some(wide),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let deadline = Instant::now() + Duration::from_secs(3);
    while fake.configured.lock().unwrap().len() < 2 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        fake.configured.lock().unwrap().len(),
        2,
        "the second host is sent to while the first still holds its call"
    );
}

/// A delay or an order out of range is refused with the field and its range named, and nothing
/// is written. The table's own check would refuse it too, but only by its constraint name.
#[tokio::test]
async fn a_value_out_of_range_or_a_missing_target_is_refused() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let install = seed_sw_instance(&fx.pool, "autostart-range").await;
    let uri = format!("/api/v1/sw-instances/{install}/autostart");
    for (body, field) in [
        (
            json!({ "start_delay_secs": 3601 }),
            "start_delay_secs must be 0 to 3600",
        ),
        (
            json!({ "start_order": 10_000 }),
            "start_order must be 0 to 9999",
        ),
    ] {
        let (status, reply) = send(&fx.app, "PUT", &uri, Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reply}");
        assert!(
            reply["error"].as_str().is_some_and(|e| e.contains(field)),
            "{reply}"
        );
    }
    let (_, body) = send(&fx.app, "GET", &uri, None).await;
    assert_eq!(
        body["overrides"]["start_delay_secs"],
        serde_json::Value::Null
    );

    let missing = uuid::Uuid::new_v4();
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/sw-packages/{missing}/autostart"),
        Some(json!({
            "enabled": true, "start_delay_secs": 0, "start_order": 0, "after_agent_restart": false
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances/{missing}/autostart"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

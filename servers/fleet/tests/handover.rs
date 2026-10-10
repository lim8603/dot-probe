//! A booted fleet asks Solution for its handover, against a
//! stand-in Solution on a real socket: the request carries the run's epoch and
//! the solution its previous run served, and an answer of "nothing runs" stands
//! the fleet released and opens its intake.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use probe_fleet_server::FleetRuntime;
use probe_fleet_server::serve::spawn_fleet_loop;
use probe_fleet_server::wire::BootPhase;
use probe_proto::fleetsignal::fleet_signal_service_server::{
    FleetSignalService, FleetSignalServiceServer,
};
use probe_proto::fleetsignal::{
    FleetReleasedRequest, FleetReleasedResponse, HandoverAnswer, RequestHandoverRequest,
    RequestHandoverResponse, RobotReadyForUpdateRequest, RobotReadyForUpdateResponse,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use tonic::{Request, Response, Status};
use uuid::Uuid;

/// Answers every handover request with "nothing runs" and keeps what it was asked.
#[derive(Clone, Default)]
struct NothingRuns {
    asked: Arc<Mutex<Vec<RequestHandoverRequest>>>,
}

#[tonic::async_trait]
impl FleetSignalService for NothingRuns {
    async fn robot_ready_for_update(
        &self,
        _: Request<RobotReadyForUpdateRequest>,
    ) -> Result<Response<RobotReadyForUpdateResponse>, Status> {
        Err(Status::unimplemented("not in this test"))
    }

    async fn fleet_released(
        &self,
        _: Request<FleetReleasedRequest>,
    ) -> Result<Response<FleetReleasedResponse>, Status> {
        Err(Status::unimplemented("not in this test"))
    }

    async fn request_handover(
        &self,
        request: Request<RequestHandoverRequest>,
    ) -> Result<Response<RequestHandoverResponse>, Status> {
        self.asked.lock().unwrap().push(request.into_inner());
        Ok(Response::new(RequestHandoverResponse {
            envelope: None,
            answer: HandoverAnswer::HandoverNone.into(),
            solution_id: String::new(),
        }))
    }
}

fn free_addr() -> std::net::SocketAddr {
    (
        [127, 0, 0, 1],
        probe_fleet_interface_conduit::test_port::loopback_test_port(),
    )
        .into()
}

#[tokio::test]
async fn nothing_to_hand_over_stands_the_fleet_released() {
    let solution = NothingRuns::default();
    let addr = free_addr();
    tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(FleetSignalServiceServer::new(solution.clone()))
            .serve(addr),
    );

    let mut runtime = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    );
    runtime.await_handover(Duration::from_secs(30), false);
    let handle = spawn_fleet_loop(runtime, Duration::from_millis(20), None, None, None, None);
    let mut status = handle.status.clone();
    assert_eq!(status.borrow().phase, BootPhase::AwaitingHandover);

    let epoch = Uuid::new_v4();
    let pair = Uuid::new_v4();
    let install = Uuid::new_v4();
    probe_fleet_server::handover::spawn_request(
        addr.to_string(),
        epoch,
        Some("sol-before".to_owned()),
        probe_fleet_server::handover::Asker {
            host: "fleet-host".to_owned(),
            pair_id: Some(pair),
            sw_instance_id: Some(install),
        },
        handle.commands.clone(),
    );
    tokio::time::timeout(
        Duration::from_secs(10),
        status.wait_for(|s| s.phase != BootPhase::AwaitingHandover),
    )
    .await
    .expect("the handover answer arrives")
    .expect("the fleet loop runs");

    let state = status.borrow().clone();
    assert_eq!(state.phase, BootPhase::Serving);
    assert_eq!(state.stop_state, Some("released"));
    let asked = solution.asked.lock().unwrap();
    assert_eq!(asked.len(), 1, "an answer ends the asking");
    assert_eq!(asked[0].fleet_epoch, epoch.to_string());
    assert_eq!(asked[0].last_solution_id, "sol-before");
    assert_eq!(
        asked[0].host, "fleet-host",
        "the asking fleet names its host"
    );
    assert_eq!(asked[0].pair_id, pair.to_string());
    assert_eq!(asked[0].sw_instance_id, install.to_string());
}

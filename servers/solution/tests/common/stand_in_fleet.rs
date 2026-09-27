//! A stand-in fleet on a real socket: it answers every call a solution makes
//! and notes which solution each was for.

use std::sync::{Arc, Mutex};

use probe_proto::fleet as pb;
use probe_proto::fleet::fleet_service_server::{FleetService, FleetServiceServer};
use tonic::{Request, Response, Status};

/// A fleet that answers every call and notes which solution it was for.
#[derive(Clone, Default)]
pub struct StandIn(Arc<Mutex<Vec<String>>>);

impl StandIn {
    pub fn heard(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }

    fn note(&self, what: &str, solution: &str) {
        self.0.lock().unwrap().push(format!("{what} {solution}"));
    }
}

#[tonic::async_trait]
impl FleetService for StandIn {
    async fn init_fleet(
        &self,
        request: Request<pb::InitFleetRequest>,
    ) -> Result<Response<pb::InitFleetResponse>, Status> {
        let id = request.into_inner().solution_id;
        self.note("init", &id);
        Ok(Response::new(pb::InitFleetResponse {
            envelope: None,
            success: true,
            fleet_id: id,
            error_message: String::new(),
        }))
    }

    async fn shutdown_fleet(
        &self,
        request: Request<pb::ShutdownFleetRequest>,
    ) -> Result<Response<pb::ShutdownFleetResponse>, Status> {
        self.note("shutdown", &request.into_inner().fleet_id);
        Ok(Response::new(pb::ShutdownFleetResponse {
            envelope: None,
            success: true,
            error_message: String::new(),
            released: true,
            blocking_missions: Vec::new(),
        }))
    }

    async fn sync_fleet(
        &self,
        request: Request<pb::SyncFleetRequest>,
    ) -> Result<Response<pb::SyncFleetResponse>, Status> {
        self.note("sync", &request.into_inner().fleet_id);
        Ok(Response::new(pb::SyncFleetResponse {
            envelope: None,
            applied: true,
            added: 0,
            updated: 0,
            removed: 0,
            deferred: 0,
            error_message: String::new(),
        }))
    }

    async fn get_run_bundle(
        &self,
        _request: Request<pb::GetRunBundleRequest>,
    ) -> Result<Response<pb::RunBundleResponse>, Status> {
        Err(Status::unimplemented("stand-in"))
    }

    async fn list_run_bundles(
        &self,
        _request: Request<pb::ListRunBundlesRequest>,
    ) -> Result<Response<pb::ListRunBundlesResponse>, Status> {
        Err(Status::unimplemented("stand-in"))
    }

    async fn fetch_work_instruction_pack(
        &self,
        _request: Request<pb::FetchPackRequest>,
    ) -> Result<Response<pb::FetchPackResponse>, Status> {
        Err(Status::unimplemented("stand-in"))
    }

    async fn software_update_installed(
        &self,
        _request: Request<pb::SoftwareUpdateInstalledRequest>,
    ) -> Result<Response<pb::SoftwareUpdateInstalledResponse>, Status> {
        Err(Status::unimplemented("stand-in"))
    }
}

/// A stand-in fleet on a free port and its URL.
pub async fn spawn_fleet() -> (StandIn, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fleet");
    let addr = listener.local_addr().expect("addr");
    let fleet = StandIn::default();
    let served = fleet.clone();
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(FleetServiceServer::new(served))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    (fleet, format!("http://{addr}"))
}

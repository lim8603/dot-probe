//! External edges of the Fleet Server (ADR-015 §10) — gRPC control + WebSocket
//! fanout, behind the `serve` feature.
//!
//! A single tick task owns the [`FleetRuntime`]; gRPC/WS handlers never touch it
//! directly. Instead:
//!
//! - **Control** (`SubmitMission` / `CancelMission` / `GetFleetStatus`) arrives
//!   as a [`ServerCommand`] over an mpsc channel; the tick task applies it
//!   (submit → next tick allocation, cancel → immediately) and replies via a
//!   oneshot. No shared lock, matching the Actor/channel architecture.
//! - **Fanout** (`fleet.robots.positions`, `fleet.events`) is a
//!   [`FleetUpdate`] the tick task `broadcast`s each tick; every WebSocket
//!   client owns a receiver (lagging clients skip, ADR-015 §10).
//!
//! Scope (TASK-049 c): SubmitMission/CancelMission/GetFleetStatus + positions/
//! events WS. The remaining `FleetService` RPCs return `unimplemented`.

use std::net::SocketAddr;
use std::time::Duration;

use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

use probe_event::ProbeEvent;

use crate::mission::Mission;
use crate::runtime::FleetRuntime;
use crate::snapshot::RobotSnapshot;

const COMMAND_BUFFER: usize = 64;
const UPDATE_BUFFER: usize = 256;

/// A control command into the runtime-owning tick task.
pub enum ServerCommand {
    /// Submit a mission; replies the new mission id or an error string.
    SubmitMission {
        /// The parsed mission.
        mission: Box<Mission>,
        /// Reply channel.
        reply: oneshot::Sender<Result<Uuid, String>>,
    },
    /// Cancel a mission by id; replies `Ok` or an error string.
    CancelMission {
        /// The mission to cancel.
        mission_id: Uuid,
        /// Reply channel.
        reply: oneshot::Sender<Result<(), String>>,
    },
    /// Query a snapshot of fleet status.
    Status {
        /// Reply channel.
        reply: oneshot::Sender<FleetStatusSnapshot>,
    },
}

/// One robot's position in a fanout update.
#[derive(Clone, Debug, serde::Serialize)]
pub struct RobotPosition {
    /// Robot id.
    pub robot_id: Uuid,
    /// X (metres).
    pub x: f64,
    /// Y (metres).
    pub y: f64,
    /// Orientation (radians).
    pub theta: f64,
}

/// A per-tick fanout update broadcast to WebSocket clients.
#[derive(Clone, Debug, serde::Serialize)]
pub struct FleetUpdate {
    /// Simulated time after the tick (ms).
    pub sim_time_ms: u64,
    /// Latest robot positions (`fleet.robots.positions`).
    pub robots: Vec<RobotPosition>,
    /// Event type names emitted this tick (`fleet.events`).
    pub events: Vec<String>,
}

/// A small status snapshot answered for `GetFleetStatus`.
#[derive(Clone, Copy, Debug)]
pub struct FleetStatusSnapshot {
    /// Registered robots.
    pub robots: usize,
    /// Non-terminal missions.
    pub active_missions: usize,
}

/// Handle to a running fleet loop: send commands, subscribe to updates.
#[derive(Clone)]
pub struct FleetServerHandle {
    /// Command intake (control plane).
    pub commands: mpsc::Sender<ServerCommand>,
    /// Fanout source (subscribe per client).
    pub updates: broadcast::Sender<FleetUpdate>,
}

/// Spawn the tick task that owns `runtime`, applying queued commands before each
/// tick and broadcasting a [`FleetUpdate`] after it. Returns the control handle.
#[must_use]
pub fn spawn_fleet_loop(mut runtime: FleetRuntime, tick_dt: Duration) -> FleetServerHandle {
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<ServerCommand>(COMMAND_BUFFER);
    let (upd_tx, _) = broadcast::channel::<FleetUpdate>(UPDATE_BUFFER);
    let updates = upd_tx.clone();

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(tick_dt);
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut emitted = 0usize;

        loop {
            interval.tick().await;

            while let Ok(command) = cmd_rx.try_recv() {
                apply_command(&mut runtime, command);
            }

            let report = runtime.tick().await;

            let events = runtime.event_log().events();
            let fresh = events
                .get(emitted.min(events.len())..)
                .unwrap_or(&[])
                .iter()
                .map(|e| ProbeEvent::type_name(e).to_string())
                .collect();
            emitted = events.len();

            let robots = runtime
                .robot_snapshots()
                .into_iter()
                .map(RobotPosition::from)
                .collect();

            // Err only means no subscribers — fine.
            let _ = updates.send(FleetUpdate {
                sim_time_ms: report.sim_time_ms,
                robots,
                events: fresh,
            });
        }
    });

    FleetServerHandle {
        commands: cmd_tx,
        updates: upd_tx,
    }
}

impl From<RobotSnapshot> for RobotPosition {
    fn from(s: RobotSnapshot) -> Self {
        Self {
            robot_id: s.robot_id,
            x: s.x,
            y: s.y,
            theta: s.theta,
        }
    }
}

fn apply_command(runtime: &mut FleetRuntime, command: ServerCommand) {
    match command {
        ServerCommand::SubmitMission { mission, reply } => {
            let id = mission.id().as_uuid();
            let result = runtime
                .submit_mission(*mission)
                .map(|()| id)
                .map_err(|e| e.to_string());
            let _ = reply.send(result);
        }
        ServerCommand::CancelMission { mission_id, reply } => {
            let _ = reply.send(
                runtime
                    .cancel_mission(mission_id)
                    .map_err(|e| e.to_string()),
            );
        }
        ServerCommand::Status { reply } => {
            let active_missions = runtime
                .missions()
                .iter()
                .filter(|m| !m.state().is_terminal())
                .count();
            let _ = reply.send(FleetStatusSnapshot {
                robots: runtime.robot_count(),
                active_missions,
            });
        }
    }
}

// ── gRPC FleetService ───────────────────────────────────────────────────

use probe_proto::fleet::fleet_service_server::{FleetService, FleetServiceServer};
use probe_proto::fleet::{
    CancelMissionRequest, CancelMissionResponse, FetchPackRequest, FetchPackResponse, FleetState,
    FleetStatus, GetFleetStatusRequest, GetMissionStatusRequest, GetRunBundleRequest,
    InitFleetRequest, InitFleetResponse, ListRunBundlesRequest, ListRunBundlesResponse,
    MissionStatus, RunBundleResponse, ShutdownFleetRequest, ShutdownFleetResponse,
    SubmitMissionRequest, SubmitMissionResponse,
};
use tonic::{Request, Response, Status};

/// gRPC `FleetService` backed by the command channel.
pub struct FleetGrpc {
    commands: mpsc::Sender<ServerCommand>,
}

impl FleetGrpc {
    /// Wrap a command sender as a tonic service.
    #[allow(
        clippy::must_use_candidate,
        reason = "FleetServiceServer is already #[must_use]; adding it here triggers double_must_use"
    )]
    pub fn server(commands: mpsc::Sender<ServerCommand>) -> FleetServiceServer<Self> {
        FleetServiceServer::new(Self { commands })
    }
}

#[tonic::async_trait]
impl FleetService for FleetGrpc {
    async fn submit_mission(
        &self,
        request: Request<SubmitMissionRequest>,
    ) -> Result<Response<SubmitMissionResponse>, Status> {
        let req = request.into_inner();
        let mission: Mission = serde_json::from_str(&req.mission_spec_json)
            .map_err(|e| Status::invalid_argument(format!("invalid mission_spec_json: {e}")))?;
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(ServerCommand::SubmitMission {
                mission: Box::new(mission),
                reply: tx,
            })
            .await
            .map_err(|_| Status::unavailable("fleet loop is not running"))?;
        let result = rx.await.map_err(|_| Status::internal("no reply"))?;
        Ok(Response::new(match result {
            Ok(id) => SubmitMissionResponse {
                envelope: None,
                success: true,
                mission_id: id.to_string(),
                error_message: String::new(),
            },
            Err(e) => SubmitMissionResponse {
                envelope: None,
                success: false,
                mission_id: String::new(),
                error_message: e,
            },
        }))
    }

    async fn cancel_mission(
        &self,
        request: Request<CancelMissionRequest>,
    ) -> Result<Response<CancelMissionResponse>, Status> {
        let req = request.into_inner();
        let mission_id = Uuid::parse_str(&req.mission_id)
            .map_err(|e| Status::invalid_argument(format!("invalid mission_id: {e}")))?;
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(ServerCommand::CancelMission {
                mission_id,
                reply: tx,
            })
            .await
            .map_err(|_| Status::unavailable("fleet loop is not running"))?;
        let result = rx.await.map_err(|_| Status::internal("no reply"))?;
        Ok(Response::new(match result {
            Ok(()) => CancelMissionResponse {
                envelope: None,
                success: true,
                error_message: String::new(),
            },
            Err(e) => CancelMissionResponse {
                envelope: None,
                success: false,
                error_message: e,
            },
        }))
    }

    async fn get_fleet_status(
        &self,
        _request: Request<GetFleetStatusRequest>,
    ) -> Result<Response<FleetStatus>, Status> {
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(ServerCommand::Status { reply: tx })
            .await
            .map_err(|_| Status::unavailable("fleet loop is not running"))?;
        let snapshot = rx.await.map_err(|_| Status::internal("no reply"))?;
        // MVP: report state + counts via the envelope-less summary fields are
        // left empty (rich RobotSummary/MissionSummary/KPI are a follow-up).
        let _ = snapshot;
        Ok(Response::new(FleetStatus {
            envelope: None,
            solution_id: String::new(),
            state: FleetState::FleetRunning as i32,
            robots: Vec::new(),
            active_missions: Vec::new(),
            kpi: None,
        }))
    }

    async fn init_fleet(
        &self,
        _request: Request<InitFleetRequest>,
    ) -> Result<Response<InitFleetResponse>, Status> {
        Err(Status::unimplemented(
            "InitFleet is not part of the MVP slice",
        ))
    }

    async fn shutdown_fleet(
        &self,
        _request: Request<ShutdownFleetRequest>,
    ) -> Result<Response<ShutdownFleetResponse>, Status> {
        Err(Status::unimplemented(
            "ShutdownFleet is not part of the MVP slice",
        ))
    }

    async fn get_mission_status(
        &self,
        _request: Request<GetMissionStatusRequest>,
    ) -> Result<Response<MissionStatus>, Status> {
        Err(Status::unimplemented(
            "GetMissionStatus is not part of the MVP slice",
        ))
    }

    async fn get_run_bundle(
        &self,
        _request: Request<GetRunBundleRequest>,
    ) -> Result<Response<RunBundleResponse>, Status> {
        Err(Status::unimplemented(
            "GetRunBundle is not part of the MVP slice",
        ))
    }

    async fn list_run_bundles(
        &self,
        _request: Request<ListRunBundlesRequest>,
    ) -> Result<Response<ListRunBundlesResponse>, Status> {
        Err(Status::unimplemented(
            "ListRunBundles is not part of the MVP slice",
        ))
    }

    async fn fetch_work_instruction_pack(
        &self,
        _request: Request<FetchPackRequest>,
    ) -> Result<Response<FetchPackResponse>, Status> {
        Err(Status::unimplemented(
            "FetchWorkInstructionPack is not part of the MVP slice",
        ))
    }
}

// ── WebSocket fanout ────────────────────────────────────────────────────

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::response::Response as AxumResponse;
use axum::routing::get;

/// Build the axum router exposing `GET /ws` (the fanout endpoint).
pub fn ws_router(updates: broadcast::Sender<FleetUpdate>) -> Router {
    Router::new()
        .route("/ws", get(ws_handler))
        .with_state(updates)
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(updates): State<broadcast::Sender<FleetUpdate>>,
) -> AxumResponse {
    let mut rx = updates.subscribe();
    ws.on_upgrade(move |mut socket| async move {
        while let Ok(update) = rx.recv().await {
            let Ok(json) = serde_json::to_string(&update) else {
                continue;
            };
            if socket.send(Message::Text(json.into())).await.is_err() {
                break;
            }
        }
    })
}

/// Run the gRPC server and the WebSocket server until one of them stops.
///
/// # Errors
/// Returns the transport error of whichever server fails first.
pub async fn serve(
    handle: &FleetServerHandle,
    grpc_addr: SocketAddr,
    ws_addr: SocketAddr,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let grpc = tonic::transport::Server::builder()
        .add_service(FleetGrpc::server(handle.commands.clone()))
        .serve(grpc_addr);

    let app = ws_router(handle.updates.clone());

    tokio::select! {
        r = grpc => r.map_err(Into::into),
        r = async {
            let listener = tokio::net::TcpListener::bind(ws_addr).await?;
            axum::serve(listener, app).await
        } => r.map_err(Into::into),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_router_astar::AstarRouter;
    use probe_scheduler_greedy::GreedyScheduler;
    use probe_traffic_basic::BasicTrafficManager;
    use probe_world::RouteGraph;

    use crate::mission::MissionSpec;
    use crate::task::{Task, TaskDag};

    fn runtime() -> FleetRuntime {
        FleetRuntime::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(RouteGraph::default())),
            Box::new(BasicTrafficManager::new()),
        )
    }

    fn a_mission() -> Mission {
        let dag = TaskDag::new(vec![Task::new("navigate")]).unwrap();
        Mission::new(MissionSpec::new("m"), dag)
    }

    #[tokio::test]
    async fn submit_then_cancel_over_the_command_channel() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20));

        // Submit.
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::SubmitMission {
                mission: Box::new(a_mission()),
                reply: tx,
            })
            .await
            .unwrap();
        let mission_id = rx.await.unwrap().expect("submit ok");

        // Status reflects the active mission.
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::Status { reply: tx })
            .await
            .unwrap();
        let status = rx.await.unwrap();
        assert_eq!(status.active_missions, 1);

        // Cancel it.
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::CancelMission {
                mission_id,
                reply: tx,
            })
            .await
            .unwrap();
        rx.await.unwrap().expect("cancel ok");

        // Cancelling an unknown mission errors.
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::CancelMission {
                mission_id: Uuid::new_v4(),
                reply: tx,
            })
            .await
            .unwrap();
        assert!(rx.await.unwrap().is_err());
    }

    #[tokio::test]
    async fn fanout_broadcasts_updates() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20));
        let mut rx = handle.updates.subscribe();
        // A tick should broadcast within a few periods.
        let update = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("an update within 2s")
            .expect("broadcast ok");
        assert!(update.sim_time_ms > 0);
    }
}

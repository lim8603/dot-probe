//! `conduit` — Probe's native, full-fidelity robot interface adapter (ADR-052).
//!
//! Where VDA5050 is the compatibility floor (any standard AGV attaches), conduit is
//! the full-fidelity ceiling: its adapters declare [`capability::FULL_FIDELITY_STATE`]
//! and the wire round-trips the robot's executing task and mission — the execution
//! state a VDA5050 projection drops (ADR-051 §D2). That fidelity is what lets the
//! fleet recover in-flight work from the robot's report after a restart, with no
//! store (the fleet's `recovery_policy_for` keys on the capability).
//!
//! The same `pb` contract rides two transports:
//!
//! - **gRPC** — [`ConduitAdapter`] dials a robot that serves the contract
//!   ([`ConduitRobotServer`] is the loopback one). The adapter bridges async gRPC to
//!   the sync [`FleetInterfacePort`] through its own tokio runtime and
//!   `std::sync::mpsc` channels, so `dispatch` blocks the calling thread on the RPC.
//! - **MQTT + protobuf** (the production transport, ADR-052 §D6) —
//!   [`MqttConduitAdapter`] and [`MqttConduitRobot`] both dial a broker, so the
//!   connection direction is robot→broker and a roaming robot on a shifting IP
//!   stays reachable. Dispatch, state and ack ride per-robot topics under
//!   `/tenants/{robot}/`, the prefix an embedded broker
//!   ([`rumqttd`](https://docs.rs/rumqttd)) confines each robot's certificate to.
//!   The adapter drives its event loop on a dedicated I/O thread, so the sync port
//!   methods enqueue and wait on a channel instead of blocking a fleet tick on a
//!   runtime. mTLS (ADR-041) rides a `rustls::ClientConfig` built by `probe-tls`.
//!   A fleet that embeds the broker does not dial it: with the `embedded-broker`
//!   feature, `ConduitHub` holds an in-process link that reaches every robot's
//!   topics. See ADR-053.

use std::sync::{Mutex, mpsc};

use probe_fleet_interface::FleetInterfacePort;
use probe_fleet_interface::error::AdapterError;
use probe_fleet_interface::state::{
    AlarmGrade, AlarmRecovery, EmergencyStopRelease, ReportedAlarm, RobotFaultState, RobotRunState,
    RobotStateUpdated, RobotTaskEvent,
};
use probe_fleet_interface::types::{AdapterAck, Capabilities, Interrupt, TaskSpec, capability};
use uuid::Uuid;

/// The tonic-generated `conduit` protocol module.
///
/// Exempt from the workspace's clippy lints because it is generated code.
#[allow(clippy::all, clippy::pedantic, clippy::nursery, missing_docs)]
pub mod pb {
    tonic::include_proto!("conduit");
}

use pb::conduit_client::ConduitClient;

#[cfg(feature = "embedded-broker")]
mod hub;
#[cfg(feature = "embedded-broker")]
pub use hub::{ConduitHub, HubConduitAdapter};

/// A conduit robot adapter — [`FleetInterfacePort`] over gRPC.
///
/// Owns the tokio runtime driving its gRPC client. `dispatch` blocks on the
/// unary call; a background task forwards the robot's `StreamState` into the
/// state channel `subscribe_state` hands out.
pub struct ConduitAdapter {
    adapter_id: Uuid,
    robot_id: Uuid,
    capabilities: Capabilities,
    runtime: tokio::runtime::Runtime,
    client: ConduitClient<tonic::transport::Channel>,
    state_rx: Mutex<Option<mpsc::Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<mpsc::Receiver<RobotTaskEvent>>>,
}

impl std::fmt::Debug for ConduitAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConduitAdapter")
            .field("adapter_id", &self.adapter_id)
            .field("robot_id", &self.robot_id)
            .finish_non_exhaustive()
    }
}

impl ConduitAdapter {
    /// Connect to a conduit robot at `endpoint` (e.g. `http://127.0.0.1:20051`)
    /// and start forwarding its state stream.
    ///
    /// The adapter always declares [`capability::FULL_FIDELITY_STATE`] — that is
    /// what a conduit channel *is*; further robot abilities are merged on top of
    /// `extra_caps`.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the endpoint is unreachable or
    /// the initial `StreamState` subscription fails.
    pub fn connect(
        endpoint: String,
        robot_id: Uuid,
        extra_caps: Capabilities,
    ) -> Result<Self, AdapterError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| AdapterError::NotConnected(format!("runtime: {e}")))?;

        let client = runtime
            .block_on(ConduitClient::connect(endpoint))
            .map_err(|e| AdapterError::NotConnected(format!("connect: {e}")))?;

        let mut capabilities = extra_caps;
        capabilities.add(capability::FULL_FIDELITY_STATE);

        let (state_tx, state_rx) = mpsc::channel();
        // The forwarding task owns a clone of the client; `dispatch` uses the
        // original. tonic clients are cheap channel-backed clones.
        let mut stream_client = client.clone();
        let sub = pb::StateSubscribe {
            robot_id: robot_id.to_string(),
        };
        runtime.spawn(async move {
            let Ok(response) = stream_client.stream_state(sub).await else {
                return;
            };
            let mut stream = response.into_inner();
            while let Ok(Some(msg)) = stream.message().await {
                if state_tx.send(from_pb_state(&msg)).is_err() {
                    break; // receiver dropped
                }
            }
        });

        Ok(Self {
            adapter_id: Uuid::new_v4(),
            robot_id,
            capabilities,
            runtime,
            client,
            state_rx: Mutex::new(Some(state_rx)),
            // Task progress rides the state stream (`executing_task`, `completed_tasks`),
            // so this port never emits separate task events.
            event_rx: Mutex::new(Some(mpsc::channel().1)),
        })
    }
}

/// Build the wire [`pb::DispatchRequest`] from a [`TaskSpec`].
///
/// This carries the full mission fidelity a flat VDA5050 Order cannot (ADR-052
/// §4): the mission grouping, the DAG dependencies (fan-in/out that VDA5050's
/// linear sequence drops), the verbatim mission source, and the upstream order's
/// external id (the order-wrapper identity VDA5050 collapses). It is the
/// transport-neutral half of the contract — the same message rides gRPC or MQTT
/// (ADR-052 §D6), so both transports build it here.
fn to_pb_dispatch(task: &TaskSpec) -> pb::DispatchRequest {
    pb::DispatchRequest {
        task_id: task.task_id.to_string(),
        task_type: task.task_type.clone(),
        mission_id: task.mission_id.map(|m| m.to_string()).unwrap_or_default(),
        mission_source: task
            .mission_source
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default(),
        depends_on: task.depends_on.iter().map(Uuid::to_string).collect(),
        external_id: task.external_id.clone().unwrap_or_default(),
    }
}

/// Map a wire [`pb::RobotState`] to the port's [`RobotStateUpdated`], carrying
/// the full-fidelity execution state through: the executing task and mission the
/// fleet re-pins bindings from, and the completed-task frontier it reconstructs
/// mission progress from after a restart (ADR-051 D2).
///
/// Empty or unparsable id strings map to `None` / nothing — an idle robot reports
/// nothing to reconcile. A robot with an executing task reads as `Navigating`,
/// otherwise `Idle`.
fn from_pb_state(msg: &pb::RobotState) -> RobotStateUpdated {
    let robot_id = Uuid::parse_str(&msg.robot_id).unwrap_or_default();
    let mut state = RobotStateUpdated::new(robot_id, msg.x, msg.y, msg.theta, RobotRunState::Idle);
    state.executing_task = Uuid::parse_str(&msg.executing_task).ok();
    state.executing_mission = Uuid::parse_str(&msg.executing_mission).ok();
    state.completed_tasks = msg
        .completed_tasks
        .iter()
        .filter_map(|s| Uuid::parse_str(s).ok())
        .collect();
    state.alarms = msg.alarms.iter().map(alarm_from_pb).collect();
    // Derive the one-bit fault summary from the robot's own alarm report (ADR-054
    // D5: `fault == Fault ⟺ active alarm ≥ 1`). This is not the fleet inventing a
    // status — it completes the contract from what the robot reported, so a robot
    // that reports an E-stop cannot read as "Ready" downstream. An Emergency-grade
    // alarm is an emergency stop (released at the vehicle, or remotely when the
    // recovery is automatic); any other active alarm is a plain fault.
    if let Some(estop) = state
        .alarms
        .iter()
        .find(|a| a.grade == AlarmGrade::Emergency)
    {
        state.fault = RobotFaultState::EmergencyStop;
        state.estop_release = Some(match estop.recovery {
            AlarmRecovery::Auto => EmergencyStopRelease::Remote,
            _ => EmergencyStopRelease::Manual,
        });
    } else if !state.alarms.is_empty() {
        state.fault = RobotFaultState::Fault;
    }
    if state.executing_task.is_some() {
        state.run_state = RobotRunState::Navigating;
    }
    state
}

/// Parse a conduit `Alarm` into the contract's [`ReportedAlarm`] (ADR-054).
///
/// Grade and recovery ride as strings on the wire (the schema is public, so it
/// stays language-neutral). Unknown values take the same conservative fallbacks the
/// fleet uses for its own wire alarms: an unrecognised grade is a `Warning`, an
/// unrecognised recovery is `Auto`.
fn alarm_from_pb(a: &pb::Alarm) -> ReportedAlarm {
    let grade = match a.grade.as_str() {
        "Caution" => AlarmGrade::Caution,
        "Danger" => AlarmGrade::Danger,
        "Emergency" => AlarmGrade::Emergency,
        "Critical" => AlarmGrade::Critical,
        _ => AlarmGrade::Warning,
    };
    let recovery = match a.recovery.as_str() {
        "Manual" => AlarmRecovery::Manual,
        "None" => AlarmRecovery::None,
        _ => AlarmRecovery::Auto,
    };
    ReportedAlarm {
        code: a.code.clone(),
        grade,
        message: a.message.clone(),
        recovery,
    }
}

#[expect(
    clippy::expect_used,
    reason = "one-shot receiver handles behind a Mutex<Option<_>>: a poisoned lock means a thread panicked while taking or draining them, and the adapter has no consistent stream left to hand back. The trait's error type describes transport faults, not that."
)]
impl FleetInterfacePort for ConduitAdapter {
    fn adapter_id(&self) -> Uuid {
        self.adapter_id
    }

    fn robot_id(&self) -> Uuid {
        self.robot_id
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        let req = to_pb_dispatch(task);
        let ack = self
            .runtime
            .block_on(self.client.dispatch(req))
            .map_err(|e| AdapterError::NotConnected(format!("dispatch: {e}")))?
            .into_inner();
        if ack.accepted {
            Ok(AdapterAck::Accepted)
        } else {
            Ok(AdapterAck::Rejected { reason: ack.reason })
        }
    }

    fn interrupt(&mut self, _interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        // The contract has no interrupt message yet: interrupts are acknowledged and
        // not forwarded to the robot.
        Ok(AdapterAck::Accepted)
    }

    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated> {
        self.state_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("subscribe_state called twice (exactly-once contract)")
    }

    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent> {
        self.event_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("subscribe_events called twice (exactly-once contract)")
    }
}

// ── Loopback robot (the conduit robot for the tracer) ────────────────────

use tokio::sync::watch;
use tokio_stream::wrappers::WatchStream;

/// A minimal conduit robot — a tonic server for the tracer and demos.
///
/// It accepts a `Dispatch` and then streams `RobotState` reporting that task as
/// its `executing_task`. That is the whole point being proven: a real gRPC hop
/// carries the executing task, so the fleet recovers the binding from the
/// report after a restart. Not a production robot — a loopback stand-in.
pub struct ConduitRobotServer {
    robot_id: Uuid,
    executing: watch::Sender<Option<Uuid>>,
    subscribe: watch::Receiver<Option<Uuid>>,
    /// The last dispatch this robot received in full — the mission grouping, the
    /// DAG dependencies, and the verbatim source, all fidelity a conduit dispatch
    /// carries and VDA5050 cannot (ADR-052 §4). Exposed for the tracer to observe.
    dispatch_seen: watch::Sender<Option<pb::DispatchRequest>>,
    dispatch_rx: watch::Receiver<Option<pb::DispatchRequest>>,
    /// The recovery frontier the robot reports: the mission it is executing and
    /// the tasks it already finished (ADR-051 D2). Read at each state emission; a
    /// plain dispatch leaves it empty, [`report_recovery`] fills it.
    ///
    /// [`report_recovery`]: Self::report_recovery
    progress: std::sync::Arc<std::sync::Mutex<(Option<Uuid>, Vec<Uuid>)>>,
    /// The robot's current active-alarm set (ADR-054), read at each state
    /// emission. Empty until [`report_alarms`](Self::report_alarms) fills it.
    alarms: std::sync::Arc<std::sync::Mutex<Vec<pb::Alarm>>>,
}

impl ConduitRobotServer {
    /// A fresh idle robot.
    #[must_use]
    pub fn new(robot_id: Uuid) -> Self {
        let (executing, subscribe) = watch::channel(None);
        let (dispatch_seen, dispatch_rx) = watch::channel(None);
        Self {
            robot_id,
            executing,
            subscribe,
            dispatch_seen,
            dispatch_rx,
            progress: std::sync::Arc::new(std::sync::Mutex::new((None, Vec::new()))),
            alarms: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        }
    }

    /// Report the robot's current active-alarm set (ADR-054). Drives one
    /// `RobotState` emission carrying the set — new codes the fleet will raise,
    /// dropped codes it will clear. Pass an empty vec to clear everything. Call
    /// after [`serve`](Self::serve) has a subscriber.
    pub fn report_alarms(&self, alarms: Vec<pb::Alarm>) {
        if let Ok(mut a) = self.alarms.lock() {
            *a = alarms;
        }
        // Notify the state stream without changing the executing task — an alarm
        // report is not a task transition.
        self.executing.send_modify(|_| {});
    }

    /// Report a restart-recovery frontier (ADR-051 D2): the mission the robot is
    /// executing and the tasks it already finished, alongside the task it is on now.
    /// Drives one `RobotState` carrying the full progress the fleet reconstructs
    /// mission state from — the fidelity a flat VDA5050 State cannot express. Call
    /// after [`serve`](Self::serve) has a subscriber.
    pub fn report_recovery(&self, executing: Uuid, mission: Uuid, completed: Vec<Uuid>) {
        if let Ok(mut p) = self.progress.lock() {
            *p = (Some(mission), completed);
        }
        // Sending on the executing watch is what triggers a stream emission; the
        // map reads `progress` (set just above) at that moment.
        let _ = self.executing.send(Some(executing));
    }

    /// Watch the full dispatch this robot receives — `None` until the first
    /// dispatch. Take it before [`serve`](Self::serve). Carries the mission
    /// grouping, DAG dependencies, and verbatim source (ADR-052 §4).
    #[must_use]
    pub fn dispatch_receiver(&self) -> watch::Receiver<Option<pb::DispatchRequest>> {
        self.dispatch_rx.clone()
    }

    /// Serve this robot on `addr` from a spawned task and return the bound address
    /// (useful when `addr` uses port 0).
    ///
    /// The server runs until the tokio runtime that called this shuts down; there is
    /// no handle to stop it earlier.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the listener cannot bind.
    pub async fn serve(
        self,
        addr: std::net::SocketAddr,
    ) -> Result<std::net::SocketAddr, AdapterError> {
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .map_err(|e| AdapterError::NotConnected(format!("bind: {e}")))?;
        let local = listener
            .local_addr()
            .map_err(|e| AdapterError::NotConnected(format!("local_addr: {e}")))?;
        let svc = pb::conduit_server::ConduitServer::new(self);
        let incoming = tokio_stream::wrappers::TcpListenerStream::new(listener);
        tokio::spawn(async move {
            let _ = tonic::transport::Server::builder()
                .add_service(svc)
                .serve_with_incoming(incoming)
                .await;
        });
        Ok(local)
    }
}

#[tonic::async_trait]
impl pb::conduit_server::Conduit for ConduitRobotServer {
    async fn dispatch(
        &self,
        request: tonic::Request<pb::DispatchRequest>,
    ) -> Result<tonic::Response<pb::DispatchAck>, tonic::Status> {
        let req = request.into_inner();
        let task_id = Uuid::parse_str(&req.task_id)
            .map_err(|e| tonic::Status::invalid_argument(format!("task_id: {e}")))?;
        // Record the full dispatch (ADR-052 §4) — the mission grouping, DAG
        // dependencies, and verbatim source a flat VDA5050 dispatch could not
        // have carried.
        let _ = self.dispatch_seen.send(Some(req));
        // The robot takes the task and now reports it as executing.
        let _ = self.executing.send(Some(task_id));
        Ok(tonic::Response::new(pb::DispatchAck {
            accepted: true,
            reason: String::new(),
            task_id: task_id.to_string(),
        }))
    }

    type StreamStateStream = std::pin::Pin<
        Box<dyn tokio_stream::Stream<Item = Result<pb::RobotState, tonic::Status>> + Send>,
    >;

    // `tonic::Status` is the stream item's error type the trait mandates; its
    // size is not ours to shrink.
    #[allow(clippy::result_large_err)]
    async fn stream_state(
        &self,
        _request: tonic::Request<pb::StateSubscribe>,
    ) -> Result<tonic::Response<Self::StreamStateStream>, tonic::Status> {
        let robot_id = self.robot_id;
        let progress = self.progress.clone();
        let alarms = self.alarms.clone();
        // Emit a RobotState every time the executing task changes (and once now).
        // Each emission reads the recovery frontier (mission + completed tasks) set by
        // `report_recovery`; a plain dispatch leaves it empty.
        let stream = WatchStream::new(self.subscribe.clone()).map(move |executing| {
            let (mission, completed) = progress.lock().map_or((None, Vec::new()), |p| p.clone());
            let alarms = alarms.lock().map(|a| a.clone()).unwrap_or_default();
            Ok(pb::RobotState {
                robot_id: robot_id.to_string(),
                x: 0.0,
                y: 0.0,
                theta: 0.0,
                executing_task: executing.map(|t| t.to_string()).unwrap_or_default(),
                executing_mission: mission.map(|m| m.to_string()).unwrap_or_default(),
                completed_tasks: completed.iter().map(ToString::to_string).collect(),
                alarms,
            })
        });
        Ok(tonic::Response::new(Box::pin(stream)))
    }
}

use tokio_stream::StreamExt as _;

// ── MQTT transport (production transport, ADR-052 §D6) ──────────────────
//
// The same `pb` contract as the gRPC adapter above — only the transport swaps.
// The decisive difference is the connection direction: gRPC has the fleet dial the
// robot (robot = server), so the fleet must know the robot's address; MQTT has both
// the fleet and the robot dial a broker, so a roaming robot on a shifting IP
// (5G / Wi-Fi, a DHCP Class-B subnet) stays reachable — it connects out, the fleet
// never dials in.
//
// Topics are per robot: the fleet publishes a dispatch to
// `/tenants/{robot}/conduit/cmd` and subscribes to `/tenants/{robot}/conduit/state`;
// the robot mirrors it. protobuf is the payload (prost-encoded `pb` messages), so
// the wire contract is identical across both transports.

use std::sync::{Arc, PoisonError};

use prost::Message as _;
use rumqttc::{
    AsyncClient, Event, MqttOptions, Packet, QoS, SubscribeFilter, TlsConfiguration, Transport,
};

/// The broker tenant of a robot: its id without hyphens.
///
/// An embedded broker reads the tenant from the Organization of the robot's client
/// certificate and refuses any topic of that connection outside `/tenants/{tenant}/`,
/// so every conduit topic starts there. `probe_tls::issue::robot_tenant` writes the
/// same string into the certificate.
fn tenant(robot_id: Uuid) -> String {
    robot_id.simple().to_string()
}

/// The topic the fleet dispatches to and the robot subscribes to.
fn cmd_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/cmd", tenant(robot_id))
}

/// The topic the robot reports state on and the fleet subscribes to.
fn state_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/state", tenant(robot_id))
}

/// The topic the robot acks a dispatch on and the fleet subscribes to. gRPC
/// replies synchronously; over MQTT's pub/sub the accept/reject comes back here,
/// correlated by `task_id`.
fn ack_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/ack", tenant(robot_id))
}

/// Waits for the robot's verdict on the dispatch of `task_id`.
///
/// gRPC replies synchronously; over MQTT's pub/sub the verdict comes back on the ack
/// topic, correlated by `task_id` so a straggler for an earlier dispatch is skipped.
fn await_ack(
    ack_rx: &mpsc::Receiver<pb::DispatchAck>,
    task_id: Uuid,
) -> Result<AdapterAck, AdapterError> {
    let want = task_id.to_string();
    let deadline = std::time::Instant::now() + DISPATCH_ACK_TIMEOUT;
    loop {
        let no_ack = || AdapterError::NotConnected("dispatch: no ack from the robot".to_string());
        let remaining = deadline
            .checked_duration_since(std::time::Instant::now())
            .ok_or_else(no_ack)?;
        match ack_rx.recv_timeout(remaining) {
            Ok(ack) if ack.task_id == want => {
                return if ack.accepted {
                    Ok(AdapterAck::Accepted)
                } else {
                    Ok(AdapterAck::Rejected { reason: ack.reason })
                };
            }
            Ok(_) => {}
            Err(_) => return Err(no_ack()),
        }
    }
}

/// A conduit robot adapter over MQTT — [`FleetInterfacePort`] with the connection
/// direction reversed from [`ConduitAdapter`]'s gRPC (ADR-052 §D6).
///
/// `connect` establishes the session and its subscriptions before returning
/// (failing fast like the gRPC adapter); a **dedicated I/O thread** with its own
/// current-thread runtime then drives the MQTT event loop, forwarding state reports
/// into the channel `subscribe_state` hands out and dispatch acks into `ack_rx`,
/// which `dispatch` blocks on.
///
/// The event loop lives on one thread of its own (not on a shared multi-thread
/// runtime), so a fleet fielding many robots pays one I/O thread per channel
/// rather than a runtime's worth each, and the sync port methods never block a
/// fleet tick on network I/O — they enqueue to that thread and wait on a channel.
pub struct MqttConduitAdapter {
    adapter_id: Uuid,
    robot_id: Uuid,
    capabilities: Capabilities,
    client: AsyncClient,
    state_rx: Mutex<Option<mpsc::Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<mpsc::Receiver<RobotTaskEvent>>>,
    /// Dispatch acks the I/O thread decodes off the ack topic. `dispatch`
    /// (`&mut self`, so calls are serialized) blocks on this for its reply. The
    /// `Mutex` is what keeps the adapter `Sync` (an `mpsc::Receiver` is not), the
    /// same wrapping `state_rx` carries.
    ack_rx: Mutex<mpsc::Receiver<pb::DispatchAck>>,
    /// Dropped when the adapter drops — the I/O thread selects on it and stops,
    /// so the event loop does not linger reconnecting after the adapter is gone.
    _shutdown: tokio::sync::oneshot::Sender<()>,
}

/// How long `dispatch` waits for the robot's ack over MQTT before giving up.
/// gRPC's reply is bounded by the RPC; MQTT's pub/sub reply needs its own bound.
const DISPATCH_ACK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// How long `connect` waits for the session to establish (`ConnAck` + `SubAck`)
/// on the I/O thread before giving up — the fail-fast bound the handshake needs.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

impl std::fmt::Debug for MqttConduitAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MqttConduitAdapter")
            .field("adapter_id", &self.adapter_id)
            .field("robot_id", &self.robot_id)
            .finish_non_exhaustive()
    }
}

impl MqttConduitAdapter {
    /// Connect to the broker at `broker_host:broker_port` in plaintext and
    /// subscribe to the robot's state and ack topics. Like the gRPC adapter,
    /// always declares [`capability::FULL_FIDELITY_STATE`] — that is what a
    /// conduit channel *is* — merging further robot abilities on top of
    /// `extra_caps`.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker is unreachable, the
    /// runtime cannot start, or the initial subscription fails.
    pub fn connect(
        broker_host: String,
        broker_port: u16,
        robot_id: Uuid,
        extra_caps: Capabilities,
    ) -> Result<Self, AdapterError> {
        Self::connect_inner(broker_host, broker_port, robot_id, extra_caps, None)
    }

    /// Connect to the broker over mTLS with `tls` — the production transport
    /// posture (ADR-041): the fleet dials the broker out and both sides present
    /// certificates. Build `tls` from a [`probe_tls::ClientTlsMaterial`] with
    /// [`probe_tls::rustls_client_config`] (site CA to verify the broker, plus this
    /// fleet's client identity). Otherwise identical to [`connect`](Self::connect).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker is unreachable, the
    /// TLS handshake fails (e.g. the broker rejects a missing/untrusted client
    /// certificate), or the initial subscription fails.
    pub fn connect_mtls(
        broker_host: String,
        broker_port: u16,
        robot_id: Uuid,
        extra_caps: Capabilities,
        tls: Arc<rustls::ClientConfig>,
    ) -> Result<Self, AdapterError> {
        Self::connect_inner(broker_host, broker_port, robot_id, extra_caps, Some(tls))
    }

    fn connect_inner(
        broker_host: String,
        broker_port: u16,
        robot_id: Uuid,
        extra_caps: Capabilities,
        tls: Option<Arc<rustls::ClientConfig>>,
    ) -> Result<Self, AdapterError> {
        let mut opts = MqttOptions::new(format!("fleet-{robot_id}"), broker_host, broker_port);
        opts.set_keep_alive(std::time::Duration::from_secs(5));
        if let Some(tls) = tls {
            opts.set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(tls)));
        }
        let (client, mut eventloop) = AsyncClient::new(opts, 32);

        let state_topic = state_topic(robot_id);
        let ack_topic = ack_topic(robot_id);
        // Enqueue the subscriptions now; the I/O thread's event loop sends them
        // once connected and the same loop reports the SubAck back through `ready`.
        client
            .try_subscribe_many([
                SubscribeFilter::new(state_topic.clone(), QoS::AtLeastOnce),
                SubscribeFilter::new(ack_topic.clone(), QoS::AtLeastOnce),
            ])
            .map_err(|e| AdapterError::NotConnected(format!("subscribe: {e}")))?;

        let (state_tx, state_rx) = mpsc::channel();
        let (ack_tx, ack_rx) = mpsc::channel();
        // `ready` carries the handshake outcome back to `connect`: `Ok` on the
        // first SubAck (connected + subscribed), `Err` if the event loop dies
        // before that (unreachable broker, TLS rejected). `_shutdown` stops the
        // thread when the adapter drops.
        let (ready_tx, ready_rx) = mpsc::channel();
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel();

        // The dedicated I/O thread: one current-thread runtime whose only job is
        // to drive this channel's event loop for the adapter's whole lifetime.
        std::thread::Builder::new()
            .name(format!("conduit-mqtt-{robot_id}"))
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("runtime: {e}")));
                        return;
                    }
                };
                rt.block_on(async move {
                    let mut ready_sent = false;
                    loop {
                        let polled = tokio::select! {
                            biased;
                            // The adapter dropped its `_shutdown`; stop the loop so
                            // the event loop does not linger reconnecting.
                            _ = &mut shutdown_rx => break,
                            polled = eventloop.poll() => polled,
                        };
                        match polled {
                            Ok(Event::Incoming(Packet::SubAck(_))) => {
                                if !ready_sent {
                                    let _ = ready_tx.send(Ok(()));
                                    ready_sent = true;
                                }
                            }
                            Ok(Event::Incoming(Packet::Publish(p))) if p.topic == state_topic => {
                                if let Ok(msg) = pb::RobotState::decode(p.payload.as_ref())
                                    && state_tx.send(from_pb_state(&msg)).is_err()
                                {
                                    break; // receiver dropped
                                }
                            }
                            Ok(Event::Incoming(Packet::Publish(p))) if p.topic == ack_topic => {
                                if let Ok(ack) = pb::DispatchAck::decode(p.payload.as_ref())
                                    && ack_tx.send(ack).is_err()
                                {
                                    break; // receiver dropped
                                }
                            }
                            Ok(_) => {}
                            Err(e) => {
                                // Report the failure to a still-waiting `connect`;
                                // once connected, a later error just ends the loop.
                                if !ready_sent {
                                    let _ = ready_tx.send(Err(format!("connect: {e}")));
                                }
                                break;
                            }
                        }
                    }
                });
            })
            .map_err(|e| AdapterError::NotConnected(format!("io thread: {e}")))?;

        // Fail fast, like the gRPC adapter's `connect`: block until the session is
        // established and subscribed, so no state report or ack can be missed by a
        // dispatch that follows.
        match ready_rx.recv_timeout(CONNECT_TIMEOUT) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(AdapterError::NotConnected(e)),
            Err(_) => {
                return Err(AdapterError::NotConnected(
                    "connect: timed out before the broker acknowledged the subscription"
                        .to_string(),
                ));
            }
        }

        let mut capabilities = extra_caps;
        capabilities.add(capability::FULL_FIDELITY_STATE);

        Ok(Self {
            adapter_id: Uuid::new_v4(),
            robot_id,
            capabilities,
            client,
            state_rx: Mutex::new(Some(state_rx)),
            // Task progress rides the state stream (`executing_task`, `completed_tasks`),
            // so this port never emits separate task events.
            event_rx: Mutex::new(Some(mpsc::channel().1)),
            ack_rx: Mutex::new(ack_rx),
            _shutdown: shutdown_tx,
        })
    }
}

#[expect(
    clippy::expect_used,
    reason = "one-shot receiver handles behind a Mutex<Option<_>>: a poisoned lock means a thread panicked while taking or draining them, and the adapter has no consistent stream left to hand back. The trait's error type describes transport faults, not that."
)]
impl FleetInterfacePort for MqttConduitAdapter {
    fn adapter_id(&self) -> Uuid {
        self.adapter_id
    }

    fn robot_id(&self) -> Uuid {
        self.robot_id
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        let payload = to_pb_dispatch(task).encode_to_vec();
        // Enqueue the publish to the I/O thread's event loop (no blocking on a
        // runtime here), then wait for the robot's ack. QoS AtLeastOnce guarantees
        // broker delivery both ways. `dispatch` is `&mut self`, so calls are
        // serialized and one ack is in flight at a time.
        self.client
            .try_publish(cmd_topic(self.robot_id), QoS::AtLeastOnce, false, payload)
            .map_err(|e| AdapterError::NotConnected(format!("dispatch: {e}")))?;

        await_ack(&self.ack_rx.lock().expect("poisoned"), task.task_id)
    }

    fn interrupt(&mut self, _interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        // The contract has no interrupt message yet: interrupts are acknowledged and
        // not forwarded to the robot.
        Ok(AdapterAck::Accepted)
    }

    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated> {
        self.state_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("subscribe_state called twice (exactly-once contract)")
    }

    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent> {
        self.event_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("subscribe_events called twice (exactly-once contract)")
    }
}

/// The robot's live execution frontier (ADR-051 D2): the task and mission it is
/// on now and the tasks of that mission it already finished. A plain dispatch
/// advances it; on reconnect the robot re-announces it so a restarted fleet
/// reconciles the binding instead of re-dispatching (the MQTT sibling of
/// [`ConduitRobotServer::report_recovery`]). Empty = idle.
#[derive(Default, Clone)]
struct Frontier {
    executing_task: String,       // uuid or empty
    executing_mission: String,    // uuid or empty
    completed_tasks: Vec<String>, // uuids
}

impl Frontier {
    /// Advance the frontier as the robot takes `task` within `mission`: within the
    /// same mission the task it was on becomes a finished leg; a new mission resets
    /// the finished-leg list. This is how accepted dispatches build the frontier a
    /// reconnect re-announces.
    fn advance(&mut self, task: String, mission: String) {
        if self.executing_mission == mission {
            if !self.executing_task.is_empty() {
                let done = std::mem::take(&mut self.executing_task);
                self.completed_tasks.push(done);
            }
        } else {
            self.completed_tasks.clear();
        }
        self.executing_task = task;
        self.executing_mission = mission;
    }
}

/// Build a `RobotState` report for the MQTT robot — an idle report when the
/// frontier is empty, an executing/recovery report otherwise. Carries the mission
/// frontier (`executing_mission` + finished tasks, ADR-051 D2 — the fidelity a
/// flat VDA5050 State drops), the pose, and any standing alarms (ADR-054).
fn robot_state(
    robot_id: Uuid,
    pose: (f64, f64, f64),
    frontier: &Frontier,
    alarms: Vec<pb::Alarm>,
) -> pb::RobotState {
    let (x, y, theta) = pose;
    pb::RobotState {
        robot_id: robot_id.to_string(),
        x,
        y,
        theta,
        executing_task: frontier.executing_task.clone(),
        executing_mission: frontier.executing_mission.clone(),
        completed_tasks: frontier.completed_tasks.clone(),
        alarms,
    }
}

/// A minimal conduit robot over MQTT — the MQTT sibling of
/// [`ConduitRobotServer`], used by the tests and the `conduit-robot` binary.
///
/// It connects to the broker, subscribes to its command topic, and on each
/// dispatch acks it (accept or reject) on the ack topic; on accept it also
/// reports that task as its `executing_task` on the state topic. That is the
/// whole point being proven over MQTT: the accept/reject reply and the
/// full-fidelity execution state both survive the hop, so the fleet learns the
/// verdict and recovers the binding from the report. Not a production robot — a
/// loopback stand-in.
pub struct MqttConduitRobot {
    robot_id: Uuid,
    /// When set, the robot rejects every dispatch with this reason instead of
    /// accepting — the tracer hook that exercises the reject path over MQTT.
    reject_reason: Option<String>,
    /// Pose the robot reports as its initial idle state on connect, so the fleet
    /// sees it as a localized, available robot before any task arrives.
    start_pose: (f64, f64, f64),
    /// Active alarms this robot reports as standing (ADR-054). They ride the state
    /// topic — the initial idle report and every reconnect re-announce — so the
    /// fleet's `AlarmManager` raises them and they stand until the robot reports an
    /// empty set. Empty = no alarm.
    alarms: Vec<pb::Alarm>,
    /// The execution frontier the robot starts already holding (ADR-051 D2).
    /// Empty in the common case — a fresh robot is idle and builds its frontier from
    /// the dispatches it accepts. A restart drill seeds it so the robot presents as
    /// already in-flight the moment it connects, exercising the re-announce path
    /// deterministically ([`executing`](Self::executing)).
    start_frontier: Frontier,
    dispatch_seen: watch::Sender<Option<pb::DispatchRequest>>,
    dispatch_rx: watch::Receiver<Option<pb::DispatchRequest>>,
}

/// A robot's MQTT options for one broker, over mTLS when `tls` is given.
fn robot_mqtt_options(
    robot_id: Uuid,
    (host, port): &(String, u16),
    tls: Option<&Arc<rustls::ClientConfig>>,
) -> MqttOptions {
    let mut opts = MqttOptions::new(format!("robot-{robot_id}"), host.clone(), *port);
    opts.set_keep_alive(std::time::Duration::from_secs(5));
    if let Some(tls) = tls {
        opts.set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(
            Arc::clone(tls),
        )));
    }
    opts
}

impl MqttConduitRobot {
    /// A fresh idle robot that accepts dispatches.
    #[must_use]
    pub fn new(robot_id: Uuid) -> Self {
        let (dispatch_seen, dispatch_rx) = watch::channel(None);
        Self {
            robot_id,
            reject_reason: None,
            start_pose: (0.0, 0.0, 0.0),
            alarms: Vec::new(),
            start_frontier: Frontier::default(),
            dispatch_seen,
            dispatch_rx,
        }
    }

    /// Seed the execution frontier this robot holds on connect (ADR-051 D2): the
    /// task and mission it is already executing and the tasks of that mission it
    /// already finished. The robot re-announces this frontier on every reconnect, so a
    /// fleet that restarts under a mid-flight robot recovers the binding from the
    /// report and reconciles it instead of re-dispatching. Accepted dispatches build
    /// the same frontier; this seeds it up front so a restart drill is deterministic.
    #[must_use]
    pub fn executing(mut self, task: Uuid, mission: Uuid, completed: Vec<Uuid>) -> Self {
        self.start_frontier = Frontier {
            executing_task: task.to_string(),
            executing_mission: mission.to_string(),
            completed_tasks: completed.into_iter().map(|u| u.to_string()).collect(),
        };
        self
    }

    /// Make this robot reject every dispatch with `reason` — exercises the
    /// accept/reject reply path the ack topic carries.
    #[must_use]
    pub fn rejecting(mut self, reason: impl Into<String>) -> Self {
        self.reject_reason = Some(reason.into());
        self
    }

    /// Set the pose this robot reports as its initial idle state. The fleet only
    /// schedules a robot it has heard from, so a conduit robot has to report where
    /// it is on connect (matching a world node keeps the first route plannable);
    /// otherwise it stays unheard and the scheduler never allocates it a task.
    #[must_use]
    pub fn at_pose(mut self, x: f64, y: f64, theta: f64) -> Self {
        self.start_pose = (x, y, theta);
        self
    }

    /// Report a standing active alarm set (ADR-054). The alarms ride the state
    /// topic — the initial idle report and every reconnect re-announce — so the
    /// fleet's `AlarmManager` raises them and they stand until this robot reports an
    /// empty set. The set is fixed for the robot's lifetime; the gRPC loopback
    /// robot's [`ConduitRobotServer::report_alarms`] can change it while serving.
    #[must_use]
    pub fn with_alarms(mut self, alarms: Vec<pb::Alarm>) -> Self {
        self.alarms = alarms;
        self
    }

    /// Watch the full dispatch this robot receives — `None` until the first
    /// dispatch. Take it before [`serve`](Self::serve). Carries the mission
    /// grouping, DAG dependencies, and verbatim source (ADR-052 §4).
    #[must_use]
    pub fn dispatch_receiver(&self) -> watch::Receiver<Option<pb::DispatchRequest>> {
        self.dispatch_rx.clone()
    }

    /// Connect to the broker in plaintext, subscribe to the command topic (driven
    /// to `SubAck` before returning, so a dispatch that follows cannot be missed),
    /// and spawn the react loop: each dispatch is recorded and acked (accept or
    /// reject), and on accept answered with a state report naming it as executing.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker is unreachable or the
    /// subscription fails.
    pub async fn serve(self, broker_host: String, broker_port: u16) -> Result<(), AdapterError> {
        self.serve_any(vec![(broker_host, broker_port)], None).await
    }

    /// Connect to the broker over mTLS with `tls`, presenting this robot's client
    /// identity — the production posture (ADR-041). Otherwise identical to
    /// [`serve`](Self::serve).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker is unreachable, the
    /// TLS handshake fails, or the subscription fails.
    pub async fn serve_mtls(
        self,
        broker_host: String,
        broker_port: u16,
        tls: Arc<rustls::ClientConfig>,
    ) -> Result<(), AdapterError> {
        self.serve_any(vec![(broker_host, broker_port)], Some(tls))
            .await
    }

    /// Like [`serve`](Self::serve), over mTLS when `tls` is given, to the first
    /// of `brokers` (a redundant fleet pair's two). Only the active
    /// fleet opens its broker, so when the connection drops the robot dials the
    /// next broker in turn until one takes it.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if `brokers` is empty, the first
    /// broker is unreachable, the TLS handshake fails, or the subscription fails.
    pub async fn serve_any(
        self,
        brokers: Vec<(String, u16)>,
        tls: Option<Arc<rustls::ClientConfig>>,
    ) -> Result<(), AdapterError> {
        let robot_id = self.robot_id;
        let options =
            move |broker: &(String, u16)| robot_mqtt_options(robot_id, broker, tls.as_ref());
        let first = brokers
            .first()
            .ok_or_else(|| AdapterError::NotConnected("no broker address".to_owned()))?;
        let (client, mut eventloop) = AsyncClient::new(options(first), 32);

        let cmd_topic = cmd_topic(self.robot_id);
        let state_topic = state_topic(self.robot_id);
        let ack_topic = ack_topic(self.robot_id);
        client
            .subscribe(&cmd_topic, QoS::AtLeastOnce)
            .await
            .map_err(|e| AdapterError::NotConnected(format!("subscribe: {e}")))?;
        loop {
            let event = eventloop
                .poll()
                .await
                .map_err(|e| AdapterError::NotConnected(format!("connect: {e}")))?;
            if let Event::Incoming(Packet::SubAck(_)) = event {
                break;
            }
        }

        // Report the initial state so the fleet registers this robot. An idle robot
        // maps to a localized, available report (`from_pb_state` maps an empty
        // `executing_task` to a localized idle report); the scheduler only allocates to
        // robots it has heard from, so without this the robot would sit unheard and
        // never be given a task. A robot seeded mid-flight announces its frontier
        // instead, so a fleet that restarted under it recovers the binding from this
        // report (ADR-051 D2).
        let pose = self.start_pose;
        let alarms = self.alarms;
        // The robot's live execution frontier — empty for a fresh robot, seeded by
        // `executing(..)` for a restart drill. Each accepted dispatch advances it and
        // each reconnect re-announces it.
        let inflight = Arc::new(std::sync::Mutex::new(self.start_frontier));
        let initial = {
            let f = inflight.lock().unwrap_or_else(PoisonError::into_inner);
            robot_state(robot_id, pose, &f, alarms.clone())
        };
        // Retained: the robot may connect before the fleet's adapter subscribes
        // (either can start first), and state is last-known — a new subscriber
        // must get the latest report, not miss it. Non-retained here would lose
        // the initial report to whichever side subscribes second, leaving the
        // robot unheard and unschedulable.
        let _ = client
            .publish(
                &state_topic,
                QoS::AtLeastOnce,
                true,
                initial.encode_to_vec(),
            )
            .await;

        let reject_reason = self.reject_reason;
        let dispatch_seen = self.dispatch_seen;
        tokio::spawn(async move {
            let mut next = 1 % brokers.len();
            loop {
                match eventloop.poll().await {
                    Ok(Event::Incoming(Packet::ConnAck(_))) => {
                        // (Re)connected. A fresh broker (the fleet just restarted) has
                        // neither our command subscription nor our retained state, so
                        // re-subscribe and re-announce our current frontier. A robot
                        // mid-flight re-announces its true executing state (task +
                        // mission + finished legs), so the restarted fleet reconciles the
                        // binding from persistence and this report (ADR-051 D2) instead
                        // of re-dispatching; an idle robot re-announces idle and is
                        // taskable again ("robots stay on, restart the fleet, same
                        // result"). On the very first connect this repeats the
                        // subscription made above, harmlessly.
                        let _ = client.subscribe(&cmd_topic, QoS::AtLeastOnce).await;
                        let report = {
                            let f = inflight.lock().unwrap_or_else(PoisonError::into_inner);
                            robot_state(robot_id, pose, &f, alarms.clone())
                        };
                        let _ = client
                            .publish(&state_topic, QoS::AtLeastOnce, true, report.encode_to_vec())
                            .await;
                    }
                    Ok(Event::Incoming(Packet::Publish(p))) if p.topic == cmd_topic => {
                        let Ok(req) = pb::DispatchRequest::decode(p.payload.as_ref()) else {
                            continue;
                        };
                        // Record the full dispatch (ADR-052 §4) — the mission
                        // grouping, DAG dependencies, and verbatim source a flat
                        // VDA5050 dispatch could not have carried.
                        let task_id = req.task_id.clone();
                        let mission_id = req.mission_id.clone();
                        let _ = dispatch_seen.send(Some(req));

                        // Ack the dispatch on the ack topic — the accept/reject
                        // reply that carries back the robot's verdict. Not retained:
                        // an ack is a one-time reply to one dispatch, not state.
                        let ack = pb::DispatchAck {
                            accepted: reject_reason.is_none(),
                            reason: reject_reason.clone().unwrap_or_default(),
                            task_id: task_id.clone(),
                        };
                        let _ = client
                            .publish(&ack_topic, QoS::AtLeastOnce, false, ack.encode_to_vec())
                            .await;

                        // On accept, the robot takes the task: it advances its
                        // frontier (within the same mission the task it was on
                        // becomes a finished leg; a new mission resets the frontier)
                        // and reports the new executing state — so a reconnect after
                        // a fleet restart re-announces exactly where it is. A
                        // rejected task is never taken up. The pose and any standing
                        // alarm carry through so the robot neither jumps to the
                        // origin nor drops a latched alarm mid-task.
                        if reject_reason.is_none() {
                            let report = {
                                let mut f = inflight.lock().unwrap_or_else(PoisonError::into_inner);
                                f.advance(task_id, mission_id);
                                robot_state(robot_id, pose, &f, alarms.clone())
                            };
                            let _ = client
                                .publish(
                                    &state_topic,
                                    QoS::AtLeastOnce,
                                    true,
                                    report.encode_to_vec(),
                                )
                                .await;
                        }
                    }
                    Ok(_) => {}
                    Err(_) => {
                        // Broker gone — the fleet restarting or handing over to its
                        // pair. Do not exit: rumqttc reconnects on the next poll, to
                        // the next broker when there are two, and the ConnAck arm
                        // re-announces us. Pause briefly to avoid a busy spin while
                        // no broker answers.
                        if brokers.len() > 1 {
                            eventloop.mqtt_options = options(&brokers[next]);
                            next = (next + 1) % brokers.len();
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                }
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tracer {
    use super::*;
    use std::time::{Duration, Instant};

    /// The full-fidelity execution state round-trips over a real gRPC loopback:
    /// dispatch a task, and the robot's report (over the wire) names it as
    /// `executing_task`. That is the field the fleet reconstructs a binding from
    /// after a restart (ADR-051 D2).
    #[test]
    fn executing_task_round_trips_over_a_real_grpc_loopback() {
        // A dedicated runtime brings the loopback robot up; the adapter owns its
        // own runtime, driven from this plain test thread.
        let boot = tokio::runtime::Runtime::new().unwrap();
        let robot_id = Uuid::new_v4();
        let addr = boot.block_on(async {
            ConduitRobotServer::new(robot_id)
                .serve("127.0.0.1:0".parse().unwrap())
                .await
                .unwrap()
        });

        let mut adapter =
            ConduitAdapter::connect(format!("http://{addr}"), robot_id, Capabilities::new())
                .expect("adapter connects to the loopback robot");

        // conduit declares full fidelity — the ceiling VDA5050 cannot reach.
        assert!(adapter.capabilities().has(capability::FULL_FIDELITY_STATE));

        let states = adapter.subscribe_state();

        let task_id = Uuid::new_v4();
        let task = TaskSpec::new(task_id, "navigate".to_string());
        assert!(matches!(
            adapter.dispatch(&task).unwrap(),
            AdapterAck::Accepted
        ));

        // The report, delivered over gRPC, names the dispatched task.
        let deadline = Instant::now() + Duration::from_secs(5);
        let recovered = loop {
            assert!(
                Instant::now() <= deadline,
                "no state carrying the executing task arrived over the wire"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.executing_task == Some(task_id)
            {
                break state.executing_task.unwrap();
            }
        };
        assert_eq!(recovered, task_id, "the executing task survived the hop");
    }

    /// The dispatch carries the full mission fidelity a flat VDA5050 Order drops
    /// (ADR-052 §4, ADR-051 §D2): the mission grouping, the DAG dependencies
    /// (fan-in/out), the verbatim source and the upstream order's external id. The
    /// robot receives all of them over the wire.
    #[test]
    fn dispatch_carries_full_mission_fidelity_over_the_wire() {
        let boot = tokio::runtime::Runtime::new().unwrap();
        let robot_id = Uuid::new_v4();
        let server = ConduitRobotServer::new(robot_id);
        let mut dispatch_rx = server.dispatch_receiver();
        let addr =
            boot.block_on(async { server.serve("127.0.0.1:0".parse().unwrap()).await.unwrap() });

        let mut adapter =
            ConduitAdapter::connect(format!("http://{addr}"), robot_id, Capabilities::new())
                .expect("adapter connects");

        let mission_id = Uuid::new_v4();
        let dep_a = Uuid::new_v4();
        let dep_b = Uuid::new_v4();
        let source = serde_json::json!({"mission": "verbatim", "steps": 2});
        let mut task = TaskSpec::new(Uuid::new_v4(), "navigate").with_mission(mission_id);
        task.depends_on = vec![dep_a, dep_b];
        task = task
            .with_mission_source(source.clone())
            .with_external_id("MES-4711");
        adapter.dispatch(&task).expect("dispatch reaches the robot");

        let got = boot.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                loop {
                    if let Some(req) = dispatch_rx.borrow_and_update().clone() {
                        return req;
                    }
                    dispatch_rx.changed().await.unwrap();
                }
            })
            .await
            .expect("the dispatch arrived over the wire")
        });

        assert_eq!(got.mission_id, mission_id.to_string(), "mission grouping");
        assert_eq!(
            got.depends_on,
            vec![dep_a.to_string(), dep_b.to_string()],
            "the DAG dependencies (fan-in) — VDA5050's linear sequence cannot carry these"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&got.mission_source).unwrap(),
            source,
            "the verbatim mission source"
        );
        assert_eq!(
            got.external_id, "MES-4711",
            "the upstream order identity — VDA5050 collapses the order wrapper"
        );
    }
}

#[cfg(test)]
mod test_broker {
    //! The embedded `rumqttd` broker the MQTT tests stand up, with the fleet's hub
    //! linked to it the way a fleet links its own.
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    /// The listener identity of an mTLS broker and the CA its clients chain to.
    pub struct BrokerTls {
        pub ca: PathBuf,
        pub cert: PathBuf,
        pub key: PathBuf,
    }

    /// Starts a v4 broker on a free loopback port, over mTLS when `tls` is given,
    /// and returns the port with the hub linked to it. Blocks until the listener
    /// accepts connections.
    pub fn start(tls: Option<&BrokerTls>) -> (u16, ConduitHub) {
        // rumqttd builds its rustls config off the process-default provider; the
        // workspace is ring-only (ADR-041), so install ring as the default here.
        let _ = rustls::crypto::ring::default_provider().install_default();

        // A small TOCTOU window remains between releasing the port and the broker
        // binding it, acceptable for a loopback test.
        let port = {
            let sock = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            sock.local_addr().unwrap().port()
        };

        let path = |p: &PathBuf| p.to_string_lossy().into_owned();
        let server = rumqttd::ServerSettings {
            name: "v4".to_owned(),
            listen: format!("127.0.0.1:{port}").parse().unwrap(),
            // A `capath` makes the broker require and verify client certificates.
            tls: tls.map(|t| rumqttd::TlsConfig::Rustls {
                capath: Some(path(&t.ca)),
                certpath: path(&t.cert),
                keypath: path(&t.key),
            }),
            next_connection_delay_ms: 0,
            connections: rumqttd::ConnectionSettings {
                connection_timeout_ms: 10_000,
                max_payload_size: 1024 * 1024,
                max_inflight_count: 100,
                auth: None,
                external_auth: None,
                dynamic_filters: false,
            },
        };
        let mut v4 = HashMap::new();
        v4.insert("v4".to_owned(), server);
        let config = rumqttd::Config {
            id: 0,
            router: rumqttd::RouterConfig {
                max_connections: 100,
                max_outgoing_packet_count: 200,
                max_segment_size: 104_857_600,
                max_segment_count: 10,
                ..Default::default()
            },
            v4: Some(v4),
            ..Default::default()
        };

        let mut broker = rumqttd::Broker::new(config);
        let hub = ConduitHub::attach(&broker).expect("the hub links to the broker");
        std::thread::spawn(move || {
            let _ = broker.start();
        });

        let deadline = Instant::now() + Duration::from_secs(5);
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(Instant::now() <= deadline, "broker did not come up");
            std::thread::sleep(Duration::from_millis(20));
        }
        (port, hub)
    }

    /// What a bare MQTT client saw from the broker.
    #[derive(Debug)]
    pub enum Seen {
        Subscribed,
        Publish,
        /// The connection ended; nothing follows.
        Closed,
    }

    /// A bare MQTT client, for the things a conduit robot never does: it publishes
    /// and subscribes wherever the test points it. Returns the client and what the
    /// broker sent back.
    pub fn raw_client(
        name: &str,
        port: u16,
        tls: Option<Arc<rustls::ClientConfig>>,
    ) -> (rumqttc::Client, mpsc::Receiver<Seen>) {
        let mut opts = MqttOptions::new(name, "127.0.0.1", port);
        opts.set_keep_alive(Duration::from_secs(5));
        if let Some(tls) = tls {
            opts.set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(tls)));
        }
        let (client, mut connection) = rumqttc::Client::new(opts, 16);
        let (tx, seen) = mpsc::channel();
        std::thread::spawn(move || {
            for event in connection.iter() {
                let sent = match event {
                    Ok(Event::Incoming(Packet::SubAck(_))) => tx.send(Seen::Subscribed),
                    Ok(Event::Incoming(Packet::Publish(_))) => tx.send(Seen::Publish),
                    Ok(_) => Ok(()),
                    Err(_) => {
                        let _ = tx.send(Seen::Closed);
                        break;
                    }
                };
                if sent.is_err() {
                    break;
                }
            }
        });
        (client, seen)
    }

    /// Waits for the state report `wanted` accepts, failing the test after 10 s.
    pub fn await_state(
        states: &mpsc::Receiver<RobotStateUpdated>,
        what: &str,
        wanted: impl Fn(&RobotStateUpdated) -> bool,
    ) -> RobotStateUpdated {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(Instant::now() <= deadline, "no state {what} arrived");
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && wanted(&state)
            {
                return state;
            }
        }
    }
}

#[cfg(test)]
mod hub_tracer {
    //! The fleet's seat on its own broker: the contract the dialing adapter keeps,
    //! over the in-process link.
    use super::test_broker::{await_state, raw_client};
    use super::*;
    use std::time::Duration;

    /// Brings `robot` up on the plaintext broker at `port`. The runtime drives the
    /// robot's react loop, so it has to outlive the test body.
    fn robot_up(robot: MqttConduitRobot, port: u16) -> tokio::runtime::Runtime {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime
            .block_on(robot.serve("127.0.0.1".to_owned(), port))
            .expect("robot connects to the broker");
        runtime
    }

    #[test]
    fn a_dispatch_round_trips_through_the_hub() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(MqttConduitRobot::new(robot_id), port);

        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        assert!(adapter.capabilities().has(capability::FULL_FIDELITY_STATE));
        let states = adapter.subscribe_state();

        let task_id = Uuid::new_v4();
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(task_id, "navigate"))
                .unwrap(),
            AdapterAck::Accepted
        ));
        await_state(&states, "naming the dispatched task", |s| {
            s.executing_task == Some(task_id)
        });
    }

    #[test]
    fn a_rejection_returns_through_the_hub() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id).rejecting("busy: carrying a load"),
            port,
        );

        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        match adapter
            .dispatch(&TaskSpec::new(Uuid::new_v4(), "navigate"))
            .unwrap()
        {
            AdapterAck::Rejected { reason } => assert_eq!(reason, "busy: carrying a load"),
            other => panic!("expected the robot's rejection, got {other:?}"),
        }
    }

    /// State is last-known: a robot that reported before the fleet opened its
    /// channel is heard all the same, or it would sit unheard and unschedulable.
    #[test]
    fn the_retained_state_reaches_an_adapter_opened_after_the_robot_reported() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let mission_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id).executing(task_id, mission_id, Vec::new()),
            port,
        );

        let adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let state = await_state(&adapter.subscribe_state(), "carrying the frontier", |s| {
            s.executing_mission.is_some()
        });
        assert_eq!(state.executing_task, Some(task_id));
        assert_eq!(state.executing_mission, Some(mission_id));
    }

    /// A robot's channel is opened again while the old adapter is still around:
    /// the new one hears the last state, and the old one going away later does not
    /// take the new one's route with it.
    #[test]
    fn a_channel_opened_again_works_and_survives_the_old_adapter() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id).executing(task_id, Uuid::new_v4(), Vec::new()),
            port,
        );

        let old = hub.adapter(robot_id, Capabilities::new()).unwrap();
        await_state(&old.subscribe_state(), "on the first adapter", |s| {
            s.executing_task == Some(task_id)
        });

        let mut new = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let states = new.subscribe_state();
        await_state(&states, "on the second adapter", |s| {
            s.executing_task == Some(task_id)
        });

        drop(old);
        let next = Uuid::new_v4();
        assert!(matches!(
            new.dispatch(&TaskSpec::new(next, "navigate")).unwrap(),
            AdapterAck::Accepted
        ));
        await_state(&states, "naming the task dispatched after the drop", |s| {
            s.executing_task == Some(next)
        });
    }

    /// The robot a report counts for is the one whose topic carried it, whatever id
    /// the payload names: the broker vouches for the topic, nothing vouches for the
    /// payload.
    #[test]
    fn a_report_counts_for_the_robot_whose_topic_carried_it() {
        let (port, hub) = test_broker::start(None);
        let sender = Uuid::new_v4();
        let named = Uuid::new_v4();
        let of_sender = hub.adapter(sender, Capabilities::new()).unwrap();
        let of_named = hub.adapter(named, Capabilities::new()).unwrap();
        let sender_states = of_sender.subscribe_state();
        let named_states = of_named.subscribe_state();

        let task_id = Uuid::new_v4();
        let (client, _seen) = raw_client("sender", port, None);
        let report = pb::RobotState {
            robot_id: named.to_string(),
            executing_task: task_id.to_string(),
            ..Default::default()
        };
        client
            .publish(
                state_topic(sender),
                QoS::AtLeastOnce,
                false,
                report.encode_to_vec(),
            )
            .unwrap();

        let state = await_state(&sender_states, "on the sender's adapter", |s| {
            s.executing_task == Some(task_id)
        });
        assert_eq!(state.robot_id, sender);
        assert!(
            named_states
                .recv_timeout(Duration::from_millis(300))
                .is_err(),
            "the robot the payload names heard nothing"
        );
    }
}

#[cfg(test)]
mod mqtt_tracer {
    //! The conduit contract over MQTT + protobuf, the production transport
    //! (ADR-052 §D6), with the fleet dialing the broker like the robot does — the
    //! posture of a broker outside the fleet process. Each test stands up an
    //! embedded `rumqttd` broker in-process, the way the gRPC tracer stands up a
    //! loopback tonic server, then proves the same full-fidelity round-trip rides MQTT
    //! with the connection direction reversed to robot->broker.
    use super::*;
    use std::time::{Duration, Instant};

    /// Start an embedded plaintext broker on a free port and return the port.
    fn start_broker() -> u16 {
        test_broker::start(None).0
    }

    /// The full-fidelity execution state round-trips over a real MQTT broker: a
    /// dispatch reaches the robot, and the robot's report (over the wire) names
    /// it as `executing_task` — the field the fleet reconstructs a binding from
    /// after a restart (ADR-051 §D2). The gRPC tracer's claim, now over the
    /// confirmed production transport (ADR-052 §D6).
    #[test]
    fn executing_task_round_trips_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();

        // Bring the loopback robot up on the broker (subscribed to its command
        // topic before any dispatch is sent).
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");

        // conduit declares full fidelity — the ceiling VDA5050 cannot reach —
        // regardless of the transport underneath.
        assert!(adapter.capabilities().has(capability::FULL_FIDELITY_STATE));

        let states = adapter.subscribe_state();

        let task_id = Uuid::new_v4();
        let task = TaskSpec::new(task_id, "navigate".to_string());
        assert!(matches!(
            adapter.dispatch(&task).unwrap(),
            AdapterAck::Accepted
        ));

        // The report, delivered over MQTT, names the dispatched task.
        let deadline = Instant::now() + Duration::from_secs(10);
        let recovered = loop {
            assert!(
                Instant::now() <= deadline,
                "no state carrying the executing task arrived over MQTT"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.executing_task == Some(task_id)
            {
                break state.executing_task.unwrap();
            }
        };
        assert_eq!(
            recovered, task_id,
            "the executing task survived the MQTT hop"
        );
    }

    /// A standing alarm rides MQTT (ADR-054): a robot with a latched E-stop
    /// carries it on its retained state report, and the adapter recovers the grade
    /// and recovery kind over the wire — the graded, recovery-tagged detail the
    /// fleet's `AlarmManager` needs, over the production transport.
    #[test]
    fn standing_alarm_round_trips_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();

        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .with_alarms(vec![pb::Alarm {
                    code: "estop_activated".to_owned(),
                    grade: "Emergency".to_owned(),
                    message: "emergency stop latched on the vehicle".to_owned(),
                    recovery: "Manual".to_owned(),
                }])
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");

        let states = adapter.subscribe_state();

        // The retained initial report carries the standing alarm to whichever side
        // subscribes second — no dispatch needed, the alarm just stands.
        let deadline = Instant::now() + Duration::from_secs(10);
        let state = loop {
            assert!(
                Instant::now() <= deadline,
                "no state carrying the standing alarm arrived over MQTT"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && !state.alarms.is_empty()
            {
                break state;
            }
        };
        let alarm = state.alarms.first().unwrap();
        assert_eq!(
            alarm.code, "estop_activated",
            "the alarm code survived the hop"
        );
        assert_eq!(
            alarm.grade,
            AlarmGrade::Emergency,
            "the grade survived — the fleet raises it at this severity"
        );
        assert_eq!(
            alarm.recovery,
            AlarmRecovery::Manual,
            "the recovery kind survived — the operator must walk to the vehicle"
        );
        // D5 (ADR-054): the fault summary is derived from the alarm report, so a
        // robot reporting an E-stop cannot decode as fault-clear (and read Ready).
        assert_eq!(
            state.fault,
            RobotFaultState::EmergencyStop,
            "an Emergency alarm decodes to an emergency-stop fault"
        );
        assert_eq!(
            state.estop_release,
            Some(EmergencyStopRelease::Manual),
            "a manual-recovery E-stop is released at the vehicle"
        );
    }

    /// A robot mid-flight re-announces its execution frontier on connect
    /// (ADR-051 D2): a robot seeded as executing a task within a mission, with two
    /// legs already finished, carries the whole frontier on its retained state
    /// report. A fleet that restarts under this robot recovers the binding from this
    /// report and reconciles it (finished legs stay done, the executing leg is
    /// pinned) rather than re-dispatching.
    #[test]
    fn a_seeded_frontier_is_reannounced_on_connect_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let mission_id = Uuid::new_v4();
        let done_a = Uuid::new_v4();
        let done_b = Uuid::new_v4();

        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .executing(task_id, mission_id, vec![done_a, done_b])
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");

        let states = adapter.subscribe_state();

        // The retained frontier reaches the adapter — the report a restarted fleet
        // reconciles from, no dispatch needed.
        let deadline = Instant::now() + Duration::from_secs(10);
        let state = loop {
            assert!(
                Instant::now() <= deadline,
                "no state carrying the recovery frontier arrived over MQTT"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.executing_mission.is_some()
            {
                break state;
            }
        };
        assert_eq!(
            state.executing_task,
            Some(task_id),
            "the executing task survived the hop"
        );
        assert_eq!(
            state.executing_mission,
            Some(mission_id),
            "and the mission it belongs to"
        );
        assert_eq!(
            state.completed_tasks,
            vec![done_a, done_b],
            "and the finished-leg frontier a flat VDA5050 State cannot carry"
        );
    }

    /// Accepted dispatches advance the robot's recovery frontier over MQTT
    /// (ADR-051 D2): a second task in the same mission carries the first as a
    /// finished leg, so a reconnect after a restart re-announces exactly where the
    /// robot is — not just the current task but the progress behind it.
    #[test]
    fn dispatches_advance_the_recovery_frontier_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();
        let mission_id = Uuid::new_v4();

        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");
        let states = adapter.subscribe_state();

        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(first, "navigate").with_mission(mission_id))
                .unwrap(),
            AdapterAck::Accepted
        ));
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(second, "navigate").with_mission(mission_id))
                .unwrap(),
            AdapterAck::Accepted
        ));

        // The report for the second task carries the first as a finished leg.
        let deadline = Instant::now() + Duration::from_secs(10);
        let state = loop {
            assert!(
                Instant::now() <= deadline,
                "no state advancing the frontier to the second task arrived over MQTT"
            );
            if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
                && state.executing_task == Some(second)
            {
                break state;
            }
        };
        assert_eq!(
            state.executing_mission,
            Some(mission_id),
            "the mission carried through"
        );
        assert_eq!(
            state.completed_tasks,
            vec![first],
            "the first task advanced to a finished leg of the frontier"
        );
    }

    /// The dispatch fidelity (ADR-052 §4) rides MQTT intact: the mission grouping,
    /// the DAG dependencies (fan-in/out), the verbatim source and the external id all
    /// reach the robot over the wire — the same fidelity the gRPC tracer proves,
    /// over the production transport.
    #[test]
    fn dispatch_carries_full_mission_fidelity_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();

        let robot = MqttConduitRobot::new(robot_id);
        let mut dispatch_rx = robot.dispatch_receiver();
        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            robot
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects");
        });

        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects");

        let mission_id = Uuid::new_v4();
        let dep_a = Uuid::new_v4();
        let dep_b = Uuid::new_v4();
        let source = serde_json::json!({"mission": "verbatim", "steps": 2});
        let mut task = TaskSpec::new(Uuid::new_v4(), "navigate").with_mission(mission_id);
        task.depends_on = vec![dep_a, dep_b];
        task = task
            .with_mission_source(source.clone())
            .with_external_id("MES-4711");
        adapter.dispatch(&task).expect("dispatch reaches the robot");

        let got = boot.block_on(async {
            tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if let Some(req) = dispatch_rx.borrow_and_update().clone() {
                        return req;
                    }
                    dispatch_rx.changed().await.unwrap();
                }
            })
            .await
            .expect("the dispatch arrived over MQTT")
        });

        assert_eq!(got.mission_id, mission_id.to_string(), "mission grouping");
        assert_eq!(
            got.depends_on,
            vec![dep_a.to_string(), dep_b.to_string()],
            "the DAG dependencies (fan-in) — VDA5050's linear sequence cannot carry these"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&got.mission_source).unwrap(),
            source,
            "the verbatim mission source"
        );
        assert_eq!(
            got.external_id, "MES-4711",
            "the upstream order identity — VDA5050 collapses the order wrapper"
        );
    }

    /// The robot's rejection travels back over MQTT: a rejecting robot acks with
    /// `accepted = false` on the ack topic, and the adapter's `dispatch` returns
    /// [`AdapterAck::Rejected`] carrying the reason — the accept/reject fidelity
    /// gRPC's synchronous reply has, now over MQTT's pub/sub.
    #[test]
    fn dispatch_rejection_returns_over_mqtt() {
        let port = start_broker();
        let robot_id = Uuid::new_v4();

        let boot = tokio::runtime::Runtime::new().unwrap();
        boot.block_on(async {
            MqttConduitRobot::new(robot_id)
                .rejecting("busy: carrying a load")
                .serve("127.0.0.1".to_owned(), port)
                .await
                .expect("robot connects to the broker");
        });

        let mut adapter = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .expect("adapter connects to the broker");

        let task = TaskSpec::new(Uuid::new_v4(), "navigate".to_string());
        match adapter.dispatch(&task).expect("the ack returns over MQTT") {
            AdapterAck::Rejected { reason } => {
                assert_eq!(
                    reason, "busy: carrying a load",
                    "the reason survived the hop"
                );
            }
            other => panic!("expected the robot's rejection, got {other:?}"),
        }
    }
}

#[cfg(test)]
mod mqtt_mtls_tracer {
    //! The conduit MQTT transport with mTLS (ADR-052 §D6, ADR-041) and the broker
    //! keeping each robot to its own topics (ADR-053). A throwaway site PKI is
    //! issued with probe-tls's issuer, the embedded broker requires client
    //! certificates, each robot dials out with the certificate naming its tenant,
    //! and the fleet sits on the hub. Proves the round trip holds over mTLS and that
    //! a robot's certificate opens no topic of another robot.
    use super::test_broker::{BrokerTls, Seen, await_state, raw_client};
    use super::*;
    use std::time::Duration;

    use probe_tls::issue::{Issued, LeafKind, new_ca, new_leaf, new_robot_leaf};
    use probe_tls::{ClientTlsMaterial, rustls_client_config};

    /// A throwaway PKI for one test: the site CA and the broker's server leaf.
    /// Client leaves are issued from it as each test needs them.
    struct Pki {
        ca: Issued,
        server: Issued,
    }

    fn issue_pki() -> Pki {
        let ca = new_ca("conduit-mtls-test", 1).expect("CA issues");
        let server = new_leaf(
            &ca.cert_pem,
            &ca.key_pem,
            LeafKind::Server,
            &["127.0.0.1".to_owned(), "localhost".to_owned()],
            1,
        )
        .expect("server leaf issues");
        Pki { ca, server }
    }

    /// The rustls client config of a dialing party: verify the broker against the
    /// site CA and present `identity`, if any. Built the way the servers build
    /// theirs (probe-tls), so the tests exercise the real material path.
    fn client_config(pki: &Pki, identity: Option<&Issued>) -> Arc<rustls::ClientConfig> {
        let material = ClientTlsMaterial {
            ca_pem: pki.ca.cert_pem.clone().into_bytes(),
            identity: identity.map(|leaf| {
                (
                    leaf.cert_pem.clone().into_bytes(),
                    leaf.key_pem.clone().into_bytes(),
                )
            }),
        };
        rustls_client_config(&material).expect("client config builds")
    }

    /// The client config of `robot_id` holding its own certificate.
    fn robot_config(pki: &Pki, robot_id: Uuid) -> Arc<rustls::ClientConfig> {
        let leaf = new_robot_leaf(&pki.ca.cert_pem, &pki.ca.key_pem, &robot_id.to_string(), 1)
            .expect("robot leaf issues");
        client_config(pki, Some(&leaf))
    }

    /// The directory a test's broker reads its TLS material from, removed when the
    /// test ends. rumqttd opens the files again for every connection it accepts, so
    /// they have to stay for as long as the broker is dialed.
    struct PkiDir(std::path::PathBuf);

    impl Drop for PkiDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Start an embedded broker over mTLS: it presents the server leaf and requires
    /// a client certificate signed by the site CA.
    fn start_tls_broker(pki: &Pki, test: &str) -> (u16, ConduitHub, PkiDir) {
        let dir = std::env::temp_dir().join(format!("conduit-mtls-{test}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let tls = BrokerTls {
            ca: dir.join("ca.crt"),
            cert: dir.join("server.crt"),
            key: dir.join("server.key"),
        };
        std::fs::write(&tls.ca, &pki.ca.cert_pem).unwrap();
        std::fs::write(&tls.cert, &pki.server.cert_pem).unwrap();
        std::fs::write(&tls.key, &pki.server.key_pem).unwrap();
        let (port, hub) = test_broker::start(Some(&tls));
        (port, hub, PkiDir(dir))
    }

    /// Brings `robot` up over mTLS with `tls`. The runtime drives the robot's react
    /// loop, so it has to outlive the test body.
    fn robot_up(
        robot: MqttConduitRobot,
        port: u16,
        tls: Arc<rustls::ClientConfig>,
    ) -> tokio::runtime::Runtime {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime
            .block_on(robot.serve_mtls("127.0.0.1".to_owned(), port, tls))
            .expect("robot connects over mTLS");
        runtime
    }

    /// Fails the test unless the first thing the broker does is end the connection.
    fn await_closed(seen: &mpsc::Receiver<Seen>, what: &str) {
        let answer = seen
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("{what}: the broker kept the connection open"));
        assert!(
            matches!(answer, Seen::Closed),
            "{what}: the broker answered {answer:?} instead of closing"
        );
    }

    /// The full-fidelity round-trip holds over mTLS: the robot presents its own
    /// certificate, the fleet sits on the hub, and the executing task survives the
    /// hop — transport security does not change the contract, only secures the wire.
    #[test]
    fn executing_task_round_trips_over_mtls() {
        let pki = issue_pki();
        let (port, hub, _pki_dir) = start_tls_broker(&pki, "ok");
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id),
            port,
            robot_config(&pki, robot_id),
        );

        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let states = adapter.subscribe_state();

        let task_id = Uuid::new_v4();
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(task_id, "navigate"))
                .unwrap(),
            AdapterAck::Accepted
        ));
        await_state(&states, "carrying the executing task over mTLS", |s| {
            s.executing_task == Some(task_id)
        });
    }

    /// mTLS is enforced, not decorative: a client that verifies the broker but
    /// presents no certificate of its own is refused at the handshake, so
    /// `connect_mtls` fails rather than silently attaching.
    #[test]
    fn broker_rejects_a_client_without_a_certificate() {
        let pki = issue_pki();
        let (port, _hub, _pki_dir) = start_tls_broker(&pki, "anonymous");

        let result = MqttConduitAdapter::connect_mtls(
            "127.0.0.1".to_owned(),
            port,
            Uuid::new_v4(),
            Capabilities::new(),
            client_config(&pki, None),
        );
        assert!(
            result.is_err(),
            "a client without a certificate must be refused by the mTLS broker"
        );
    }

    /// A CA signature alone says only "one of ours". The certificate every site
    /// service shares names no robot, so the broker has no topics to give it.
    #[test]
    fn a_certificate_that_names_no_robot_is_refused() {
        let pki = issue_pki();
        let (port, _hub, _pki_dir) = start_tls_broker(&pki, "shared");
        let shared = new_leaf(&pki.ca.cert_pem, &pki.ca.key_pem, LeafKind::Client, &[], 1)
            .expect("client leaf issues");

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let served = runtime.block_on(MqttConduitRobot::new(Uuid::new_v4()).serve_mtls(
            "127.0.0.1".to_owned(),
            port,
            client_config(&pki, Some(&shared)),
        ));
        assert!(
            served.is_err(),
            "the shared client certificate must not open a robot's channel"
        );
    }

    #[test]
    fn a_robot_cannot_read_another_robots_commands() {
        let pki = issue_pki();
        let (port, hub, _pki_dir) = start_tls_broker(&pki, "read");
        let owner = Uuid::new_v4();
        let intruder = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(owner),
            port,
            robot_config(&pki, owner),
        );
        let mut adapter = hub.adapter(owner, Capabilities::new()).unwrap();

        let (spy, seen) = raw_client("spy", port, Some(robot_config(&pki, intruder)));
        spy.subscribe(cmd_topic(owner), QoS::AtLeastOnce).unwrap();
        await_closed(&seen, "subscribing to another robot's command topic");

        // The owner is untouched by the intruder's attempt.
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(Uuid::new_v4(), "navigate"))
                .unwrap(),
            AdapterAck::Accepted
        ));
    }

    #[test]
    fn a_robot_cannot_forge_another_robots_state() {
        let pki = issue_pki();
        let (port, hub, _pki_dir) = start_tls_broker(&pki, "forge");
        let victim = Uuid::new_v4();
        let intruder = Uuid::new_v4();
        let adapter = hub.adapter(victim, Capabilities::new()).unwrap();
        let states = adapter.subscribe_state();

        let (client, seen) = raw_client("forger", port, Some(robot_config(&pki, intruder)));
        let forged = pb::RobotState {
            robot_id: victim.to_string(),
            executing_task: Uuid::new_v4().to_string(),
            ..Default::default()
        };
        client
            .publish(
                state_topic(victim),
                QoS::AtLeastOnce,
                true,
                forged.encode_to_vec(),
            )
            .unwrap();
        await_closed(&seen, "publishing another robot's state");

        assert!(
            states.recv_timeout(Duration::from_millis(300)).is_err(),
            "nothing reached the victim's adapter"
        );
    }

    #[test]
    fn a_robot_cannot_subscribe_outside_its_tenant() {
        let pki = issue_pki();
        let (port, _hub, _pki_dir) = start_tls_broker(&pki, "wide");

        let (wide, seen) = raw_client("wide", port, Some(robot_config(&pki, Uuid::new_v4())));
        wide.subscribe("#", QoS::AtLeastOnce).unwrap();
        await_closed(&seen, "subscribing to every topic");
    }

    /// A fleet that dials the broker is one more client to it, held to whatever the
    /// broker's rule gives its certificate. Against this broker that is one robot's
    /// tenant, which is why a fleet embedding the broker sits on the hub instead.
    #[test]
    fn a_dialing_adapter_reaches_the_robot_whose_tenant_its_certificate_names() {
        let pki = issue_pki();
        let (port, _hub, _pki_dir) = start_tls_broker(&pki, "dialing");
        let robot_id = Uuid::new_v4();
        let _robot = robot_up(
            MqttConduitRobot::new(robot_id),
            port,
            robot_config(&pki, robot_id),
        );

        let mut adapter = MqttConduitAdapter::connect_mtls(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
            robot_config(&pki, robot_id),
        )
        .expect("adapter connects over mTLS");
        let states = adapter.subscribe_state();

        let task_id = Uuid::new_v4();
        assert!(matches!(
            adapter
                .dispatch(&TaskSpec::new(task_id, "navigate"))
                .unwrap(),
            AdapterAck::Accepted
        ));
        await_state(&states, "carrying the executing task over mTLS", |s| {
            s.executing_task == Some(task_id)
        });
    }
}

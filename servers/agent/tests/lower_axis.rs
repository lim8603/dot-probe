//! The lower axis: the agent asks the managed software and respects its answer.
//!
//! The real order-sim surface is stood up. A hand-made responder would prove only that our
//! client matches our stub and say nothing about whether `managed_sw.proto` is a contract
//! that can actually be implemented; that is exactly the claim under test, so a stub would
//! leave nothing to test.
//!
//! Tests that start processes use this test binary itself. `sleep` does not exist on
//! Windows and `ping` takes different arguments per OS; a test that cannot run on every OS
//! hides exactly the defects it is meant to catch.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use probe_proto::managedsw as mpb;
use probe_proto::managedsw::managed_software_service_server::{
    ManagedSoftwareService, ManagedSoftwareServiceServer,
};
use tonic::Request;
use uuid::Uuid;

use probe_agent_server::control::AgentControl;
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::supervise::{ManagedEntry, Registry, Supervisor};
use probe_order_sim_server::managed::{ManagedSurface, PACKAGE_NAME, SafetySource};

/// Port the child opens the lower axis on. When unset, [`linger`] below returns at once so
/// nobody running `cargo test -- --ignored` waits a minute.
const PORT_ENV: &str = "PROBE_AGENT_TEST_PEER_PORT";
/// Number of orders the child reports as in flight.
const OUTSTANDING_ENV: &str = "PROBE_AGENT_TEST_OUTSTANDING";
/// What the child does when asked to stop cleanly: `exit` leaves at once, `ignore` accepts
/// and stays. Unset, it serves order-sim's surface as is, which leaves `RequestStop`
/// unimplemented.
const ON_STOP_ENV: &str = "PROBE_AGENT_TEST_ON_STOP";
/// File the child writes when it is asked to stop cleanly.
const STOP_MARK_ENV: &str = "PROBE_AGENT_TEST_STOP_MARK";
/// How long the child lingers. It leaves on its own even if a failed test never reaches the
/// stop.
const LINGER_SECS: u64 = 60;

/// Stand-in for managed software: both the process and the lower-axis endpoint.
///
/// Splitting the two (the process a child, the surface a task inside the test) would let
/// the stop tests pass falsely: kill the child and the surface still answers `Alive`, so
/// the agent honestly reports *running*. In a real deployment the two are one process.
#[test]
#[ignore = "helper — spawned as a child by the supervise tests, not run on its own"]
fn linger() {
    let Ok(port) = std::env::var(PORT_ENV) else {
        return;
    };
    let port: u16 = port.parse().expect("peer port");
    let outstanding: usize = std::env::var(OUTSTANDING_ENV)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let runtime = tokio::runtime::Runtime::new().expect("child runtime");
    runtime.block_on(async move {
        // 0 means the lower axis is never opened: the stand-in the silence test uses.
        if port != 0 {
            let surface = ManagedSurface::new(Arc::new(Outstanding(
                (0..outstanding).map(|i| format!("o-{i}")).collect(),
            )));
            let router = match std::env::var(ON_STOP_ENV) {
                Ok(on_stop) => tonic::transport::Server::builder().add_service(
                    ManagedSoftwareServiceServer::new(StopsCleanly {
                        inner: surface,
                        exit: on_stop == "exit",
                        mark: std::env::var(STOP_MARK_ENV).expect("stop mark path").into(),
                    }),
                ),
                Err(_) => tonic::transport::Server::builder()
                    .add_service(ManagedSoftwareServiceServer::new(surface)),
            };
            tokio::spawn(async move {
                let _ = router.serve(([127, 0, 0, 1], port).into()).await;
            });
        }
        tokio::time::sleep(Duration::from_secs(LINGER_SECS)).await;
    });
}

/// Order-sim's surface plus the optional `RequestStop`: it marks that it was asked, then
/// exits or stays as the test set.
struct StopsCleanly {
    inner: ManagedSurface<Outstanding>,
    exit: bool,
    mark: std::path::PathBuf,
}

#[tonic::async_trait]
impl ManagedSoftwareService for StopsCleanly {
    async fn query_safety(
        &self,
        request: Request<mpb::SafetyQuery>,
    ) -> Result<tonic::Response<mpb::SafetyVerdict>, tonic::Status> {
        self.inner.query_safety(request).await
    }

    async fn push_host_health(
        &self,
        request: Request<mpb::HostHealth>,
    ) -> Result<tonic::Response<mpb::HostHealthAck>, tonic::Status> {
        self.inner.push_host_health(request).await
    }

    async fn alive(
        &self,
        request: Request<mpb::AliveQuery>,
    ) -> Result<tonic::Response<mpb::AliveReply>, tonic::Status> {
        self.inner.alive(request).await
    }

    async fn request_stop(
        &self,
        request: Request<mpb::StopRequest>,
    ) -> Result<tonic::Response<mpb::StopAck>, tonic::Status> {
        let request = request.into_inner();
        std::fs::write(&self.mark, request.grace_secs.to_string()).expect("stop mark");
        if self.exit {
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                std::process::exit(0);
            });
        }
        Ok(tonic::Response::new(mpb::StopAck {
            request_id: request.request_id,
            accepted: true,
            detail: String::new(),
        }))
    }
}

/// Simulator with as many orders in flight as the test sets.
struct Outstanding(Vec<String>);

impl SafetySource for Outstanding {
    fn outstanding(&self) -> Vec<String> {
        self.0.clone()
    }
}

/// A port nobody uses.
async fn free_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    port
}

/// Waits until the child's lower axis starts answering.
///
/// Without waiting, the first call would fail with connection refused and become
/// `Unreachable`, and every test would only re-check *silence holds*.
async fn wait_ready(port: u16) {
    let probe = probe_agent_server::peers::client::PeerClient::connect_lazy(
        PACKAGE_NAME,
        &format!("http://127.0.0.1:{port}"),
    )
    .expect("peer address");
    for _ in 0..150 {
        if probe.alive().await.is_some() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the managed surface never came up on {port}");
}

/// Ledger line that starts `linger` as a child.
///
/// `serve_port` is the port the child actually opens; `peer_port` is the port the ledger
/// tells the agent. Usually equal, but the silence test sets them apart on purpose.
fn linger_entry(
    package_name: &str,
    peer_port: u16,
    serve_port: u16,
    outstanding: usize,
) -> ManagedEntry {
    ManagedEntry {
        package_name: package_name.to_owned(),
        version: "0.1.0".to_owned(),
        executable: std::env::current_exe().expect("test binary path"),
        args: vec![
            "--ignored".to_owned(),
            "--exact".to_owned(),
            "linger".to_owned(),
        ],
        // Given to the child only: `set_var` is process-wide and would taint other tests running
        // in parallel, which is also why the workspace lints forbid `unsafe`.
        env: [
            (PORT_ENV.to_owned(), serve_port.to_string()),
            (OUTSTANDING_ENV.to_owned(), outstanding.to_string()),
        ]
        .into_iter()
        .collect(),
        working_dir: None,
        peer_port,
        peer_host: "127.0.0.1".to_owned(),
        peer_url: None,
        stop_grace_secs: None,
        restart: probe_agent_server::supervise::RestartPolicy::default(),
        respawn_exit_codes: Vec::new(),
        memory_protected: false,
        sw_instance_id: None,
        autostart: probe_agent_server::autostart::AutostartOptions::default(),
    }
}

/// [`linger_entry`] for a child that implements `RequestStop`; `on_stop` is `exit` or
/// `ignore`.
fn stopping_entry(port: u16, on_stop: &str, mark: &Path, grace_secs: Option<u32>) -> ManagedEntry {
    let mut entry = linger_entry(PACKAGE_NAME, port, port, 0);
    entry.env.insert(ON_STOP_ENV.to_owned(), on_stop.to_owned());
    entry
        .env
        .insert(STOP_MARK_ENV.to_owned(), mark.display().to_string());
    entry.stop_grace_secs = grace_secs;
    entry
}

fn agent_with(entries: Vec<ManagedEntry>) -> AgentControl {
    let registry = Registry::from_entries(entries, Path::new("test")).expect("registry");
    let identity = AgentIdentity::new(Uuid::new_v4(), "test-host".to_owned(), 47412);
    // The data directory is where installs write the ledger back. This suite runs no
    // install, so a temporary folder is enough and nothing is written there.
    let data_dir = std::env::temp_dir().join(format!("probe-agent-lower-axis-{}", Uuid::new_v4()));
    AgentControl::new(identity, Supervisor::new(registry, &data_dir))
}

async fn control(agent: &AgentControl, package: &str, verb: pb::ControlVerb) -> pb::ControlAck {
    agent
        .control(Request::new(pb::ControlCommand {
            envelope: None,
            package_name: package.to_owned(),
            verb: verb as i32,
        }))
        .await
        .expect("control call")
        .into_inner()
}

/// Reaps the child without going through the safety gate; for test cleanup only.
///
/// A test that confirmed a refusal cannot, by definition, stop it with `Control(Stop)`
/// (that is what it confirmed). Left alone, the child would hold the port for
/// [`LINGER_SECS`].
async fn kill(agent: &AgentControl, package: &str) {
    let _ = agent.supervisor().stop(package).await;
}

async fn state_of(agent: &AgentControl, package: &str) -> pb::SoftwareState {
    let status = agent
        .get_status(Request::new(pb::GetStatusRequest { envelope: None }))
        .await
        .expect("status")
        .into_inner();
    let entry = status
        .managed
        .into_iter()
        .find(|m| m.package_name == package)
        .expect("the package is in the status");
    pb::SoftwareState::try_from(entry.state).expect("known state")
}

#[tokio::test]
async fn a_refusal_from_the_managed_software_stops_the_stop() {
    // This test is the whole claim of the lower axis: the agent is not an errand runner.
    let port = free_port().await;
    let agent = agent_with(vec![linger_entry(PACKAGE_NAME, port, port, 2)]);

    assert!(
        control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    wait_ready(port).await;

    let ack = control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStop).await;
    assert!(!ack.accepted, "a refusal must not be silently overridden");
    assert!(
        ack.error_message.contains("2 order(s) still in flight"),
        "the operator reads the vendor's sentence verbatim: {}",
        ack.error_message
    );
    assert!(
        ack.error_message.contains("retry in 30s"),
        "the retry hint must survive to the operator: {}",
        ack.error_message
    );
    // The same refusal as a code and values, for a console that words it in the operator's language.
    assert_eq!(ack.reason_code, "orders_in_flight");
    assert_eq!(
        ack.reason_params.get("count").map(String::as_str),
        Some("2")
    );
    assert_eq!(ack.retry_after_secs, 30);

    // And it really did not stop. A refusal reflected only in the message while the process
    // dies anyway is the worst defect this contract could have.
    assert_eq!(
        state_of(&agent, PACKAGE_NAME).await,
        pb::SoftwareState::SoftwareRunning
    );

    kill(&agent, PACKAGE_NAME).await;
}

#[tokio::test]
async fn an_idle_peer_lets_the_stop_through() {
    let port = free_port().await;
    let agent = agent_with(vec![linger_entry(PACKAGE_NAME, port, port, 0)]);

    assert!(
        control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    wait_ready(port).await;
    assert_eq!(
        state_of(&agent, PACKAGE_NAME).await,
        pb::SoftwareState::SoftwareRunning
    );

    let ack = control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStop).await;
    assert!(ack.accepted, "idle should clear: {}", ack.error_message);
    // Process and surface are one, so the stop takes both. If `Alive` promotion revived it
    // here, that would mean we did not kill it.
    assert_eq!(
        state_of(&agent, PACKAGE_NAME).await,
        pb::SoftwareState::SoftwareStopped
    );
}

#[tokio::test]
async fn silence_holds_the_stop() {
    // Fail closed. If nobody listens on the port the ledger names, the software may be dead or
    // busy; to the agent it is the same silence, and one of them may be moving a robot now.
    //
    // The child is alive but does not open the lower axis (`serve_port = 0`). Without a
    // process it would not be silence but plain death, and the test would be weak.
    let unheard = free_port().await;
    let agent = agent_with(vec![linger_entry("quiet-vendor", unheard, 0, 0)]);

    assert!(
        control(&agent, "quiet-vendor", pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    let ack = control(&agent, "quiet-vendor", pb::ControlVerb::ControlStop).await;
    assert!(!ack.accepted, "no answer is not permission");
    assert!(
        ack.error_message.contains("no answer"),
        "the operator must learn it was silence, not a refusal: {}",
        ack.error_message
    );
    assert_eq!(
        state_of(&agent, "quiet-vendor").await,
        pb::SoftwareState::SoftwareRunning,
        "held means still running"
    );

    kill(&agent, "quiet-vendor").await;
}

#[tokio::test]
async fn a_package_with_no_lower_axis_is_not_blocked_forever() {
    // `peer_port = 0` is a declaration, not silence. Treated like silence, every program that
    // does not implement the contract could never be stopped.
    let agent = agent_with(vec![linger_entry("legacy-wcs", 0, 0, 0)]);

    assert!(
        control(&agent, "legacy-wcs", pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    let ack = control(&agent, "legacy-wcs", pb::ControlVerb::ControlStop).await;
    assert!(ack.accepted, "{}", ack.error_message);
    assert_eq!(
        state_of(&agent, "legacy-wcs").await,
        pb::SoftwareState::SoftwareStopped
    );
}

#[tokio::test]
async fn starting_needs_no_permission() {
    // Nothing is running yet, so there is no work to endanger. If it had to ask, a start
    // would seek permission from a peer that by definition cannot answer.
    let port = free_port().await;
    let agent = agent_with(vec![linger_entry(PACKAGE_NAME, port, port, 5)]);

    let ack = control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStart).await;
    assert!(ack.accepted, "{}", ack.error_message);

    kill(&agent, PACKAGE_NAME).await;
}

#[tokio::test]
async fn alive_promotes_what_the_agent_did_not_start() {
    // For what the agent did not start, `Unreachable` is the honest answer, but a peer
    // answering `Alive` confirms at that moment that it runs. This is where the lower axis
    // earns its keep.
    //
    // It is started by hand, bypassing the agent: that is the situation this test reproduces.
    let port = free_port().await;
    let entry = linger_entry(PACKAGE_NAME, port, port, 0);
    let mut child = std::process::Command::new(&entry.executable)
        .args(&entry.args)
        .envs(&entry.env)
        .spawn()
        .expect("spawn by hand");
    wait_ready(port).await;

    let agent = agent_with(vec![entry]);
    let observed = state_of(&agent, PACKAGE_NAME).await;

    // And the agent does not claim it can stop it: a screen showing `Running` whose stop
    // button did nothing yet answered success is exactly the failure this pins down.
    let ack = control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStop).await;
    let ack_message = ack.error_message.clone();
    let ack_accepted = ack.accepted;
    // Kill and reap it. Otherwise a zombie remains, and a later test reading the process
    // table cannot tell what is alive.
    let _ = child.kill();
    let _ = child.wait();

    assert_eq!(
        observed,
        pb::SoftwareState::SoftwareRunning,
        "the peer answered, so it is running even though the agent never started it"
    );
    assert!(!ack_accepted, "the agent cannot stop what it did not start");
    assert!(
        ack_message.contains("did not start"),
        "the operator must learn why nothing happened: {ack_message}"
    );
}

#[tokio::test]
async fn a_package_this_host_does_not_manage_is_an_error_not_a_refusal() {
    // A refusal and an error differ. This means the caller's ledger and this host's ledger
    // disagree; sent in the reason field, an operator would read it as a safety refusal.
    let agent = agent_with(vec![]);
    let status = agent
        .control(Request::new(pb::ControlCommand {
            envelope: None,
            package_name: "nothing-here".to_owned(),
            verb: pb::ControlVerb::ControlStop as i32,
        }))
        .await
        .expect_err("must be a status, not an ack");
    assert_eq!(status.code(), tonic::Code::NotFound);
}

#[tokio::test]
async fn a_peer_offering_a_clean_stop_is_asked_and_exits_on_its_own() {
    let port = free_port().await;
    let mark = std::env::temp_dir().join(format!("probe-agent-stop-{}", Uuid::new_v4()));
    let agent = agent_with(vec![stopping_entry(port, "exit", &mark, None)]);
    assert!(
        control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    wait_ready(port).await;

    let started = std::time::Instant::now();
    let ack = control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStop).await;
    assert!(ack.accepted, "{}", ack.error_message);
    assert_eq!(
        std::fs::read_to_string(&mark).expect("asked to stop cleanly"),
        "30",
        "the default grace travels with the request"
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "it exited on its own, well inside the grace"
    );
    assert_eq!(
        state_of(&agent, PACKAGE_NAME).await,
        pb::SoftwareState::SoftwareStopped
    );
    let _ = std::fs::remove_file(&mark);
}

#[tokio::test]
async fn a_peer_that_outstays_its_grace_is_killed() {
    let port = free_port().await;
    let mark = std::env::temp_dir().join(format!("probe-agent-stop-{}", Uuid::new_v4()));
    let agent = agent_with(vec![stopping_entry(port, "ignore", &mark, Some(1))]);
    assert!(
        control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    wait_ready(port).await;

    let started = std::time::Instant::now();
    let ack = control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStop).await;
    assert!(ack.accepted, "{}", ack.error_message);
    assert!(mark.exists(), "asked first");
    assert!(
        started.elapsed() >= Duration::from_secs(1),
        "the grace was waited out before the kill"
    );
    assert_eq!(
        state_of(&agent, PACKAGE_NAME).await,
        pb::SoftwareState::SoftwareStopped
    );
    let _ = std::fs::remove_file(&mark);
}

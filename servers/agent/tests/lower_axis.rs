//! 아래 축 — agent 가 관리 대상에게 묻고, 그 답을 존중한다 (TASK-064 슬라이스 ②-a).
//!
//! **진짜 order-sim 의 표면을 세운다.** 손으로 만든 응답자를 쓰면 우리 클라이언트가
//! 우리 스텁과 맞는다는 것만 증명되고, `managed_sw.proto` 가 실제로 구현 가능한
//! 계약인지는 아무것도 말하지 못한다 — 이 슬라이스의 주장이 정확히 그것이라
//! 스텁으로 대신하면 시험할 것이 남지 않는다 (슬라이스 ① 이 진짜 agent 를 세운
//! 것과 같은 이유).
//!
//! 프로세스를 띄우는 시험에는 **이 테스트 바이너리 자신**을 쓴다. `sleep` 은
//! Windows 에 없고 `ping` 은 인자가 OS 마다 다르다 — 크로스 OS 를 못 도는 시험은
//! 정확히 #128 이 2주 동안 숨겼던 종류다.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use probe_proto::managedsw::managed_software_service_server::ManagedSoftwareServiceServer;
use tonic::Request;
use uuid::Uuid;

use probe_agent_server::control::AgentControl;
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::supervise::{ManagedEntry, Registry, Supervisor};
use probe_order_sim_server::managed::{ManagedSurface, PACKAGE_NAME, SafetySource};

/// 자식이 아래 축을 열 포트. 없으면 아래 [`linger`] 는 즉시 끝난다 —
/// `cargo test -- --ignored` 를 누른 사람이 1분을 기다리게 두지 않는다.
const PORT_ENV: &str = "PROBE_AGENT_TEST_PEER_PORT";
/// 자식이 *"진행 중"* 이라고 답할 주문 수.
const OUTSTANDING_ENV: &str = "PROBE_AGENT_TEST_OUTSTANDING";
/// 자식이 버티는 시간. 시험이 실패해 정지에 도달하지 못해도 스스로 물러난다.
const LINGER_SECS: u64 = 60;

/// **관리 대상 소프트웨어 대역 — 프로세스이자 아래 축 엔드포인트다.**
///
/// 둘을 갈라 놓으면(프로세스는 자식, 표면은 테스트 안 태스크) 정지 시험이
/// 거짓 통과한다: 자식을 죽여도 표면은 살아서 `Alive` 에 답하고, agent 는
/// 정직하게 *"돌고 있다"* 고 보고한다. 실제 배치에서 그 둘은 한 프로세스다.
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
        // 0 이면 아래 축을 아예 열지 않는다 — "침묵" 시험이 쓰는 대역이다.
        if port != 0 {
            let surface = ManagedSurface::new(Arc::new(Outstanding(
                (0..outstanding).map(|i| format!("o-{i}")).collect(),
            )));
            tokio::spawn(async move {
                let _ = tonic::transport::Server::builder()
                    .add_service(ManagedSoftwareServiceServer::new(surface))
                    .serve(([127, 0, 0, 1], port).into())
                    .await;
            });
        }
        tokio::time::sleep(Duration::from_secs(LINGER_SECS)).await;
    });
}

/// 시험이 정한 만큼 주문이 떠 있는 시뮬레이터.
struct Outstanding(Vec<String>);

impl SafetySource for Outstanding {
    fn outstanding(&self) -> Vec<String> {
        self.0.clone()
    }
}

/// 아무도 안 쓰는 포트 하나.
async fn free_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    port
}

/// 자식의 아래 축이 답하기 시작할 때까지 기다린다.
///
/// 기다리지 않으면 첫 호출이 연결 거부로 떨어져 `Unreachable` 이 되고, 그러면
/// 모든 시험이 *"침묵은 보류"* 만 반복 확인한다.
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

/// `linger` 를 자식으로 띄우는 원장 한 줄.
///
/// `serve_port` 는 자식이 **실제로 열** 포트, `peer_port` 는 원장이 agent 에게
/// **알려 주는** 포트다. 보통 같지만, 침묵 시험은 일부러 어긋나게 둔다.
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
        // 자식에게만 준다 — `set_var` 는 프로세스 전역이라 병렬로 도는 다른
        // 테스트까지 물들이고, 워크스페이스 린트가 `unsafe` 를 막는 이유도
        // 그것이다.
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
    }
}

fn agent_with(entries: Vec<ManagedEntry>) -> AgentControl {
    let registry = Registry::from_entries(entries, Path::new("test")).expect("registry");
    let identity = AgentIdentity::new(Uuid::new_v4(), "test-host".to_owned(), 47412);
    // 데이터 디렉터리는 **설치가 원장을 되쓸 곳**이다(③-b). 이 스위트는 설치를
    // 시키지 않으므로 임시 폴더면 충분하고, 그래서 아무것도 쓰이지 않는다.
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

/// 안전 게이트를 지나지 않고 자식을 거둔다 — **시험 뒷정리 전용**이다.
///
/// 거부를 확인한 시험은 정의상 `Control(Stop)` 으로 못 내린다(그게 확인한
/// 내용이다). 그대로 두면 자식이 [`LINGER_SECS`] 동안 포트를 물고 남는다.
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
    // 이 시험이 이 슬라이스의 주장 전부다 — agent 는 심부름꾼이 아니다.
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

    // 그리고 **정말로 안 멈췄다** — 거부가 메시지에만 반영되고 프로세스는 죽는
    // 것이 이 계약에서 가능한 최악의 결함이다.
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
    // 프로세스와 표면이 하나라 정지는 둘 다 가져간다 — `Alive` 승격이 여기서
    // 살아나면 그것은 우리가 안 죽였다는 뜻이다.
    assert_eq!(
        state_of(&agent, PACKAGE_NAME).await,
        pb::SoftwareState::SoftwareStopped
    );
}

#[tokio::test]
async fn silence_holds_the_stop() {
    // 닫히는 쪽으로 실패한다. 원장이 가리키는 포트에서 아무도 안 들으면, 그 SW 는
    // 죽었을 수도 있고 바쁠 수도 있다 — agent 에게는 같은 침묵이고, 둘 중 하나는
    // 지금 로봇을 움직이고 있다.
    //
    // 자식은 **살아 있되 아래 축을 열지 않는다**(`serve_port = 0`). 프로세스가
    // 없으면 침묵이 아니라 그냥 죽은 것이고, 그러면 시험이 무르다.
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
    // `peer_port = 0` 은 침묵이 아니라 **선언**이다. 이것을 침묵과 같이 다루면
    // 계약을 구현하지 않은 모든 SW 가 영원히 멈추지 않는다.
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
    // 아직 아무것도 안 돌고 있으니 위험에 빠뜨릴 작업이 없다. 물어봐야 한다면
    // 기동은 **정의상 답할 수 없는 상대**에게 허락을 구하는 셈이 된다.
    let port = free_port().await;
    let agent = agent_with(vec![linger_entry(PACKAGE_NAME, port, port, 5)]);

    let ack = control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStart).await;
    assert!(ack.accepted, "{}", ack.error_message);

    kill(&agent, PACKAGE_NAME).await;
}

#[tokio::test]
async fn alive_promotes_what_the_agent_did_not_start() {
    // agent 가 띄우지 않은 것은 `Unreachable` 이 정직한 답이지만, 상대가 `Alive`
    // 에 답하면 그 순간 돌고 있음이 확인된다. 아래 축이 값을 하는 자리다.
    //
    // **agent 를 거치지 않고** 손으로 띄운다 — 그게 이 시험이 재현하려는 상황이다.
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

    // 그리고 **그것을 멈출 수 있다고 말하지 않는다.** 이 조합이 #143 실기동에서
    // 나온 자리다 — 화면에는 `Running` 이라 뜨는데 정지 버튼은 아무 일도 하지
    // 않고 성공을 답했다.
    let ack = control(&agent, PACKAGE_NAME, pb::ControlVerb::ControlStop).await;
    let ack_message = ack.error_message.clone();
    let ack_accepted = ack.accepted;
    // 죽이고 **거둔다** — 거두지 않으면 좀비가 남고, 그 상태에서 다음 시험이
    // 프로세스 표를 읽으면 무엇이 살아 있는지 알 수 없다.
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
    // 거부와 오류는 다르다 — 이것은 부르는 쪽의 원장과 이 호스트의 원장이
    // 어긋났다는 뜻이고, 사유 칸에 담아 보내면 운영자가 안전 거부로 읽는다.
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

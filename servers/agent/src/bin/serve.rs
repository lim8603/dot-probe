//! `agent-serve` — 호스트에 심는 대리인 (TASK-064 슬라이스 ①).
//!
//! 사람이 손으로 심는 **유일한 물건**이다 (ADR-046 §Decision 3). 심고 나면 이
//! 호스트는 원격에서 쓸 수 있게 되고, 그 뒤 올라가는 것들은 전부 원격이다.
//!
//! 지금 하는 일 — **발견 질의에 답하고**(UDP + mDNS), `AgentControlService` 를
//! 열고, **관리 대상 소프트웨어를 띄우고 내리고**(아래 축 3 RPC 로 먼저 물어보고
//! 나서), 헬스를 보고하며, **릴리즈를 당겨 받아 검증까지 한다**(③-a).
//! 설치 국면(`Install`)은 ③-b.
//!
//! # 환경변수
//!
//! | 이름 | 기본값 | 무엇 |
//! |---|---|---|
//! | `PROBE_AGENT_DATA_DIR` | `./storages/agent` | `agent-id` 와 `managed.json` 이 사는 곳 |
//! | `PROBE_AGENT_DISCOVERY_PORT` | `27411` | UDP 질의를 듣는 포트 |
//! | `PROBE_AGENT_CONTROL_ADDR` | `0.0.0.0:27412` | gRPC 제어 표면 |
//! | `PROBE_AGENT_REPORT_URL` | `http://127.0.0.1:27420` | Solution 의 `ReportHealth`·`DownloadRelease` 표면 |
//! | `PROBE_AGENT_REPORT_INTERVAL_SECS` | `15` | 보고 주기 — **주기는 agent 가 정한다** |
//! | `OTA_PUBLIC_KEY` | (없음) | 믿는 서명 키. 쉼표로 **여러 개**(회전 창). 없으면 `Stage`·`Install` 만 거절한다 |
//! | `PROBE_AGENT_INSTALL_ROOT` | `<data_dir>/apps` | 설치가 풀릴 뿌리. **호스트가 정한다** — 벤더 매니페스트는 이 아래 폴더 이름만 고른다 |
//!
//! TLS 는 `probe-tls` 의 환경변수를 그대로 따른다 (ADR-041) — **위 축만** 그렇다.
//! 아래 축은 같은 호스트 안이라 기본이 평문이고, 걸어야 하면 `managed.json` 의
//! `peer_url` 에 `https://…` 를 적는다 (`supervise::ManagedEntry::peer_endpoint`).

use std::net::SocketAddr;
use std::path::PathBuf;

use probe_agent_server::control::{AgentControl, StageContext};
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::{DEFAULT_CONTROL_PORT, DEFAULT_DISCOVERY_PORT, net};

use probe_proto::agent::agent_control_service_server::AgentControlServiceServer;

/// Solution 의 인바운드 표면 기본 주소 (`SOLUTION_AGENT_GRPC_ADDR` 의 짝).
const DEFAULT_REPORT_URL: &str = "http://127.0.0.1:27420";

fn env_or<T: std::str::FromStr>(name: &str, fallback: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(fallback)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // `fmt::init()` 의 기본값은 ERROR 라, 기동 배너도 경고도 안 보인다 —
    // #130 이 정확히 그 자리에서 물렸다. info 로 세운다.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let data_dir: PathBuf = std::env::var("PROBE_AGENT_DATA_DIR")
        .unwrap_or_else(|_| "./storages/agent".to_owned())
        .into();
    let control_addr: SocketAddr = std::env::var("PROBE_AGENT_CONTROL_ADDR")
        .unwrap_or_else(|_| format!("0.0.0.0:{DEFAULT_CONTROL_PORT}"))
        .parse()?;
    let discovery_port: u16 = env_or("PROBE_AGENT_DISCOVERY_PORT", DEFAULT_DISCOVERY_PORT);

    let identity = AgentIdentity::load_or_create(&data_dir, control_addr.port())?;
    tracing::info!(
        agent_id = %identity.agent_id,
        host = %identity.host_name,
        os = %identity.os,
        version = %identity.agent_version,
        "probe-agent starting"
    );

    // 이 호스트가 무엇을 관리하는지. 없으면 빈 원장이다 — 갓 심은 agent 가
    // 정상적으로 지나는 상태이고, 여기서 세우면 아직 아무것도 안 깐 호스트에
    // agent 를 심을 수 없다.
    let registry = probe_agent_server::supervise::Registry::load(&data_dir)?;
    for entry in registry.entries() {
        tracing::info!(
            package = %entry.package_name,
            version = %entry.version,
            lower_axis = entry.peer_endpoint().as_deref().unwrap_or("(none declared)"),
            "agent: managing"
        );
    }
    if registry.is_empty() {
        tracing::info!(
            "agent: managing nothing yet — put {} in {} to declare it",
            probe_agent_server::supervise::REGISTRY_FILE,
            data_dir.display()
        );
    }
    let supervisor = probe_agent_server::supervise::Supervisor::new(registry, &data_dir);

    let discovery = tokio::spawn(net::serve_discovery(identity.clone(), discovery_port));

    // 두 번째 갈래. **실패해도 계속 간다** — 멀티캐스트를 막는 현장이 흔하고,
    // 그 현장에서 UDP 갈래는 멀쩡하다. 여기서 죽으면 사각이 둘인 이유가 사라진다.
    // 손잡이를 들고 있어야 광고가 유지된다(떨어뜨리면 내려간다).
    let _mdns = match probe_agent_server::mdns::advertise_service(&identity) {
        Ok(handle) => Some(handle),
        Err(e) => {
            tracing::warn!(error = %e, "agent: mDNS unavailable — UDP discovery continues");
            None
        }
    };

    let mut builder = control_server(control_addr, discovery_port)?;

    // 헬스 축(슬라이스 ②-b) — 위로 보고하고 아래로 밀어 넣는 한 틱.
    //
    // 샘플러는 전용 스레드에 세운다 — `SysinfoBackend` 는 플랫폼 핸들을 들고 있어
    // `Send` 가 아니고, 그래서 **스레드 안에서 만든다**. 백엔드가 없어도 루프는 돈다:
    // 프레임에 사유가 실려 나가고, Solution 은 그 호스트가 죽은 것이 아니라 관측이
    // 고장 났다는 것을 안다.
    let endpoint =
        std::env::var("PROBE_AGENT_REPORT_URL").unwrap_or_else(|_| DEFAULT_REPORT_URL.to_owned());
    let interval = std::time::Duration::from_secs(env_or(
        "PROBE_AGENT_REPORT_INTERVAL_SECS",
        probe_agent_server::reporting::DEFAULT_INTERVAL.as_secs(),
    ));
    let host_indicators = probe_agent_server::reporting::spawn_sampler(
        || match probe_system::SysinfoBackend::new() {
            Ok(backend) => Some(backend),
            Err(e) => {
                tracing::error!(error = %e, "agent: no system monitor on this host");
                None
            }
        },
        interval,
    );

    // 제어 표면과 보고 루프가 **같은 `AgentControl` 을 본다.** 갈라 두면 화면이
    // 묻는 상태와 원장에 흐르는 상태가 서로 다른 관측이 된다.
    //
    // 전송 국면(③-a)의 재료는 **믿는 키가 있을 때만** 붙는다. 없으면 `Stage` 만
    // 사유와 함께 거절하고 나머지는 그대로 선다 — 키가 없다고 기동을 막으면 갓
    // 심은 호스트가 발견·헬스까지 잃고, 그 호스트를 고칠 경로가 바로 그것이다.
    let mut control_surface =
        AgentControl::new(identity, supervisor).with_host_indicators(host_indicators.clone());
    if let Some(context) = stage_context(&data_dir, &endpoint) {
        control_surface = control_surface.with_stage(context);
    }
    let control_surface = std::sync::Arc::new(control_surface);

    tracing::info!(%endpoint, interval_secs = interval.as_secs(), "agent: reporting health");
    tokio::spawn(probe_agent_server::reporting::run(
        std::sync::Arc::clone(&control_surface),
        host_indicators,
        endpoint,
        interval,
    ));

    let control = builder
        .add_service(AgentControlServiceServer::from_arc(control_surface))
        .serve(control_addr);

    // 둘 중 하나가 끝나면 그것이 이유다 — 발견만 죽은 채 제어만 살아 있으면
    // 호스트는 "보이지 않는데 명령은 받는" 상태가 되고, 그게 가장 헷갈린다.
    tokio::select! {
        r = control => r?,
        r = discovery => r??,
    }
    Ok(())
}

/// 제어 표면의 전송 계층 (ADR-041).
///
/// 클라이언트 인증서를 요구하지 않는 TLS 는 **경고 대상**이다 — 이 표면은
/// 설치·기동·정지를 받으므로, 누가 부르는지 확인하지 않으면 우리 CA 를 믿는
/// 아무나 이 호스트에 소프트웨어를 올린다.
fn control_server(
    control_addr: SocketAddr,
    discovery_port: u16,
) -> Result<tonic::transport::Server, Box<dyn std::error::Error + Send + Sync>> {
    let transport = probe_tls::server_transport()?;
    let mut builder = tonic::transport::Server::builder();
    if let probe_tls::ServerTransport::Tls(material) = &transport {
        let id = tonic::transport::Identity::from_pem(&material.cert_pem, &material.key_pem);
        let mut tls = tonic::transport::ServerTlsConfig::new().identity(id);
        if let Some(ca) = &material.client_ca_pem {
            tls = tls.client_ca_root(tonic::transport::Certificate::from_pem(ca.clone()));
        } else {
            tracing::warn!(
                "AgentControlService is served over TLS without {} — any client trusting our CA \
                 could install software on this host. Set it to require client certificates.",
                probe_tls::ENV_CLIENT_CA
            );
        }
        builder = builder.tls_config(tls)?;
    }
    tracing::info!(
        "probe-agent: control on {}://{control_addr} · discovery on udp/{discovery_port}",
        transport.http_scheme()
    );
    Ok(builder)
}

/// 전송 국면(③-a)의 재료 — **믿는 키가 있을 때만** 선다.
///
/// 키가 없다고 기동을 막지 않는 이유: 갓 심은 호스트가 발견·헬스까지 잃고, 그
/// 호스트를 고칠 경로가 바로 그것이다. 대신 `Stage` 만 사유와 함께 거절하고,
/// 그 사실을 기동 배너가 말한다 — 조용히 없는 것이 가장 나쁘다.
fn stage_context(data_dir: &std::path::Path, endpoint: &str) -> Option<StageContext> {
    match probe_agent_server::trust::TrustedKeys::from_env() {
        Ok(keys) => {
            tracing::info!(
                trusted_keys = keys.len(),
                delivery = %endpoint,
                "agent: staging enabled (release bytes are pulled, signatures verified here)"
            );
            Some(StageContext {
                store: probe_agent_server::store::ReleaseStore::new(data_dir),
                keys,
                delivery_endpoint: endpoint.to_owned(),
                // **호스트가 정하는 자리다.** 벤더 매니페스트는 이 아래의 폴더
                // 이름만 고르고, 절대 경로를 적으면 거절된다 — 그러지 않으면
                // 릴리즈 한 줄이 호스트의 아무 데나 쓸 수 있다.
                install_root: std::env::var("PROBE_AGENT_INSTALL_ROOT")
                    .map_or_else(|_| data_dir.join("apps"), PathBuf::from),
            })
        }
        Err(e) => {
            tracing::warn!(
                error = %e,
                "agent: no trusted signing key — Stage will refuse. Set {} (comma-separated for \
                 a rotation window).",
                probe_agent_server::trust::ENV_PUBLIC_KEY
            );
            None
        }
    }
}

//! agent 발견 — **후보는 원장이 아니다** (ADR-047 §Decision 3, TASK-064 슬라이스 ①).
//!
//! 브로드캐스트에 답한 것이 우리 agent 라는 보장은 없다. 그래서 응답은 **후보**로만
//! 서고, `sw_instances` 행이 되는 것은 **사람이 승인하는 순간**이다. 그 승인이
//! 연결 신원의 첫 방벽이고, 서명은 *무엇이* 설치되는지는 증명해도 *누가 말하는지*는
//! 증명하지 않기 때문에 이 관문이 필요하다.
//!
//! # 후보를 DB 에 두지 않는 이유
//!
//! 후보는 **관측**이지 사실이 아니다. 스캔할 때마다 달라지고, 방금 꺼진 호스트는
//! 다음 스캔에 없다. 이것을 표로 만들면 *"원장에 있는데 아무도 승인한 적 없는 행"*
//! 이 생기고, 그러면 원장이 답해야 할 질문(*"어느 조직에 무엇이 도는가"*)에
//! 관측치가 섞인다. 프로세스 메모리에 두고, 승인된 것만 표로 간다.
//!
//! # 이 모듈이 `entities/` 에 있는 이유
//!
//! `authz_sweep` 의 인벤토리가 **`src/entities/` 아래의 라우트 선언만** 훑는다.
//! 밖에 두면 새 변경 라우트가 등급 분류 없이 조용히 출하된다 — #142 가 고친 것이
//! 정확히 *"검사가 그 자리에 도달하지 않는다"* 는 부류다. `map_imports` 도 같은
//! 이유로 여기 산다(엔티티가 아니라 동작이다).
//!
//! ⚠ 그 인벤토리는 **소스 텍스트를 훑으므로 주석 속 라우트 표기도 잡는다.** 이
//! 문단이 그 함정에 한 번 걸렸다 — 산문에서는 메서드 호출 형태를 쓰지 않는다.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_proto::agent as pb;
use prost::Message as _;
use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, require_sw_install};
use crate::error::{ApiError, ApiResult};

/// agent 가 발견 질의를 듣는 포트 (`probe-agent` 의 기본값과 같아야 한다).
const ENV_PORT: &str = "PROBE_AGENT_DISCOVERY_PORT";
/// 질의를 쏠 곳. 쉼표로 나눈 목록이며 기본은 제한 브로드캐스트.
///
/// 목록인 이유는 **브로드캐스트가 서브넷을 못 넘기 때문**이다(ADR-047 §1). 라우팅된
/// 현장에서는 운영자가 대상을 적어 준다 — 그것이 mDNS 와 수동 등록 사이의 세 번째 길이다.
const ENV_TARGETS: &str = "PROBE_AGENT_DISCOVERY_TARGETS";
/// 응답을 모으는 창.
const ENV_WINDOW_MS: &str = "PROBE_AGENT_DISCOVERY_WINDOW_MS";
/// `0` / `false` turns the mDNS browse off for sites that block multicast
/// (the UDP probe still runs). A scan request may override per call.
const ENV_MDNS: &str = "PROBE_AGENT_DISCOVERY_MDNS";

const DEFAULT_PORT: u16 = 27411;
const DEFAULT_TARGETS: &str = "255.255.255.255";
const DEFAULT_WINDOW_MS: u64 = 700;
/// `probe-agent` 의 `MAX_DATAGRAM_BYTES` 와 같은 값.
const MAX_DATAGRAM_BYTES: usize = 1200;
/// 승인 직후 상태를 물을 때 기다리는 시간. 못 닿으면 행은 그대로 서고 상태만
/// `Unreachable` 이 된다 — 승인은 사람이 한 결정이므로 네트워크가 취소하지 않는다.
const STATUS_TIMEOUT: Duration = Duration::from_secs(3);

/// 한 번의 스캔에서 답한 호스트 하나.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AgentCandidate {
    /// 호스트에 영속하는 식별자 — 재시작해도 같다.
    pub agent_id: String,
    pub host_name: String,
    /// **응답이 온 곳.** agent 가 주장한 값이 아니라 우리가 관측한 출처다.
    pub host_address: String,
    pub control_port: u16,
    pub agent_version: String,
    pub os: String,
    pub protocol_version: u32,
    pub discovered_at: DateTime<Utc>,
    /// 이미 원장에 있는가 — 운영자가 같은 기계를 두 번 승인하지 않게.
    pub already_registered: bool,
    /// **어느 갈래로 보였는가** — `"udp"` · `"mdns"`, 둘 다면 둘 다.
    ///
    /// ⚠ **ADR-047 §1 은 이 값이 `sw_instances.source` 에 남는다고 적었는데, 한
    /// 호스트가 두 갈래로 동시에 답한다**(#142 실측). 단일 값 컬럼은 그때 하나를
    /// 임의로 골라야 하므로 원장은 `Discovered` 하나로 두고, 갈래는 후보에만 둔다.
    /// 진단 가치는 여기 있다 — *"mDNS 로만 보인다"* 는 **브로드캐스트가 막혔다**는
    /// 뜻이고, 그 반대는 멀티캐스트가 막혔다는 뜻이다.
    pub via: Vec<String>,
    /// **같은 `agent_id` 로 답한 다른 주소들** — 비어 있으면 정상이다 (TASK-167 ①).
    ///
    /// 현장은 세팅을 마친 **SSD 를 통째로 복제해** 여러 대를 만든다(Master #146).
    /// `agent_id` 는 `<root>/agent-id` **파일**이라 그 복제에 함께 실려 가므로,
    /// 한 배치에서 **주소가 다른데 id 가 같은** 응답이 오면 그것이 증거다
    /// (Master: *"IP 가 다른데 uuid 가 같다? 이건 얘네 하드디스크 복사 방식으로
    /// 로봇 제조했네"*).
    ///
    /// **주소는 관측치라 믿을 수 있다** — agent 가 주장한 값이 아니라 datagram 이
    /// 온 곳이다. 그래서 판정을 여기에 걸 수 있다.
    ///
    /// ⚠ **UDP 배치 안에서만 판정한다.** mDNS 는 같은 호스트의 주소를 다르게
    /// 광고할 수 있어(인터페이스마다 광고한다) 주소를 대조 열쇠에 넣으면
    /// **정상 단일 호스트가 복제로 보인다.**
    pub clone_addresses: Vec<String>,
}

/// mDNS 로 광고되는 서비스 종류. `probe_agent_server::discovery::SERVICE_TYPE` 와
/// 같아야 한다.
const SERVICE_TYPE: &str = "_probe-agent._tcp.local.";

/// mDNS TXT 키 — **agent 쪽 `discovery::txt` 의 복제본이다.**
///
/// 서버 크레이트끼리 런타임 의존을 만들지 않으려는 선택이고, 대신
/// `tests/agent_discovery.rs` 가 dev-dependency 로 저쪽을 읽어 **값이 같은지
/// 단언한다** — 복제는 남기되 어긋남은 못 남게(이월 B23 관용구 + 가드).
mod txt {
    pub const AGENT_ID: &str = "id";
    pub const HOST_NAME: &str = "host";
    pub const AGENT_VERSION: &str = "ver";
    pub const OS: &str = "os";
    pub const PROTOCOL_VERSION: &str = "proto";
}

/// 발견 갈래의 이름 — 후보의 `via` 에 담긴다.
const VIA_UDP: &str = "udp";
const VIA_MDNS: &str = "mdns";

/// 마지막 스캔 결과. 프로세스 메모리에만 산다.
#[derive(Debug, Default)]
pub struct CandidateStore {
    seen: RwLock<HashMap<String, AgentCandidate>>,
}

impl CandidateStore {
    /// 빈 저장소.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn replace(&self, found: Vec<AgentCandidate>) {
        // Recover the guard rather than panicking: this is an in-memory cache
        // of discovered agents, and a lock poisoned by one panicking request
        // would otherwise take discovery down for the rest of the process's
        // life — every later call panicking on the same poison (RSK-014 (3)).
        let mut seen = self.seen.write().unwrap_or_else(PoisonError::into_inner);
        seen.clear();
        for c in found {
            seen.insert(c.agent_id.clone(), c);
        }
    }

    fn list(&self) -> Vec<AgentCandidate> {
        let seen = self.seen.read().unwrap_or_else(PoisonError::into_inner);
        let mut out: Vec<_> = seen.values().cloned().collect();
        out.sort_by(|a, b| a.host_name.cmp(&b.host_name));
        out
    }

    fn get(&self, agent_id: &str) -> Option<AgentCandidate> {
        self.seen
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(agent_id)
            .cloned()
    }
}

/// `/agent-discovery` 라우트.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/agent-discovery/scan", post(scan))
        .route("/agent-discovery/candidates", get(list))
        .route(
            "/agent-discovery/candidates/{agent_id}/approve",
            post(approve),
        )
        .route(
            "/agent-discovery/candidates/{agent_id}/rebind",
            post(rebind),
        )
        .route(
            "/agent-discovery/candidates/{agent_id}/host-info",
            post(host_info),
        )
}

fn env_or<T: std::str::FromStr>(name: &str, fallback: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(fallback)
}

/// 스캔 요청 — 비우면 환경 기본값으로 돈다.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ScanRequest {
    /// 질의를 쏠 곳. **브로드캐스트는 서브넷을 못 넘으므로**(ADR-047 §1) 라우팅된
    /// 현장에서는 운영자가 여기에 대상 서브넷을 적는다.
    pub targets: Option<Vec<String>>,
    /// 응답을 모으는 창(ms).
    pub window_ms: Option<u64>,
    /// agent 가 질의를 듣는 포트. 비우면 환경 기본값 — 현장이 기본 포트를 못 열어
    /// agent 를 다른 포트에 세운 경우를 위해 요청으로도 받는다.
    pub port: Option<u16>,
    /// mDNS 갈래를 돌릴지. 비우면 환경 기본값(`PROBE_AGENT_DISCOVERY_MDNS`, 기본 켜짐).
    /// 멀티캐스트를 막는 현장은 끄고 UDP 갈래만 쓴다 — 멀티캐스트 가입은 호스트
    /// 방화벽이 묻는 동작이라, 루프백만 겨누는 호출(테스트)도 여기서 끈다.
    pub mdns: Option<bool>,
}

/// 요청과 환경에서 대상 목록을 정한다. **오타는 그 자리에서 돌려준다** — 조용히
/// 건너뛰면 운영자는 "아무도 없다"와 "주소를 잘못 적었다"를 구별하지 못한다.
fn resolve_targets(req: &ScanRequest) -> ApiResult<Vec<IpAddr>> {
    let raw: Vec<String> = match &req.targets {
        Some(list) if !list.is_empty() => list.clone(),
        _ => std::env::var(ENV_TARGETS)
            .unwrap_or_else(|_| DEFAULT_TARGETS.to_owned())
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
    };
    if raw.is_empty() {
        return Err(ApiError::Validation(format!(
            "no discovery target: pass `targets` or set {ENV_TARGETS}"
        )));
    }
    raw.iter()
        .map(|t| {
            t.parse::<IpAddr>()
                .map_err(|_| ApiError::Validation(format!("`{t}` is not an IP address")))
        })
        .collect()
}

/// 서브넷에 질의를 쏘고 창이 닫힐 때까지 답을 모은다.
///
/// **모르는 프로토콜 버전은 조용히 버리지 않는다** — 안 보이는 호스트와 못 읽은
/// 호스트는 운영자에게 전혀 다른 사건이라, 후보로 세우고 버전을 함께 보여 준다.
async fn probe_subnet(
    targets: &[IpAddr],
    window: Duration,
    port: u16,
) -> Result<Vec<AgentCandidate>, String> {
    // Loopback targets get a loopback socket: a wildcard bind is what makes
    // the host firewall ask about this binary, and every test build is a new
    // binary (the hash in its name) — one prompt per rebuild (#209).
    let bind_ip: IpAddr = if targets.iter().all(IpAddr::is_loopback) {
        IpAddr::from([127, 0, 0, 1])
    } else {
        IpAddr::from([0, 0, 0, 0])
    };
    let socket = UdpSocket::bind(SocketAddr::new(bind_ip, 0))
        .await
        .map_err(|e| format!("cannot open a discovery socket: {e}"))?;
    socket
        .set_broadcast(true)
        .map_err(|e| format!("cannot enable broadcast: {e}"))?;

    // 이번 라운드의 표식. 앞 라운드의 늦은 응답이 섞이면 이미 사라진 호스트가
    // 후보로 남는다.
    let nonce = Uuid::new_v4().to_string();
    let payload = pb::AgentProbe {
        protocol_version: 1,
        nonce: nonce.clone(),
    }
    .encode_to_vec();

    let mut sent = 0_usize;
    for ip in targets {
        match socket.send_to(&payload, SocketAddr::new(*ip, port)).await {
            Ok(_) => sent += 1,
            // 한 대상이 막혀 있다고 스캔 전체를 실패시키지 않는다 — 다른 대상은
            // 답할 수 있고, 운영자가 보는 것은 "아무도 없다"가 아니라 "이만큼 있다"다.
            Err(e) => tracing::warn!(target = %ip, error = %e, "discovery probe failed"),
        }
    }
    if sent == 0 {
        return Err("every discovery target refused the probe".to_owned());
    }

    // **열쇠가 `(id, 주소)` 인 것이 요점이다.** `agent_id` 만으로 키를 잡으면
    // 복제된 두 대 중 나중에 답한 쪽이 앞의 것을 **조용히 덮어쓰고**, 운영자는
    // 두 대가 있다는 사실 자체를 못 본다 (TASK-167 ①).
    let mut found: HashMap<(String, String), AgentCandidate> = HashMap::new();
    let mut buf = vec![0_u8; MAX_DATAGRAM_BYTES];
    let deadline = tokio::time::Instant::now() + window;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let Ok(Ok((len, from))) = tokio::time::timeout(remaining, socket.recv_from(&mut buf)).await
        else {
            break;
        };
        let Ok(reply) = pb::AgentAnnouncement::decode(&buf[..len]) else {
            continue;
        };
        if reply.nonce != nonce || reply.agent_id.is_empty() {
            continue;
        }
        let port = u16::try_from(reply.control_port).unwrap_or(0);
        let address = from.ip().to_string();
        found.insert(
            (reply.agent_id.clone(), address.clone()),
            AgentCandidate {
                agent_id: reply.agent_id,
                host_name: reply.host_name,
                host_address: address,
                control_port: port,
                agent_version: reply.agent_version,
                os: reply.os,
                protocol_version: reply.protocol_version,
                discovered_at: Utc::now(),
                already_registered: false,
                via: vec![VIA_UDP.to_owned()],
                clone_addresses: Vec::new(),
            },
        );
    }
    Ok(fold_clones(found.into_values().collect()))
}

/// 같은 `agent_id` 로 답한 여러 주소를 **한 후보로 접고, 사실은 남긴다**.
///
/// 접는 이유 — 원장 대조·저장소·승인이 전부 `agent_id` 를 열쇠로 쓴다(0032).
/// 복제분을 행으로 늘리면 *"둘 중 어느 것을 승인하나"* 가 생기는데, **답은
/// 「둘 다 아니다」**다: 먼저 기계를 갈라야 한다. 그래서 한 줄이 *"이 id 가 세
/// 주소에서 답했다"* 를 말하는 편이 정직하다.
///
/// 남는 후보는 **주소 오름차순 첫 번째**다. 임의로 고르면 스캔마다 대표가 바뀌어
/// 화면이 흔들린다.
fn fold_clones(mut all: Vec<AgentCandidate>) -> Vec<AgentCandidate> {
    all.sort_by(|a, b| {
        a.agent_id
            .cmp(&b.agent_id)
            .then_with(|| a.host_address.cmp(&b.host_address))
    });

    let mut out: Vec<AgentCandidate> = Vec::new();
    for candidate in all {
        match out.last_mut() {
            Some(kept) if kept.agent_id == candidate.agent_id => {
                // **주소가 같으면 기계도 같다** — 한 호스트가 창 안에서 두 번 답하는
                // 일은 있다(재전송). 부르는 쪽이 이미 `(id, 주소)` 로 접어 주지만
                // 그 규율에 기대지 않는다: 여기서 세는 것이 곧 경고이고, 정상 현장이
                // 매 스캔마다 「복제됨」을 보는 것이 가장 나쁜 실패다.
                if kept.host_address != candidate.host_address
                    && !kept.clone_addresses.contains(&candidate.host_address)
                {
                    kept.clone_addresses.push(candidate.host_address);
                }
            }
            _ => out.push(candidate),
        }
    }
    out
}

/// 두 번째 갈래 — `_probe-agent._tcp` 를 브라우즈한다.
///
/// **실패는 스캔을 실패시키지 않는다.** 멀티캐스트를 막는 현장이 흔하고, 거기서는
/// UDP 갈래가 답한다. 사각이 둘인 이유가 그것이라 한쪽이 죽었다고 전체를 세우면
/// 설계가 자기를 배반한다.
async fn browse_mdns(window: Duration) -> Vec<AgentCandidate> {
    let daemon = match mdns_sd::ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!(error = %e, "mDNS unavailable — the UDP path still ran");
            return Vec::new();
        }
    };
    let Ok(events) = daemon.browse(SERVICE_TYPE) else {
        let _ = daemon.shutdown();
        return Vec::new();
    };

    let mut found: HashMap<String, AgentCandidate> = HashMap::new();
    let deadline = tokio::time::Instant::now() + window;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let Ok(Ok(event)) = tokio::time::timeout(remaining, events.recv_async()).await else {
            break;
        };
        let mdns_sd::ServiceEvent::ServiceResolved(info) = event else {
            continue;
        };
        let props = info.get_properties();
        let get = |key: &str| {
            props
                .get_property_val_str(key)
                .unwrap_or_default()
                .to_owned()
        };
        let agent_id = get(txt::AGENT_ID);
        if agent_id.is_empty() {
            // 우리 서비스 종류를 쓰면서 우리 TXT 를 안 싣는 것 — 후보로 세울 수 없다.
            tracing::debug!(
                name = info.get_fullname(),
                "mDNS answer without an agent id"
            );
            continue;
        }
        // 주소는 여기서도 **관측한 것**을 쓴다 — TXT 가 주소를 주장하지 않는다.
        let address = info
            .get_addresses()
            .iter()
            .next()
            .map_or_else(|| "unknown".to_owned(), ToString::to_string);
        found.insert(
            agent_id.clone(),
            AgentCandidate {
                agent_id,
                host_name: get(txt::HOST_NAME),
                host_address: address,
                control_port: info.get_port(),
                agent_version: get(txt::AGENT_VERSION),
                os: get(txt::OS),
                protocol_version: get(txt::PROTOCOL_VERSION).parse().unwrap_or(0),
                discovered_at: Utc::now(),
                already_registered: false,
                via: vec![VIA_MDNS.to_owned()],
                clone_addresses: Vec::new(),
            },
        );
    }
    let _ = daemon.shutdown();
    found.into_values().collect()
}

/// 두 갈래의 결과를 하나로. **한 호스트가 둘 다로 답할 수 있으므로** `via` 는
/// 합집합이고, 나머지 칸은 먼저 본 쪽(UDP)을 남긴다 — UDP 는 우리가 질의해 받은
/// 것이라 응답 시점이 확실하다.
fn merge(udp: Vec<AgentCandidate>, mdns: Vec<AgentCandidate>) -> Vec<AgentCandidate> {
    let mut by_id: HashMap<String, AgentCandidate> = HashMap::new();
    for c in udp {
        by_id.insert(c.agent_id.clone(), c);
    }
    for c in mdns {
        match by_id.get_mut(&c.agent_id) {
            Some(existing) => {
                if !existing.via.contains(&VIA_MDNS.to_owned()) {
                    existing.via.push(VIA_MDNS.to_owned());
                }
            }
            None => {
                by_id.insert(c.agent_id.clone(), c);
            }
        }
    }
    by_id.into_values().collect()
}

/// 원장에 이미 있는 호스트를 표시한다.
///
/// **열쇠는 `agent_id` 다** (0032). 이름으로 대조하던 것을 옮긴 이유가 둘이다:
/// ① 승인이 이름을 고칠 수 있게 됐으므로 원장의 이름과 후보가 알리는 OS 호스트명이
/// 갈린다 — 이름으로 보면 **같은 기계를 못 알아보고 두 번 승인시킨다.**
/// ② 이름 기능이 없었더라도 옳았다 — 누가 PC 이름을 바꾸면 옛 검사는 원장을 놓쳤다.
/// `agent_id` 는 호스트에 영속하고 재시작에도 같다(`AgentAnnouncement`).
async fn mark_registered(state: &AppState, found: &mut [AgentCandidate]) -> ApiResult<()> {
    for c in found.iter_mut() {
        let exists: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM sw_instances WHERE agent_id = $1 LIMIT 1")
                .bind(&c.agent_id)
                .fetch_optional(&state.pool)
                .await?;
        c.already_registered = exists.is_some();
    }
    Ok(())
}

#[utoipa::path(
    post, path = "/api/v1/agent-discovery/scan", tag = "agent-discovery",
    responses((status = 200, description = "Hosts that answered this round", body = [AgentCandidate]))
)]
async fn scan(
    State(state): State<AppState>,
    Json(req): Json<ScanRequest>,
) -> ApiResult<Json<Vec<AgentCandidate>>> {
    let targets = resolve_targets(&req)?;
    let window = Duration::from_millis(
        req.window_ms
            .unwrap_or_else(|| env_or(ENV_WINDOW_MS, DEFAULT_WINDOW_MS)),
    );
    let port = req.port.unwrap_or_else(|| env_or(ENV_PORT, DEFAULT_PORT));
    let with_mdns = req.mdns.unwrap_or_else(|| env_or(ENV_MDNS, true));
    // 두 갈래를 **같은 창 안에서 함께** 돈다. 순차로 돌리면 창이 두 배가 되고,
    // 운영자는 스캔 한 번에 두 번 기다린다.
    let (udp, mdns) = tokio::join!(probe_subnet(&targets, window, port), async {
        if with_mdns {
            browse_mdns(window).await
        } else {
            Vec::new()
        }
    });
    let mut found = merge(udp.map_err(ApiError::Internal)?, mdns);
    mark_registered(&state, &mut found).await?;
    state.agents.replace(found.clone());
    Ok(Json(state.agents.list()))
}

#[utoipa::path(
    get, path = "/api/v1/agent-discovery/candidates", tag = "agent-discovery",
    responses((status = 200, description = "The last scan's candidates", body = [AgentCandidate]))
)]
async fn list(State(state): State<AppState>) -> Json<Vec<AgentCandidate>> {
    Json(state.agents.list())
}

/// 승인 요청 — 사람이 **어느 릴리즈인지**와 **어느 조직인지**를 함께 붙인다.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ApproveCandidate {
    /// 이 호스트에 깔린 `probe-agent` 릴리즈. `probe-agent` 도 패키지 하나이므로
    /// 카탈로그에 먼저 서 있어야 한다 (ADR-046 §Decision 4).
    ///
    /// **OS 빌드까지 고르지는 않는다** — 후보가 발견 응답에 자기 OS 를 실어 왔으므로
    /// 원장이 `(릴리즈, 그 OS)` 로 빌드를 집는다(0031).
    pub release_id: Uuid,
    /// **소유자 조직** (ADR-030 Amendment 1). 발견 직후에는 비어 있을 수 있다.
    /// 이 값은 **호스트 하나에 한 번** 붙고, 같은 호스트의 다른 설치본이 상속한다.
    pub organization_id: Option<Uuid>,

    /// **원장에 남길 이름.** 비우면 agent 가 알린 OS 호스트명을 쓴다 — 화면은 그것을
    /// **프리필**로 채우고 사람이 고칠 수 있다(Master #146).
    ///
    /// ⚠ **OS 호스트명은 유일하지 않다.** 현장에서는 OS 세팅을 마친 **SSD 를 통째로
    /// 복제해** 여러 대를 만드는 일이 흔하고, 그러면 **알려 오는 이름이 전부 같다**
    /// (Master 현장 지식). 그래서 이름은 *"고칠 필요가 없는 값"* 이 아니라 **사람이
    /// 갈라 줘야 하는 값**이다 — 여기가 그 유일한 자리다(agent 는 winget·apt 로 깔리는
    /// 백그라운드 서비스라 설치 시점에 물을 창이 없다).
    ///
    /// 고쳐도 원장이 안 깨진다 — 대조 열쇠는 이름이 아니라 `agent_id` 다(0032).
    pub host_name: Option<String>,

    /// **이 호스트가 무엇인가** — `Server` / `Robot` / `Equipment` (0032).
    pub host_kind: Option<String>,

    /// 분류가 `Robot` 일 때 **어느 로봇인가**. 아직 모르면 비워 둔다 — 분류는 지금
    /// 정하고 결속은 나중에 붙어도 된다.
    pub robot_instance_id: Option<Uuid>,
    /// 분류가 `Equipment` 일 때 **어느 설비인가**.
    pub equipment_id: Option<Uuid>,
}

#[utoipa::path(
    post, path = "/api/v1/agent-discovery/candidates/{agent_id}/approve",
    tag = "agent-discovery",
    responses((status = 201, description = "The host is now on the ledger"))
)]
async fn approve(
    State(state): State<AppState>,
    user: AuthUser,
    Path(agent_id): Path<String>,
    Json(body): Json<ApproveCandidate>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    // 원장 진입은 Administrator 급이 여는 문이다 (ADR-047 §Decision 3).
    require_sw_install(&user)?;

    let candidate = state
        .agents
        .get(&agent_id)
        .ok_or_else(|| ApiError::NotFound)?;

    // **복제분은 승인하지 않는다** (TASK-167 ①).
    //
    // 같은 `agent_id` 가 여러 주소에서 답했다면 SSD 를 복제해 만든 기계들이다.
    // 그중 하나를 승인하면 원장은 그 id 로 **한 행**을 세우고, 나머지 대수는 다음
    // 스캔부터 `already_registered` 로 보인다 — 즉 **여러 대가 한 줄 뒤에 숨는다.**
    // 헬스도 조작도 전부 이 열쇠를 타므로(0032, #146) 그 뒤로는 어느 기계에 말하고
    // 있는지 아무도 모른다.
    //
    // 여기서 세우는 편이 낫다. 고치는 법은 새 코드가 필요 없다 — 한 대만 남기고
    // 나머지에서 `<root>/agent-id` 를 지우고 재시작하면 agent 가 스스로 새로 만든다
    // (`load_or_create_id`).
    if !candidate.clone_addresses.is_empty() {
        let mut addresses = vec![candidate.host_address.clone()];
        addresses.extend(candidate.clone_addresses.iter().cloned());
        return Err(ApiError::Conflict(format!(
            "agent id {agent_id} answered from {} addresses ({}) — these hosts were cloned from \
             one disk image and share an identity. Delete `<root>/agent-id` on all but one and \
             restart the agent there; it issues a fresh id on the next start.",
            addresses.len(),
            addresses.join(", "),
        )));
    }

    // 승인 직후 물어본다 — 아무도 안 본 것을 `Running` 이라 적지 않는다.
    let observed = observe_state(&candidate).await;

    // **OS 빌드는 사람이 고르지 않는다** (0031) — 후보가 발견 응답에 자기 OS 를 이미
    // 실어 보냈다(`AgentAnnouncement.os`). 사람은 *어느 릴리즈인지*만 고르고, 그 안에서
    // 이 호스트에 맞는 빌드를 원장이 집는다. 없으면 **거절한다** — 깔 수 없는 것을
    // 원장에 세우면 설치 시점까지 그 사실이 숨는다.
    let artifact_id: Uuid =
        sqlx::query_scalar("SELECT id FROM sw_release_artifacts WHERE release_id = $1 AND os = $2")
            .bind(body.release_id)
            .bind(&candidate.os)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| {
                ApiError::Validation(format!(
                    "release {} has no build for this host's OS ('{}')",
                    body.release_id, candidate.os
                ))
            })?;

    // **agent 가 알린 이름을 프리필로 쓰고, 사람이 고칠 수 있다** (Master #146).
    //
    // ⚠ **OS 호스트명은 유일하지 않다** — 현장은 OS 세팅을 마친 **SSD 를 통째로 복제해**
    // 여러 대를 만드는 일이 흔하고, 그러면 **알려 오는 이름이 전부 같다**(Master 현장
    // 지식). 그러니 이름은 고칠 필요가 없는 값이 아니라 **사람이 갈라 줘야 하는 값**이고,
    // 승인이 그 유일한 자리다(agent 는 백그라운드 서비스라 설치 시점에 물을 창이 없다).
    //
    // 고쳐도 원장은 안 깨진다 — 대조도 헬스 매칭도 열쇠가 `agent_id` 다(0032, #146).
    let host_name = body
        .host_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&candidate.host_name);

    // 분류와 결속은 서로를 지킨다 (0032). DB CHECK 가 최종 방어선이지만, 여기서 걸러야
    // 승인자가 제약 이름 대신 무엇이 어긋났는지 읽는다.
    if let Some(kind) = &body.host_kind
        && !crate::entities::sw_instances::HOST_KINDS.contains(&kind.as_str())
    {
        return Err(ApiError::Validation(format!(
            "host_kind must be one of {}",
            crate::entities::sw_instances::HOST_KINDS.join(" / ")
        )));
    }
    let kind = body.host_kind.as_deref();
    if body.robot_instance_id.is_some() && kind != Some("Robot") {
        return Err(ApiError::Validation(
            "robot_instance_id requires host_kind = Robot".to_owned(),
        ));
    }
    if body.equipment_id.is_some() && kind != Some("Equipment") {
        return Err(ApiError::Validation(
            "equipment_id requires host_kind = Equipment".to_owned(),
        ));
    }

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances
           (artifact_id, organization_id, host_name, host_address, host_kind, agent_id,
            robot_instance_id, equipment_id, source, state, installed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'Discovered', $9, now())
         RETURNING id",
    )
    .bind(artifact_id)
    .bind(body.organization_id)
    .bind(host_name)
    .bind(format!(
        "{}:{}",
        candidate.host_address, candidate.control_port
    ))
    .bind(&body.host_kind)
    // 두 번째 승인은 **부분 유니크가 막는다**(409) — 화면 안내가 유일한 방어선이면
    // 두 사람이 동시에 누르는 순간 무너진다.
    .bind(&candidate.agent_id)
    .bind(body.robot_instance_id)
    .bind(body.equipment_id)
    .bind(observed)
    .fetch_one(&state.pool)
    .await?;

    // **승인이 지문을 남기는 첫 자리다** (TASK-167 ③-b). 실패해도 승인을 취소하지
    // 않는다 — 사람이 내린 결정을 네트워크가 되돌리지 않는다는 원칙(이 파일의
    // `observe_state` 와 같은 판단)이고, 지문은 다음 조회에서 다시 채워진다.
    match pull_host_info(&candidate).await {
        Ok(info) => {
            if let Err(e) = remember_host_info(&state.pool, &candidate.agent_id, &info).await {
                tracing::warn!(agent = %candidate.agent_id, error = %e, "could not record the host fingerprint");
            }
        }
        Err(e) => {
            tracing::warn!(agent = %candidate.agent_id, error = ?e, "the host did not describe itself at approval");
        }
    }

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "id": id,
            "host_name": candidate.host_name,
            "state": observed,
            "source": "Discovered",
        })),
    ))
}

/// 제어 표면에 붙어 살아 있는지 본다. 못 닿으면 `Unreachable` — 승인은 사람의
/// 결정이므로 네트워크가 그것을 취소하지 않는다.
async fn observe_state(candidate: &AgentCandidate) -> &'static str {
    // 스킴은 환경의 TLS 재료가 정한다 — 제어 표면은 agent 붙기(`sw_operations`)와 같은
    // 자리라 같은 규칙을 타야 mTLS 를 켤 때 한쪽만 죽지 않는다.
    let addr = format!("{}:{}", candidate.host_address, candidate.control_port);
    let Ok(endpoint) = probe_tls::grpc::endpoint_for(&addr) else {
        return "Unknown";
    };
    let Ok(channel) = endpoint.connect_timeout(STATUS_TIMEOUT).connect().await else {
        return "Unreachable";
    };
    let mut client = pb::agent_control_service_client::AgentControlServiceClient::new(channel);
    match client
        .get_status(pb::GetStatusRequest { envelope: None })
        .await
    {
        Ok(_) => "Running",
        Err(e) => {
            tracing::warn!(host = %candidate.host_name, error = %e, "agent did not answer GetStatus");
            "Unreachable"
        }
    }
}

/// 후보 호스트의 정체와 사양 — `HostInfo` 를 화면이 읽는 모양으로 옮긴 것
/// (TASK-167 ③, B44).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CandidateHostInfo {
    pub os: String,
    /// ⚠ **장식이 아니다** — `aarch64` 호스트에 `x86_64` 빌드를 깔면 설치는 성공하고
    /// 기동만 실패한다. 승인 전에 보이는 것이 요점이다.
    pub arch: String,
    pub os_version: String,
    pub os_name: String,
    /// 호스트가 자기를 부르는 이름. **유일하지 않다**(복제 디스크).
    pub host_name: String,
    pub cpu_model: String,
    pub core_count: u32,
    pub memory_total_bytes: u64,
    pub disk_total_bytes: u64,
    /// 정렬된 MAC 목록 — 정체를 잃은 호스트를 알아보는 재료다.
    pub mac_addresses: Vec<String>,
    /// 위 값들의 짧은 해시.
    pub revision: String,
}

/// 원장이 기억하는 감독자 하나 — 대조의 왼쪽.
#[derive(Debug, Clone, sqlx::FromRow)]
struct KnownHost {
    id: Uuid,
    host_name: String,
    host_info: serde_json::Value,
}

/// *"이 후보가 저 행일 수 있다"* — 근거와 함께 (TASK-167 ③-b).
#[derive(Debug, Serialize, ToSchema)]
pub struct HostMatch {
    /// 원장 행 id — 화면이 재바인딩 대상으로 바로 쓴다.
    pub instance_id: Uuid,
    pub host_name: String,
    /// 0~100. **점수는 순위를 정할 뿐 결정하지 않는다** — 잇는 것은 사람이다.
    pub score: u32,
    /// 무엇이 같아서 이 점수인가. 사람이 읽고 판단할 근거다.
    pub reasons: Vec<String>,
}

/// 후보와 원장 행 하나를 대조한다. **순수 함수** — DB 도 시계도 안 본다.
///
/// # 무엇을 얼마나 믿는가
///
/// **MAC 겹침이 압도적이다.** 하드웨어 주소는 기계가 만들어질 때 받은 것이라,
/// 하나만 겹쳐도 *"전에 본 기계"* 라는 말이 선다. 사양(CPU·코어·메모리·디스크)은
/// **같은 모델을 여러 대 산 현장에서 전부 같다** — 혼자서는 아무것도 못 가른다.
/// 그래서 사양은 MAC 을 **거들 뿐** 단독으로는 제안까지 못 간다.
///
/// 이름은 **일부러 안 본다.** 복제 디스크로 만든 기계들은 이름이 전부 같고
/// (Master #146), 승인자가 고쳐 놓았을 수도 있다 — 이름으로 대조하던 것을
/// `agent_id` 로 옮긴 것이 0032 이고, 여기서 되돌릴 이유가 없다.
fn score_match(candidate: &CandidateHostInfo, known: &serde_json::Value) -> (u32, Vec<String>) {
    let mut score = 0;
    let mut reasons = Vec::new();

    let known_macs: Vec<&str> = known
        .get("mac_addresses")
        .and_then(serde_json::Value::as_array)
        .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
        .unwrap_or_default();
    let shared = candidate
        .mac_addresses
        .iter()
        .filter(|mac| known_macs.contains(&mac.as_str()))
        .count();
    if shared > 0 {
        score += 70;
        reasons.push(format!("mac:{shared}"));
    }

    let same_str = |key: &str, value: &str| -> bool {
        !value.is_empty() && known.get(key).and_then(serde_json::Value::as_str) == Some(value)
    };
    let same_u64 = |key: &str, value: u64| -> bool {
        value != 0 && known.get(key).and_then(serde_json::Value::as_u64) == Some(value)
    };

    if same_str("cpu_model", &candidate.cpu_model) {
        score += 10;
        reasons.push("cpu".to_owned());
    }
    if same_u64("core_count", u64::from(candidate.core_count)) {
        score += 5;
        reasons.push("cores".to_owned());
    }
    if same_u64("memory_total_bytes", candidate.memory_total_bytes) {
        score += 10;
        reasons.push("memory".to_owned());
    }
    if same_u64("disk_total_bytes", candidate.disk_total_bytes) {
        score += 5;
        reasons.push("disk".to_owned());
    }

    // **OS 가 다르면 다른 기계다** — 재바인딩이 거절하는 것과 같은 판단이라,
    // 제안 단계에서 미리 떨어뜨린다. 사람에게 고를 수 없는 것을 보여 주지 않는다.
    if !same_str("os", &candidate.os) {
        return (0, Vec::new());
    }

    // **사양만으로는 제안하지 않는다.** 같은 모델 열 대를 산 현장에서 그 점수는
    // 열 행에 똑같이 붙고, 그러면 목록이 답이 아니라 소음이 된다.
    if shared == 0 {
        return (0, Vec::new());
    }

    (score.min(100), reasons)
}

/// 후보를 원장의 감독자들과 대조해 **제안 목록**을 만든다.
///
/// 이미 그 정체로 등록된 행은 뺀다 — 그것은 제안이 아니라 사실이고, 화면이
/// `already_registered` 로 따로 말한다.
async fn propose_matches(
    pool: &sqlx::PgPool,
    candidate: &CandidateHostInfo,
    exclude_agent_id: &str,
) -> ApiResult<Vec<HostMatch>> {
    let known: Vec<KnownHost> = sqlx::query_as(
        "SELECT id, host_name, host_info
           FROM sw_instances
          WHERE host_info IS NOT NULL AND agent_id IS NOT NULL AND agent_id <> $1",
    )
    .bind(exclude_agent_id)
    .fetch_all(pool)
    .await?;

    let mut matches: Vec<HostMatch> = known
        .into_iter()
        .filter_map(|row| {
            let (score, reasons) = score_match(candidate, &row.host_info);
            (score > 0).then_some(HostMatch {
                instance_id: row.id,
                host_name: row.host_name,
                score,
                reasons,
            })
        })
        .collect();
    // 높은 것부터. 동점이면 이름순 — 순서가 흔들리면 같은 화면이 두 번 달라 보인다.
    matches.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.host_name.cmp(&b.host_name))
    });
    Ok(matches)
}

/// 지문을 원장에 적는다 — **감독자 행에만**, 그리고 **등록된 것에만**.
///
/// 후보는 원장이 아니므로(ADR-047 §3) 아직 승인되지 않은 호스트에는 적을 곳이 없다.
/// 그것이 맞다: 지문은 *"우리가 아는 그 기계"* 를 위한 기억이고, 모르는 기계를
/// 미리 기억할 이유가 없다.
async fn remember_host_info(
    pool: &sqlx::PgPool,
    agent_id: &str,
    info: &CandidateHostInfo,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sw_instances
            SET host_info = $1, host_info_revision = $2, host_info_seen_at = now(),
                updated_at = now()
          WHERE agent_id = $3",
    )
    .bind(serde_json::to_value(info).unwrap_or(serde_json::Value::Null))
    .bind(&info.revision)
    .bind(agent_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// `POST /agent-discovery/candidates/{agent_id}/host-info` — **후보를 살찌운다.**
///
/// Master 원안(#144): *"agent 가 os 자원에 접근 가능하다면 cpu·ram·disk 같은 hw
/// 자원정보, 설정된 ip 목록, HOST 설명을 스캔 응답에 넣어주면 「아 이거 무슨 용도로
/// 여기 넣었구나」 알 수 있었을 것 같다."*
///
/// # 스캔 응답이 아니라 여기인 이유
///
/// 발견 응답은 **인증 전 브로드캐스트**라 아무나 듣는다. hw 사양과 NIC 목록을 거기
/// 실으면 정찰 정보를 방송하는 것이 된다. 그래서 자리를 옮겼다 — 이 호출은 승인
/// 직전 `observe_state` 가 이미 붙는 **그 인증된 제어 표면**을 탄다(ADR-041).
///
/// # 스캔이 전부 당기지 않는 이유
///
/// 200대 현장에서 스캔 한 번이 200 왕복이 된다. 사람이 **한 후보를 고른 순간**이
/// 물어볼 순간이고, 그때는 왕복 하나다.
///
/// `POST` 인 이유는 이것이 조회처럼 보여도 **바깥 호스트에 연결을 여는 일**이기
/// 때문이다 — 캐시되거나 프리페치되면 곤란하다.
#[utoipa::path(
    post, path = "/api/v1/agent-discovery/candidates/{agent_id}/host-info",
    tag = "agent-discovery",
    responses(
        (status = 200, description = "What kind of machine this host is", body = CandidateHostInfo),
        (status = 404, description = "no such candidate"),
        (status = 409, description = "the host did not answer"),
    )
)]
async fn host_info(
    State(state): State<AppState>,
    user: AuthUser,
    Path(agent_id): Path<String>,
) -> ApiResult<Json<CandidateHostReport>> {
    // 승인을 판단하는 사람이 보는 값이므로 승인과 같은 문을 쓴다.
    require_sw_install(&user)?;
    let candidate = state.agents.get(&agent_id).ok_or(ApiError::NotFound)?;
    let info = pull_host_info(&candidate).await?;

    // **아는 기계면 기억을 갱신한다.** 재승인·재조회가 곧 지문 새로고침이 되고,
    // `revision` 이 그대로면 값도 그대로라 쓰기가 아깝지도 않다.
    remember_host_info(&state.pool, &agent_id, &info).await?;

    let matches = propose_matches(&state.pool, &info, &agent_id).await?;
    Ok(Json(CandidateHostReport { info, matches }))
}

/// 지문과 **그것이 닮은 원장 행들**. 화면은 둘을 한 왕복으로 받는다.
#[derive(Debug, Serialize, ToSchema)]
pub struct CandidateHostReport {
    pub info: CandidateHostInfo,
    /// 점수 높은 순. **비어 있는 것이 정상이다** — 처음 보는 기계이거나, 원장에
    /// 아직 지문이 적힌 호스트가 없거나.
    pub matches: Vec<HostMatch>,
}

/// agent 에게 *"무슨 기계인가"* 를 묻는다. 승인 경로와 조회 경로가 함께 쓴다.
async fn pull_host_info(candidate: &AgentCandidate) -> ApiResult<CandidateHostInfo> {
    // 스킴은 환경의 TLS 재료가 정한다(`endpoint_for`) — 제어 표면은 agent 붙기와 같은 자리.
    let addr = format!("{}:{}", candidate.host_address, candidate.control_port);
    let endpoint = probe_tls::grpc::endpoint_for(&addr)
        .map_err(|e| ApiError::Conflict(format!("cannot address {addr}: {e}")))?;
    let channel = endpoint
        .connect_timeout(STATUS_TIMEOUT)
        .connect()
        .await
        .map_err(|_| {
            ApiError::Conflict(format!(
                "the host at {addr} did not answer — it may have gone away since the scan"
            ))
        })?;

    let info = pb::agent_control_service_client::AgentControlServiceClient::new(channel)
        .get_host_info(pb::GetHostInfoRequest { envelope: None })
        .await
        // `Status` 를 통째로 흘리지 않는다 — `Display` 가 전송 계층 덤프까지
        // 뱉어서 운영자가 읽을 한 문장이 묻힌다(#146 과 같은 자리).
        .map_err(|e| {
            ApiError::Conflict(format!(
                "the host refused to describe itself ({:?}): {}",
                e.code(),
                e.message()
            ))
        })?
        .into_inner();

    Ok(CandidateHostInfo {
        os: info.os,
        arch: info.arch,
        os_version: info.os_version,
        os_name: info.os_name,
        host_name: info.host_name,
        cpu_model: info.cpu_model,
        core_count: info.core_count,
        memory_total_bytes: info.memory_total_bytes,
        disk_total_bytes: info.disk_total_bytes,
        mac_addresses: info.mac_addresses,
        revision: info.revision,
    })
}

/// 재바인딩 요청 — *"이 후보는 원장의 **저 행**이다"*.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RebindCandidate {
    /// 새 정체를 붙일 감독자 행. `agent_id` 를 든 행이어야 한다.
    pub instance_id: Uuid,
}

/// `POST /agent-discovery/candidates/{agent_id}/rebind` — **정체가 바뀐 호스트를
/// 원장의 옛 행에 다시 잇는다** (TASK-167 ②).
///
/// # 왜 필요한가 — 없으면 막다른 길이다
///
/// `agent_id` 는 `<root>/agent-id` **파일**이라 디스크를 갈거나 그 파일을 잃으면
/// 사라지고, agent 는 다음 기동에 **새 id 를 만든다**(`load_or_create_id`). 그러면
/// 같은 기계인데 원장이 모르는 상태가 되고, 옛 행은 다음 넷을 동시에 겪는다:
///
/// - 영영 `Unreachable` — 헬스도 조작도 전부 `agent_id` 로 찾는다(0032, #146)
/// - 딸린 설치본은 `agent_instance_id` 로 옛 행을 가리켜 **조작이 함께 죽는다**
/// - 새로 승인해도 그 설치본들은 **안 옮겨진다** — 새 행일 뿐이다
/// - 옛 행은 **FK RESTRICT** 로 지울 수도 없다
///
/// 그래서 답은 「완벽한 식별자」가 아니라 **「어긋났을 때 사람이 이을 수 있게」**다.
///
/// # 무엇을 옮기는가
///
/// `agent_id` 와 **관측된 주소** 둘이다. 조직·분류·개체·결속은 그대로 둔다 — 그것들은
/// **호스트의 성질**이고, 바뀐 것은 정체를 담은 파일 하나뿐이다. 딸린 설치본은
/// `agent_instance_id` 로 이 행을 가리키므로 **손대지 않아도 함께 살아난다.**
#[utoipa::path(
    post, path = "/api/v1/agent-discovery/candidates/{agent_id}/rebind",
    tag = "agent-discovery",
    request_body = RebindCandidate,
    responses(
        (status = 200, description = "The ledger row now answers to this identity"),
        (status = 404, description = "no such candidate, or no such instance"),
        (status = 409, description = "the candidate is cloned, already registered, or the row is not an agent"),
    )
)]
async fn rebind(
    State(state): State<AppState>,
    user: AuthUser,
    Path(agent_id): Path<String>,
    Json(body): Json<RebindCandidate>,
) -> ApiResult<Json<serde_json::Value>> {
    // 원장의 정체를 바꾸는 일이다 — 승인과 같은 문 (ADR-047 §Decision 3).
    require_sw_install(&user)?;

    let candidate = state.agents.get(&agent_id).ok_or(ApiError::NotFound)?;

    // 복제분으로는 잇지 않는다 — 어느 기계에 이었는지 아무도 모르게 된다.
    if !candidate.clone_addresses.is_empty() {
        return Err(ApiError::Conflict(format!(
            "agent id {agent_id} answered from more than one address — resolve the cloned \
             identities before binding it to a ledger row"
        )));
    }

    // 이미 원장에 있는 정체를 또 잇지 않는다. 이것을 허용하면 한 id 가 두 행에
    // 붙고, 그 뒤로는 헬스 프레임이 **어느 행을 쓸지 임의로** 고른다.
    let taken: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM sw_instances WHERE agent_id = $1 LIMIT 1")
            .bind(&candidate.agent_id)
            .fetch_optional(&state.pool)
            .await?;
    if let Some(existing) = taken {
        return Err(ApiError::Conflict(if existing == body.instance_id {
            "this row already answers to that identity — nothing to rebind".to_owned()
        } else {
            format!("agent id {agent_id} is already bound to instance {existing}")
        }));
    }

    // 대상은 **감독자 행**이어야 한다. 상속받는 설치본에는 붙일 `agent_id` 자리가
    // 없고(0032), 붙일 수 있는 척하면 조용히 아무 일도 안 일어난다.
    let target: Option<(Option<String>, String, String)> = sqlx::query_as(
        "SELECT si.agent_id, si.host_name, a.os
           FROM sw_instances si
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
          WHERE si.id = $1",
    )
    .bind(body.instance_id)
    .fetch_optional(&state.pool)
    .await?;
    let (row_agent_id, host_name, row_os) = target.ok_or(ApiError::NotFound)?;
    if row_agent_id.is_none() {
        return Err(ApiError::Conflict(
            "that row is not a host agent — only the supervisor row carries an identity to rebind"
                .to_owned(),
        ));
    }

    // **OS 가 다르면 다른 기계다.** 정체 파일만 잃은 호스트는 OS 가 그대로다.
    // 여기서 세우지 않으면 운영자가 엉뚱한 행을 되살리고, 그 뒤로 원장은 설치된
    // 빌드와 실제 호스트가 어긋난 채 조용히 산다.
    if row_os != candidate.os {
        return Err(ApiError::Conflict(format!(
            "the row runs a {row_os} build but this host reports {} — that is a different machine, \
             not a lost identity",
            candidate.os
        )));
    }

    // 이은 다음 물어본다 — 아무도 안 본 것을 `Running` 이라 적지 않는다.
    let observed = observe_state(&candidate).await;

    sqlx::query(
        "UPDATE sw_instances
            SET agent_id = $1, host_address = $2, state = $3, updated_at = now()
          WHERE id = $4",
    )
    .bind(&candidate.agent_id)
    .bind(format!(
        "{}:{}",
        candidate.host_address, candidate.control_port
    ))
    .bind(observed)
    .bind(body.instance_id)
    .execute(&state.pool)
    .await?;

    // 이은 기계의 지문으로 **갈아 끼운다.** 옛 지문을 그대로 두면 다음에 또
    // 정체를 잃었을 때 이미 틀린 기억으로 대조하게 된다 — 디스크를 갈았다면
    // 사양도 달라졌을 수 있다.
    match pull_host_info(&candidate).await {
        Ok(info) => {
            if let Err(e) = remember_host_info(&state.pool, &candidate.agent_id, &info).await {
                tracing::warn!(agent = %candidate.agent_id, error = %e, "could not refresh the host fingerprint after rebinding");
            }
        }
        Err(e) => {
            tracing::warn!(agent = %candidate.agent_id, error = ?e, "the host did not describe itself after rebinding");
        }
    }

    Ok(Json(serde_json::json!({
        "id": body.instance_id,
        "host_name": host_name,
        "agent_id": candidate.agent_id,
        "state": observed,
    })))
}

#[cfg(test)]
mod tests {
    use super::{
        CandidateHostInfo, SERVICE_TYPE, VIA_MDNS, VIA_UDP, fold_clones, merge, score_match, txt,
    };

    fn host(macs: &[&str], cpu: &str, memory: u64) -> CandidateHostInfo {
        CandidateHostInfo {
            os: "linux".to_owned(),
            arch: "x86_64".to_owned(),
            os_version: "6.8".to_owned(),
            os_name: "Debian".to_owned(),
            host_name: "any".to_owned(),
            cpu_model: cpu.to_owned(),
            core_count: 32,
            memory_total_bytes: memory,
            disk_total_bytes: 1_000,
            mac_addresses: macs.iter().map(|m| (*m).to_owned()).collect(),
            revision: "r1".to_owned(),
        }
    }

    fn remembered(info: &CandidateHostInfo) -> serde_json::Value {
        serde_json::to_value(info).expect("serialize")
    }

    #[test]
    fn a_shared_hardware_address_is_what_makes_a_match() {
        let candidate = host(&["aa:bb"], "Ryzen", 32);
        let same_machine = remembered(&host(&["aa:bb"], "Ryzen", 32));
        let (score, reasons) = score_match(&candidate, &same_machine);
        assert!(score >= 70, "MAC 겹침만으로 제안이 서야 한다: {score}");
        assert!(reasons.iter().any(|r| r.starts_with("mac:")));
    }

    /// **같은 모델 열 대를 산 현장**에서 사양은 전부 같다. 그것으로 제안하면
    /// 목록이 답이 아니라 소음이 된다 — 겹치는 MAC 이 없으면 0 이다.
    #[test]
    fn identical_specs_alone_never_propose() {
        let candidate = host(&["aa:bb"], "Ryzen", 32);
        let twin = remembered(&host(&["cc:dd"], "Ryzen", 32));
        let (score, reasons) = score_match(&candidate, &twin);
        assert_eq!(score, 0, "사양만으로는 같은 기계라 말할 수 없다");
        assert!(reasons.is_empty());
    }

    /// OS 가 다르면 재바인딩이 어차피 거절한다 — 고를 수 없는 것을 보여 주지 않는다.
    #[test]
    fn a_different_os_is_dropped_before_it_is_offered() {
        let candidate = host(&["aa:bb"], "Ryzen", 32);
        let mut other = host(&["aa:bb"], "Ryzen", 32);
        other.os = "windows".to_owned();
        let (score, _) = score_match(&candidate, &remembered(&other));
        assert_eq!(score, 0);
    }

    /// 원장에 지문이 없는 행(이 기능 전에 승인된 것)은 **조용히 0** 이어야 한다 —
    /// 빈 값이 우연히 빈 값과 같다고 세면 모든 행이 제안으로 뜬다.
    #[test]
    fn a_row_with_no_remembered_fingerprint_matches_nothing() {
        let candidate = host(&["aa:bb"], "Ryzen", 32);
        let (score, _) = score_match(&candidate, &serde_json::json!({}));
        assert_eq!(score, 0);
    }
    use probe_agent_server::discovery as agent;

    /// TXT 키와 서비스 이름은 이 크레이트에 **복제돼 있다**. 서버 크레이트끼리
    /// 런타임 의존을 만들지 않으려는 선택이고, 대신 어긋나면 여기서 걸린다 —
    /// 복제 자체가 아니라 **조용한 어긋남**이 이월 B23 이 경고한 것이다.
    #[test]
    fn the_mdns_contract_matches_the_agents() {
        assert_eq!(SERVICE_TYPE, agent::SERVICE_TYPE);
        assert_eq!(txt::AGENT_ID, agent::txt::AGENT_ID);
        assert_eq!(txt::HOST_NAME, agent::txt::HOST_NAME);
        assert_eq!(txt::AGENT_VERSION, agent::txt::AGENT_VERSION);
        assert_eq!(txt::OS, agent::txt::OS);
        assert_eq!(txt::PROTOCOL_VERSION, agent::txt::PROTOCOL_VERSION);
    }

    fn candidate(id: &str, via: &str) -> super::AgentCandidate {
        super::AgentCandidate {
            agent_id: id.to_owned(),
            host_name: format!("host-{id}"),
            host_address: "10.0.0.9".to_owned(),
            control_port: 47412,
            agent_version: "0.1.0".to_owned(),
            os: "linux".to_owned(),
            protocol_version: 1,
            discovered_at: chrono::Utc::now(),
            already_registered: false,
            via: vec![via.to_owned()],
            clone_addresses: Vec::new(),
        }
    }

    #[test]
    fn a_host_seen_on_both_paths_is_one_candidate_with_both() {
        // ADR-047 은 갈래가 `sw_instances.source` 에 남는다고 적었으나, 한 호스트가
        // 둘 다로 답한다 — 단일 값이면 하나를 임의로 골라야 한다.
        let merged = merge(
            vec![candidate("a", VIA_UDP)],
            vec![candidate("a", VIA_MDNS)],
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].via, vec![VIA_UDP, VIA_MDNS]);
    }

    fn at(id: &str, address: &str) -> super::AgentCandidate {
        super::AgentCandidate {
            host_address: address.to_owned(),
            ..candidate(id, VIA_UDP)
        }
    }

    #[test]
    fn one_id_answering_from_two_addresses_is_folded_and_flagged() {
        // 현장이 SSD 를 복제해 기계를 만든다 — `agent_id` 는 파일이라 함께 복제된다.
        // 접기 전에는 **나중에 답한 쪽이 앞의 것을 조용히 덮어썼다.**
        let folded = fold_clones(vec![
            at("dup", "10.0.0.20"),
            at("dup", "10.0.0.11"),
            at("solo", "10.0.0.30"),
        ]);

        assert_eq!(folded.len(), 2, "id 마다 한 줄로 접힌다");
        let dup = folded.iter().find(|c| c.agent_id == "dup").expect("dup");
        // 대표는 **주소 오름차순 첫 번째**다 — 임의로 고르면 스캔마다 대표가 바뀐다.
        assert_eq!(dup.host_address, "10.0.0.11");
        assert_eq!(dup.clone_addresses, vec!["10.0.0.20"]);

        let solo = folded.iter().find(|c| c.agent_id == "solo").expect("solo");
        assert!(
            solo.clone_addresses.is_empty(),
            "정상 호스트는 빈 목록이어야 한다 — 비어 있음이 곧 「복제 아님」이다"
        );
    }

    #[test]
    fn the_same_address_answering_twice_is_not_a_clone() {
        // 한 호스트가 같은 창 안에서 두 번 답하는 일은 있다(재전송). 주소가 같으면
        // 기계는 하나다 — 이것을 복제로 세면 정상 현장이 매번 경고를 본다.
        let folded = fold_clones(vec![at("same", "10.0.0.5"), at("same", "10.0.0.5")]);
        assert_eq!(folded.len(), 1);
        assert!(folded[0].clone_addresses.is_empty());
    }

    #[test]
    fn a_host_only_multicast_can_see_still_becomes_a_candidate() {
        // 이 조합이 곧 진단이다 — mDNS 로만 보이면 브로드캐스트가 막힌 것이다.
        let merged = merge(Vec::new(), vec![candidate("b", VIA_MDNS)]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].via, vec![VIA_MDNS]);
    }

    #[test]
    fn merging_keeps_both_hosts_when_they_differ() {
        let merged = merge(
            vec![candidate("a", VIA_UDP)],
            vec![candidate("b", VIA_MDNS)],
        );
        assert_eq!(merged.len(), 2);
    }
}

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
use std::sync::{Arc, RwLock};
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

const DEFAULT_PORT: u16 = 47411;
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
        let mut seen = self.seen.write().expect("candidate store poisoned");
        seen.clear();
        for c in found {
            seen.insert(c.agent_id.clone(), c);
        }
    }

    fn list(&self) -> Vec<AgentCandidate> {
        let seen = self.seen.read().expect("candidate store poisoned");
        let mut out: Vec<_> = seen.values().cloned().collect();
        out.sort_by(|a, b| a.host_name.cmp(&b.host_name));
        out
    }

    fn get(&self, agent_id: &str) -> Option<AgentCandidate> {
        self.seen
            .read()
            .expect("candidate store poisoned")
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
    let socket = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0)))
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

    let mut found: HashMap<String, AgentCandidate> = HashMap::new();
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
        found.insert(
            reply.agent_id.clone(),
            AgentCandidate {
                agent_id: reply.agent_id,
                host_name: reply.host_name,
                host_address: from.ip().to_string(),
                control_port: port,
                agent_version: reply.agent_version,
                os: reply.os,
                protocol_version: reply.protocol_version,
                discovered_at: Utc::now(),
                already_registered: false,
                via: vec![VIA_UDP.to_owned()],
            },
        );
    }
    Ok(found.into_values().collect())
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
    // 두 갈래를 **같은 창 안에서 함께** 돈다. 순차로 돌리면 창이 두 배가 되고,
    // 운영자는 스캔 한 번에 두 번 기다린다.
    let (udp, mdns) = tokio::join!(probe_subnet(&targets, window, port), browse_mdns(window));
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
    let url = format!(
        "http://{}:{}",
        candidate.host_address, candidate.control_port
    );
    let Ok(endpoint) = probe_tls::grpc::endpoint(&url) else {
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

#[cfg(test)]
mod tests {
    use super::{SERVICE_TYPE, VIA_MDNS, VIA_UDP, merge, txt};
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

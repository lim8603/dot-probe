//! `ManagedSoftwareService` — order-sim 이 **agent 에게 답하는 쪽**
//! (TASK-064 슬라이스 ②-a, ADR-048 §5).
//!
//! 이 파일이 있는 이유는 order-sim 이 필요해서가 아니라 **계약이 구현 가능한지
//! 보이기 위해서**다. 타사 벤더가 `proto/managed_sw.proto` 하나만 받고 붙일 수
//! 있어야 하는데, 그 주장은 우리가 한 번 붙여 보기 전에는 주장일 뿐이다.
//!
//! # 무엇이 여기의 "안전"인가
//!
//! order-sim 에게 위험한 순간은 **발행해 둔 주문이 아직 살아 있을 때**다. 그때
//! 죽으면 Fleet 은 주문을 들고 있는데 그것을 낸 쪽이 사라진 상태가 되고,
//! 되감기·대조 원장에는 끝을 모르는 행이 남는다. 그래서 판정 기준은 진행 중인
//! 주문 수 하나다 — *"바쁜가"* 가 아니라 *"잃을 것이 있는가"*.
//!
//! # 왜 loopback 평문인가
//!
//! 이 표면은 **같은 호스트의 agent 만** 부른다. 위 축(ADR-041 · mTLS)과 규칙이
//! 다른 것은 청중이 달라서다 — 아래 축을 구현하는 쪽은 타사이고, 우리 CA 를
//! 요구하는 순간 계약 세 줄짜리 통합이 인증서 배포 사업이 된다. 실질 통제는
//! 인증서가 아니라 **loopback 바인드**다: 호스트 밖에서는 닿지 않는다.

use std::sync::Arc;

use probe_proto::managedsw as pb;
use probe_proto::managedsw::managed_software_service_server::ManagedSoftwareService;
use tonic::{Request, Response, Status};

/// 이 시뮬레이터가 agent 원장에서 불리는 이름. `managed.json` 의
/// `package_name` 과 **글자 그대로 같아야 한다** — agent 는 이 이름으로 묻고,
/// 아래 [`ManagedSurface::query_safety`] 는 다른 이름을 거부한다.
pub const PACKAGE_NAME: &str = "order-sim";

/// 아래 축 기본 포트. 위 축(`ORDER_SIM_GRPC_ADDR` = 21081)과 다른 포트다 —
/// 같은 포트에 얹으면 그 포트의 TLS 정책이 이 축까지 끌고 온다. 값은 전 OS 의
/// 동적 범위(Linux 32768–, Windows/macOS 49152–) 밑이라 F1 충돌을 안 밟는다(ADR-057).
pub const DEFAULT_PEER_PORT: u16 = 21091;

/// agent 의 질문에 답하려면 시뮬레이터에서 무엇을 알아야 하는가.
///
/// 트레이트인 이유는 [`ManagedSurface`] 를 **러너의 `Runtime` 없이 시험**하기
/// 위해서다. 안전 판정은 한 줄이지만 그 한 줄이 틀리면 진행 중인 주문을 들고
/// 죽는다.
pub trait SafetySource: Send + Sync + 'static {
    /// 발행했으나 아직 끝나지 않은 주문의 외부 id.
    fn outstanding(&self) -> Vec<String>;
}

/// 이 프로세스의 아래 축 표면.
pub struct ManagedSurface<S: SafetySource> {
    source: Arc<S>,
    version: String,
}

impl<S: SafetySource> ManagedSurface<S> {
    /// 시뮬레이터 상태를 들여다볼 수 있는 것으로 표면을 만든다.
    pub fn new(source: Arc<S>) -> Self {
        Self {
            source,
            version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }
}

/// 다시 물어보라고 권하는 간격. **약속이 아니라 힌트다** — 주문이 언제 끝날지는
/// Fleet 이 정하고 우리는 모른다. 0(추정 없음)을 주면 agent 가 자기 정책으로
/// 물러서는데 그쪽이 더 거칠다.
const RETRY_HINT_SECS: u32 = 30;

/// 이 정도면 호스트가 곤란하다 — 자기보호 경고를 낼 선. 정수 퍼센트로 두는
/// 것은 취향이 아니라 정확도다: 바이트 수는 `f64` 의 가수를 넘길 수 있다.
const MEMORY_PRESSURE_PCT: u64 = 90;
const DISK_PRESSURE_PCT: u64 = 5;

/// `part / whole` 을 손실 없이 퍼센트로. 분모가 0 이면 `None`.
///
/// `u128` 로 올려 곱하는 것은 `part * 100` 이 `u64` 를 넘길 수 있어서다
/// (184 EB 부터). 부동소수를 안 쓰는 이유도 같다 — 바이트 수는 `f64` 의 가수를
/// 넘긴다.
fn percent(part: u64, whole: u64) -> Option<u64> {
    (whole > 0)
        .then(|| u64::try_from(u128::from(part) * 100 / u128::from(whole)).unwrap_or(u64::MAX))
}

#[tonic::async_trait]
impl<S: SafetySource> ManagedSoftwareService for ManagedSurface<S> {
    async fn query_safety(
        &self,
        request: Request<pb::SafetyQuery>,
    ) -> Result<Response<pb::SafetyVerdict>, Status> {
        let query = request.into_inner();

        // 계약이 시키는 대로 — 한 엔드포인트는 한 소프트웨어를 섬긴다. 이름이
        // 다르면 agent 의 원장이 어긋난 것이고, 그 상태에서 "안전하다"고 답하면
        // **다른 프로세스를 대신 죽여도 좋다고 말한 셈**이 된다.
        if !query.package_name.is_empty() && query.package_name != PACKAGE_NAME {
            return Ok(Response::new(pb::SafetyVerdict {
                request_id: query.request_id,
                safe: false,
                reason: format!(
                    "this endpoint serves `{PACKAGE_NAME}`, not `{}`",
                    query.package_name
                ),
                retry_after_secs: 0,
            }));
        }

        let outstanding = self.source.outstanding();
        let intent = pb::Intent::try_from(query.intent).unwrap_or(pb::Intent::Unspecified);

        // 셋 다 같은 것을 잃는다(주문을 들고 사라진다). 중단 길이가 다를 뿐이라
        // 판정을 나누지 않는다 — 나누면 "재시작은 괜찮다"가 되고, 재시작 중에
        // 도착한 상태 보고는 똑같이 사라진다.
        let verdict = if outstanding.is_empty() {
            pb::SafetyVerdict {
                request_id: query.request_id,
                safe: true,
                reason: String::new(),
                retry_after_secs: 0,
            }
        } else {
            pb::SafetyVerdict {
                request_id: query.request_id,
                safe: false,
                // 운영자가 그대로 읽는 문장이다 — 코드의 어휘가 아니라 사람의
                // 어휘로 쓴다.
                reason: format!("{} order(s) still in flight", outstanding.len()),
                retry_after_secs: RETRY_HINT_SECS,
            }
        };

        tracing::info!(
            intent = ?intent,
            outstanding = outstanding.len(),
            safe = verdict.safe,
            "order-sim: safety asked"
        );
        Ok(Response::new(verdict))
    }

    async fn push_host_health(
        &self,
        request: Request<pb::HostHealth>,
    ) -> Result<Response<pb::HostHealthAck>, Status> {
        let health = request.into_inner();

        // 자기보호 — 지금은 소리를 내는 데까지다. 발행을 스스로 늦추는 것은
        // 시뮬레이터의 재현성(seed, hash)을 흔들기 때문에, 그 결정은 여기가
        // 아니라 시나리오 쪽에서 해야 한다.
        if let Some(used) = percent(health.memory_used_bytes, health.memory_total_bytes)
            && used > MEMORY_PRESSURE_PCT
        {
            tracing::warn!(
                used_percent = used,
                "order-sim: host memory is tight — publications may start to lag"
            );
        }
        if let Some(free) = percent(health.disk_free_bytes, health.disk_total_bytes)
            && free < DISK_PRESSURE_PCT
        {
            tracing::warn!(free_percent = free, "order-sim: host disk is nearly full");
        }

        Ok(Response::new(pb::HostHealthAck {
            request_id: health.request_id,
            accepted: true,
            preferred_interval_secs: RETRY_HINT_SECS,
        }))
    }

    async fn alive(
        &self,
        request: Request<pb::AliveQuery>,
    ) -> Result<Response<pb::AliveReply>, Status> {
        Ok(Response::new(pb::AliveReply {
            request_id: request.into_inner().request_id,
            // 이 표면이 답한다는 것은 러너가 섰다는 뜻이다 — 발행 루프와 같은
            // 프로세스이고, 부팅 중에는 아직 바인드하지 않는다.
            ready: true,
            version: self.version.clone(),
            detail: String::new(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Vec<String>);

    impl SafetySource for Fixed {
        fn outstanding(&self) -> Vec<String> {
            self.0.clone()
        }
    }

    fn surface(outstanding: &[&str]) -> ManagedSurface<Fixed> {
        ManagedSurface::new(Arc::new(Fixed(
            outstanding.iter().map(|s| (*s).to_owned()).collect(),
        )))
    }

    fn ask(package_name: &str, intent: pb::Intent) -> Request<pb::SafetyQuery> {
        Request::new(pb::SafetyQuery {
            request_id: "req-1".to_owned(),
            package_name: package_name.to_owned(),
            intent: intent as i32,
            expected_downtime_secs: 0,
        })
    }

    #[tokio::test]
    async fn idle_is_safe_to_stop() {
        let verdict = surface(&[])
            .query_safety(ask(PACKAGE_NAME, pb::Intent::Stop))
            .await
            .unwrap()
            .into_inner();
        assert!(verdict.safe);
        assert_eq!(verdict.request_id, "req-1", "the id must come back");
    }

    #[tokio::test]
    async fn orders_in_flight_refuse_with_a_reason_an_operator_can_read() {
        let verdict = surface(&["o-1", "o-2", "o-3"])
            .query_safety(ask(PACKAGE_NAME, pb::Intent::Update))
            .await
            .unwrap()
            .into_inner();
        assert!(!verdict.safe);
        assert_eq!(verdict.reason, "3 order(s) still in flight");
        assert_eq!(verdict.retry_after_secs, RETRY_HINT_SECS);
    }

    #[tokio::test]
    async fn a_restart_is_not_treated_as_cheaper_than_a_stop() {
        // 재시작이라고 봐주면, 재시작 중에 도착한 상태 보고는 똑같이 사라진다.
        let verdict = surface(&["o-1"])
            .query_safety(ask(PACKAGE_NAME, pb::Intent::Restart))
            .await
            .unwrap()
            .into_inner();
        assert!(!verdict.safe);
    }

    #[tokio::test]
    async fn a_query_for_someone_else_is_refused() {
        // 여기서 "안전하다"고 답하면 다른 프로세스를 죽여도 좋다고 말한 것이다.
        let verdict = surface(&[])
            .query_safety(ask("vendor-wcs", pb::Intent::Stop))
            .await
            .unwrap()
            .into_inner();
        assert!(!verdict.safe);
        assert!(verdict.reason.contains("vendor-wcs"), "{}", verdict.reason);
    }

    #[tokio::test]
    async fn alive_reports_the_running_version() {
        let reply = surface(&[])
            .alive(Request::new(pb::AliveQuery {
                request_id: "a-1".to_owned(),
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(reply.ready);
        assert_eq!(reply.version, env!("CARGO_PKG_VERSION"));
    }

    #[tokio::test]
    async fn host_health_is_acknowledged_with_a_preferred_interval() {
        let ack = surface(&[])
            .push_host_health(Request::new(pb::HostHealth {
                request_id: "h-1".to_owned(),
                cpu_percent: 12.0,
                memory_total_bytes: 16_000_000_000,
                memory_used_bytes: 8_000_000_000,
                disk_total_bytes: 500_000_000_000,
                disk_free_bytes: 200_000_000_000,
                host_uptime_secs: 3600,
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(ack.accepted);
        assert_eq!(ack.preferred_interval_secs, RETRY_HINT_SECS);
    }
}

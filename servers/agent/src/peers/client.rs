//! 아래 축 호출 — `ManagedSoftwareService` 클라이언트 (TASK-064 슬라이스 ②-a).
//!
//! # 타임아웃이 계약의 일부다
//!
//! 관리 대상이 답하지 않는 것과 느리게 답하는 것은 agent 에게 같아야 한다 —
//! 상한이 없으면 설치가 *"안전 질의 중"* 에서 영원히 멈추고, 그 상태는 거부보다
//! 나쁘다(운영자가 볼 사유가 없다). 그래서 모든 호출에 상한이 있고, 상한을
//! 넘긴 것은 [`PeerVerdict::Unreachable`] 로 접혀 **진행을 막는다**.

use std::time::Duration;

use probe_proto::managedsw as pb;
use probe_proto::managedsw::managed_software_service_client::ManagedSoftwareServiceClient;
use tonic::transport::{Channel, Endpoint};

use crate::peers::safety::{PeerVerdict, SafetyIntent};

/// 아래 축 호출의 상한. 같은 호스트 안이라 넉넉하다 — 이보다 오래 걸리는 것은
/// 느린 것이 아니라 막힌 것이다.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// 연결 자체의 상한. loopback 이므로 짧아도 된다.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// 관리 대상 하나에게 붙는 손잡이.
///
/// 채널은 **게으르게** 연다 — 관리 대상이 아직 안 떠 있어도 agent 는 서야 하고
/// (기동 명령을 받는 것이 agent 의 일이다), 죽었다 살아난 상대에게 다시 붙는
/// 것도 채널이 알아서 한다.
#[derive(Clone)]
pub struct PeerClient {
    package_name: String,
    endpoint: String,
    channel: Channel,
}

impl PeerClient {
    /// 주소로 손잡이를 만든다. 아직 붙지 않는다.
    ///
    /// # Errors
    ///
    /// 주소가 gRPC 엔드포인트로 쓸 수 없는 문자열이면.
    pub fn connect_lazy(
        package_name: &str,
        endpoint: &str,
    ) -> Result<Self, tonic::transport::Error> {
        let channel = Endpoint::from_shared(endpoint.to_owned())?
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(CALL_TIMEOUT)
            .connect_lazy();
        Ok(Self {
            package_name: package_name.to_owned(),
            endpoint: endpoint.to_owned(),
            channel,
        })
    }

    /// 어느 패키지의 손잡이인지.
    #[must_use]
    pub fn package_name(&self) -> &str {
        &self.package_name
    }

    /// 어디에 붙는지.
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    fn client(&self) -> ManagedSoftwareServiceClient<Channel> {
        // 채널 복제는 tonic 의 관용구다 — 연결이 아니라 손잡이가 복제된다.
        ManagedSoftwareServiceClient::new(self.channel.clone())
    }

    /// *"지금 멈춰도 되나?"*
    ///
    /// 오류를 되돌리지 않는다 — 전송 실패도 **답의 한 종류**이고
    /// ([`PeerVerdict::Unreachable`]), 부르는 쪽은 그것을 거부와 같은 무게로
    /// 다뤄야 한다. `Result` 로 주면 `?` 한 글자에 진행이 새어 나간다.
    pub async fn query_safety(
        &self,
        intent: SafetyIntent,
        expected_downtime_secs: u32,
    ) -> PeerVerdict {
        let request = pb::SafetyQuery {
            request_id: new_request_id(),
            package_name: self.package_name.clone(),
            intent: intent_to_proto(intent) as i32,
            expected_downtime_secs,
        };

        match self.client().query_safety(request).await {
            Ok(response) => {
                let verdict = response.into_inner();
                if verdict.safe {
                    PeerVerdict::Clear
                } else {
                    PeerVerdict::Refused {
                        reason: verdict.reason,
                        retry_after_secs: verdict.retry_after_secs,
                    }
                }
            }
            Err(status) => PeerVerdict::Unreachable {
                detail: describe(&status),
            },
        }
    }

    /// 호스트 지표를 밀어 넣는다. 관리 대상의 **자기보호용**이라 실패해도
    /// agent 가 할 일은 없다 — 다음 주기에 다시 보낸다.
    ///
    /// 돌려주는 것은 상대가 원하는 주기(초)다. 0 이면 agent 가 정한다.
    pub async fn push_host_health(&self, health: pb::HostHealth) -> Option<u32> {
        match self.client().push_host_health(health).await {
            Ok(response) => {
                let ack = response.into_inner();
                ack.accepted.then_some(ack.preferred_interval_secs)
            }
            Err(_) => None,
        }
    }

    /// *"떴나?"* — 답하는 것 자체가 프로세스의 존재를 증명하지만, 이 호출이
    /// 실제로 묻는 것은 **서비스 가능한가**다.
    ///
    /// `None` = 답이 없었다. `Some(reply)` 라도 `ready` 가 false 면 아직이다.
    pub async fn alive(&self) -> Option<pb::AliveReply> {
        let request = pb::AliveQuery {
            request_id: new_request_id(),
        };
        self.client()
            .alive(request)
            .await
            .ok()
            .map(tonic::Response::into_inner)
    }
}

/// 상대가 로그에 남길 수 있는 불투명한 상관 id.
fn new_request_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn intent_to_proto(intent: SafetyIntent) -> pb::Intent {
    match intent {
        SafetyIntent::Stop => pb::Intent::Stop,
        SafetyIntent::Restart => pb::Intent::Restart,
        SafetyIntent::Update => pb::Intent::Update,
    }
}

/// 전송 실패를 운영자가 읽을 한 줄로. `Status` 의 `Display` 는 `metadata` 까지
/// 물고 나와 사유 칸을 덮는다.
fn describe(status: &tonic::Status) -> String {
    let message = status.message().trim();
    if message.is_empty() {
        status.code().to_string()
    } else {
        format!("{}: {message}", status.code())
    }
}

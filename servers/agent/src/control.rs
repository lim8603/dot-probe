//! `AgentControlService` — Solution 이 부르는 쪽.
//!
//! 슬라이스 ②-a 에서 [`Control`](AgentControl::control) 이 섰다. 남은 셋
//! (`Stage`·`Install`·`Rollback`)은 **계약으로 먼저 서 있고**(`agent.proto`)
//! 여기서는 `Unimplemented` 를 되돌린다 — 슬라이스 ③ 에서 채운다.
//!
//! 빈 구현을 두는 이유는 계약이 먼저 보이게 하기 위해서다. 나중에 proto 를 다시
//! 열면 그때마다 *"이 자리에 무엇이 오기로 했었지"* 를 되묻게 된다.
//!
//! # 이 파일이 두 축을 잇는다
//!
//! 위에서 *"멈춰라"* 가 내려오면 아래에 *"멈춰도 되나"* 를 먼저 묻는다. 그
//! 한 번의 왕복이 심부름꾼과 대리인을 가르는 자리다 (ADR-048 · BR-AGT-01).

use std::collections::BTreeMap;
use std::time::Instant;

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use tonic::{Request, Response, Status};

use crate::identity::AgentIdentity;
use crate::net::announcement_to_proto;
use crate::peers::client::PeerClient;
use crate::peers::safety::{PeerAnswer, SafetyDecision, SafetyIntent, decide};
use crate::supervise::{SoftwareState, Supervisor};

/// 이 호스트의 제어 표면.
pub struct AgentControl {
    identity: AgentIdentity,
    started: Instant,
    supervisor: Supervisor,
    /// 관리 대상별 아래 축 손잡이. 원장에 `peer_port` 가 0 인 것은 **여기 없다**
    /// — 없는 것은 못 물어본 것이 아니라 물을 상대가 없는 것이다.
    peers: BTreeMap<String, PeerClient>,
}

impl AgentControl {
    /// 이 호스트의 정체와 관리 원장으로 표면을 연다.
    ///
    /// 아래 축 손잡이는 여기서 만든다(게으른 연결이라 상대가 아직 안 떠 있어도
    /// 된다). 주소가 엉망인 항목은 **기동을 막지 않고 경고만 남긴다** — 관리
    /// 대상 하나의 오타가 agent 전체를 세우면, 그 호스트는 고칠 수단까지 잃는다.
    #[must_use]
    pub fn new(identity: AgentIdentity, supervisor: Supervisor) -> Self {
        let mut peers = BTreeMap::new();
        for entry in supervisor.registry().entries() {
            let Some(endpoint) = entry.peer_endpoint() else {
                continue;
            };
            match PeerClient::connect_lazy(&entry.package_name, &endpoint) {
                Ok(client) => {
                    peers.insert(entry.package_name.clone(), client);
                }
                Err(e) => tracing::warn!(
                    package = %entry.package_name,
                    %endpoint,
                    error = %e,
                    "agent: unusable lower-axis address — this package cannot be asked before a stop"
                ),
            }
        }
        Self {
            identity,
            started: Instant::now(),
            supervisor,
            peers,
        }
    }

    /// 이 표면이 들고 있는 감독자.
    ///
    /// 슬라이스 ③ 의 `Install` 은 설치를 마친 뒤 **안전 질의 없이** 기동해야
    /// 한다(방금 자기가 내려 둔 것을 다시 올리는 것이라 물을 상대가 없다).
    /// 그 경로가 [`Self::control`] 을 우회할 자리다.
    #[must_use]
    pub fn supervisor(&self) -> &Supervisor {
        &self.supervisor
    }

    /// 이 호스트의 정체.
    #[must_use]
    pub fn identity(&self) -> &AgentIdentity {
        &self.identity
    }

    /// agent 가 선 뒤로 흐른 시간.
    #[must_use]
    pub fn uptime_secs(&self) -> u64 {
        self.started.elapsed().as_secs()
    }

    /// 아래 축 손잡이들. 헬스 틱이 호스트 지표를 밀어 넣을 때 쓴다.
    pub fn peers(&self) -> impl Iterator<Item = &PeerClient> {
        self.peers.values()
    }

    /// 관리 대상들의 지금 상태.
    ///
    /// `GetStatus` 응답과 헬스 프레임이 **같은 함수**에서 나온다 — 두 경로가 같은
    /// 것을 말해야 하고, 갈라 두면 언젠가 한쪽만 고쳐진다.
    pub async fn managed_snapshot(&self) -> Vec<pb::ManagedSoftware> {
        let mut managed = Vec::new();
        for entry in self.supervisor.registry().entries() {
            let mut state = self.supervisor.tracked_state(&entry.package_name).await;
            // **아래 축이 여기서 값을 한다.** 상대가 `Alive` 에 답하면 그 순간
            // 도는 것이 확인된다 — 답했다는 사실 자체가 증거이고(`ready` 가
            // false 라도 프로세스는 있다), 그 사실은 우리 장부보다 세다.
            //
            // 두 경우에 다 건다. `Unreachable` = 사람이 손으로 띄워 둔 것,
            // `Stopped` = **우리가 내린 뒤 누가 다시 띄운 것**(서비스 매니저가
            // 흔히 그렇게 한다). 후자를 안 물으면 agent 는 자기가 내렸다는
            // 기억만 믿고 돌고 있는 프로세스를 죽었다고 보고한다.
            if state != SoftwareState::Running
                && let Some(peer) = self.peers.get(&entry.package_name)
                && peer.alive().await.is_some()
            {
                state = SoftwareState::Running;
            }
            managed.push(pb::ManagedSoftware {
                package_name: entry.package_name.clone(),
                version: entry.version.clone(),
                state: state_to_proto(state) as i32,
                // 받아만 둔 릴리즈는 `Stage` 가 서는 슬라이스 ③ 의 산출이다.
                staged_version: String::new(),
            });
        }
        managed
    }

    /// 한 패키지에게 *"지금 해도 되나"* 를 묻고 판정까지 접는다.
    ///
    /// 물을 상대가 없으면 [`SafetyDecision::Proceed`] — 아래 축을 구현하지
    /// 않겠다는 **선언은 답이다** (`peers::safety` 모듈 문서).
    async fn ask(&self, package_name: &str, intent: SafetyIntent) -> SafetyDecision {
        let Some(peer) = self.peers.get(package_name) else {
            return SafetyDecision::Proceed;
        };
        let verdict = peer.query_safety(intent, 0).await;
        decide(&[PeerAnswer {
            package_name: package_name.to_owned(),
            verdict,
        }])
    }
}

/// 진행 상황 스트림. 두 국면이 둘 다 *"지금 어디까지 왔는지"* 를 흘려보내므로
/// 같은 모양을 공유한다 (Fleet 의 `StreamOrderStatus` 와 같은 관용구).
pub type ProgressStream<T> =
    std::pin::Pin<Box<dyn futures_util::Stream<Item = Result<T, Status>> + Send>>;

/// 아직 서지 않은 슬라이스의 자리 — 무엇이 오기로 했는지 함께 말한다.
fn not_yet(what: &str, slice: &str) -> Status {
    Status::unimplemented(format!(
        "{what} lands in TASK-064 slice {slice} (ADR-048); the contract is fixed, the implementation is not"
    ))
}

fn refused(reason: String) -> Response<pb::ControlAck> {
    Response::new(pb::ControlAck {
        envelope: None,
        accepted: false,
        error_message: reason,
    })
}

fn accepted() -> Response<pb::ControlAck> {
    Response::new(pb::ControlAck {
        envelope: None,
        accepted: true,
        error_message: String::new(),
    })
}

fn state_to_proto(state: SoftwareState) -> pb::SoftwareState {
    match state {
        SoftwareState::Running => pb::SoftwareState::SoftwareRunning,
        SoftwareState::Stopped => pb::SoftwareState::SoftwareStopped,
        SoftwareState::Unreachable => pb::SoftwareState::SoftwareUnreachable,
    }
}

#[tonic::async_trait]
impl AgentControlService for AgentControl {
    async fn get_status(
        &self,
        _request: Request<pb::GetStatusRequest>,
    ) -> Result<Response<pb::AgentStatus>, Status> {
        let managed = self.managed_snapshot().await;

        Ok(Response::new(pb::AgentStatus {
            envelope: None,
            identity: Some(announcement_to_proto(&crate::discovery::advertise(
                &self.identity,
            ))),
            managed,
            uptime_secs: self.started.elapsed().as_secs(),
        }))
    }

    type StageStream = ProgressStream<pb::TransferProgress>;

    async fn stage(
        &self,
        _request: Request<pb::StageCommand>,
    ) -> Result<Response<Self::StageStream>, Status> {
        Err(not_yet("Stage (the transfer phase)", "③"))
    }

    type InstallStream = ProgressStream<pb::InstallProgress>;

    async fn install(
        &self,
        _request: Request<pb::InstallCommand>,
    ) -> Result<Response<Self::InstallStream>, Status> {
        Err(not_yet("Install (the install phase)", "③"))
    }

    async fn control(
        &self,
        request: Request<pb::ControlCommand>,
    ) -> Result<Response<pb::ControlAck>, Status> {
        let command = request.into_inner();
        let package = command.package_name.trim().to_owned();
        if package.is_empty() {
            return Err(Status::invalid_argument("package_name is required"));
        }
        if self.supervisor.registry().get(&package).is_none() {
            // 관리하지 않는 것은 만지지 않는다. 이것은 거부가 아니라 오류다 —
            // 부르는 쪽의 원장과 이 호스트의 원장이 어긋났다는 뜻이다.
            return Err(Status::not_found(format!(
                "`{package}` is not in this host's managed registry"
            )));
        }

        let verb = pb::ControlVerb::try_from(command.verb).map_err(|_| {
            Status::invalid_argument(format!("unknown control verb {}", command.verb))
        })?;

        // 기동에는 안전 질의가 없다. 아직 아무것도 안 돌고 있으니 위험에 빠뜨릴
        // 작업이 없고, 물어볼 상대도 (정의상) 아직 안 떠 있다.
        let intent = match verb {
            pb::ControlVerb::Unspecified => {
                return Err(Status::invalid_argument(
                    "verb is required — one of CONTROL_START, CONTROL_STOP, CONTROL_RESTART",
                ));
            }
            pb::ControlVerb::ControlStart => None,
            pb::ControlVerb::ControlStop => Some(SafetyIntent::Stop),
            pb::ControlVerb::ControlRestart => Some(SafetyIntent::Restart),
        };

        if let Some(intent) = intent
            && let SafetyDecision::Hold {
                reason,
                retry_after_secs,
            } = self.ask(&package, intent).await
        {
            // 거부는 오류가 아니다 — 계약이 그러라고 준 답이고, 그래서 `Status`
            // 가 아니라 ack 로 나간다. 운영자는 사유를 그대로 읽는다.
            tracing::info!(
                %package, %intent, %reason, retry_after_secs,
                "agent: held by the managed software"
            );
            let hint = if retry_after_secs > 0 {
                format!(" (retry in {retry_after_secs}s)")
            } else {
                String::new()
            };
            return Ok(refused(format!("{intent} refused — {reason}{hint}")));
        }

        let outcome = match verb {
            pb::ControlVerb::ControlStart => self.supervisor.start(&package).await,
            pb::ControlVerb::ControlStop => self.supervisor.stop(&package).await,
            pb::ControlVerb::ControlRestart => self.supervisor.restart(&package).await,
            pb::ControlVerb::Unspecified => unreachable!("rejected above"),
        };

        match outcome {
            Ok(()) => {
                tracing::info!(%package, verb = ?verb, "agent: control applied");
                Ok(accepted())
            }
            Err(e) => Ok(refused(e.to_string())),
        }
    }

    type RollbackStream = ProgressStream<pb::InstallProgress>;

    async fn rollback(
        &self,
        _request: Request<pb::RollbackCommand>,
    ) -> Result<Response<Self::RollbackStream>, Status> {
        Err(not_yet("Rollback", "③"))
    }
}

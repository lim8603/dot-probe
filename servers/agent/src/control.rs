//! `AgentControlService` — Solution 이 부르는 쪽.
//!
//! 슬라이스 ① 은 [`GetStatus`](AgentControl::get_status) 하나만 세운다. 나머지
//! 넷은 **계약으로 먼저 서 있고**(`agent.proto`) 여기서는 `Unimplemented` 를
//! 되돌린다 — 슬라이스 ③ 에서 채운다.
//!
//! 빈 구현을 두는 이유는 계약이 먼저 보이게 하기 위해서다. 나중에 proto 를 다시
//! 열면 그때마다 *"이 자리에 무엇이 오기로 했었지"* 를 되묻게 된다.

use std::time::Instant;

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use tonic::{Request, Response, Status};

use crate::identity::AgentIdentity;
use crate::net::announcement_to_proto;

/// 이 호스트의 제어 표면.
pub struct AgentControl {
    identity: AgentIdentity,
    started: Instant,
}

impl AgentControl {
    /// 이 호스트의 정체로 표면을 연다.
    #[must_use]
    pub fn new(identity: AgentIdentity) -> Self {
        Self {
            identity,
            started: Instant::now(),
        }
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

#[tonic::async_trait]
impl AgentControlService for AgentControl {
    async fn get_status(
        &self,
        _request: Request<pb::GetStatusRequest>,
    ) -> Result<Response<pb::AgentStatus>, Status> {
        Ok(Response::new(pb::AgentStatus {
            envelope: None,
            identity: Some(announcement_to_proto(&crate::discovery::advertise(
                &self.identity,
            ))),
            // 아래 축이 서야 채워진다 (슬라이스 ②) — 빈 목록은 "관리 중인 것이
            // 없다"가 아니라 "아직 물어볼 상대가 없다"는 뜻이고, 그 구별은
            // `managed_sw.proto` 가 서면 사라진다.
            managed: Vec::new(),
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
        _request: Request<pb::ControlCommand>,
    ) -> Result<Response<pb::ControlAck>, Status> {
        Err(not_yet("Control (start/stop/restart)", "②"))
    }

    type RollbackStream = ProgressStream<pb::InstallProgress>;

    async fn rollback(
        &self,
        _request: Request<pb::RollbackCommand>,
    ) -> Result<Response<Self::RollbackStream>, Status> {
        Err(not_yet("Rollback", "③"))
    }
}

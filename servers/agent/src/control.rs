//! `AgentControlService` — Solution 이 부르는 쪽.
//!
//! 다섯 RPC 가 다 섰다: `GetStatus`(①) · `Control`(②-a) · `Stage`(③-a) ·
//! `Install`·`Rollback`(③-b).
//!
//! # 이 파일이 두 축을 잇는다
//!
//! 위에서 *"멈춰라"* 가 내려오면 아래에 *"멈춰도 되나"* 를 먼저 묻는다. 그
//! 한 번의 왕복이 심부름꾼과 대리인을 가르는 자리다 (ADR-048 · BR-AGT-01).
//!
//! # 오래 걸리는 것은 스트림을 먼저 돌려준다
//!
//! `Stage`·`Install`·`Rollback` 은 응답을 붙잡고 기다리지 않는다. 부르는 쪽이
//! 끊어도 **일은 계속된다** — 위임받은 일이고, 특히 설치는 도중에 멈추는 것이
//! 가장 나쁜 상태다(반쯤 깔린 소프트웨어).

use std::time::Instant;

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use tonic::{Request, Response, Status};

use crate::identity::AgentIdentity;
use crate::install;
use crate::net::announcement_to_proto;
use crate::peers::book::PeerBook;
use crate::peers::client::PeerClient;
use crate::peers::safety::{PeerAnswer, SafetyDecision, SafetyIntent, decide};
use crate::stage;
use crate::store::ReleaseStore;
use crate::supervise::{SoftwareState, Supervisor};
use crate::trust::TrustedKeys;

/// 전송 국면이 바이트를 당겨 올 곳과, 그것을 믿을 근거.
///
/// 함께 묶는 이유 — **주소만 있고 키가 없으면 받아만 두고 아무것도 못 하고**,
/// 키만 있고 주소가 없으면 받을 곳이 없다. 둘 중 하나가 빠진 상태를 표현할 수
/// 없게 두면 그 조합을 처리하는 코드가 필요 없다.
pub struct StageContext {
    /// 받아 둘 자리.
    pub store: ReleaseStore,
    /// 믿는 서명 키들 (회전 창).
    pub keys: TrustedKeys,
    /// Solution 의 `ReleaseDeliveryService` 주소. 헬스 보고와 **같은 표면**이다.
    pub delivery_endpoint: String,
    /// 설치가 풀릴 뿌리. **호스트가 정한다** — 벤더 매니페스트는 이 아래의 폴더
    /// 이름만 고를 수 있고, 절대 경로를 적으면 거절된다 (ADR-048 Amendment 1).
    pub install_root: std::path::PathBuf,
}

/// 이 호스트의 제어 표면.
pub struct AgentControl {
    identity: AgentIdentity,
    started: Instant,
    /// **설치가 이 원장을 바꾼다**(③-b) — 그래서 공유 소유다.
    supervisor: std::sync::Arc<Supervisor>,
    /// 관리 대상별 아래 축 손잡이. 원장에 `peer_port` 가 0 인 것은 **여기 없다**
    /// — 없는 것은 못 물어본 것이 아니라 물을 상대가 없는 것이다. 설치가 끝나면
    /// 그 자리에서 갱신된다([`crate::peers::book`]).
    peers: std::sync::Arc<PeerBook>,
    /// 전송 국면의 재료. 없으면 `Stage` 는 **사유와 함께 거절한다** — 조용히
    /// 성공한 척하는 것보다 낫다.
    stage: Option<std::sync::Arc<StageContext>>,
    /// 호스트 지표를 보는 창. 디스크 여유를 **받기 전에** 보려고 든다.
    host: Option<tokio::sync::watch::Receiver<crate::health::HostIndicators>>,
}

impl AgentControl {
    /// 이 호스트의 정체와 관리 원장으로 표면을 연다.
    ///
    /// 아래 축 손잡이는 여기서 만든다(게으른 연결이라 상대가 아직 안 떠 있어도
    /// 된다). 주소가 엉망인 항목은 **기동을 막지 않고 경고만 남긴다** — 관리
    /// 대상 하나의 오타가 agent 전체를 세우면, 그 호스트는 고칠 수단까지 잃는다.
    #[must_use]
    pub fn new(identity: AgentIdentity, supervisor: Supervisor) -> Self {
        let peers = PeerBook::from_registry(&supervisor.registry());
        Self {
            identity,
            started: Instant::now(),
            supervisor: std::sync::Arc::new(supervisor),
            peers: std::sync::Arc::new(peers),
            stage: None,
            host: None,
        }
    }

    /// 전송 국면의 재료를 붙인다 (③-a).
    ///
    /// 옵션인 이유 — 통합 시험은 아래 축만 보는 것이 있고, 그때 Solution 주소도
    /// 서명 키도 없다. 없으면 `Stage` 만 거절하고 나머지 표면은 그대로 선다.
    #[must_use]
    pub fn with_stage(mut self, context: StageContext) -> Self {
        self.stage = Some(std::sync::Arc::new(context));
        self
    }

    /// 호스트 지표 창을 붙인다. 디스크 여유 판정에 쓴다.
    #[must_use]
    pub fn with_host_indicators(
        mut self,
        host: tokio::sync::watch::Receiver<crate::health::HostIndicators>,
    ) -> Self {
        self.host = Some(host);
        self
    }

    /// 지금 이 호스트의 남은 디스크. 관측이 고장 났으면 **모른다**(`None`) —
    /// 0 으로 접으면 멀쩡한 호스트가 전부 거절당한다.
    fn free_disk_bytes(&self) -> Option<u64> {
        let host = self.host.as_ref()?.borrow().clone();
        host.is_usable().then_some(host.disk_free_bytes)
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
    ///
    /// 사본을 주는 이유 — **설치가 이 목록을 바꾼다**(③-b). 참조를 들고 한 틱을
    /// 도는 동안 새 설치가 손잡이를 갈아 끼울 수 있다.
    #[must_use]
    pub fn peers(&self) -> Vec<PeerClient> {
        self.peers.snapshot().into_values().collect()
    }

    /// 관리 대상들의 지금 상태.
    ///
    /// `GetStatus` 응답과 헬스 프레임이 **같은 함수**에서 나온다 — 두 경로가 같은
    /// 것을 말해야 하고, 갈라 두면 언젠가 한쪽만 고쳐진다.
    pub async fn managed_snapshot(&self) -> Vec<pb::ManagedSoftware> {
        // First pass — the state the agent can decide from its own handle plus the
        // lower axis. `probe` collects the entries still `Unreachable` that this
        // agent once launched (a persisted pid), so the OS process-list scan runs
        // once, only on the rare recovery path, not every frame.
        let mut rows: Vec<(String, String, SoftwareState)> = Vec::new();
        let mut probe: Vec<(usize, u32, String)> = Vec::new();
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
            // B46: still `Unreachable` after asking the lower axis, but this agent
            // launched it before (a persisted pid). It may be running-but-hung — the
            // handle was lost to an agent restart, not the process. Defer the OS
            // check; if the pid's process is still alive it is `Unresponsive`, and
            // force-kill (B46-B) opens on that.
            if state == SoftwareState::Unreachable
                && let Some(pid) = self.supervisor.persisted_pid(&entry.package_name)
                && let Some(name) = entry.executable.file_name().and_then(|n| n.to_str())
            {
                probe.push((rows.len(), pid, name.to_owned()));
            }
            rows.push((entry.package_name.clone(), entry.version.clone(), state));
        }

        // One OS process-table scan for every deferred probe (blocking → off the
        // async runtime, same as `get_host_info`).
        if !probe.is_empty() {
            let matched = tokio::task::spawn_blocking(move || {
                use probe_system::SystemMonitorPort as _;
                let mut backend = probe_system::SysinfoBackend::new().ok()?;
                let hits: Vec<usize> = probe
                    .into_iter()
                    .filter(|(_, pid, name)| backend.process_matches(*pid, name).unwrap_or(false))
                    .map(|(idx, _, _)| idx)
                    .collect();
                Some(hits)
            })
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
            for idx in matched {
                rows[idx].2 = SoftwareState::Unresponsive;
            }
        }

        rows.into_iter()
            .map(|(package_name, version, state)| pb::ManagedSoftware {
                // 받아만 두고 아직 안 깐 것 (③-a). **설치본의 버전과 다른 칸**이라
                // 원장을 보는 사람이 *"받아는 놨는데 아직 안 깔았다"* 를 구별한다.
                staged_version: self
                    .stage
                    .as_ref()
                    .and_then(|ctx| ctx.store.latest_for(&package_name))
                    .map(|meta| meta.version)
                    .unwrap_or_default(),
                package_name,
                version,
                state: state_to_proto(state) as i32,
            })
            .collect()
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
        SoftwareState::Unresponsive => pb::SoftwareState::SoftwareUnresponsive,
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

    /// **이 호스트가 무슨 기계인가** (TASK-167 ③, B44).
    ///
    /// 읽기는 OS 를 찌르는 일이라 블로킹이다 — `spawn_blocking` 에 얹어 런타임
    /// 스레드를 붙잡지 않는다(`SysinfoBackend` 는 `Send` 라 넘길 수 있다;
    /// 헬스 샘플러가 전용 스레드를 쓰는 것과 같은 이유의 다른 해법이다).
    ///
    /// 못 읽으면 **거절한다.** 빈 값을 돌려주면 부르는 쪽이 *"이 기계는 CPU 가
    /// 없다"* 와 *"못 물어봤다"* 를 구분하지 못하고, 그 둘은 운영자가 다음에
    /// 무엇을 할지를 다르게 만든다.
    async fn get_host_info(
        &self,
        _request: Request<pb::GetHostInfoRequest>,
    ) -> Result<Response<pb::HostInfo>, Status> {
        let info = tokio::task::spawn_blocking(|| {
            use probe_system::SystemMonitorPort as _;
            let mut backend = probe_system::SysinfoBackend::new()
                .map_err(|e| format!("cannot open a system monitor: {e}"))?;
            backend
                .platform()
                .map_err(|e| format!("cannot describe this host: {e}"))
        })
        .await
        .map_err(|e| Status::internal(format!("host description task failed: {e}")))?
        .map_err(Status::internal)?;

        Ok(Response::new(crate::hostinfo::to_proto(&info)))
    }

    type StageStream = ProgressStream<pb::TransferProgress>;

    /// 전송 국면 (③-a) — **로봇을 세우지 않는다.**
    ///
    /// 받는 일은 오래 걸리므로 응답을 기다리게 하지 않고 **스트림을 먼저 돌려준
    /// 뒤** 백그라운드에서 받는다. 부르는 쪽이 끊어도 받기는 계속된다 — 위임받은
    /// 일이고, 다음에 물으면 `staged_version` 이 답한다 (ADR-048).
    async fn stage(
        &self,
        request: Request<pb::StageCommand>,
    ) -> Result<Response<Self::StageStream>, Status> {
        let command = request.into_inner();
        let Some(context) = self.stage.clone() else {
            return Err(Status::failed_precondition(
                "this agent has no release store or trusted key configured — set OTA_PUBLIC_KEY \
                 and PROBE_AGENT_REPORT_URL",
            ));
        };

        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let agent_id = self.identity.agent_id.to_string();
        let free = self.free_disk_bytes();
        tokio::spawn(async move {
            let release_id = command.release_id.trim().to_owned();
            let result = stage::run(
                &context.store,
                &context.keys,
                context.delivery_endpoint.clone(),
                agent_id,
                command,
                free,
                &tx,
            )
            .await;
            if let Err(e) = result {
                // 실패는 **스트림의 마지막 프레임**으로 나간다. `Status` 로 끊으면
                // 그때까지의 진행이 함께 사라진다.
                tracing::warn!(%release_id, error = %e, "agent: staging failed");
                stage::report_failure(&tx, 0, 0, &e.to_string()).await;
            }
        });

        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
    }

    type InstallStream = ProgressStream<pb::InstallProgress>;

    /// 설치 국면 (③-b) — **여기서부터 로봇의 시간을 쓴다.**
    ///
    /// 전송과 달리 이 호출은 소프트웨어를 멈추고 바꾸므로 안전 조건이 선행하고,
    /// 실패하면 agent 가 **스스로 되돌린다**(BR-AGT-02). 끊겨도 마무리한다 —
    /// 반쯤 깔린 채로 멈추는 것이 가장 나쁜 상태다.
    async fn install(
        &self,
        request: Request<pb::InstallCommand>,
    ) -> Result<Response<Self::InstallStream>, Status> {
        let command = request.into_inner();
        let Some(context) = self.stage.clone() else {
            return Err(Status::failed_precondition(
                "this agent has no release store or trusted key configured — set OTA_PUBLIC_KEY",
            ));
        };

        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let supervisor = std::sync::Arc::clone(&self.supervisor);
        let peers = std::sync::Arc::clone(&self.peers);
        tokio::spawn(async move {
            let release_id = command.release_id.trim().to_owned();
            let outcome = install::run(
                &context.store,
                &context.keys,
                &supervisor,
                &context.install_root,
                &peers.snapshot(),
                &command,
                &tx,
            )
            .await;
            match outcome {
                Ok(installed) => {
                    // 새 판이 아래 축을 연다면 손잡이도 새로 잡는다 — 안 잡으면
                    // 다음 정지에서 **물어보지 않고 멈춘다**(BR-AGT-01 이 무력해진다).
                    peers.refresh(&installed.entry);
                    tracing::info!(
                        package = %installed.package_name,
                        version = %installed.version,
                        previous = installed.previous_version.as_deref().unwrap_or("(none)"),
                        "agent: installed"
                    );
                }
                Err(e) => {
                    tracing::warn!(%release_id, error = %e, "agent: install failed");
                    install::report_failure(&tx, &e.to_string()).await;
                }
            }
        });

        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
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

        let intent = match verb {
            pb::ControlVerb::Unspecified => {
                return Err(Status::invalid_argument(
                    "verb is required — one of CONTROL_START, CONTROL_STOP, CONTROL_RESTART, CONTROL_FORCE_STOP",
                ));
            }
            // 둘 다 안전 질의를 건너뛴다 — 이유는 다르다. **기동**은 아직 아무것도
            // 안 돌고 있어 위험에 빠뜨릴 작업도, 물을 상대도 없다. **강제 종료**(B46-B)
            // 는 대상이 `Unresponsive` 라 물을 상대가 답하지 않는다 — 문은 부르는
            // 쪽(Solution: developer 등급 + 개체 결속 거절)이 대신 지킨다.
            pb::ControlVerb::ControlStart | pb::ControlVerb::ControlForceStop => None,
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
            pb::ControlVerb::ControlForceStop => self.supervisor.force_stop(&package).await,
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

    /// 사람이 시키는 되돌리기 (③-b).
    ///
    /// **설치 실패의 자동 롤백과 다른 일이다** — 그쪽은 agent 가 스스로 하고
    /// (BR-AGT-02, [`install`]), 이쪽은 *"깔리긴 했는데 현장에서 보니 아니더라"*
    /// 다. 그래서 안전 질의를 **다시** 한다: 지금 도는 판이 일을 하고 있을 수 있다.
    async fn rollback(
        &self,
        request: Request<pb::RollbackCommand>,
    ) -> Result<Response<Self::RollbackStream>, Status> {
        let command = request.into_inner();
        let package = command.package_name.trim().to_owned();
        if package.is_empty() {
            return Err(Status::invalid_argument("package_name is required"));
        }
        let Some(context) = self.stage.clone() else {
            return Err(Status::failed_precondition(
                "this agent has no release store configured",
            ));
        };
        if self.supervisor.registry().get(&package).is_none() {
            return Err(Status::not_found(format!(
                "`{package}` is not in this host's managed registry"
            )));
        }
        if let SafetyDecision::Hold { reason, .. } = self.ask(&package, SafetyIntent::Update).await
        {
            return Err(Status::failed_precondition(format!(
                "rollback refused — {reason}"
            )));
        }

        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let supervisor = std::sync::Arc::clone(&self.supervisor);
        let peers = std::sync::Arc::clone(&self.peers);
        tokio::spawn(async move {
            match install::roll_back_to_previous(&supervisor, &context.install_root, &package, &tx)
                .await
            {
                Ok(entry) => {
                    peers.refresh(&entry);
                    tracing::warn!(%package, version = %entry.version, "agent: rolled back on request");
                }
                Err(e) => {
                    tracing::error!(%package, error = %e, "agent: rollback failed");
                    install::report_failure(&tx, &e.to_string()).await;
                }
            }
        });

        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
    }
}

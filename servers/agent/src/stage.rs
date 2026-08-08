//! 전송 국면 — 받아만 둔다 (TASK-064 ③-a, ADR-048 §Decision 1).
//!
//! **로봇의 시간을 쓰지 않는다.** 여기서 하는 일은 대역폭을 쓰는 것뿐이라, 이
//! 국면이 실패해도 현장은 멈추지 않고 성공해도 아무것도 바뀌지 않는다. 그래서
//! 안전 조건이 없다 — 안전은 설치 국면이 요구한다.
//!
//! # 바이트는 당겨 온다
//!
//! Solution 이 밀지 않고 agent 가 `ReleaseDeliveryService` 로 당긴다(D1). 근거 셋:
//!
//! | | 왜 |
//! |---|---|
//! | 인증 | agent → Solution 축은 ②-b 에서 **이미 mTLS 로 섰다**. HTTP URL 로 받으면 두 번째 인증 체계를 발명하게 된다 |
//! | 페이싱 | **받는 쪽이 언제 받을지 정한다.** 100대에 동시에 밀면 디스크가 모자란 호스트는 거절할 방법이 없다 |
//! | 의존성 | HTTP 클라이언트가 새로 들지 않는다 |
//!
//! # 판정은 받는 쪽이 한다
//!
//! 보내는 쪽이 *"이 해시가 맞다"* 고 말해 주는 것은 증거가 아니다. 해시는 받으면서
//! 계산하고, 서명은 **우리가 믿는 키**로 검증한다 (ADR-047 · [`crate::trust`]).

use std::path::PathBuf;

use tokio::io::AsyncWriteExt as _;

use probe_proto::agent as pb;
use probe_proto::agent::release_delivery_service_client::ReleaseDeliveryServiceClient;

use crate::store::{ReleaseStore, StagedRelease, StoreError};
use crate::trust::{self, TrustError, TrustedKeys};

/// 전송이 실패한 이유. **어느 단계에서 멈췄는지가 사유에 남는다** — 못 붙은 것과
/// 받다 끊긴 것과 서명이 틀린 것은 운영자가 할 일이 서로 다르다.
#[derive(Debug, thiserror::Error)]
pub enum StageError {
    /// 명령이 비어 있다.
    #[error("{0}")]
    Invalid(String),
    /// 아직 지원하지 않는 경로를 요구했다.
    #[error("{0}")]
    Unsupported(String),
    /// Solution 에 붙지 못했거나 스트림이 끊겼다.
    #[error("release delivery: {0}")]
    Transport(String),
    /// 이 호스트에 자리가 없다.
    #[error("not enough disk space: need {needed} bytes, {free} free")]
    NoSpace {
        /// 받아야 하는 크기.
        needed: u64,
        /// 남은 공간.
        free: u64,
    },
    /// 디스크에 쓰지 못했다.
    #[error("writing the staged release: {0}")]
    Io(String),
    /// 받아 둘 자리를 만들지 못했다.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// 무결성·서명이 맞지 않는다.
    #[error(transparent)]
    Trust(#[from] TrustError),
}

/// 이 릴리즈에 대해 **두 경로가 합의한 사실**.
///
/// 명령(`StageCommand`)과 첫 청크가 각각 해시·서명을 말한다. 둘 다 Solution 에서
/// 오지만 **같은 순간의 원장을 읽었다는 보장이 없다** — 명령을 만든 뒤 릴리즈가
/// 교체되면 두 값이 갈린다. 갈리면 받지 않는다: 어느 쪽이 맞는지 agent 는 알 수
/// 없고, 반반의 확률로 옳은 것을 설치하는 것은 안전 판정이 아니다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseFacts {
    /// 어느 릴리즈인지.
    pub release_id: String,
    /// 어느 관리 대상의 새 판인지.
    pub package_name: String,
    /// 버전.
    pub version: String,
    /// SHA-256 (hex).
    pub package_hash: String,
    /// Ed25519 서명 (hex).
    pub signature: String,
    /// 전체 크기. 0 이면 보내는 쪽이 말하지 않았다.
    pub total_bytes: u64,
}

/// 명령과 첫 청크를 맞춰 본다.
///
/// # Errors
///
/// 해시·서명이 서로 다르거나([`StageError::Invalid`]) 양쪽 다 비었으면.
pub fn reconcile(
    command: &pb::StageCommand,
    first: &pb::ReleaseChunk,
) -> Result<ReleaseFacts, StageError> {
    let package_hash = agree("package_hash", &command.package_hash, &first.package_hash)?;
    let signature = agree("signature", &command.signature, &first.signature)?;
    if package_hash.is_empty() {
        return Err(StageError::Invalid(
            "neither the command nor the stream carried a package hash".to_owned(),
        ));
    }
    if signature.is_empty() {
        return Err(StageError::Invalid(
            "neither the command nor the stream carried a signature".to_owned(),
        ));
    }

    Ok(ReleaseFacts {
        release_id: command.release_id.trim().to_owned(),
        // 이름·버전은 갈려도 스트림 쪽을 쓴다 — 원장을 읽어 보낸 쪽이 더 최신이고,
        // 이 둘은 **무결성 판정에 쓰이지 않는다**(어디에 이어 붙일지를 정할 뿐).
        package_name: pick(&first.package_name, &command.package_name),
        version: pick(&first.version, &command.version),
        package_hash,
        signature,
        total_bytes: first.total_bytes,
    })
}

fn agree(field: &str, command: &str, stream: &str) -> Result<String, StageError> {
    let (a, b) = (command.trim(), stream.trim());
    match (a.is_empty(), b.is_empty()) {
        (true, _) => Ok(b.to_owned()),
        (false, true) => Ok(a.to_owned()),
        (false, false) if a.eq_ignore_ascii_case(b) => Ok(a.to_owned()),
        (false, false) => Err(StageError::Invalid(format!(
            "the command and the stream disagree on {field} (`{a}` vs `{b}`) — refusing to guess"
        ))),
    }
}

fn pick(first: &str, second: &str) -> String {
    let first = first.trim();
    if first.is_empty() {
        second.trim().to_owned()
    } else {
        first.to_owned()
    }
}

/// 진행 보고를 흘려보내는 쪽.
pub type ProgressSink = tokio::sync::mpsc::Sender<Result<pb::TransferProgress, tonic::Status>>;

/// 몇 바이트마다 진행을 흘릴지. 너무 촘촘하면 보고가 전송을 방해하고, 너무 성기면
/// 큰 릴리즈에서 화면이 멈춘 것처럼 보인다.
const PROGRESS_EVERY_BYTES: u64 = 4 * 1024 * 1024;

/// 릴리즈 하나를 받아 검증하고 보관한다.
///
/// 성공하면 받아 둔 것의 메타를 돌려준다. **진행은 흘리고 결과는 돌려준다** —
/// 부르는 쪽이 원장(`staged_version`)을 갱신할 자리가 필요하다.
///
/// # Errors
///
/// [`StageError`] 의 어느 경우든. 실패하면 받다 만 조각은 **치운다**.
pub async fn run(
    store: &ReleaseStore,
    keys: &TrustedKeys,
    endpoint: String,
    agent_id: String,
    command: pb::StageCommand,
    free_bytes: Option<u64>,
    progress: &ProgressSink,
) -> Result<StagedRelease, StageError> {
    let release_id = command.release_id.trim().to_owned();
    if release_id.is_empty() {
        return Err(StageError::Invalid("release_id is required".to_owned()));
    }
    if !command.download_url.trim().is_empty() {
        // 계약에 칸은 있지만 경로는 없다. 조용히 무시하면 운영자는 그 URL 에서
        // 받았다고 믿는다 (#144 D1 — 그 칸은 외부 미러를 위한 자리 표시다).
        return Err(StageError::Unsupported(format!(
            "download_url `{}` is not implemented — the agent pulls bytes over \
             ReleaseDeliveryService (TASK-064 ③ D1)",
            command.download_url.trim()
        )));
    }

    match stage_inner(
        store,
        keys,
        endpoint,
        agent_id,
        command,
        free_bytes,
        progress,
        &release_id,
    )
    .await
    {
        Ok(meta) => Ok(meta),
        Err(e) => {
            store.discard(&release_id);
            Err(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn stage_inner(
    store: &ReleaseStore,
    keys: &TrustedKeys,
    endpoint: String,
    agent_id: String,
    command: pb::StageCommand,
    free_bytes: Option<u64>,
    progress: &ProgressSink,
    release_id: &str,
) -> Result<StagedRelease, StageError> {
    let mut client = ReleaseDeliveryServiceClient::connect(endpoint)
        .await
        .map_err(|e| StageError::Transport(e.to_string()))?;

    let mut stream = client
        .download_release(pb::DownloadReleaseRequest {
            envelope: None,
            release_id: release_id.to_owned(),
            agent_id,
        })
        .await
        .map_err(|e| StageError::Transport(e.message().to_owned()))?
        .into_inner();

    let first = stream
        .message()
        .await
        .map_err(|e| StageError::Transport(e.message().to_owned()))?
        .ok_or_else(|| StageError::Transport("the delivery stream was empty".to_owned()))?;
    let facts = reconcile(&command, &first)?;

    // **다 받고 나서가 아니라 시작 전에 거절한다.** 이 칸이 첫 청크에 실려 오는
    // 이유가 이것이고, 그러지 않으면 꽉 찬 디스크에 몇 분을 쓴 뒤에야 안다.
    if let (Some(free), true) = (free_bytes, facts.total_bytes > 0)
        && facts.total_bytes > free
    {
        return Err(StageError::NoSpace {
            needed: facts.total_bytes,
            free,
        });
    }

    let path = store.begin(release_id)?;
    let mut file = tokio::fs::File::create(&path)
        .await
        .map_err(|e| StageError::Io(format!("{}: {e}", path.display())))?;

    let mut hasher = trust::Hasher::new();
    let mut next_report = PROGRESS_EVERY_BYTES;
    let mut chunk = Some(first);
    while let Some(current) = chunk.take() {
        if !current.data.is_empty() {
            file.write_all(&current.data)
                .await
                .map_err(|e| StageError::Io(format!("{}: {e}", path.display())))?;
            hasher.update(&current.data);
        }
        if hasher.received() >= next_report {
            report(
                progress,
                hasher.received(),
                facts.total_bytes,
                String::new(),
            )
            .await;
            next_report = hasher.received() + PROGRESS_EVERY_BYTES;
        }
        chunk = stream
            .message()
            .await
            .map_err(|e| StageError::Transport(e.message().to_owned()))?;
    }
    file.flush()
        .await
        .map_err(|e| StageError::Io(format!("{}: {e}", path.display())))?;
    drop(file);

    let received = hasher.received();
    trust::expect_hash(&facts.package_hash, &hasher.finish())?;

    // ⚠ 서명 검증은 전체 바이트를 든다 — Ed25519 에 부분 검증이 없다
    // (`trust::Hasher` 문서). 상한은 Solution 의 업로드 한도(256 MiB)다.
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|e| StageError::Io(format!("{}: {e}", path.display())))?;
    keys.verify(&bytes, &facts.signature)?;
    drop(bytes);

    let meta = StagedRelease {
        release_id: facts.release_id.clone(),
        package_name: facts.package_name.clone(),
        version: facts.version.clone(),
        package_hash: facts.package_hash.clone(),
        signature: facts.signature.clone(),
        size_bytes: received,
        staged_at: chrono::Utc::now().to_rfc3339(),
    };
    let artifact: PathBuf = store.commit(&meta)?;
    tracing::info!(
        release_id = %meta.release_id,
        package = %meta.package_name,
        version = %meta.version,
        bytes = received,
        path = %artifact.display(),
        "agent: release staged (verified, not installed)"
    );
    report(progress, received, received, String::new()).await;
    Ok(meta)
}

async fn report(progress: &ProgressSink, received: u64, total: u64, error_message: String) {
    // 보는 쪽이 사라졌으면 그것으로 끝이다 — 전송을 멈출 이유는 아니다. 받아 두는
    // 일은 부르는 쪽이 지켜보든 말든 **위임받은 일**이다 (ADR-048).
    let _ = progress
        .send(Ok(pb::TransferProgress {
            envelope: None,
            received_bytes: received,
            total_bytes: total,
            error_message,
        }))
        .await;
}

/// 실패를 스트림의 **마지막 한 프레임**으로 흘린다.
///
/// `Status` 로 끊지 않는 이유 — 그때까지의 진행이 함께 사라진다. 운영자가 알아야
/// 하는 것은 *"몇 바이트에서 무엇 때문에 멈췄는가"* 이고, 그것을 말할 수 있는
/// 마지막 자리가 여기다.
pub async fn report_failure(progress: &ProgressSink, received: u64, total: u64, reason: &str) {
    report(progress, received, total, reason.to_owned()).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(hash: &str, signature: &str) -> pb::StageCommand {
        pb::StageCommand {
            envelope: None,
            release_id: "rel-1".to_owned(),
            download_url: String::new(),
            package_hash: hash.to_owned(),
            signature: signature.to_owned(),
            package_name: "probe-robot".to_owned(),
            version: "1.0.0".to_owned(),
        }
    }

    fn chunk(hash: &str, signature: &str) -> pb::ReleaseChunk {
        pb::ReleaseChunk {
            data: Vec::new(),
            total_bytes: 10,
            package_hash: hash.to_owned(),
            signature: signature.to_owned(),
            package_name: "probe-robot".to_owned(),
            version: "1.0.1".to_owned(),
        }
    }

    #[test]
    fn the_two_paths_agreeing_is_the_normal_case() {
        let facts = reconcile(&command("aa", "bb"), &chunk("aa", "bb")).expect("agree");
        assert_eq!(facts.package_hash, "aa");
        assert_eq!(facts.total_bytes, 10);
        // 이름·버전은 스트림 쪽이 이긴다 — 원장을 읽어 보낸 쪽이 더 최신이다.
        assert_eq!(facts.version, "1.0.1");
    }

    #[test]
    fn one_side_being_silent_is_fine() {
        let facts = reconcile(&command("", ""), &chunk("aa", "bb")).expect("stream only");
        assert_eq!(facts.package_hash, "aa");
        let facts = reconcile(&command("aa", "bb"), &chunk("", "")).expect("command only");
        assert_eq!(facts.signature, "bb");
    }

    /// 둘이 다르면 **고르지 않는다.** 반반의 확률로 옳은 것을 설치하는 것은
    /// 안전 판정이 아니다.
    #[test]
    fn a_disagreement_is_refused_rather_than_guessed() {
        let err = reconcile(&command("aa", "bb"), &chunk("cc", "bb")).expect_err("hash differs");
        assert!(matches!(err, StageError::Invalid(_)), "{err}");
        let err =
            reconcile(&command("aa", "bb"), &chunk("aa", "dd")).expect_err("signature differs");
        assert!(matches!(err, StageError::Invalid(_)), "{err}");
    }

    #[test]
    fn neither_side_saying_anything_is_refused() {
        let err =
            reconcile(&command("", ""), &chunk("", "")).expect_err("nothing to verify against");
        assert!(matches!(err, StageError::Invalid(_)), "{err}");
    }
}

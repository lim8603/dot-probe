//! 설치 국면 — **로봇의 시간을 쓴다** (TASK-064 ③-b, ADR-048 §Decision 1·3).
//!
//! 전송 국면과 갈린 이유가 여기 다 있다: 이 국면은 소프트웨어를 **멈추고 바꾼다.**
//! 그래서 안전 조건이 선행하고, 실패하면 **스스로 되돌린다**(BR-AGT-02).
//!
//! # 순서가 곧 안전이다
//!
//! ```text
//! 안전 질의 → 서명 재검증 → 압축 해제 → post-install → 기동 → Alive → 포인터 이동
//!                                                                      ↑ 여기까지 와야 "설치됐다"
//! ```
//!
//! **포인터 이동이 마지막**인 것이 롤백의 뼈대다. 그 앞에서 실패하면 도는 것은
//! 여전히 옛 판이고, 되돌릴 것도 이미 디스크에 있다([`crate::manifest`]).
//!
//! # 안전의 두 주인, 그리고 두 종류의 침묵
//!
//! 설치 가능 = ⟨관제⟩ 위치·전원·작업·모드 **AND** ⟨그 SW⟩ 오류·백업·로그
//! (ADR-048 §3). 아래쪽은 `QuerySafety` 로 묻지만 **물을 상대가 없을 때 뜻이 갈린다**:
//!
//! | 침묵 | 뜻 | 판정 |
//! |---|---|---|
//! | `peer_port = 0` | *"아래 축을 구현하지 않겠다"* — **선언** | 진행 |
//! | 원장에 아예 없다 (첫 설치) | *"아직 거기까지 안 갔다"* — **미도달** | **사람의 클릭만이 근거** |
//!
//! 그래서 명령이 [`SafetyBasis`](probe_proto::agent::SafetyBasis) 를 들고 온다.
//! 관제가 만든 안전(`FLEET_PREPARED`)은 **이미 도는 것을 바꿀 때**만 성립한다 —
//! 첫 설치에는 관제가 아는 로봇이 아직 없기 때문이다 (KB #48, TASK-065).

use std::collections::BTreeMap;
use std::path::Path;

use probe_proto::agent as pb;

use crate::manifest::{CurrentInstall, InstallSite, Manifest, ManifestError, safe_entry_path};
use crate::peers::client::PeerClient;
use crate::peers::safety::{PeerAnswer, SafetyDecision, SafetyIntent, decide};
use crate::store::{ReleaseStore, StagedRelease, StoreError};
use crate::supervise::{ManagedEntry, SuperviseError, Supervisor};
use crate::trust::{self, TrustError, TrustedKeys};

/// 설치가 멈춘 이유.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// 명령이 비었거나 앞뒤가 안 맞는다.
    #[error("{0}")]
    Invalid(String),
    /// 받아 둔 것이 없다. **전송이 선행한다.**
    #[error("release {0} is not staged on this host — run Stage first")]
    NotStaged(String),
    /// 안전 조건이 아니다. **거부는 오류가 아니라 답이다.**
    #[error("held: {reason}")]
    Held {
        /// 사유 — 운영자가 그대로 읽는다.
        reason: String,
        /// 다시 물어볼 때까지.
        retry_after_secs: u32,
    },
    /// 매니페스트를 따를 수 없다.
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    /// 받아 둔 것을 읽지 못했다.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// 서명·해시가 맞지 않는다. **디스크에 있던 사이에 바뀌었을 수 있다.**
    #[error(transparent)]
    Trust(#[from] TrustError),
    /// 압축을 풀지 못했다.
    #[error("unpacking the release: {0}")]
    Unpack(String),
    /// post-install 이 실패했다.
    #[error("post-install script `{script}` {outcome}")]
    PostInstall {
        /// 무엇을 돌렸는지.
        script: String,
        /// 어떻게 끝났는지.
        outcome: String,
    },
    /// 기동하지 못했다.
    #[error(transparent)]
    Supervise(#[from] SuperviseError),
    /// 떴는데 대답하지 않는다.
    #[error("{package} started but never answered Alive — the install did not take")]
    NotAlive {
        /// 어느 패키지인지.
        package: String,
    },
    /// 파일을 다루지 못했다.
    #[error("{0}")]
    Io(String),
}

/// 설치가 끝난 뒤의 사실.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// 무엇이 깔렸는지.
    pub package_name: String,
    /// 어느 판인지.
    pub version: String,
    /// 되돌릴 자리. 첫 설치면 없다.
    pub previous_version: Option<String>,
    /// 감독자 원장에 들어간 줄.
    pub entry: ManagedEntry,
}

/// 이 설치의 안전을 누가 만들었는가.
///
/// proto 열거를 그대로 쓰지 않는 이유 — 판정은 **소켓 없는 층**에 있어야 하고,
/// 그래야 *"첫 설치인데 관제가 준비했다고 말한다"* 는 조합을 네트워크 없이 시험한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyBasis {
    /// 아무도 말하지 않았다.
    Unstated,
    /// **사람이 현장에서** 만들었다.
    HumanAtSite,
    /// **관제가** 만들었다 — 로봇을 보내고 배차를 붙잡아 뒀다.
    FleetPrepared,
}

impl From<i32> for SafetyBasis {
    fn from(raw: i32) -> Self {
        match pb::SafetyBasis::try_from(raw) {
            Ok(pb::SafetyBasis::HumanAtSite) => Self::HumanAtSite,
            Ok(pb::SafetyBasis::FleetPrepared) => Self::FleetPrepared,
            _ => Self::Unstated,
        }
    }
}

/// 아래 축 침묵의 두 종류를 가른다 (KB #48).
///
/// `known` = 이 패키지가 **이미 원장에 있는가**. 없으면 첫 설치이고, 그때의 침묵은
/// 선언이 아니라 미도달이다.
///
/// # Errors
///
/// 근거가 모자라면 [`InstallError::Held`] — 거부는 오류가 아니라 **답**이다.
// 두 통과 갈래를 합치지 않는다 — 같은 답이지만 **근거가 다르고**, 그 차이가 이
// 함수의 존재 이유다(기계가 판정한 것 / 사람이 그 자리에 있었던 것).
#[allow(clippy::match_same_arms)]
pub fn admit(known: bool, basis: SafetyBasis) -> Result<(), InstallError> {
    match (known, basis) {
        // 이미 도는 것을 바꾼다 — 아래 축이 답할 수 있고, 관제도 그 로봇을 안다.
        (true, _) => Ok(()),
        // 첫 설치. 사람이 그 기계 앞에 서 있었다는 것이 유일한 근거다.
        (false, SafetyBasis::HumanAtSite) => Ok(()),
        (false, SafetyBasis::FleetPrepared) => Err(InstallError::Held {
            reason: "first install on this host: the fleet cannot have prepared safety for a \
                     machine it does not know yet — a person has to click (ADR-046 §3, TASK-065)"
                .to_owned(),
            retry_after_secs: 0,
        }),
        (false, SafetyBasis::Unstated) => Err(InstallError::Held {
            reason: "first install on this host and the command does not say who made the safety \
                     — set safety_basis"
                .to_owned(),
            retry_after_secs: 0,
        }),
    }
}

/// 설치 국면을 한 번 돈다.
///
/// 진행은 `progress` 로 흘리고 결과는 돌려준다 — 부르는 쪽이 원장을 갱신할 자리가
/// 필요하다.
///
/// # Errors
///
/// [`InstallError`] 의 어느 경우든. **기동 이후 실패하면 되돌린 뒤** 오류를 낸다.
#[allow(clippy::too_many_arguments)]
pub async fn run(
    store: &ReleaseStore,
    keys: &TrustedKeys,
    supervisor: &Supervisor,
    install_root: &Path,
    peers: &BTreeMap<String, PeerClient>,
    command: &pb::InstallCommand,
    progress: &ProgressSink,
) -> Result<Installed, InstallError> {
    let release_id = command.release_id.trim().to_owned();
    if release_id.is_empty() {
        return Err(InstallError::Invalid("release_id is required".to_owned()));
    }
    let staged = store
        .staged(&release_id)?
        .ok_or_else(|| InstallError::NotStaged(release_id.clone()))?;
    let package = staged.package_name.clone();
    if package.is_empty() {
        return Err(InstallError::Invalid(format!(
            "staged release {release_id} carries no package name"
        )));
    }

    // ① 안전. **두 주인이 AND 로** 낸다 (ADR-048 §3).
    report(
        progress,
        pb::InstallState::InstallSafetyCheck,
        "checking safety",
    )
    .await;
    let known = supervisor.registry().get(&package).is_some();
    admit(known, SafetyBasis::from(command.safety_basis))?;
    if let Some(peer) = peers.get(&package) {
        let verdict = peer.query_safety(SafetyIntent::Update, 0).await;
        if let SafetyDecision::Hold {
            reason,
            retry_after_secs,
        } = decide(&[PeerAnswer {
            package_name: package.clone(),
            verdict,
        }]) {
            return Err(InstallError::Held {
                reason,
                retry_after_secs,
            });
        }
    }

    // ② 서명 재검증. **보낸 쪽을 믿어서 설치하는 것이 아니다** (ADR-047) — 받을 때
    // 이미 봤지만 디스크에 있던 사이에 바뀌었을 수 있다.
    report(
        progress,
        pb::InstallState::InstallVerifying,
        "verifying the artifact",
    )
    .await;
    let artifact = read_artifact(store, &staged).await?;
    trust::expect_hash(&staged.package_hash, &trust::sha256_hex(&artifact))?;
    keys.verify(&artifact, &staged.signature)?;

    // ③ 매니페스트는 **릴리즈 안에** 있다 (ADR-048 Amendment 1). 풀기 전에 읽는다 —
    // 이 파일이 없으면 그것은 Probe 릴리즈가 아니고, 판정은 한 항목만 읽어도 난다.
    let manifest = read_manifest(&artifact)?;
    reconcile_with_command(&manifest, &package, command.manifest.as_ref())?;
    let site = InstallSite::new(&manifest.site_dir(install_root, &package)?);
    let previous = site.current()?;
    let version_dir = site.version_dir(&staged.version)?;

    // ④ 압축 해제. 새 판은 **자기 폴더**로 간다 — 덮어쓰면 되돌릴 것이 없어진다.
    report(progress, pb::InstallState::InstallExtracting, "unpacking").await;
    unpack(&artifact, &version_dir)?;

    // ⑤ post-install. 벤더가 선언한 한 번짜리 절차.
    if let Some(script) = &manifest.post_install_script {
        report(
            progress,
            pb::InstallState::InstallPostScript,
            "post-install",
        )
        .await;
        run_post_install(&version_dir, script).await?;
    }

    // ⑥ 기동. 여기서부터 실패하면 **되돌린다.**
    //
    // 되돌릴 재료를 **지금** 챙긴다 — 원장의 옛 줄은 다음 줄에서 덮어써진다.
    let previous_entry = supervisor.registry().get(&package).cloned();
    report(progress, pb::InstallState::InstallStarting, "starting").await;
    let entry = crate::manifest::to_entry(
        &package,
        &staged.version,
        &manifest,
        &command.instance_config.clone().into_iter().collect(),
        &site,
    )?;
    if let Err(e) = take_over(supervisor, entry.clone(), known).await {
        roll_back(supervisor, &package, previous_entry, progress).await;
        return Err(e);
    }

    // ⑦ `Alive` — Master 의 *"agent 와 통신이 이루어지는지까지"* (ADR-048 §5).
    report(
        progress,
        pb::InstallState::InstallHealthCheck,
        "waiting for Alive",
    )
    .await;
    if !confirm_alive(&entry).await {
        roll_back(supervisor, &package, previous_entry, progress).await;
        return Err(InstallError::NotAlive { package });
    }

    // ⑧ 포인터 이동 — **이 줄 뒤로만 "설치됐다"** 이다.
    site.set_current(&CurrentInstall {
        version: staged.version.clone(),
        release_id: release_id.clone(),
        installed_at: chrono::Utc::now().to_rfc3339(),
        previous_version: previous.as_ref().map(|p| p.version.clone()),
    })?;
    report(progress, pb::InstallState::InstallCompleted, "installed").await;

    Ok(Installed {
        package_name: package,
        version: staged.version,
        previous_version: previous.map(|p| p.version),
        entry,
    })
}

/// 사람이 시키는 되돌리기 — **직전 판으로**.
///
/// 설치 실패의 자동 롤백과 재료가 같다(디스크에 남아 있는 옛 판 + 원장 한 줄)지만
/// **부르는 이유가 다르다**: 그쪽은 *"방금 깐 것이 안 떴다"* 이고 이쪽은 *"깔리긴
/// 했는데 현장에서 보니 아니더라"* 다.
///
/// **아티팩트를 다시 읽지 않는다.** 옛 판의 폴더가 그대로 있고 원장 줄에 실행
/// 경로가 있으므로, **Solution 이 닿지 않아도 성립한다**(ADR-048 §Decision 4).
///
/// # Errors
///
/// 되돌릴 판이 없거나([`InstallError::Invalid`]) 그 폴더가 사라졌거나 기동에
/// 실패하면.
pub async fn roll_back_to_previous(
    supervisor: &Supervisor,
    install_root: &Path,
    package: &str,
    progress: &ProgressSink,
) -> Result<ManagedEntry, InstallError> {
    report(
        progress,
        pb::InstallState::InstallRollingBack,
        "rolling back",
    )
    .await;

    let current = supervisor
        .registry()
        .get(package)
        .cloned()
        .ok_or_else(|| InstallError::Invalid(format!("`{package}` is not managed here")))?;
    // 자리 배치에서 되짚는다: `<site>/versions/<version>` 이 작업 디렉터리다.
    let version_dir = current.working_dir.clone().ok_or_else(|| {
        InstallError::Invalid(format!(
            "`{package}` has no working directory — it was not installed by this agent"
        ))
    })?;
    let site_root = version_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| InstallError::Invalid(format!("`{package}` is not in an install site")))?;
    if !site_root.starts_with(install_root) {
        // 원장에 적힌 경로가 이 호스트의 설치 뿌리 밖을 가리킨다. 손으로 만든
        // `managed.json` 이 그럴 수 있고, 그 자리를 우리가 다루면 안 된다.
        return Err(InstallError::Invalid(format!(
            "`{package}` lives outside this host's install root — rollback is for what the agent installed"
        )));
    }
    let site = InstallSite::new(site_root);

    let pointer = site
        .current()?
        .ok_or_else(|| InstallError::Invalid(format!("`{package}` has no install pointer")))?;
    let previous_version = pointer.previous_version.clone().ok_or_else(|| {
        InstallError::Invalid(format!(
            "`{package}` {} is the first install on this host — there is nothing behind it",
            pointer.version
        ))
    })?;
    let previous_dir = site.version_dir(&previous_version)?;
    if !previous_dir.exists() {
        return Err(InstallError::Invalid(format!(
            "version {previous_version} is gone from disk at {} — reinstall it instead",
            previous_dir.display()
        )));
    }

    // 옛 줄을 **경로만 바꿔** 되살린다. 인자·환경·아래 축 포트는 그대로다 —
    // 개체값(`instance_config`)은 호스트의 사실이지 판의 사실이 아니다.
    let relative = current
        .executable
        .strip_prefix(&version_dir)
        .map_err(|_| {
            InstallError::Invalid(format!(
                "`{package}` executable is not inside its version directory"
            ))
        })?
        .to_path_buf();
    let restored = ManagedEntry {
        version: previous_version.clone(),
        executable: previous_dir.join(relative),
        working_dir: Some(previous_dir),
        ..current
    };

    if let Err(e) = supervisor.stop(package).await {
        tracing::warn!(%package, error = %e, "rollback: could not stop the current version");
    }
    supervisor
        .register(restored.clone())
        .map_err(|e| InstallError::Io(e.to_string()))?;
    supervisor.start(package).await?;

    // 포인터는 **한 걸음만** 기억한다. 되돌린 판의 앞은 우리가 모르므로
    // `previous_version` 을 비운다 — 방금 떠난 판을 적으면 다음 롤백이 앞으로
    // 가는 핑퐁이 된다.
    site.set_current(&CurrentInstall {
        version: previous_version,
        release_id: String::new(),
        installed_at: chrono::Utc::now().to_rfc3339(),
        previous_version: None,
    })?;
    report(progress, pb::InstallState::InstallCompleted, "rolled back").await;
    Ok(restored)
}

/// 진행 보고를 흘려보내는 쪽.
pub type ProgressSink = tokio::sync::mpsc::Sender<Result<pb::InstallProgress, tonic::Status>>;

async fn report(progress: &ProgressSink, state: pb::InstallState, message: &str) {
    // 보는 쪽이 사라져도 설치는 계속된다 — 위임받은 일이고, 도중에 멈추는 것이
    // 가장 나쁜 상태다(반쯤 깔린 소프트웨어).
    let _ = progress
        .send(Ok(pb::InstallProgress {
            envelope: None,
            state: state as i32,
            message: message.to_owned(),
        }))
        .await;
}

/// 실패를 스트림의 마지막 프레임으로. `Status` 로 끊으면 **어디까지 갔는지**가 사라진다.
pub async fn report_failure(progress: &ProgressSink, reason: &str) {
    report(progress, pb::InstallState::InstallFailed, reason).await;
}

async fn read_artifact(
    store: &ReleaseStore,
    staged: &StagedRelease,
) -> Result<Vec<u8>, InstallError> {
    let path = store
        .release_dir(&staged.release_id)?
        .join(crate::store::ARTIFACT_FILE);
    tokio::fs::read(&path)
        .await
        .map_err(|e| InstallError::Io(format!("{}: {e}", path.display())))
}

/// 압축물 루트의 `probe-manifest.json` 하나만 읽는다.
fn read_manifest(artifact: &[u8]) -> Result<Manifest, InstallError> {
    use std::io::Read as _;

    let cursor = std::io::Cursor::new(artifact);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|e| InstallError::Unpack(e.to_string()))?;
    let mut file = archive
        .by_name(crate::manifest::MANIFEST_FILE)
        .map_err(|_| ManifestError::NoManifest(crate::manifest::MANIFEST_FILE))?;
    let mut raw = Vec::new();
    file.read_to_end(&mut raw)
        .map_err(|e| InstallError::Unpack(e.to_string()))?;
    Ok(Manifest::parse(&raw)?)
}

/// 아티팩트와 명령이 **다른 말을 하면 거절한다** — ③-a 의 해시 대조와 같은 규칙.
///
/// 명령이 매니페스트를 실어 보낼 수는 있지만, **정본은 서명 안에 있는 것**이다.
/// 덮어쓰기를 허용하면 인증된 호출자 하나가 이 호스트에서 임의의 실행파일을 돌릴 수
/// 있고, 그때 서명은 아무것도 지키지 못한다.
fn reconcile_with_command(
    manifest: &Manifest,
    ledger_name: &str,
    from_command: Option<&pb::InstallManifest>,
) -> Result<(), InstallError> {
    if !manifest.package_name.is_empty() && manifest.package_name != ledger_name {
        return Err(ManifestError::Disagreement {
            field: "package_name",
            in_release: manifest.package_name.clone(),
            in_command: ledger_name.to_owned(),
        }
        .into());
    }
    let Some(command) = from_command else {
        return Ok(());
    };
    let check = |field: &'static str, in_release: String, in_command: &str| {
        let in_command = in_command.trim();
        if in_command.is_empty() || in_command == in_release {
            Ok(())
        } else {
            Err(ManifestError::Disagreement {
                field,
                in_release,
                in_command: in_command.to_owned(),
            })
        }
    };
    check(
        "executable",
        manifest.executable.to_string_lossy().into_owned(),
        &command.executable,
    )?;
    check(
        "post_install_script",
        manifest
            .post_install_script
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        &command.post_install_script,
    )?;
    if command.peer_port != 0 && command.peer_port != u32::from(manifest.peer_port) {
        return Err(ManifestError::Disagreement {
            field: "peer_port",
            in_release: manifest.peer_port.to_string(),
            in_command: command.peer_port.to_string(),
        }
        .into());
    }
    Ok(())
}

/// 압축을 푼다. **모든 항목이 설치 폴더 안에 머무는지 먼저 본다.**
fn unpack(artifact: &[u8], version_dir: &Path) -> Result<(), InstallError> {
    use std::io::Read as _;

    // 같은 판을 다시 깔 수 있다(앞의 설치가 기동에서 실패했다든지). 남은 파일이
    // 새 판과 섞이지 않게 자리를 비우고 시작한다.
    if version_dir.exists() {
        std::fs::remove_dir_all(version_dir)
            .map_err(|e| InstallError::Io(format!("{}: {e}", version_dir.display())))?;
    }
    let cursor = std::io::Cursor::new(artifact);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|e| InstallError::Unpack(e.to_string()))?;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| InstallError::Unpack(e.to_string()))?;
        let name = entry.name().to_owned();
        if name.ends_with('/') || name.ends_with('\\') {
            continue; // 디렉터리 항목은 파일이 만들어질 때 함께 생긴다
        }
        let relative = safe_entry_path(&name)?;
        let target = version_dir.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| InstallError::Io(format!("{}: {e}", parent.display())))?;
        }
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|e| InstallError::Unpack(format!("{name}: {e}")))?;
        std::fs::write(&target, bytes)
            .map_err(|e| InstallError::Io(format!("{}: {e}", target.display())))?;
        set_executable_bit(&target, entry.unix_mode());
    }
    Ok(())
}

/// 유닉스 실행 권한을 세운다.
///
/// **zip 이 권한 비트를 선택적으로만 나른다** — Windows 에서 만든 압축물에는 아예
/// 없다(#144 Master 확정 시 함께 적은 주의). 없으면 우리가 세운다: 리눅스 호스트에서
/// 실행 비트가 빠지면 설치는 성공하고 **기동만 실패한다**.
#[cfg(unix)]
fn set_executable_bit(path: &Path, mode: Option<u32>) {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = mode.unwrap_or(0o755);
    // 최선 노력이다 — 못 세워도 여기서 설치를 세우는 것보다 기동에서 사유가
    // 분명하게 실패하는 편이 낫다.
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o755));
}

#[cfg(not(unix))]
fn set_executable_bit(_path: &Path, _mode: Option<u32>) {}

async fn run_post_install(version_dir: &Path, script: &Path) -> Result<(), InstallError> {
    let relative = safe_entry_path(&script.to_string_lossy())?;
    let target = version_dir.join(relative);
    let display = target.display().to_string();

    let status = tokio::process::Command::new(&target)
        .current_dir(version_dir)
        .status()
        .await
        .map_err(|e| InstallError::PostInstall {
            script: display.clone(),
            outcome: format!("could not run: {e}"),
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(InstallError::PostInstall {
            script: display,
            outcome: format!("exited with {status}"),
        })
    }
}

/// 옛 판을 내리고 새 줄로 갈아 끼운 뒤 띄운다.
async fn take_over(
    supervisor: &Supervisor,
    entry: ManagedEntry,
    known: bool,
) -> Result<(), InstallError> {
    let package = entry.package_name.clone();
    if known {
        // 이미 우리가 띄운 것이면 내린다. 우리가 안 띄운 것이면 `NotOurs` 인데,
        // 그것은 **여기서 실패가 아니다** — 사람이 손으로 띄워 둔 옛 판이 있을 수
        // 있고, 그 프로세스를 죽일 권한은 위임받지 않았다. 대신 그대로 두면 포트를
        // 두고 싸우므로 사유를 남긴다.
        match supervisor.stop(&package).await {
            Ok(()) => {}
            Err(SuperviseError::NotOurs(_)) => tracing::warn!(
                %package,
                "install: the running copy was not started by this agent — it is left alone, and \
                 the new version may fail to bind its port"
            ),
            Err(e) => return Err(e.into()),
        }
    }
    supervisor
        .register(entry)
        .map_err(|e| InstallError::Io(e.to_string()))?;
    supervisor.start(&package).await?;
    Ok(())
}

/// 아래 축이 `Alive` 에 답하는지. **없다고 선언한 것은 프로세스 존재로 갈음한다.**
async fn confirm_alive(entry: &ManagedEntry) -> bool {
    let Some(endpoint) = entry.peer_endpoint() else {
        // `peer_port = 0` — 계약을 구현하지 않겠다는 선언이다(KB #48). 물을 상대가
        // 없으므로 기동 성공 자체가 우리가 가진 전부다.
        return true;
    };
    let Ok(peer) = PeerClient::connect_lazy(&entry.package_name, &endpoint) else {
        return false;
    };
    // 갓 뜬 프로세스는 소켓을 여는 데 시간이 걸린다. 한 번 물어보고 죽었다고
    // 판정하면 **느린 호스트에서 정상 설치가 롤백된다.**
    for attempt in 0..ALIVE_ATTEMPTS {
        if peer.alive().await.is_some() {
            return true;
        }
        tokio::time::sleep(ALIVE_INTERVAL).await;
        tracing::debug!(package = %entry.package_name, attempt, "install: still waiting for Alive");
    }
    false
}

/// `Alive` 를 몇 번까지 물어볼지.
const ALIVE_ATTEMPTS: u32 = 10;

/// 물어보는 간격. 합쳐서 ~10초 — 갓 뜬 서버가 소켓을 여는 데 충분하고,
/// 죽은 설치를 붙잡고 있기에는 짧다.
const ALIVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

/// 되돌린다 — **스스로**, 상위에 묻지 않고 (BR-AGT-02).
///
/// 되돌릴 재료는 **원장의 옛 줄**이다. 그것이 이미 실행파일 경로·인자·환경을 다
/// 들고 있으므로 매니페스트를 다시 읽을 필요가 없고, 그래서 **Solution 이 닿지
/// 않아도 롤백이 성립한다**(ADR-048 §Decision 4 — 끊겨도 위임 범위는 끝낸다).
///
/// 되돌릴 것이 없으면(첫 설치) *"설치 전 상태"* 는 **아무것도 없음**이다 — 그러면
/// 방금 넣은 줄을 원장에서 뺀다. 남겨 두면 agent 는 **뜨지 않는 것을 관리 대상이라
/// 믿고** 매 틱 보고한다.
///
/// 포인터는 손대지 않는다. 아직 옛 판을 가리키고 있고, 그것을 바꾸는 것은 설치의
/// 마지막 동작인데 우리는 거기까지 가지 못했다.
async fn roll_back(
    supervisor: &Supervisor,
    package: &str,
    previous_entry: Option<ManagedEntry>,
    progress: &ProgressSink,
) {
    report(
        progress,
        pb::InstallState::InstallRollingBack,
        "rolling back",
    )
    .await;
    // 새 판이 떠 있을 수 있다 — 답을 안 했을 뿐이다. 내리지 않으면 옛 판이 같은
    // 포트를 두고 싸운다.
    if let Err(e) = supervisor.stop(package).await {
        tracing::warn!(%package, error = %e, "install: could not stop the failed version");
    }

    let Some(previous) = previous_entry else {
        if let Err(e) = supervisor.unregister(package) {
            tracing::error!(%package, error = %e, "install: could not withdraw the failed entry");
        }
        tracing::warn!(%package, "install: nothing to roll back to — the entry was withdrawn");
        return;
    };

    let version = previous.version.clone();
    if let Err(e) = supervisor.register(previous) {
        tracing::error!(%package, error = %e, "install: could not restore the previous entry");
        return;
    }
    match supervisor.start(package).await {
        Ok(()) => tracing::warn!(%package, %version, "install: rolled back"),
        // **조용히 성공한 척하지 않는다** — 운영자는 이 호스트가 손이 필요하다는
        // 것을 알아야 하고, 원장에는 곧 `Stopped` 가 흐른다.
        Err(e) => {
            tracing::error!(%package, %version, error = %e, "install: rollback could not start the previous version");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// **선언된 부재와 미도달을 가르는 자리** — 이 표가 KB #48 의 코드 판본이다.
    #[test]
    fn the_first_install_admits_only_a_person() {
        assert!(admit(false, SafetyBasis::HumanAtSite).is_ok());
        assert!(matches!(
            admit(false, SafetyBasis::FleetPrepared),
            Err(InstallError::Held { .. })
        ));
        assert!(matches!(
            admit(false, SafetyBasis::Unstated),
            Err(InstallError::Held { .. })
        ));
    }

    /// 이미 도는 것을 바꿀 때는 **둘 다** 근거가 된다 — 관제가 로봇을 준비했거나,
    /// 사람이 옆에 붙어 있거나(카나리, ADR-048 §7).
    #[test]
    fn an_update_admits_either_basis() {
        for basis in [
            SafetyBasis::HumanAtSite,
            SafetyBasis::FleetPrepared,
            SafetyBasis::Unstated,
        ] {
            assert!(admit(true, basis).is_ok(), "{basis:?} on a known package");
        }
    }

    #[test]
    fn the_proto_enum_maps_and_unknown_values_are_unstated() {
        assert_eq!(
            SafetyBasis::from(pb::SafetyBasis::HumanAtSite as i32),
            SafetyBasis::HumanAtSite
        );
        assert_eq!(
            SafetyBasis::from(pb::SafetyBasis::FleetPrepared as i32),
            SafetyBasis::FleetPrepared
        );
        assert_eq!(SafetyBasis::from(9999), SafetyBasis::Unstated);
    }

    fn manifest() -> Manifest {
        Manifest {
            schema_version: crate::manifest::SCHEMA_VERSION,
            package_name: "probe-robot".to_owned(),
            install_dir: PathBuf::new(),
            post_install_script: None,
            executable: PathBuf::from("bin/app"),
            args: Vec::new(),
            peer_port: 51091,
        }
    }

    fn command_manifest(executable: &str, peer_port: u32) -> pb::InstallManifest {
        pb::InstallManifest {
            install_dir: String::new(),
            post_install_script: String::new(),
            executable: executable.to_owned(),
            args: Vec::new(),
            peer_port,
        }
    }

    #[test]
    fn a_command_that_says_nothing_defers_to_the_release() {
        assert!(reconcile_with_command(&manifest(), "probe-robot", None).is_ok());
        assert!(
            reconcile_with_command(&manifest(), "probe-robot", Some(&command_manifest("", 0)))
                .is_ok()
        );
    }

    /// **정본은 서명 안이다.** 명령이 다른 실행파일을 말하면 거절한다 — 덮어쓰기를
    /// 허용하면 인증된 호출자 하나가 이 호스트에서 임의의 파일을 돌릴 수 있고,
    /// 그때 서명은 아무것도 지키지 못한다.
    #[test]
    fn a_command_cannot_swap_the_executable() {
        let err = reconcile_with_command(
            &manifest(),
            "probe-robot",
            Some(&command_manifest("bin/something-else", 0)),
        )
        .expect_err("must refuse");
        assert!(
            matches!(err, InstallError::Manifest(ManifestError::Disagreement { field, .. }) if field == "executable"),
            "{err}"
        );
    }

    #[test]
    fn a_release_that_calls_itself_something_else_is_refused() {
        let err = reconcile_with_command(&manifest(), "probe-fleet", None).expect_err("refuse");
        assert!(
            matches!(err, InstallError::Manifest(ManifestError::Disagreement { field, .. }) if field == "package_name"),
            "{err}"
        );
    }
}

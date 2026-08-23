//! 설치 국면 — 압축을 풀고 띄우고 확인하고, 안 되면 되돌린다 (TASK-064 ③-b).
//!
//! **진짜 zip 을 만들고 진짜 프로세스를 띄운다.** 압축 해제를 흉내 내면 경로 탈출
//! 판정이 우리 흉내에만 걸리고, 기동을 흉내 내면 `Alive` 왕복이 사라진다 — 이
//! 슬라이스의 주장이 정확히 그 둘이다.
//!
//! 깔리는 물건은 **이 테스트 바이너리 자신의 사본**이다. `sleep` 은 Windows 에
//! 없고 `ping` 은 인자가 OS 마다 다르다(②-a 가 같은 이유로 같은 선택을 했다).
//! 사본이 `--ignored --exact serve_lower_axis` 로 불리면 아래 축을 연다.
//!
//! # 이 스위트가 지키는 것
//!
//! | | 무엇 |
//! |---|---|
//! | 관통 | 서명된 zip → 압축 해제 → 기동 → **`Alive` 응답** → 포인터 이동 |
//! | 계약 | `probe-manifest.json` 이 **없으면 Probe 릴리즈가 아니다** |
//! | 안전 | **첫 설치는 사람만** 승인한다(관제는 그 기계를 아직 모른다) |
//! | 경계 | 압축 항목이 설치 폴더를 **못 벗어난다** |
//! | 회복 | 새 판이 안 뜨면 **스스로 옛 판으로** 돌아간다 |
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ed25519_dalek::{Signer as _, SigningKey};
use probe_proto::agent as pb;
use uuid::Uuid;

use probe_agent_server::install::{self, InstallError};
use probe_agent_server::manifest::{MANIFEST_FILE, SCHEMA_VERSION};
use probe_agent_server::store::{ReleaseStore, StagedRelease};
use probe_agent_server::supervise::{Registry, Supervisor};
use probe_agent_server::trust::TrustedKeys;

/// 깔린 사본이 아래 축을 열 포트. 없으면 즉시 끝난다.
const PORT_ENV: &str = "PROBE_AGENT_INSTALL_TEST_PORT";
/// 사본이 버티는 시간. 시험이 정지에 도달하지 못해도 스스로 물러난다.
const LINGER_SECS: u64 = 60;
/// 이 스위트가 깔았다고 말하는 패키지 이름.
const PACKAGE: &str = "probe-install-fixture";

/// **깔린 소프트웨어 대역.** 압축에 들어가 설치 폴더에서 실행된다.
#[test]
#[ignore = "helper — unpacked and started by the install tests, not run on its own"]
fn serve_lower_axis() {
    let Ok(port) = std::env::var(PORT_ENV) else {
        return;
    };
    let port: u16 = port.parse().expect("peer port");
    let runtime = tokio::runtime::Runtime::new().expect("child runtime");
    runtime.block_on(async move {
        if port != 0 {
            // order-sim 의 진짜 표면을 쓴다 — 계약이 구현 가능하다는 것은 ②-a 가
            // 증명했고, 여기서 보려는 것은 **설치된 것이 대답한다**는 사실이다.
            let surface = probe_order_sim_server::managed::ManagedSurface::new(
                std::sync::Arc::new(NoWork),
            );
            tokio::spawn(async move {
                let _ = tonic::transport::Server::builder()
                    .add_service(
                        probe_proto::managedsw::managed_software_service_server::ManagedSoftwareServiceServer::new(surface),
                    )
                    .serve(([127, 0, 0, 1], port).into())
                    .await;
            });
        }
        tokio::time::sleep(Duration::from_secs(LINGER_SECS)).await;
    });
}

struct NoWork;

impl probe_order_sim_server::managed::SafetySource for NoWork {
    fn outstanding(&self) -> Vec<String> {
        Vec::new()
    }
}

// --- 픽스처 ----------------------------------------------------------------

const SEED: [u8; 32] = [21_u8; 32];

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&SEED)
}

fn trusted() -> TrustedKeys {
    TrustedKeys::parse(&hex::encode(signing_key().verifying_key())).expect("one key")
}

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("probe-agent-install-{tag}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// 실행파일 이름 — 사본이므로 이 플랫폼의 확장자를 따른다.
fn runner_name() -> String {
    format!("runner{}", std::env::consts::EXE_SUFFIX)
}

fn manifest_json(peer_port: u16, executable: &str) -> String {
    format!(
        r#"{{
  "schema_version": {SCHEMA_VERSION},
  "package_name": "{PACKAGE}",
  "executable": "{executable}",
  "args": ["--ignored", "--exact", "serve_lower_axis"],
  "peer_port": {peer_port}
}}"#
    )
}

/// 릴리즈 zip 하나. `entries` 는 매니페스트 **외에** 넣을 것들이다.
fn build_zip(manifest: Option<&str>, entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        if let Some(manifest) = manifest {
            writer.start_file(MANIFEST_FILE, options).expect("manifest");
            writer.write_all(manifest.as_bytes()).expect("write");
        }
        for (name, bytes) in entries {
            writer.start_file(*name, options).expect("entry");
            writer.write_all(bytes).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

/// 이 테스트 바이너리의 사본을 실행파일로 싣는 정상 릴리즈.
fn release_zip(peer_port: u16) -> Vec<u8> {
    let me = std::env::current_exe().expect("test binary");
    let bytes = std::fs::read(me).expect("read test binary");
    let runner = runner_name();
    build_zip(
        Some(&manifest_json(peer_port, &runner)),
        &[(&runner, bytes)],
    )
}

/// 받아 둔 것처럼 원장에 넣는다 — 전송 국면은 ③-a 스위트가 덮는다.
fn stage(store: &ReleaseStore, version: &str, artifact: &[u8]) -> String {
    let release_id = Uuid::new_v4().to_string();
    let path = store.begin(&release_id).expect("staging");
    std::fs::write(path, artifact).expect("write artifact");
    store
        .commit(&StagedRelease {
            release_id: release_id.clone(),
            package_name: PACKAGE.to_owned(),
            version: version.to_owned(),
            package_hash: probe_agent_server::trust::sha256_hex(artifact),
            signature: hex::encode(signing_key().sign(artifact).to_bytes()),
            size_bytes: artifact.len() as u64,
            staged_at: "2026-08-08T00:00:00Z".to_owned(),
        })
        .expect("commit");
    release_id
}

fn command(release_id: &str, basis: pb::SafetyBasis, port: u16) -> pb::InstallCommand {
    pb::InstallCommand {
        envelope: None,
        release_id: release_id.to_owned(),
        // 명령은 매니페스트를 말하지 않는다 — **정본은 아티팩트 안**이다.
        manifest: None,
        // 개체값이 자식 환경으로 흐른다 (TASK-065 결정 2).
        instance_config: [(PORT_ENV.to_owned(), port.to_string())]
            .into_iter()
            .collect(),
        safety_basis: basis as i32,
    }
}

fn sink() -> (
    install::ProgressSink,
    tokio::task::JoinHandle<Vec<pb::InstallState>>,
) {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Result<pb::InstallProgress, tonic::Status>>(16);
    let drain = tokio::spawn(async move {
        let mut states = Vec::new();
        while let Some(Ok(frame)) = rx.recv().await {
            if let Ok(state) = pb::InstallState::try_from(frame.state) {
                states.push(state);
            }
        }
        states
    });
    (tx, drain)
}

struct Host {
    supervisor: Supervisor,
    store: ReleaseStore,
    install_root: PathBuf,
}

fn host(tag: &str) -> Host {
    let data_dir = temp(tag);
    Host {
        supervisor: Supervisor::new(Registry::default(), &data_dir),
        store: ReleaseStore::new(&data_dir),
        install_root: data_dir.join("apps"),
    }
}

async fn free_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    port
}

// --- 시험 ------------------------------------------------------------------

/// **관통.** 서명된 zip 이 풀리고, 떠서, `Alive` 에 답하고, 포인터가 옮겨진다.
#[tokio::test]
async fn a_signed_release_unpacks_starts_and_answers_before_it_counts_as_installed() {
    let host = host("through");
    let port = free_port().await;
    let release_id = stage(&host.store, "1.0.0", &release_zip(port));
    let (tx, drain) = sink();

    let installed = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&release_id, pb::SafetyBasis::HumanAtSite, port),
        &tx,
    )
    .await
    .expect("install");
    drop(tx);

    assert_eq!(installed.package_name, PACKAGE);
    assert_eq!(installed.version, "1.0.0");
    assert_eq!(installed.previous_version, None);

    // 자리 배치 — 판별 폴더 + 포인터. 롤백이 복사가 아니라 포인터 되돌리기가
    // 되려면 이 모양이어야 한다.
    let site = host.install_root.join(PACKAGE);
    assert!(
        site.join("versions")
            .join("1.0.0")
            .join(runner_name())
            .exists()
    );
    let pointer: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(site.join("current.json")).expect("pointer"))
            .expect("json");
    assert_eq!(pointer["version"], "1.0.0");

    // 설치는 **재시작을 넘어야 한다** — 원장이 파일에 남는다.
    assert!(host.supervisor.registry().get(PACKAGE).is_some());

    // 진행 보고가 안전 → 검증 → 해제 → 기동 → 확인 → 완료 순으로 흐른다.
    let states = drain.await.expect("drain");
    assert_eq!(states.first(), Some(&pb::InstallState::InstallSafetyCheck));
    assert_eq!(states.last(), Some(&pb::InstallState::InstallCompleted));
    assert!(states.contains(&pb::InstallState::InstallHealthCheck));

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// **첫 설치는 사람만 승인한다.** 관제는 그 기계를 아직 모르므로 안전을 만들 수 없다
/// (KB #48 · TASK-065 §왜 첫 설치만 하나하나인가).
#[tokio::test]
async fn the_fleet_cannot_vouch_for_a_host_it_has_never_seen() {
    let host = host("first-install");
    let port = free_port().await;
    let release_id = stage(&host.store, "1.0.0", &release_zip(port));
    let (tx, drain) = sink();

    let err = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&release_id, pb::SafetyBasis::FleetPrepared, port),
        &tx,
    )
    .await
    .expect_err("the fleet cannot have prepared this");
    drop(tx);
    let _ = drain.await;

    assert!(matches!(err, InstallError::Held { .. }), "{err}");
    assert!(
        !host.install_root.exists(),
        "a held install must not have unpacked anything"
    );
}

/// 매니페스트가 없는 압축물은 **Probe 릴리즈가 아니다** (ADR-048 Amendment 1).
#[tokio::test]
async fn an_archive_without_the_manifest_is_not_a_release() {
    let host = host("no-manifest");
    let release_id = stage(
        &host.store,
        "1.0.0",
        &build_zip(None, &[("readme.txt", b"hello".to_vec())]),
    );
    let (tx, drain) = sink();

    let err = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&release_id, pb::SafetyBasis::HumanAtSite, 0),
        &tx,
    )
    .await
    .expect_err("no manifest");
    drop(tx);
    let _ = drain.await;

    assert!(
        err.to_string().contains(MANIFEST_FILE),
        "the reason must name the file a vendor has to add: {err}"
    );
}

/// 압축 항목은 설치 폴더를 **벗어나지 못한다.** 서명이 맞아도 이 검사는 필요하다 —
/// 서명은 *"우리가 만든 것"* 을 말할 뿐 *"안전한 내용"* 을 말하지 않는다.
#[tokio::test]
async fn an_entry_that_escapes_the_install_directory_stops_the_install() {
    let host = host("escape");
    let runner = runner_name();
    let artifact = build_zip(
        Some(&manifest_json(0, &runner)),
        &[
            (&runner, b"not really a binary".to_vec()),
            ("../escaped.txt", b"should never be written".to_vec()),
        ],
    );
    let release_id = stage(&host.store, "1.0.0", &artifact);
    let (tx, drain) = sink();

    let err = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&release_id, pb::SafetyBasis::HumanAtSite, 0),
        &tx,
    )
    .await
    .expect_err("path traversal");
    drop(tx);
    let _ = drain.await;

    assert!(
        matches!(err, InstallError::Manifest(_)),
        "expected a refusal from the path check, got {err}"
    );
    assert!(
        !host.install_root.join("escaped.txt").exists()
            && !host
                .install_root
                .parent()
                .unwrap()
                .join("escaped.txt")
                .exists(),
        "nothing may be written outside the install directory"
    );
}

/// **회복.** 두 번째 판이 뜨지 않으면 agent 가 스스로 옛 판으로 돌아가고,
/// 옛 판은 다시 답한다.
#[tokio::test]
async fn a_version_that_cannot_start_is_rolled_back_to_the_one_that_could() {
    let host = host("rollback");
    let port = free_port().await;
    let first = stage(&host.store, "1.0.0", &release_zip(port));
    let (tx, drain) = sink();
    install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&first, pb::SafetyBasis::HumanAtSite, port),
        &tx,
    )
    .await
    .expect("first install");
    drop(tx);
    let _ = drain.await;

    // 두 번째 판은 매니페스트가 **없는 실행파일**을 가리킨다 — 압축은 정상이고
    // 기동에서 실패한다. 설치 절차가 어디까지 갔다가 되돌아오는지를 본다.
    let broken = build_zip(
        Some(&manifest_json(port, "missing-binary")),
        &[("readme.txt", b"no executable here".to_vec())],
    );
    let second = stage(&host.store, "2.0.0", &broken);
    let (tx, drain) = sink();
    let err = install::run(
        &host.store,
        &trusted(),
        &host.supervisor,
        &host.install_root,
        &BTreeMap::new(),
        &command(&second, pb::SafetyBasis::HumanAtSite, port),
        &tx,
    )
    .await
    .expect_err("the second version cannot start");
    drop(tx);

    let states = drain.await.expect("drain");
    assert!(
        states.contains(&pb::InstallState::InstallRollingBack),
        "the operator has to see that it rolled back: {states:?} ({err})"
    );

    // 원장은 옛 판을 다시 든다 …
    let entry = host
        .supervisor
        .registry()
        .get(PACKAGE)
        .cloned()
        .expect("the previous entry is restored");
    assert_eq!(entry.version, "1.0.0");

    // … 그리고 포인터는 **처음부터 옮겨진 적이 없다**: 포인터 이동은 설치의
    // 마지막 동작이고, 우리는 거기까지 가지 못했다.
    let pointer: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(host.install_root.join(PACKAGE).join("current.json"))
            .expect("pointer"),
    )
    .expect("json");
    assert_eq!(pointer["version"], "1.0.0");

    // 옛 판이 실제로 다시 돌고 있다 — 되돌렸다는 말이 아니라 **답하는 것**이 증거다.
    let peer = probe_agent_server::peers::client::PeerClient::connect_lazy(
        PACKAGE,
        &format!("http://127.0.0.1:{port}"),
    )
    .expect("peer address");
    let mut answered = false;
    for _ in 0..150 {
        if peer.alive().await.is_some() {
            answered = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(answered, "the rolled-back version must be serving again");

    let _ = host.supervisor.stop(PACKAGE).await;
}

/// 사람이 시키는 되돌리기는 **직전 판**으로 간다.
#[tokio::test]
async fn a_requested_rollback_returns_to_the_previous_version() {
    let host = host("requested");
    let port = free_port().await;
    for version in ["1.0.0", "2.0.0"] {
        let release_id = stage(&host.store, version, &release_zip(port));
        let (tx, drain) = sink();
        install::run(
            &host.store,
            &trusted(),
            &host.supervisor,
            &host.install_root,
            &BTreeMap::new(),
            &command(&release_id, pb::SafetyBasis::HumanAtSite, port),
            &tx,
        )
        .await
        .unwrap_or_else(|e| panic!("install {version}: {e}"));
        drop(tx);
        let _ = drain.await;
    }
    assert_eq!(
        host.supervisor
            .registry()
            .get(PACKAGE)
            .expect("entry")
            .version,
        "2.0.0"
    );

    let (tx, drain) = sink();
    let restored =
        install::roll_back_to_previous(&host.supervisor, &host.install_root, PACKAGE, &tx)
            .await
            .expect("rollback");
    drop(tx);
    let _ = drain.await;

    assert_eq!(restored.version, "1.0.0");
    assert!(
        restored
            .working_dir
            .as_deref()
            .expect("working dir")
            .ends_with(Path::new("versions").join("1.0.0"))
    );
    // 포인터는 **한 걸음만** 기억한다 — 되돌린 판의 앞은 우리가 모른다.
    let pointer: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(host.install_root.join(PACKAGE).join("current.json"))
            .expect("pointer"),
    )
    .expect("json");
    assert_eq!(pointer["version"], "1.0.0");
    assert!(pointer["previous_version"].is_null());

    let _ = host.supervisor.stop(PACKAGE).await;
}

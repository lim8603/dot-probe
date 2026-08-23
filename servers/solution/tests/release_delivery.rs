//! 전송 국면 관통 — 서명된 릴리즈가 Solution 에서 agent 의 디스크까지 (TASK-064 ③-a).
//!
//! **진짜 둘을 세운다.** Solution 의 `ReleaseDeliveryService` 와 agent 의 `stage`
//! 를 함께 돌린다 — 한쪽을 손으로 흉내 내면 *"우리 인코더가 우리 디코더와 맞는다"*
//! 만 증명되고, 두 크레이트가 갈라지는 순간을 못 잡는다(①·② 가 세운 관용구).
//!
//! 그리고 **양성 대조가 이 스위트의 핵심이다.** 서명 검증은 통과하는 것만 봐서는
//! 아무것도 증명하지 못한다 — 남의 키로 서명한 것이 실제로 거절되는지, 거절된 뒤
//! 받다 만 조각이 남지 않는지를 함께 본다.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test release_delivery
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use ed25519_dalek::{Signer as _, SigningKey};
use probe_proto::agent as pb;
use probe_proto::agent::release_delivery_service_server::ReleaseDeliveryServiceServer;
use probe_solution_server::release_delivery::ReleaseDelivery;
use sha2::{Digest as _, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use probe_agent_server::stage::{self, StageError};
use probe_agent_server::store::ReleaseStore;
use probe_agent_server::trust::{TrustError, TrustedKeys};

mod common;
use common::{Fixture, fixture, name};

/// 이 스위트가 믿는 키. `ota.rs` 와 같은 씨앗을 쓸 이유가 없어 따로 둔다 —
/// 이 스위트는 **키가 다르면 거절된다**를 시험하므로 키를 두 개 다룬다.
const TRUSTED_SEED: [u8; 32] = [11_u8; 32];
const STRANGER_SEED: [u8; 32] = [12_u8; 32];

fn key(seed: [u8; 32]) -> SigningKey {
    SigningKey::from_bytes(&seed)
}

fn trusted_keys() -> TrustedKeys {
    TrustedKeys::parse(&hex::encode(key(TRUSTED_SEED).verifying_key())).expect("one trusted key")
}

/// 계열 → 릴리즈 → **OS 빌드** 하나를 원장과 디스크에 올린다. 서명자를 고를 수
/// 있어야 **남의 키로 서명된 릴리즈**를 만들 수 있다.
///
/// ⚠ 돌려주는 id 는 **아티팩트**의 것이다 — wire 의 `release_id` 가 가리키는 것이
/// 그것이다(0031 · TASK-160 §D2, 이름 정리는 후속).
async fn seed_release(pool: &PgPool, bytes: &[u8], signer: &SigningKey) -> (Uuid, String) {
    let package = name("rel");
    let hash = hex::encode(Sha256::digest(bytes));
    let dir = std::env::temp_dir().join("probe-release-delivery-test");
    std::fs::create_dir_all(&dir).expect("storage root");
    let path = dir.join(format!("{hash}.bin"));
    std::fs::write(&path, bytes).expect("write artifact");

    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(&package)
    .fetch_one(pool)
    .await
    .expect("seed package");

    let release_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '2.0.0') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(pool)
    .await
    .expect("seed release");

    let artifact_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts
            (release_id, os, package_hash, signature, file_size_bytes, storage_path)
         VALUES ($1, 'linux', $2, $3, $4, $5)
         RETURNING id",
    )
    .bind(release_id)
    .bind(&hash)
    .bind(hex::encode(signer.sign(bytes).to_bytes()))
    .bind(i64::try_from(bytes.len()).ok())
    .bind(path.to_string_lossy().as_ref())
    .fetch_one(pool)
    .await
    .expect("seed artifact");

    (artifact_id, package)
}

/// 진짜 배달 표면을 빈 포트에 띄운다. 평문인 이유 — 이 스위트가 보는 것은
/// **전송 국면의 판정**이고, TLS 는 `probe-tls` 가 자기 스위트에서 증명한다.
async fn spawn_delivery(pool: PgPool) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind delivery");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(ReleaseDeliveryServiceServer::new(ReleaseDelivery::new(
                pool,
            )))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    format!("http://{addr}")
}

fn store_for(tag: &str) -> (ReleaseStore, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("probe-agent-stage-{tag}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("agent data dir");
    (ReleaseStore::new(&dir), dir)
}

fn command(release_id: Uuid, package: &str) -> pb::StageCommand {
    pb::StageCommand {
        envelope: None,
        release_id: release_id.to_string(),
        download_url: String::new(),
        // 해시·서명은 **일부러 비운다** — 스트림이 실어 오는 것으로 판정되는지를
        // 보려는 것이고, 둘 다 채우는 경로는 `stage::reconcile` 의 단위 시험이 덮는다.
        package_hash: String::new(),
        signature: String::new(),
        package_name: package.to_owned(),
        version: String::new(),
    }
}

/// 진행 보고를 받아 두는 채널. 받는 쪽이 없으면 전송이 첫 보고에서 막힌다.
fn progress() -> (stage::ProgressSink, tokio::task::JoinHandle<Vec<u64>>) {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Result<pb::TransferProgress, tonic::Status>>(8);
    let drain = tokio::spawn(async move {
        let mut seen = Vec::new();
        while let Some(Ok(frame)) = rx.recv().await {
            seen.push(frame.received_bytes);
        }
        seen
    });
    (tx, drain)
}

#[tokio::test]
async fn a_signed_release_reaches_the_agent_disk_and_only_then_counts_as_staged() {
    let Some(Fixture { pool, .. }) = fixture().await else {
        return;
    };
    let bytes = b"probe release payload -- pretend this is a zip".repeat(4);
    let (release_id, package) = seed_release(&pool, &bytes, &key(TRUSTED_SEED)).await;
    let endpoint = spawn_delivery(pool.clone()).await;
    let (store, _dir) = store_for("ok");
    let (tx, drain) = progress();

    let meta = stage::run(
        &store,
        &trusted_keys(),
        endpoint,
        "agent-under-test".to_owned(),
        command(release_id, &package),
        None,
        &tx,
    )
    .await
    .expect("staging a signed release");
    drop(tx);

    assert_eq!(meta.package_name, package);
    assert_eq!(meta.version, "2.0.0", "the version comes from the ledger");
    assert_eq!(meta.size_bytes, bytes.len() as u64);

    // 받아 둔 것이 **바이트 단위로** 같은가. 해시가 맞다고 파일이 맞는 것은 아니다
    // — 옮기는 단계가 하나 더 있고, 거기서 틀리면 해시는 이미 지나갔다.
    let artifact = store
        .release_dir(&release_id.to_string())
        .expect("release dir")
        .join(probe_agent_server::store::ARTIFACT_FILE);
    assert_eq!(std::fs::read(artifact).expect("artifact"), bytes);

    // 원장이 *"받아는 놨다"* 를 말할 수 있어야 한다 — `staged_version` 이 여기서 나온다.
    assert_eq!(store.latest_for(&package).expect("staged").version, "2.0.0");

    let reported = drain.await.expect("drain");
    assert_eq!(
        reported.last().copied(),
        Some(bytes.len() as u64),
        "the last progress frame must say the whole thing arrived"
    );
}

/// **양성 대조.** 남의 키로 서명된 릴리즈는 거절되고, 받다 만 조각도 남지 않는다.
/// 이것이 없으면 위 시험은 *"파일이 옮겨진다"* 만 증명한다.
#[tokio::test]
async fn a_release_signed_by_a_stranger_is_refused_and_leaves_nothing_behind() {
    let Some(Fixture { pool, .. }) = fixture().await else {
        return;
    };
    let bytes = b"payload signed by someone we do not trust".to_vec();
    let (release_id, package) = seed_release(&pool, &bytes, &key(STRANGER_SEED)).await;
    let endpoint = spawn_delivery(pool.clone()).await;
    let (store, _dir) = store_for("stranger");
    let (tx, drain) = progress();

    let err = stage::run(
        &store,
        &trusted_keys(),
        endpoint,
        "agent-under-test".to_owned(),
        command(release_id, &package),
        None,
        &tx,
    )
    .await
    .expect_err("a stranger's signature must not stage");
    drop(tx);
    let _ = drain.await;

    assert!(
        matches!(err, StageError::Trust(TrustError::Untrusted)),
        "expected an untrusted signature, got {err}"
    );
    assert!(
        store
            .staged(&release_id.to_string())
            .expect("read")
            .is_none(),
        "a refused release must not look staged"
    );
    assert!(
        !store
            .staging_path(&release_id.to_string())
            .expect("path")
            .exists(),
        "the half-received file must be cleaned up"
    );
    assert!(store.latest_for(&package).is_none());
}

/// 명령과 스트림이 **다른 해시를 말하면 받지 않는다.** 어느 쪽이 맞는지 agent 는
/// 알 수 없고, 반반의 확률로 옳은 것을 설치하는 것은 안전 판정이 아니다.
#[tokio::test]
async fn the_command_and_the_stream_disagreeing_stops_the_transfer() {
    let Some(Fixture { pool, .. }) = fixture().await else {
        return;
    };
    let bytes = b"payload".to_vec();
    let (release_id, package) = seed_release(&pool, &bytes, &key(TRUSTED_SEED)).await;
    let endpoint = spawn_delivery(pool.clone()).await;
    let (store, _dir) = store_for("disagree");
    let (tx, drain) = progress();

    let mut command = command(release_id, &package);
    command.package_hash = hex::encode(Sha256::digest(b"a different artifact"));

    let err = stage::run(
        &store,
        &trusted_keys(),
        endpoint,
        "agent-under-test".to_owned(),
        command,
        None,
        &tx,
    )
    .await
    .expect_err("disagreement must stop the transfer");
    drop(tx);
    let _ = drain.await;

    assert!(matches!(err, StageError::Invalid(_)), "got {err}");
    assert!(
        store
            .staged(&release_id.to_string())
            .expect("read")
            .is_none()
    );
}

/// 자리가 모자라면 **받기 전에** 거절한다. 다 받고 나서 아는 것은 그 호스트의
/// 디스크를 한 번 더 채운 뒤에 아는 것이다.
#[tokio::test]
async fn a_host_without_room_refuses_before_it_starts() {
    let Some(Fixture { pool, .. }) = fixture().await else {
        return;
    };
    let bytes = b"a payload larger than the free space we claim".to_vec();
    let (release_id, package) = seed_release(&pool, &bytes, &key(TRUSTED_SEED)).await;
    let endpoint = spawn_delivery(pool.clone()).await;
    let (store, _dir) = store_for("full");
    let (tx, drain) = progress();

    let err = stage::run(
        &store,
        &trusted_keys(),
        endpoint,
        "agent-under-test".to_owned(),
        command(release_id, &package),
        Some(8),
        &tx,
    )
    .await
    .expect_err("no room");
    drop(tx);
    let _ = drain.await;

    assert!(matches!(err, StageError::NoSpace { .. }), "got {err}");
    assert!(
        !store
            .staging_path(&release_id.to_string())
            .expect("path")
            .exists(),
        "nothing should have been written"
    );
}

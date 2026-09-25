//! The transfer phase end to end: a signed release travels from the Solution to
//! the agent's disk.
//!
//! **Both real sides run.** The Solution's `ReleaseDeliveryService` and the
//! agent's `stage` run together: imitating one side by hand would only prove
//! *"our encoder matches our decoder"* and would miss the moment the two crates
//! drift.
//!
//! And **the positive control is the heart of this suite.** Watching a signature
//! check pass proves nothing on its own; it also checks that a release signed by
//! someone else's key is actually refused, and that no half-received piece is
//! left behind.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test release_delivery
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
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

/// The keys this suite trusts, separate from the `ota.rs` seed. This suite tests
/// that **a different key is refused**, so it handles two keys.
const TRUSTED_SEED: [u8; 32] = [11_u8; 32];
const STRANGER_SEED: [u8; 32] = [12_u8; 32];

fn key(seed: [u8; 32]) -> SigningKey {
    SigningKey::from_bytes(&seed)
}

fn trusted_keys() -> TrustedKeys {
    TrustedKeys::parse(&hex::encode(key(TRUSTED_SEED).verifying_key())).expect("one trusted key")
}

/// Puts one package, release and **OS build** on the ledger and on disk. The
/// signer is a parameter so that **a release signed by someone else's key** can
/// be made.
///
/// The returned id is the **artifact's**: the wire's `release_id` points at it.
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

/// Serves the real delivery surface on a free port. Plaintext because this
/// suite checks **the transfer phase's verdicts**; `probe-tls` proves TLS in its
/// own suite.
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
        // Hash and signature are **left empty on purpose**: the point is that the
        // verdict comes from what the stream carries. The path with both filled is
        // covered by the unit tests of `stage::reconcile`.
        package_hash: String::new(),
        signature: String::new(),
        package_name: package.to_owned(),
        version: String::new(),
    }
}

/// Collects progress reports. Without a receiver the transfer blocks on the first report.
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

    // Is what was received the same **byte for byte**? A matching hash does not
    // mean a matching file: there is one more step (the move), and an error there
    // comes after the hash has passed.
    let artifact = store
        .release_dir(&release_id.to_string())
        .expect("release dir")
        .join(probe_agent_server::store::ARTIFACT_FILE);
    assert_eq!(std::fs::read(artifact).expect("artifact"), bytes);

    // The ledger must be able to say *"received"*: `staged_version` comes from
    // here.
    assert_eq!(store.latest_for(&package).expect("staged").version, "2.0.0");

    let reported = drain.await.expect("drain");
    assert_eq!(
        reported.last().copied(),
        Some(bytes.len() as u64),
        "the last progress frame must say the whole thing arrived"
    );
}

/// **Positive control.** A release signed by someone else's key is refused, and
/// no half-received piece is left. Without this the test above only proves
/// *"the file gets moved"*.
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

/// When the command and the stream **name different hashes, nothing is
/// accepted.** The agent cannot know which is right, and installing the right
/// one half the time is not a safety verdict.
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

/// Out of room is refused **before receiving**. Finding out after receiving it
/// all means the host's disk has been filled once more.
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

/// Reads one delivery from `offset` straight off the real surface.
async fn download_from(
    endpoint: &str,
    release_id: Uuid,
    offset: u64,
) -> Result<Vec<pb::ReleaseChunk>, tonic::Status> {
    use probe_proto::agent::release_delivery_service_client::ReleaseDeliveryServiceClient;
    let mut client = ReleaseDeliveryServiceClient::connect(endpoint.to_owned())
        .await
        .expect("connect delivery");
    let mut stream = client
        .download_release(pb::DownloadReleaseRequest {
            envelope: None,
            release_id: release_id.to_string(),
            agent_id: "agent-under-test".to_owned(),
            offset,
        })
        .await?
        .into_inner();
    let mut chunks = Vec::new();
    while let Some(chunk) = stream.message().await? {
        chunks.push(chunk);
    }
    Ok(chunks)
}

/// A resumed delivery carries only the bytes after the offset, but its first
/// chunk still describes the whole release: the receiver hashes what it held
/// plus what arrives, and sizes the disk check against the whole.
#[tokio::test]
async fn a_delivery_resumes_from_the_offset_and_still_describes_the_whole_release() {
    let Some(Fixture { pool, .. }) = fixture().await else {
        return;
    };
    // Past one chunk, so the resume point sits inside the second.
    let bytes: Vec<u8> = (0..300_000_u32).map(|i| (i % 251) as u8).collect();
    let (release_id, _) = seed_release(&pool, &bytes, &key(TRUSTED_SEED)).await;
    let endpoint = spawn_delivery(pool.clone()).await;

    let offset = 270_000_usize;
    let chunks = download_from(&endpoint, release_id, offset as u64)
        .await
        .expect("resumed delivery");
    let first = chunks.first().expect("a first chunk");
    assert_eq!(first.total_bytes, bytes.len() as u64, "the whole size");
    assert_eq!(first.package_hash, hex::encode(Sha256::digest(&bytes)));
    assert!(!first.signature.is_empty());
    let received: Vec<u8> = chunks.into_iter().flat_map(|c| c.data).collect();
    assert!(
        received == bytes[offset..],
        "only the remainder: got {} bytes, expected {}",
        received.len(),
        bytes.len() - offset
    );

    // Exactly at the end is an empty remainder, not an error.
    let at_end = download_from(&endpoint, release_id, bytes.len() as u64)
        .await
        .expect("offset at the end");
    assert!(at_end.iter().all(|c| c.data.is_empty()));
    assert_eq!(at_end[0].total_bytes, bytes.len() as u64);

    let past = download_from(&endpoint, release_id, bytes.len() as u64 + 1)
        .await
        .expect_err("past the end");
    assert_eq!(past.code(), tonic::Code::OutOfRange);
}

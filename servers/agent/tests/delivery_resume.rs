//! The transfer phase over a link that drops: what was received is kept and the rest is
//! pulled from where it stopped.
//!
//! The delivery side is a script, not Solution: the point is the agent's reaction to a
//! stream that breaks at a known byte, which a real listener does not do on demand. The
//! offset contract itself is proven against Solution's real surface in its own suite.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ed25519_dalek::{Signer as _, SigningKey};
use probe_proto::agent as pb;
use probe_proto::agent::release_delivery_service_server::{
    ReleaseDeliveryService, ReleaseDeliveryServiceServer,
};
use tonic::{Request, Response, Status};
use uuid::Uuid;

use probe_agent_server::stage::{self, Retry, StageError};
use probe_agent_server::store::ReleaseStore;
use probe_agent_server::trust::{self, TrustedKeys};

const SEED: [u8; 32] = [44_u8; 32];
const CHUNK: usize = 16 * 1024;
const RELEASE_ID: &str = "rel-resume";

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&SEED)
}

fn artifact() -> Vec<u8> {
    (0..100_000_u32).map(|i| (i % 253) as u8).collect()
}

/// What the delivery side does on one call.
#[derive(Clone, Copy)]
enum Call {
    /// Sends this many chunks from the offset, then drops the stream.
    Break(usize),
    /// Refuses the call outright, as an unreachable Solution would.
    Refuse,
    /// Advertises one chunk as the whole release, sends this many chunks, then drops the
    /// stream.
    Overrun(usize),
}

/// Serves [`artifact`] from the requested offset, following a script of misbehaviour and
/// serving faithfully once the script runs out. Records every offset asked for.
#[derive(Clone, Default)]
struct Scripted {
    script: Arc<Mutex<VecDeque<Call>>>,
    offsets: Arc<Mutex<Vec<u64>>>,
    /// Wait before each chunk, so that transfers running side by side overlap.
    pace: Duration,
}

impl Scripted {
    fn new(script: &[Call]) -> Self {
        Self {
            script: Arc::new(Mutex::new(script.iter().copied().collect())),
            offsets: Arc::default(),
            pace: Duration::ZERO,
        }
    }

    fn paced(pace: Duration) -> Self {
        Self {
            pace,
            ..Self::new(&[])
        }
    }

    fn offsets(&self) -> Vec<u64> {
        self.offsets.lock().unwrap().clone()
    }
}

#[tonic::async_trait]
impl ReleaseDeliveryService for Scripted {
    type DownloadReleaseStream = std::pin::Pin<
        Box<dyn tokio_stream::Stream<Item = Result<pb::ReleaseChunk, Status>> + Send>,
    >;

    async fn download_release(
        &self,
        request: Request<pb::DownloadReleaseRequest>,
    ) -> Result<Response<Self::DownloadReleaseStream>, Status> {
        let offset = request.into_inner().offset;
        self.offsets.lock().unwrap().push(offset);
        let call = self.script.lock().unwrap().pop_front();
        if matches!(call, Some(Call::Refuse)) {
            return Err(Status::unavailable("solution is out of reach"));
        }

        let bytes = artifact();
        let rest = &bytes[usize::try_from(offset).unwrap()..];
        let mut data: Vec<Vec<u8>> = rest.chunks(CHUNK).map(<[u8]>::to_vec).collect();
        if data.is_empty() {
            data.push(Vec::new());
        }
        let mut frames: Vec<Result<pb::ReleaseChunk, Status>> = data
            .into_iter()
            .enumerate()
            .map(|(i, data)| {
                if i == 0 {
                    let total_bytes = if matches!(call, Some(Call::Overrun(_))) {
                        CHUNK as u64
                    } else {
                        bytes.len() as u64
                    };
                    pb::ReleaseChunk {
                        data,
                        total_bytes,
                        package_hash: trust::sha256_hex(&bytes),
                        signature: hex::encode(signing_key().sign(&bytes).to_bytes()),
                        package_name: "probe-resume-fixture".to_owned(),
                        version: "1.0.0".to_owned(),
                    }
                } else {
                    pb::ReleaseChunk {
                        data,
                        ..Default::default()
                    }
                }
            })
            .map(Ok)
            .collect();
        if let Some(Call::Break(sent) | Call::Overrun(sent)) = call {
            frames.truncate(sent);
            frames.push(Err(Status::unavailable("link dropped")));
        }
        let pace = self.pace;
        let stream =
            tokio_stream::StreamExt::then(tokio_stream::iter(frames), move |frame| async move {
                tokio::time::sleep(pace).await;
                frame
            });
        Ok(Response::new(Box::pin(stream)))
    }
}

async fn serve(delivery: Scripted) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(ReleaseDeliveryServiceServer::new(delivery))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    format!("http://{addr}")
}

fn store(tag: &str) -> (ReleaseStore, PathBuf) {
    let dir = std::env::temp_dir().join(format!("probe-agent-resume-{tag}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("data dir");
    (ReleaseStore::new(&dir), dir)
}

/// Retries quickly so the suite does not sit out real backoff.
fn retry(stalled_attempts: u32) -> Retry {
    Retry {
        stalled_attempts,
        first_backoff: Duration::from_millis(10),
    }
}

async fn stage_once(
    store: &ReleaseStore,
    endpoint: String,
    retry: &Retry,
) -> Result<probe_agent_server::store::StagedRelease, StageError> {
    let keys = TrustedKeys::parse(&hex::encode(signing_key().verifying_key())).expect("key");
    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let command = pb::StageCommand {
        envelope: None,
        release_id: RELEASE_ID.to_owned(),
        download_url: String::new(),
        package_hash: String::new(),
        signature: String::new(),
        package_name: String::new(),
        version: String::new(),
    };
    let result = stage::run_with(
        store,
        &keys,
        endpoint,
        "agent-under-test".to_owned(),
        command,
        None,
        &tx,
        retry,
    )
    .await;
    drop(tx);
    let _ = drain.await;
    result
}

fn staged_bytes(store: &ReleaseStore) -> Vec<u8> {
    let path = store
        .release_dir(RELEASE_ID)
        .expect("dir")
        .join(probe_agent_server::store::ARTIFACT_FILE);
    std::fs::read(path).expect("artifact")
}

/// A stream that drops mid-transfer is picked up from the last byte written, not from zero.
#[tokio::test]
async fn a_dropped_stream_resumes_from_the_last_byte_received() {
    let delivery = Scripted::new(&[Call::Break(1), Call::Break(2)]);
    let endpoint = serve(delivery.clone()).await;
    let (store, _dir) = store("drop");

    let staged = stage_once(&store, endpoint, &retry(3))
        .await
        .expect("staged across two drops");

    assert_eq!(delivery.offsets(), vec![0, CHUNK as u64, 3 * CHUNK as u64]);
    assert_eq!(staged.size_bytes, artifact().len() as u64);
    assert_eq!(staged_bytes(&store), artifact());
    assert!(
        store.partial(RELEASE_ID).is_none(),
        "nothing left in staging"
    );
}

/// When the link stays down, the piece is kept for the next command, which resumes it.
#[tokio::test]
async fn a_piece_the_link_gave_up_on_is_resumed_by_the_next_command() {
    let delivery = Scripted::new(&[Call::Break(1), Call::Refuse, Call::Refuse]);
    let endpoint = serve(delivery.clone()).await;
    let (store, _dir) = store("keep");

    let err = stage_once(&store, endpoint.clone(), &retry(2))
        .await
        .expect_err("the link stayed down");
    assert!(matches!(err, StageError::Transport(_)), "got {err}");
    let piece = store.partial(RELEASE_ID).expect("the piece is kept");
    assert_eq!(piece.bytes, CHUNK as u64);

    stage_once(&store, endpoint, &retry(2))
        .await
        .expect("the next command finishes it");
    assert_eq!(delivery.offsets().last().copied(), Some(CHUNK as u64));
    assert_eq!(staged_bytes(&store), artifact());
}

/// A piece held for another build of the release (a different hash) is not resumed.
#[tokio::test]
async fn a_piece_of_another_build_is_received_again_from_zero() {
    let delivery = Scripted::new(&[]);
    let endpoint = serve(delivery.clone()).await;
    let (store, _dir) = store("other");
    let path = store.begin(RELEASE_ID).expect("staging");
    std::fs::write(&path, &artifact()[..CHUNK]).expect("piece");
    store
        .hold(RELEASE_ID, &trust::sha256_hex(b"another build"))
        .expect("hold");

    stage_once(&store, endpoint, &retry(2))
        .await
        .expect("received again");

    assert_eq!(delivery.offsets(), vec![CHUNK as u64, 0]);
    assert_eq!(staged_bytes(&store), artifact());
}

/// A piece that claims the right build but holds wrong bytes fails the hash once resumed;
/// that costs one fresh transfer, never a wrong install.
#[tokio::test]
async fn a_corrupt_piece_fails_the_hash_and_is_received_again_once() {
    let delivery = Scripted::new(&[]);
    let endpoint = serve(delivery.clone()).await;
    let (store, _dir) = store("corrupt");
    let path = store.begin(RELEASE_ID).expect("staging");
    std::fs::write(&path, vec![0xFF_u8; CHUNK]).expect("piece");
    store
        .hold(RELEASE_ID, &trust::sha256_hex(&artifact()))
        .expect("hold");

    stage_once(&store, endpoint, &retry(2))
        .await
        .expect("received again");

    assert_eq!(delivery.offsets(), vec![CHUNK as u64, 0]);
    assert_eq!(staged_bytes(&store), artifact());
}

/// A stream carrying more than the size it advertised is refused at the first byte past it,
/// not written on and retried: a sender that overruns and drops each time would otherwise
/// fill the disk, since every attempt counts as progress.
#[tokio::test]
async fn bytes_past_the_advertised_size_are_refused_not_written() {
    let delivery = Scripted::new(&[Call::Overrun(3)]);
    let endpoint = serve(delivery.clone()).await;
    let (store, _dir) = store("overrun");

    let err = stage_once(&store, endpoint, &retry(3))
        .await
        .expect_err("more bytes than advertised");

    assert!(matches!(err, StageError::Oversized { .. }), "got {err}");
    assert_eq!(delivery.offsets(), vec![0], "an overrun is not retried");
    assert!(
        !store.staging_path(RELEASE_ID).expect("path").exists(),
        "the overrun piece is cleared"
    );
    assert!(store.partial(RELEASE_ID).is_none());
}

/// Two commands staging the same release at once share one staging slot; neither clears
/// or writes into the other's piece, and both end with the whole release.
#[tokio::test]
async fn the_same_release_staged_twice_at_once_both_succeed() {
    let delivery = Scripted::paced(Duration::from_millis(15));
    let endpoint = serve(delivery.clone()).await;
    let (store, _dir) = store("concurrent");

    let retry = retry(2);
    let (a, b) = tokio::join!(
        stage_once(&store, endpoint.clone(), &retry),
        stage_once(&store, endpoint, &retry),
    );

    let a = a.expect("the first command stages");
    let b = b.expect("the second command stages");
    assert_eq!(a.size_bytes, artifact().len() as u64);
    assert_eq!(b.size_bytes, artifact().len() as u64);
    assert_eq!(staged_bytes(&store), artifact());
    assert!(store.partial(RELEASE_ID).is_none());
}

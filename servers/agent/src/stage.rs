//! The transfer phase: receive and keep, nothing more. See ADR-048.
//!
//! It spends none of the robot's time. All it uses is bandwidth, so a failure here does not
//! stop the site and a success changes nothing. That is why it has no safety condition;
//! safety is required by the install phase.
//!
//! # Bytes are pulled
//!
//! Solution does not push; the agent pulls over `ReleaseDeliveryService`. Three reasons:
//!
//! | | Why |
//! |---|---|
//! | Authentication | The agent-to-Solution axis already runs over mTLS. Downloading from an HTTP URL would mean inventing a second authentication scheme |
//! | Pacing | The receiver decides when to receive. Pushing to 100 hosts at once leaves a host short of disk no way to refuse |
//! | Dependencies | No HTTP client is added |
//!
//! # The receiver judges
//!
//! The sender saying *this hash is right* is not evidence. The hash is computed while
//! receiving, and the signature is verified against keys we trust (ADR-047,
//! [`crate::trust`]).
//!
//! # A dropped link resumes
//!
//! A stream that breaks is asked for again from the last byte on disk, and a piece the link
//! gave up on is resumed by the next command (see [`crate::store`] for why that is safe).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use probe_proto::agent as pb;
use probe_proto::agent::release_delivery_service_client::ReleaseDeliveryServiceClient;

use crate::store::{ReleaseStore, StagedRelease, StoreError};
use crate::trust::{self, TrustError, TrustedKeys};

/// Why a transfer failed. The reason records which step it stopped at: failing to connect,
/// being cut off mid-transfer and a bad signature each call for different operator action.
#[derive(Debug, thiserror::Error)]
pub enum StageError {
    /// The command is empty.
    #[error("{0}")]
    Invalid(String),
    /// A path that is not supported yet was requested.
    #[error("{0}")]
    Unsupported(String),
    /// Could not connect to Solution, or the stream broke.
    #[error("release delivery: {0}")]
    Transport(String),
    /// Not enough room on this host.
    #[error("not enough disk space: need {needed} bytes, {free} free")]
    NoSpace {
        /// Size to receive.
        needed: u64,
        /// Free space.
        free: u64,
    },
    /// The stream carried more bytes than the size it advertised.
    #[error("the delivery stream ran past its advertised {advertised} bytes")]
    Oversized {
        /// Size the first chunk advertised.
        advertised: u64,
    },
    /// Could not write to disk.
    #[error("writing the staged release: {0}")]
    Io(String),
    /// Could not create the staging place.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Integrity or signature does not match.
    #[error(transparent)]
    Trust(#[from] TrustError),
}

/// Facts about this release that both paths agree on.
///
/// The command (`StageCommand`) and the first chunk each state a hash and a signature. Both
/// come from Solution, but nothing guarantees they read the ledger at the same moment: if the
/// release is replaced after the command was built, the two differ. Then nothing is
/// received: the agent cannot know which is right, and installing the right one with even
/// odds is not a safety decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseFacts {
    /// Which release.
    pub release_id: String,
    /// Which managed program this is a new version of.
    pub package_name: String,
    /// Version.
    pub version: String,
    /// SHA-256 (hex).
    pub package_hash: String,
    /// Ed25519 signature (hex).
    pub signature: String,
    /// Total size. 0 = the sender did not say.
    pub total_bytes: u64,
}

/// Reconciles the command with the first chunk.
///
/// # Errors
///
/// [`StageError::Invalid`] when hash or signature differ, or when both sides left them empty.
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
        // Name and version come from the stream even when they differ: the sender that read the
        // ledger is more recent, and neither is used for the integrity decision (they only decide
        // what the release belongs to).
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

/// Where progress reports flow.
pub type ProgressSink = tokio::sync::mpsc::Sender<Result<pb::TransferProgress, tonic::Status>>;

/// How many bytes between progress reports. Too dense and reporting gets in the way of the
/// transfer; too sparse and a large release looks stuck on screen.
const PROGRESS_EVERY_BYTES: u64 = 4 * 1024 * 1024;

/// How a transfer rides out a link that drops.
#[derive(Debug, Clone)]
pub struct Retry {
    /// Attempts in a row that may fail without receiving a byte before the transfer gives up.
    /// An attempt that received something resets the count: a slow link that keeps moving
    /// keeps going.
    pub stalled_attempts: u32,
    /// Wait before a retry; doubles with each stalled attempt, up to [`MAX_BACKOFF`].
    pub first_backoff: Duration,
}

impl Default for Retry {
    fn default() -> Self {
        Self {
            stalled_attempts: 5,
            first_backoff: Duration::from_secs(1),
        }
    }
}

/// Longest wait between two attempts.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);

impl Retry {
    fn backoff(&self, stalled: u32) -> Duration {
        self.first_backoff
            .saturating_mul(1_u32 << stalled.min(5))
            .min(MAX_BACKOFF)
    }
}

/// Receives, verifies and keeps one release, with the default [`Retry`].
///
/// Returns the metadata of what was staged. Progress is streamed and the result returned,
/// because the caller needs a place to update the ledger (`staged_version`).
///
/// # Errors
///
/// Any [`StageError`]. When the link gave up ([`StageError::Transport`]) the piece received
/// so far is kept for the next command to resume; on any other failure it is cleared.
pub async fn run(
    store: &ReleaseStore,
    keys: &TrustedKeys,
    endpoint: String,
    agent_id: String,
    command: pb::StageCommand,
    free_bytes: Option<u64>,
    progress: &ProgressSink,
) -> Result<StagedRelease, StageError> {
    run_with(
        store,
        keys,
        endpoint,
        agent_id,
        command,
        free_bytes,
        progress,
        &Retry::default(),
    )
    .await
}

/// [`run`] with an explicit [`Retry`].
///
/// # Errors
///
/// As [`run`].
#[allow(clippy::too_many_arguments)]
pub async fn run_with(
    store: &ReleaseStore,
    keys: &TrustedKeys,
    endpoint: String,
    agent_id: String,
    command: pb::StageCommand,
    free_bytes: Option<u64>,
    progress: &ProgressSink,
    retry: &Retry,
) -> Result<StagedRelease, StageError> {
    let release_id = command.release_id.trim().to_owned();
    if release_id.is_empty() {
        return Err(StageError::Invalid("release_id is required".to_owned()));
    }
    if !command.download_url.trim().is_empty() {
        // The contract has the field but no path behind it. Ignoring it silently would make the
        // operator believe the bytes came from that URL; the field is a placeholder for external
        // mirrors.
        return Err(StageError::Unsupported(format!(
            "download_url `{}` is not implemented — the agent pulls bytes over \
             ReleaseDeliveryService",
            command.download_url.trim()
        )));
    }

    // Another command for the same release shares the staging slot: it waits its turn rather
    // than clearing or writing into this one's piece.
    let _slot = StagingSlot::claim(store.staging_path(&release_id)?).await;

    let link = Link {
        store,
        endpoint: &endpoint,
        agent_id: &agent_id,
        command: &command,
        free_bytes,
        progress,
        release_id: &release_id,
    };
    match stage_inner(&link, keys, retry).await {
        Ok(meta) => Ok(meta),
        Err(e) => {
            // A piece the link gave up on is worth resuming; after any other failure the
            // bytes, the release or this host is at fault, and the piece is worth nothing.
            if !matches!(e, StageError::Transport(_)) {
                store.discard(&release_id);
            }
            Err(e)
        }
    }
}

/// Staging slots held by a transfer in this process, keyed by the piece's path.
type Slots = HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>;

static SLOTS: LazyLock<Mutex<Slots>> = LazyLock::new(Mutex::default);

/// Exclusive use of one staging slot for one transfer, from the first byte to the commit or
/// the cleanup.
struct StagingSlot {
    path: PathBuf,
    guard: Option<tokio::sync::OwnedMutexGuard<()>>,
}

impl StagingSlot {
    async fn claim(path: PathBuf) -> Self {
        let lock = Arc::clone(
            SLOTS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(path.clone())
                .or_default(),
        );
        Self {
            path,
            guard: Some(lock.lock_owned().await),
        }
    }
}

impl Drop for StagingSlot {
    fn drop(&mut self) {
        let mut slots = SLOTS.lock().unwrap_or_else(PoisonError::into_inner);
        self.guard.take();
        // Nobody else holds or waits for the slot: forget it.
        if slots
            .get(&self.path)
            .is_some_and(|lock| Arc::strong_count(lock) == 1)
        {
            slots.remove(&self.path);
        }
    }
}

/// What every attempt of one transfer shares.
struct Link<'a> {
    store: &'a ReleaseStore,
    endpoint: &'a str,
    agent_id: &'a str,
    command: &'a pb::StageCommand,
    free_bytes: Option<u64>,
    progress: &'a ProgressSink,
    release_id: &'a str,
}

/// A whole release on disk in staging, hashed but not yet verified.
struct Received {
    facts: ReleaseFacts,
    path: PathBuf,
    digest: String,
    bytes: u64,
    /// Whether some of it was held from before this attempt.
    resumed: bool,
}

/// How one attempt ended.
enum Pulled {
    Done(Received),
    /// The link dropped; `moved` when this attempt received something first.
    Broke {
        error: StageError,
        moved: bool,
    },
    /// The held piece belongs to another build and was cleared; go again from zero.
    Restart,
    Failed(StageError),
}

async fn stage_inner(
    link: &Link<'_>,
    keys: &TrustedKeys,
    retry: &Retry,
) -> Result<StagedRelease, StageError> {
    let mut restarted = false;
    let received = loop {
        let received = receive(link, retry).await?;
        match trust::expect_hash(&received.facts.package_hash, &received.digest) {
            Ok(()) => break received,
            // A resumed piece that fails the hash may be at fault rather than the release:
            // receive it once more from zero before blaming the release.
            Err(e) if received.resumed && !restarted => {
                tracing::warn!(release_id = %link.release_id, error = %e, "agent: a resumed piece failed the hash — receiving again from zero");
                link.store.begin(link.release_id)?;
                restarted = true;
            }
            Err(e) => return Err(e.into()),
        }
    };
    let Received {
        facts, path, bytes, ..
    } = received;

    // Signature verification holds all bytes: Ed25519 has no partial verification (see
    // `trust::Hasher`). The bound is Solution's upload limit (256 MiB).
    let whole = tokio::fs::read(&path)
        .await
        .map_err(|e| StageError::Io(format!("{}: {e}", path.display())))?;
    keys.verify(&whole, &facts.signature)?;
    drop(whole);

    let meta = StagedRelease {
        release_id: facts.release_id.clone(),
        package_name: facts.package_name.clone(),
        version: facts.version.clone(),
        package_hash: facts.package_hash.clone(),
        signature: facts.signature.clone(),
        size_bytes: bytes,
        staged_at: chrono::Utc::now().to_rfc3339(),
        staged_seq: 0,
    };
    let artifact: PathBuf = link.store.commit(&meta)?;
    tracing::info!(
        release_id = %meta.release_id,
        package = %meta.package_name,
        version = %meta.version,
        bytes,
        path = %artifact.display(),
        "agent: release staged (verified, not installed)"
    );
    report(link.progress, bytes, bytes, String::new()).await;
    Ok(meta)
}

/// Pulls until the whole release is in staging, resuming across dropped streams.
async fn receive(link: &Link<'_>, retry: &Retry) -> Result<Received, StageError> {
    let mut stalled = 0_u32;
    loop {
        match pull(link).await {
            Pulled::Done(received) => return Ok(received),
            Pulled::Restart => {}
            Pulled::Failed(e) => return Err(e),
            Pulled::Broke { error, moved } => {
                stalled = if moved { 0 } else { stalled + 1 };
                if stalled >= retry.stalled_attempts.max(1) {
                    return Err(error);
                }
                let wait = retry.backoff(stalled);
                tracing::warn!(release_id = %link.release_id, error = %error, ?wait, "agent: the release transfer broke off — resuming");
                tokio::time::sleep(wait).await;
            }
        }
    }
}

/// One attempt: asks for the release from the end of the held piece.
async fn pull(link: &Link<'_>) -> Pulled {
    let held = link.store.partial(link.release_id);
    let offset = held.as_ref().map_or(0, |piece| piece.bytes);
    let broke = |error: String| Pulled::Broke {
        error: StageError::Transport(error),
        moved: false,
    };

    let endpoint = match crate::solution_link::endpoint(link.endpoint) {
        Ok(endpoint) => endpoint,
        Err(e) => return Pulled::Failed(StageError::Transport(e)),
    };
    let channel = match endpoint.connect().await {
        Ok(channel) => channel,
        Err(e) => return broke(error_chain(&e)),
    };
    let mut client = ReleaseDeliveryServiceClient::new(channel);
    let mut stream = match client
        .download_release(pb::DownloadReleaseRequest {
            envelope: None,
            release_id: link.release_id.to_owned(),
            agent_id: link.agent_id.to_owned(),
            offset,
        })
        .await
    {
        Ok(response) => response.into_inner(),
        // Longer than the release: the piece is of another build.
        Err(status) if status.code() == tonic::Code::OutOfRange && offset > 0 => {
            return restart(link);
        }
        Err(status) => return broke(status.message().to_owned()),
    };

    let first = match stream.message().await {
        Ok(Some(first)) => first,
        Ok(None) => return broke("the delivery stream was empty".to_owned()),
        Err(status) => return broke(status.message().to_owned()),
    };
    let facts = match reconcile(link.command, &first) {
        Ok(facts) => facts,
        Err(e) => return Pulled::Failed(e),
    };
    if held
        .as_ref()
        .is_some_and(|piece| !piece.package_hash.eq_ignore_ascii_case(&facts.package_hash))
    {
        return restart(link);
    }

    // Refuse before starting, not after receiving everything. That is why this field rides on
    // the first chunk; otherwise a full disk would show only after minutes of writing.
    let needed = facts.total_bytes.saturating_sub(offset);
    if let (Some(free), true) = (link.free_bytes, facts.total_bytes > 0)
        && needed > free
    {
        return Pulled::Failed(StageError::NoSpace { needed, free });
    }

    match receive_rest(link, facts, first, &mut stream, offset).await {
        Ok(pulled) => pulled,
        Err(e) => Pulled::Failed(e),
    }
}

fn restart(link: &Link<'_>) -> Pulled {
    match link.store.begin(link.release_id) {
        Ok(_) => Pulled::Restart,
        Err(e) => Pulled::Failed(e.into()),
    }
}

/// Writes the stream after the held piece. `Err` is a local failure; a dropped stream is
/// [`Pulled::Broke`] with the piece flushed so the next attempt resumes from its end.
async fn receive_rest(
    link: &Link<'_>,
    facts: ReleaseFacts,
    first: pb::ReleaseChunk,
    stream: &mut tonic::Streaming<pb::ReleaseChunk>,
    offset: u64,
) -> Result<Pulled, StageError> {
    let io = |path: &std::path::Path, e: std::io::Error| {
        StageError::Io(format!("{}: {e}", path.display()))
    };
    let mut hasher = trust::Hasher::new();
    let path = if offset == 0 {
        link.store.begin(link.release_id)?
    } else {
        link.store.staging_path(link.release_id)?
    };
    link.store.hold(link.release_id, &facts.package_hash)?;
    if offset > 0 {
        // The hash covers the held bytes too, which is what makes resuming safe.
        let mut held = tokio::fs::File::open(&path)
            .await
            .map_err(|e| io(&path, e))?;
        let mut buffer = vec![0_u8; 64 * 1024];
        loop {
            let read = held.read(&mut buffer).await.map_err(|e| io(&path, e))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
    }
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
        .map_err(|e| io(&path, e))?;

    let mut next_report = hasher.received() + PROGRESS_EVERY_BYTES;
    let mut chunk = Some(first);
    while let Some(current) = chunk.take() {
        // The free-space check above trusted the advertised size, so nothing past it is
        // written. A failure rather than a dropped link: the piece is cleared, not resumed.
        if facts.total_bytes > 0
            && hasher.received() + current.data.len() as u64 > facts.total_bytes
        {
            return Err(StageError::Oversized {
                advertised: facts.total_bytes,
            });
        }
        if !current.data.is_empty() {
            file.write_all(&current.data)
                .await
                .map_err(|e| io(&path, e))?;
            hasher.update(&current.data);
        }
        if hasher.received() >= next_report {
            report(
                link.progress,
                hasher.received(),
                facts.total_bytes,
                String::new(),
            )
            .await;
            next_report = hasher.received() + PROGRESS_EVERY_BYTES;
        }
        chunk = match stream.message().await {
            Ok(next) => next,
            Err(status) => {
                file.flush().await.map_err(|e| io(&path, e))?;
                return Ok(Pulled::Broke {
                    error: StageError::Transport(status.message().to_owned()),
                    moved: hasher.received() > offset,
                });
            }
        };
    }
    file.flush().await.map_err(|e| io(&path, e))?;
    drop(file);

    Ok(Pulled::Done(Received {
        facts,
        path,
        bytes: hasher.received(),
        digest: hasher.finish(),
        resumed: offset > 0,
    }))
}

/// tonic's transport error displays only "transport error"; the cause (refused, handshake,
/// unknown CA) is in its sources.
fn error_chain(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        // An I/O error wrapping a TLS error displays the same text twice.
        let cause_text = cause.to_string();
        if !message.ends_with(&cause_text) {
            message.push_str(": ");
            message.push_str(&cause_text);
        }
        source = cause.source();
    }
    message
}

async fn report(progress: &ProgressSink, received: u64, total: u64, error_message: String) {
    // If the watcher is gone, so be it; that is no reason to stop the transfer. Staging is
    // delegated work whether or not the caller keeps watching (ADR-048).
    let _ = progress
        .send(Ok(pb::TransferProgress {
            envelope: None,
            received_bytes: received,
            total_bytes: total,
            error_message,
        }))
        .await;
}

/// Sends a failure as the last frame of the stream.
///
/// Not ended with a `Status`, which would lose the progress so far. The operator needs to
/// know *at how many bytes and why it stopped*, and this is the last place to say it.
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
        // Name and version from the stream win: the side that read the ledger is more recent.
        assert_eq!(facts.version, "1.0.1");
    }

    #[test]
    fn one_side_being_silent_is_fine() {
        let facts = reconcile(&command("", ""), &chunk("aa", "bb")).expect("stream only");
        assert_eq!(facts.package_hash, "aa");
        let facts = reconcile(&command("aa", "bb"), &chunk("", "")).expect("command only");
        assert_eq!(facts.signature, "bb");
    }

    /// When the two differ, neither is picked. Installing the right one with even odds is not
    /// a safety decision.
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

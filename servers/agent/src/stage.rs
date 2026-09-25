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

use std::path::PathBuf;

use tokio::io::AsyncWriteExt as _;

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

/// Receives, verifies and keeps one release.
///
/// Returns the metadata of what was staged. Progress is streamed and the result returned,
/// because the caller needs a place to update the ledger (`staged_version`).
///
/// # Errors
///
/// Any [`StageError`]. On failure the partially received piece is cleared.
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
        // The contract has the field but no path behind it. Ignoring it silently would make the
        // operator believe the bytes came from that URL; the field is a placeholder for external
        // mirrors.
        return Err(StageError::Unsupported(format!(
            "download_url `{}` is not implemented — the agent pulls bytes over \
             ReleaseDeliveryService",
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
    let channel = crate::solution_link::endpoint(&endpoint)
        .map_err(StageError::Transport)?
        .connect()
        .await
        .map_err(|e| StageError::Transport(error_chain(&e)))?;
    let mut client = ReleaseDeliveryServiceClient::new(channel);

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

    // Refuse before starting, not after receiving everything. That is why this field rides on
    // the first chunk; otherwise a full disk would show only after minutes of writing.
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

    // Signature verification holds all bytes: Ed25519 has no partial verification (see
    // `trust::Hasher`). The bound is Solution's upload limit (256 MiB).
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

//! `ReleaseDeliveryService` — the surface agents **pull** release bytes from
//! (ADR-048 §Decision 1).
//!
//! # Why pull rather than push
//!
//! - **Authentication.** The agent → Solution axis already runs over mTLS. Handing
//!   out an HTTP download URL would mean inventing **a second authentication
//!   scheme** to guard it (short-lived tokens or signed queries), which goes
//!   against *"no new trust system"* (ADR-047 §4).
//! - **Pacing.** **The receiver decides when to receive.** Pushing to 100 hosts at
//!   once leaves a host short on disk no way to refuse.
//! - **Resuming.** A request names the byte to start from, so a link that drops
//!   mid-release costs only what had not arrived yet.
//!
//! # Integrity is not judged here
//!
//! The hash and signature **ride on the first chunk**, but the receiver checks
//! them. The sender saying *"it is fine"* is no evidence — the agent verifies
//! **with the key it trusts** before installing (ADR-047).
//!
//! ⚠ **Authorization is carried by mTLS.** This surface stands on **the same
//! port** as `AgentReportingService` and requires the same client CA. Left open
//! without certificates, anyone who trusts our CA could download whole releases;
//! the warning for that is logged once at startup.

use std::path::PathBuf;

use probe_proto::agent as pb;
use probe_proto::agent::release_delivery_service_server::ReleaseDeliveryService;
use sqlx::PgPool;
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
use tonic::{Request, Response, Status};
use uuid::Uuid;

/// Bytes streamed per chunk. Kept well under gRPC's default message limit
/// (4 MiB) — sitting right at the limit would bounce the last chunk over a few
/// header bytes.
const CHUNK_BYTES: usize = 256 * 1024;

/// Streams releases to agents.
pub struct ReleaseDelivery {
    pool: PgPool,
}

impl ReleaseDelivery {
    /// Opens the surface over the pool that reads the ledger.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// One build the ledger knows.
///
/// ⚠ **The wire's `release_id` names an artifact** (one OS build), not a
/// release. To the agent the value has always identified *"one bundle to fetch
/// and install"*; that bundle is simply per OS, so the same version on a
/// different OS is a different id. Renaming the field would move the proto, the
/// agent and its `managed.json` ledger together.
struct ReleaseRow {
    name: String,
    version: String,
    package_hash: String,
    signature: String,
    storage_path: String,
}

#[tonic::async_trait]
impl ReleaseDeliveryService for ReleaseDelivery {
    type DownloadReleaseStream = std::pin::Pin<
        Box<dyn futures_util::Stream<Item = Result<pb::ReleaseChunk, Status>> + Send>,
    >;

    async fn download_release(
        &self,
        request: Request<pb::DownloadReleaseRequest>,
    ) -> Result<Response<Self::DownloadReleaseStream>, Status> {
        let req = request.into_inner();
        let release_id = Uuid::parse_str(req.release_id.trim())
            .map_err(|_| Status::invalid_argument(format!("release_id `{}`", req.release_id)))?;

        let row = sqlx::query_as::<_, (String, String, String, String, String)>(
            "SELECT p.name, r.version, a.package_hash, a.signature, a.storage_path
             FROM sw_release_artifacts a
             JOIN sw_releases r ON r.id = a.release_id
             JOIN sw_packages  p ON p.id = r.package_id
             WHERE a.id = $1",
        )
        .bind(release_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| Status::internal(format!("reading the release: {e}")))?
        .map(
            |(name, version, package_hash, signature, storage_path)| ReleaseRow {
                name,
                version,
                package_hash,
                signature,
                storage_path,
            },
        )
        .ok_or_else(|| Status::not_found(format!("no release {release_id}")))?;

        let path = PathBuf::from(&row.storage_path);
        let mut file = tokio::fs::File::open(&path).await.map_err(|e| {
            // The ledger has the row but the file is missing. **Not folded into
            // `not_found`** — the receiver acts differently on *"no such release"* and
            // *"it exists but we lost it"* (the latter needs a re-upload).
            Status::internal(format!("release {release_id} has no stored file: {e}"))
        })?;
        let total_bytes = file
            .metadata()
            .await
            .map(|m| m.len())
            .map_err(|e| Status::internal(format!("sizing the release: {e}")))?;
        let offset = req.offset;
        if offset > total_bytes {
            return Err(Status::out_of_range(format!(
                "offset {offset} is past the end of release {release_id} ({total_bytes} bytes)"
            )));
        }
        if offset > 0 {
            file.seek(std::io::SeekFrom::Start(offset))
                .await
                .map_err(|e| Status::internal(format!("seeking the release: {e}")))?;
        }

        tracing::info!(
            %release_id,
            agent_id = %req.agent_id,
            package = %row.name,
            version = %row.version,
            total_bytes,
            offset,
            "release delivery: streaming"
        );

        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tokio::spawn(stream_file(file, row, total_bytes, offset, tx));

        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
    }
}

/// Streams `file` from `offset`, where it is positioned, up to `total_bytes`.
///
/// Metadata rides **on the first chunk only**: on every chunk it would be constant
/// overhead, and the receiver reads only the first. Its size is the whole release's even
/// when resuming, because the receiver's disk check and progress are about the whole.
/// Nothing past that size is sent, even if the file grew after it was measured.
async fn stream_file(
    file: tokio::fs::File,
    row: ReleaseRow,
    total_bytes: u64,
    offset: u64,
    tx: tokio::sync::mpsc::Sender<Result<pb::ReleaseChunk, Status>>,
) {
    let mut file = file.take(total_bytes.saturating_sub(offset));
    let mut buffer = vec![0_u8; CHUNK_BYTES];
    let mut head = Some(pb::ReleaseChunk {
        data: Vec::new(),
        total_bytes,
        package_hash: row.package_hash,
        signature: row.signature,
        package_name: row.name,
        version: row.version,
    });
    loop {
        let read = match file.read(&mut buffer).await {
            Ok(read) => read,
            Err(e) => {
                let _ = tx
                    .send(Err(Status::internal(format!("reading the release: {e}"))))
                    .await;
                return;
            }
        };
        if read == 0 && head.is_none() {
            return;
        }
        let chunk = pb::ReleaseChunk {
            data: buffer[..read].to_vec(),
            ..head.take().unwrap_or_default()
        };
        // A receiver that hung up calls again with the offset it reached.
        if tx.send(Ok(chunk)).await.is_err() || read == 0 {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> ReleaseRow {
        ReleaseRow {
            name: "probe-robot".to_owned(),
            version: "1.0.0".to_owned(),
            package_hash: "aa".to_owned(),
            signature: "bb".to_owned(),
            storage_path: String::new(),
        }
    }

    /// A file that grew after it was measured is streamed only up to the measured size.
    #[tokio::test]
    async fn nothing_past_the_advertised_size_is_sent() {
        let path = std::env::temp_dir().join(format!("probe-delivery-grown-{}", Uuid::new_v4()));
        std::fs::write(&path, [7_u8; 10]).expect("file");
        let file = tokio::fs::File::open(&path).await.expect("open");

        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        stream_file(file, row(), 6, 0, tx).await;
        let mut sent = Vec::new();
        while let Some(chunk) = rx.recv().await {
            sent.extend(chunk.expect("chunk").data);
        }
        let _ = std::fs::remove_file(&path);

        assert_eq!(sent, vec![7_u8; 6]);
    }
}

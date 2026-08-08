//! `ReleaseDeliveryService` — agent 가 릴리즈 바이트를 **당겨 가는** 표면
//! (TASK-064 ③-a, ADR-048 §Decision 1).
//!
//! # 왜 밀지 않고 당기게 하는가
//!
//! | | 왜 |
//! |---|---|
//! | 인증 | agent → Solution 축은 ②-b 에서 **이미 mTLS 로 섰다**. HTTP 다운로드 URL 을 주면 그 URL 을 지킬 **두 번째 인증 체계**(단명 토큰이든 서명된 쿼리든)를 발명하게 되고, 그것은 *"새 신뢰 체계를 만들지 않는다"*(ADR-047 §4)와 어긋난다 |
//! | 페이싱 | **받는 쪽이 언제 받을지 정한다.** 100대에 동시에 밀면 디스크가 모자란 호스트는 거절할 방법이 없다 |
//!
//! # 무결성은 여기서 판정하지 않는다
//!
//! 해시와 서명을 **첫 청크에 실어 보내되**, 맞는지는 받는 쪽이 본다. 보내는 쪽이
//! *"맞다"* 고 말해 주는 것은 증거가 아니다 — agent 는 **자기가 믿는 키로** 검증해서
//! 설치한다 (ADR-047).
//!
//! ⚠ **인가는 mTLS 가 든다.** 이 표면은 `AgentReportingService` 와 **같은 포트**에
//! 서고 같은 클라이언트 CA 를 요구한다. 인증서 없이 열려 있으면 우리 CA 를 믿는
//! 아무나 릴리즈를 통째로 받아 갈 수 있고, 그 경고는 기동 때 한 번 나간다.

use std::path::PathBuf;

use probe_proto::agent as pb;
use probe_proto::agent::release_delivery_service_server::ReleaseDeliveryService;
use sqlx::PgPool;
use tokio::io::AsyncReadExt as _;
use tonic::{Request, Response, Status};
use uuid::Uuid;

/// 한 번에 흘리는 크기. gRPC 기본 메시지 상한(4 MiB)보다 넉넉히 작게 둔다 —
/// 상한에 붙여 두면 헤더 몇 바이트 때문에 마지막 청크가 튕기는 일이 생긴다.
const CHUNK_BYTES: usize = 256 * 1024;

/// 릴리즈를 흘려 주는 쪽.
pub struct ReleaseDelivery {
    pool: PgPool,
}

impl ReleaseDelivery {
    /// 원장을 읽을 풀로 표면을 연다.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// 원장이 아는 릴리즈 하나.
///
/// ⚠ 테이블 이름은 `sw_packages` 지만 **행 하나가 곧 릴리즈**다(`(name, version)`).
/// ADR-046 이 3층을 세우며 확인한 대로 *"이름만 패키지고 내용은 릴리즈"* 이고,
/// 계열 실체화는 트리거 대기다.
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
            "SELECT name, version, package_hash, signature, storage_path
             FROM sw_packages WHERE id = $1",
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
            // 원장에 행은 있는데 파일이 없다. **`not_found` 로 접지 않는다** —
            // 받는 쪽은 *"그런 릴리즈는 없다"* 와 *"있는데 우리가 잃어버렸다"* 에
            // 대해 할 일이 다르다(후자는 재업로드다).
            Status::internal(format!("release {release_id} has no stored file: {e}"))
        })?;
        let total_bytes = file
            .metadata()
            .await
            .map(|m| m.len())
            .map_err(|e| Status::internal(format!("sizing the release: {e}")))?;

        tracing::info!(
            %release_id,
            agent_id = %req.agent_id,
            package = %row.name,
            version = %row.version,
            total_bytes,
            "release delivery: streaming"
        );

        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tokio::spawn(async move {
            let mut buffer = vec![0_u8; CHUNK_BYTES];
            // 메타는 **첫 청크에만** 실린다. 매 청크에 실으면 상시 대역이 되고,
            // 받는 쪽은 첫 것만 읽는다.
            let mut first = true;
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
                if read == 0 && !first {
                    return;
                }
                let chunk = pb::ReleaseChunk {
                    data: buffer[..read].to_vec(),
                    total_bytes: if first { total_bytes } else { 0 },
                    package_hash: if first {
                        row.package_hash.clone()
                    } else {
                        String::new()
                    },
                    signature: if first {
                        row.signature.clone()
                    } else {
                        String::new()
                    },
                    package_name: if first {
                        row.name.clone()
                    } else {
                        String::new()
                    },
                    version: if first {
                        row.version.clone()
                    } else {
                        String::new()
                    },
                };
                first = false;
                if tx.send(Ok(chunk)).await.is_err() {
                    // 받는 쪽이 끊었다. 이쪽에서 할 일은 없다 — 다시 부르면
                    // 처음부터 흘린다(이어받기를 안 하는 이유는 agent 쪽 `store`
                    // 모듈 문서에 있다).
                    return;
                }
                if read == 0 {
                    return;
                }
            }
        });

        Ok(Response::new(Box::pin(
            tokio_stream::wrappers::ReceiverStream::new(rx),
        )))
    }
}

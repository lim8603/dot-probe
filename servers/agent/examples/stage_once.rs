//! 도는 agent 에게 `Stage` 를 한 번 시킨다 — **손으로 확인하는 용도** (TASK-064 ③-a).
//!
//! 실제 운영에서 이 호출을 하는 것은 Solution 이다(사람이 화면에서 누른다 —
//! ADR-046 §Decision 3). 그 화면은 TASK-160 이고, 그때까지 이 표면을 **실기동으로**
//! 확인할 방법이 필요했다. 시험이 만든 세계에는 없는 조합이 실기동에서 나온다는
//! 것을 #143 이 이미 한 번 배웠다.
//!
//! `[[bin]]` 이 아니라 **example** 인 이유 — 출하 바이너리 목록에 섞이지 않는다.
//! #113 이 물린 자리가 정확히 *"시험용과 출하용이 같은 이름을 두고 싸운"* 것이었다.
//!
//! ```bash
//! cargo run -p probe-agent-server --features serve,insecure-plaintext \
//!     --example stage_once -- http://127.0.0.1:47412 <release-uuid>
//! ```

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_client::AgentControlServiceClient;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut argv = std::env::args().skip(1);
    let (Some(endpoint), Some(release_id)) = (argv.next(), argv.next()) else {
        eprintln!("usage: stage_once <agent-control-url> <release-id>");
        std::process::exit(2);
    };

    let mut client = AgentControlServiceClient::connect(endpoint).await?;
    let mut stream = client
        .stage(pb::StageCommand {
            envelope: None,
            release_id,
            // 비운다 — agent 는 `ReleaseDeliveryService` 로 당겨 온다 (D1).
            download_url: String::new(),
            // 해시·서명도 비운다: 스트림이 원장에서 읽어 실어 온다. 둘 다 채우면
            // agent 가 대조하고, 어긋나면 받지 않는다(`stage::reconcile`).
            package_hash: String::new(),
            signature: String::new(),
            package_name: String::new(),
            version: String::new(),
        })
        .await?
        .into_inner();

    let mut last = 0_u64;
    while let Some(progress) = stream.message().await? {
        if progress.error_message.is_empty() {
            last = progress.received_bytes;
            println!(
                "received {} / {} bytes",
                progress.received_bytes, progress.total_bytes
            );
        } else {
            eprintln!(
                "staging failed after {last} bytes: {}",
                progress.error_message
            );
            std::process::exit(1);
        }
    }
    println!("done — the release is staged, not installed");
    Ok(())
}

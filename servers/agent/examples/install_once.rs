//! 도는 agent 에게 `Install` 을 한 번 시킨다 — **손으로 확인하는 용도** (③-b).
//!
//! `stage_once` 의 짝이다. 실제 호출자는 Solution 이고 그 화면은 TASK-160 이지만,
//! 그때까지 이 표면을 **실기동으로** 확인할 방법이 필요하다 — #143 이 배운 대로
//! 시험이 만든 세계에는 없는 조합이 실기동에서 나온다.
//!
//! ```bash
//! cargo run -p probe-agent-server --features serve,insecure-plaintext \
//!     --example install_once -- http://127.0.0.1:27412 <release-uuid> [KEY=VALUE]...
//! ```
//!
//! 첫 설치는 **사람이 그 자리에 있었다는 것**이 유일한 안전 근거라
//! `SAFETY_BASIS_HUMAN_AT_SITE` 로 보낸다 (ADR-046 §3 · TASK-065).

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_client::AgentControlServiceClient;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut argv = std::env::args().skip(1);
    let (Some(endpoint), Some(release_id)) = (argv.next(), argv.next()) else {
        eprintln!("usage: install_once <agent-control-url> <release-id> [KEY=VALUE]...");
        std::process::exit(2);
    };
    // 개체값 — 호스트마다 다른 것(로봇 번호 등)이고 **서명 밖**이다 (TASK-065 결정 2).
    let instance_config: std::collections::HashMap<String, String> = argv
        .filter_map(|pair| {
            pair.split_once('=')
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
        })
        .collect();

    let mut client = AgentControlServiceClient::connect(endpoint).await?;
    let mut stream = client
        .install(pb::InstallCommand {
            envelope: None,
            release_id,
            // 비운다 — **정본은 아티팩트 안의 `probe-manifest.json`** 이다.
            manifest: None,
            instance_config,
            safety_basis: pb::SafetyBasis::HumanAtSite as i32,
        })
        .await?
        .into_inner();

    while let Some(progress) = stream.message().await? {
        let state = pb::InstallState::try_from(progress.state).unwrap_or_default();
        println!("{state:?}: {}", progress.message);
        if state == pb::InstallState::InstallFailed {
            std::process::exit(1);
        }
    }
    Ok(())
}

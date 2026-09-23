//! Asks a running agent to `Stage` once, for checking by hand.
//!
//! In operation Solution makes this call when a person presses the button (ADR-046). This
//! exercises the surface against a real running agent, which turns up combinations a
//! test-built world does not have.
//!
//! An example rather than a `[[bin]]` so it never mixes into the shipped binaries.
//!
//! ```bash
//! cargo run -p probe-agent-server --features serve,insecure-plaintext \
//!     --example stage_once -- http://127.0.0.1:27412 <release-uuid>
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
            // Left empty: the agent pulls the release over `ReleaseDeliveryService`.
            download_url: String::new(),
            // Hash and signature are left empty too: the stream carries them from the ledger. When
            // both sides fill them, the agent compares and refuses a mismatch (`stage::reconcile`).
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

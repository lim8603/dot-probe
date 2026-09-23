//! Asks a running agent to `Install` once, for checking by hand.
//!
//! The counterpart of `stage_once`. In operation Solution makes this call; this exercises
//! the surface against a real running agent, which turns up combinations a test-built world
//! does not have.
//!
//! ```bash
//! cargo run -p probe-agent-server --features serve,insecure-plaintext \
//!     --example install_once -- http://127.0.0.1:27412 <release-uuid> [KEY=VALUE]...
//! ```
//!
//! A first install has no evidence of safety other than a person being on site, so it is
//! sent as `SAFETY_BASIS_HUMAN_AT_SITE`. See ADR-046.

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_client::AgentControlServiceClient;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut argv = std::env::args().skip(1);
    let (Some(endpoint), Some(release_id)) = (argv.next(), argv.next()) else {
        eprintln!("usage: install_once <agent-control-url> <release-id> [KEY=VALUE]...");
        std::process::exit(2);
    };
    // Instance values differ per host (a robot number, say) and sit outside the signature.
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
            // Left empty: the authoritative manifest is `probe-manifest.json` inside the artifact.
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

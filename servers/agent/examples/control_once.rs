//! Asks a running agent to start, stop or restart one managed program, for checking by hand.
//!
//! The counterpart of `install_once`. In operation Solution makes this call; a drill uses it to
//! have a real agent start programs inside its own unit.
//!
//! ```bash
//! cargo run -p probe-agent-server --features serve,insecure-plaintext \
//!     --example control_once -- http://127.0.0.1:27412 start <package>
//! ```
//!
//! The call carries no owner token, so it reaches only an agent enrolled with nobody.

use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_client::AgentControlServiceClient;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut argv = std::env::args().skip(1);
    let (Some(endpoint), Some(verb), Some(package_name)) = (argv.next(), argv.next(), argv.next())
    else {
        eprintln!("usage: control_once <agent-control-url> start|stop|restart <package>");
        std::process::exit(2);
    };
    let verb = match verb.as_str() {
        "start" => pb::ControlVerb::ControlStart,
        "stop" => pb::ControlVerb::ControlStop,
        "restart" => pb::ControlVerb::ControlRestart,
        other => {
            eprintln!("unknown verb '{other}': start, stop or restart");
            std::process::exit(2);
        }
    };

    let mut client = AgentControlServiceClient::connect(endpoint).await?;
    let ack = client
        .control(pb::ControlCommand {
            envelope: None,
            package_name,
            verb: verb as i32,
        })
        .await?
        .into_inner();
    if !ack.accepted {
        eprintln!("refused: {}", ack.error_message);
        std::process::exit(1);
    }
    println!("accepted");
    Ok(())
}

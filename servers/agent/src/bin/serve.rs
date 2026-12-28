//! `agent-serve`: the delegate placed on each host.
//!
//! It is the only thing a person installs by hand (ADR-046). Once it is in place the host
//! can be used remotely, and everything installed after it arrives remotely.
//!
//! It answers discovery queries (UDP and mDNS), serves `AgentControlService`, starts and
//! stops managed software (asking over the three lower-axis RPCs first), reports health,
//! and pulls, verifies, installs and rolls back releases.
//!
//! # Environment variables
//!
//! | Name | Default | What |
//! |---|---|---|
//! | `PROBE_AGENT_DATA_DIR` | `./storages/agent` | Where `agent-id` and `managed.json` live |
//! | `PROBE_AGENT_DISCOVERY_PORT` | `27411` | Port the UDP query listens on |
//! | `PROBE_AGENT_CONTROL_ADDR` | `0.0.0.0:27412` | gRPC control surface |
//! | `PROBE_AGENT_REPORT_URL` | `http://127.0.0.1:27420` | Solution's `ReportHealth` and `DownloadRelease` surface |
//! | `PROBE_AGENT_REPORT_INTERVAL_SECS` | `15` | Reporting interval; the agent decides it |
//! | `OTA_PUBLIC_KEY` | (none) | Trusted signing keys, several separated by commas (the rotation window). Without it only `Stage`, `Install` and `Rollback` refuse |
//! | `PROBE_AGENT_INSTALL_ROOT` | `<data_dir>/apps` | Root installs are unpacked under. The host decides it; a vendor manifest only picks a folder name below it |
//!
//! TLS follows the `probe-tls` environment variables (ADR-041), for the upper axis only. The
//! lower axis stays inside the host and is plaintext by default; where it needs TLS, set
//! `https://...` in the `peer_url` of `managed.json`
//! (`supervise::ManagedEntry::peer_endpoint`).

use std::net::SocketAddr;
use std::path::PathBuf;

use probe_agent_server::control::{AgentControl, StageContext};
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::{DEFAULT_CONTROL_PORT, DEFAULT_DISCOVERY_PORT, net};

use probe_proto::agent::agent_control_service_server::AgentControlServiceServer;

/// Default address of Solution's inbound surface (the counterpart of `SOLUTION_AGENT_GRPC_ADDR`).
const DEFAULT_REPORT_URL: &str = "http://127.0.0.1:27420";

fn env_or<T: std::str::FromStr>(name: &str, fallback: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(fallback)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // `fmt::init()` defaults to ERROR, which hides both the startup banner and warnings. Set
    // it to info.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    probe_tls::check_client_role(probe_tls::ROLE_AGENT);

    let data_dir: PathBuf = std::env::var("PROBE_AGENT_DATA_DIR")
        .unwrap_or_else(|_| "./storages/agent".to_owned())
        .into();
    let control_addr: SocketAddr = std::env::var("PROBE_AGENT_CONTROL_ADDR")
        .unwrap_or_else(|_| format!("0.0.0.0:{DEFAULT_CONTROL_PORT}"))
        .parse()?;
    let discovery_port: u16 = env_or("PROBE_AGENT_DISCOVERY_PORT", DEFAULT_DISCOVERY_PORT);

    let identity = AgentIdentity::load_or_create(&data_dir, control_addr.port())?;
    tracing::info!(
        agent_id = %identity.agent_id,
        host = %identity.host_name,
        os = %identity.os,
        version = %identity.agent_version,
        "probe-agent starting"
    );
    probe_agent_server::oom::protect_self();

    // What this host manages. No file means an empty ledger: a freshly placed agent passes
    // through that state normally, and failing here would make it impossible to place an agent
    // on a host with nothing installed yet.
    let registry = probe_agent_server::supervise::Registry::load(&data_dir)?;
    for entry in registry.entries() {
        tracing::info!(
            package = %entry.package_name,
            version = %entry.version,
            lower_axis = entry.peer_endpoint().as_deref().unwrap_or("(none declared)"),
            "agent: managing"
        );
    }
    if registry.is_empty() {
        tracing::info!(
            "agent: managing nothing yet — put {} in {} to declare it",
            probe_agent_server::supervise::REGISTRY_FILE,
            data_dir.display()
        );
    }
    let supervisor = probe_agent_server::supervise::Supervisor::new(registry, &data_dir);

    // Which server this host belongs to. A damaged file holds the host for an owner nobody
    // knows instead of stopping the start.
    let enrollment =
        std::sync::Arc::new(probe_agent_server::enrollment::Enrollment::load(&data_dir));
    if let Some(owner) = enrollment.owner() {
        tracing::info!(server = %owner.server_name, id = %owner.server_id, "agent: enrolled");
    }

    let discovery = tokio::spawn(net::serve_discovery(
        identity.clone(),
        std::sync::Arc::clone(&enrollment),
        discovery_port,
    ));

    // The second path. Failure does not stop startup: many sites block multicast, and on
    // those the UDP path works fine. Dying here would defeat the point of having two paths with
    // different blind spots. The handle must be held for the advertisement to stay up.
    let _mdns = match probe_agent_server::mdns::advertise_service(&identity) {
        Ok(handle) => Some(handle),
        Err(e) => {
            tracing::warn!(error = %e, "agent: mDNS unavailable — UDP discovery continues");
            None
        }
    };

    let mut builder = control_server(control_addr, discovery_port)?;

    // Health axis: one tick reports upward and pushes downward.
    //
    // The sampler runs on a dedicated thread: `SysinfoBackend` holds platform handles and is
    // not `Send`, so it is built inside that thread. Without a backend the loop still runs:
    // frames carry a reason, and Solution learns the host is not dead but its observation is
    // broken.
    let endpoint =
        std::env::var("PROBE_AGENT_REPORT_URL").unwrap_or_else(|_| DEFAULT_REPORT_URL.to_owned());
    let interval = std::time::Duration::from_secs(env_or(
        "PROBE_AGENT_REPORT_INTERVAL_SECS",
        probe_agent_server::reporting::DEFAULT_INTERVAL.as_secs(),
    ));
    let host_indicators = probe_agent_server::reporting::spawn_sampler(
        || match probe_system::SysinfoBackend::new() {
            Ok(backend) => Some(backend),
            Err(e) => {
                tracing::error!(error = %e, "agent: no system monitor on this host");
                None
            }
        },
        interval,
    );

    // The control surface and the reporting loop share one `AgentControl`. Split apart, the
    // state a screen queries and the state flowing into the ledger would be different
    // observations.
    //
    // The transfer material is attached only when trusted keys exist. Without them only the
    // release calls refuse with a reason and the rest stands: blocking startup over missing
    // keys would cost a freshly placed host its discovery and health, which are exactly the
    // paths needed to fix it.
    let mut control_surface = AgentControl::new(identity, supervisor)
        .with_host_indicators(host_indicators.clone())
        .with_enrollment(enrollment)
        .with_time_backend(std::sync::Arc::new(probe_agent_server::timesvc::Os));
    if let Some(context) = stage_context(&data_dir, &endpoint) {
        control_surface = control_surface.with_stage(context);
    }
    let control_surface = std::sync::Arc::new(control_surface);
    probe_agent_server::control::spawn_watch(std::sync::Arc::clone(&control_surface));

    start_on_its_own(&control_surface, &data_dir);

    tracing::info!(%endpoint, interval_secs = interval.as_secs(), "agent: reporting health");
    tokio::spawn(probe_agent_server::reporting::run(
        std::sync::Arc::clone(&control_surface),
        host_indicators,
        endpoint,
        interval,
    ));

    let control = builder
        .add_service(AgentControlServiceServer::from_arc(control_surface))
        .serve(control_addr);

    // Whichever of the two ends is the reason to exit. With discovery dead but control alive
    // the host would be *invisible yet taking commands*, the most confusing state.
    tokio::select! {
        r = control => r?,
        r = discovery => r??,
    }
    Ok(())
}

/// Starts what the ledger records to start: after a host boot every enabled program, after an
/// agent restart within one boot only what asks for that and is not running. See ADR-048.
fn start_on_its_own(control: &std::sync::Arc<AgentControl>, data_dir: &std::path::Path) {
    let boot = probe_system::boot::check_boot(
        data_dir,
        &probe_agent_server::autostart::boot_marker_name(data_dir),
    );
    if let probe_system::boot::BootCheck::Unknown(reason) = &boot {
        tracing::warn!(
            %reason,
            "agent: cannot tell a host boot from an agent restart, so only what asks to start \
             after an agent restart is started"
        );
    }
    probe_agent_server::control::spawn_autostart(std::sync::Arc::clone(control), (&boot).into());
}

/// Transport layer of the control surface (ADR-041).
///
/// TLS without client certificates is refused: this surface accepts installs, starts and
/// stops, and the owner token it judges them by must not travel to a caller nobody checked.
/// Plaintext stays a development build's choice (`insecure-plaintext`).
fn control_server(
    control_addr: SocketAddr,
    discovery_port: u16,
) -> Result<tonic::transport::Server, Box<dyn std::error::Error + Send + Sync>> {
    let transport = probe_tls::server_transport()?;
    let mut builder = tonic::transport::Server::builder();
    if let probe_tls::ServerTransport::Tls(material) = &transport {
        let id = tonic::transport::Identity::from_pem(&material.cert_pem, &material.key_pem);
        let mut tls = tonic::transport::ServerTlsConfig::new().identity(id);
        let Some(ca) = &material.client_ca_pem else {
            return Err(format!(
                "AgentControlService over TLS needs {} so that only clients with a certificate \
                 from the site's CA reach it",
                probe_tls::ENV_CLIENT_CA
            )
            .into());
        };
        tls = tls.client_ca_root(tonic::transport::Certificate::from_pem(ca.clone()));
        builder = builder.tls_config(tls)?;
    }
    tracing::info!(
        "probe-agent: control on {}://{control_addr} · discovery on udp/{discovery_port}",
        transport.http_scheme()
    );
    Ok(builder)
}

/// Transfer phase material, built only when trusted keys exist.
///
/// Startup is not blocked over missing keys: a freshly placed host would lose discovery and
/// health, which are exactly the paths needed to fix it. Instead the release calls refuse
/// with a reason, and the startup banner says so: being silently absent is the worst.
fn stage_context(data_dir: &std::path::Path, endpoint: &str) -> Option<StageContext> {
    match probe_agent_server::trust::TrustedKeys::from_env() {
        Ok(keys) => {
            tracing::info!(
                trusted_keys = keys.len(),
                delivery = %endpoint,
                "agent: staging enabled (release bytes are pulled, signatures verified here)"
            );
            Some(StageContext {
                store: probe_agent_server::store::ReleaseStore::new(data_dir),
                keys,
                delivery_endpoint: endpoint.to_owned(),
                // The host decides this place. A vendor manifest only picks a folder name under it,
                // and an absolute path is refused; otherwise one line in a release could write
                // anywhere on the host.
                install_root: std::env::var("PROBE_AGENT_INSTALL_ROOT")
                    .map_or_else(|_| data_dir.join("apps"), PathBuf::from),
            })
        }
        Err(e) => {
            tracing::warn!(
                error = %e,
                "agent: no trusted signing key — Stage will refuse. Set {} (comma-separated for \
                 a rotation window).",
                probe_agent_server::trust::ENV_PUBLIC_KEY
            );
            None
        }
    }
}

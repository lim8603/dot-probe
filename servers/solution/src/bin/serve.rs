//! Run the Solution-server REST API.
//!
//! Applies pending migrations on startup, then serves baseline-data CRUD
//! (TASK-015) over HTTP.
//!
//! ```bash
//! export DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! export OTA_PUBLIC_KEY=<64 hex chars, Ed25519 public key>   # required for OTA
//! export OTA_STORAGE_ROOT=./ota-storage                      # optional
//! export JWT_SECRET=<≥ 32-byte HMAC secret>                  # required for auth
//! export BOOTSTRAP_ADMIN_USERNAME=admin BOOTSTRAP_ADMIN_PASSWORD=<pw>  # optional first admin
//! cargo run -p probe-solution-server --bin serve   # listens on 0.0.0.0:8080
//! ```

use anyhow::Context as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::{AuthConfig, MapConfig, OtaConfig};
use probe_solution_server::{connect_and_migrate, ensure_bootstrap_admin};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // A build carrying the test-only forced-delete routes must announce itself
    // (#113, 이월 A3). The cargo feature already keeps them out of a normal
    // build; this line is what makes an accidental one visible — seeing it in
    // an operational log means that deployment has no single-live protection,
    // no deletion audit trail and no organization reference guard.
    #[cfg(feature = "test-support")]
    tracing::warn!(
        "built with `test-support`: forced-delete routes are mounted at \
         /api/v1/test-support/* — THIS BUILD MUST NOT BE DEPLOYED"
    );

    let database_url = std::env::var("DATABASE_URL").context(
        "DATABASE_URL must be set (e.g. postgresql://probe:probe@localhost:5432/probe_solution)",
    )?;
    let bind_addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());

    let ota = OtaConfig::from_env().context("invalid OTA configuration")?;
    let auth = AuthConfig::from_env().context("invalid auth configuration")?;

    let pool = connect_and_migrate(&database_url)
        .await
        .context("failed to connect / migrate")?;
    ensure_bootstrap_admin(&pool)
        .await
        .context("failed to seed bootstrap admin")?;

    let maps = MapConfig::from_env();

    // Publish jobs only advance while the process that owns them is alive
    // (ADR-028 §7). Whatever a previous run left mid-render will never move
    // again, so close it out now instead of letting a wizard poll it forever.
    match probe_solution_server::entities::map_versions::fail_orphaned_jobs(&pool).await {
        Ok(0) => {}
        Ok(closed) => tracing::warn!(closed, "closed background publishes orphaned by a restart"),
        Err(err) => tracing::error!(%err, "could not close orphaned background publishes"),
    }
    probe_solution_server::entities::map_versions::sweep_staging(&maps).await;
    tokio::spawn(staging_janitor(maps.clone()));

    let app = build_router(AppState {
        pool,
        ota,
        auth,
        maps,
    });

    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("failed to bind {bind_addr}"))?;
    tracing::info!(addr = %bind_addr, "Solution server listening");

    // connect_info makes the peer address available to the audit-trail
    // `ClientIp` extractor (#101 B3).
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .context("server error")?;

    Ok(())
}

/// Periodically reclaim staged uploads nobody published (ADR-028 §7).
///
/// Staging is reachable only through the `import_id` a publish request carries,
/// so an abandoned wizard leaves a file with no owner. The sweep runs hourly;
/// the TTL, not the interval, decides what is abandoned.
async fn staging_janitor(maps: MapConfig) {
    let mut ticker = tokio::time::interval(std::time::Duration::from_hours(1));
    ticker.tick().await; // the first tick fires immediately; startup already swept
    loop {
        ticker.tick().await;
        probe_solution_server::entities::map_versions::sweep_staging(&maps).await;
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}

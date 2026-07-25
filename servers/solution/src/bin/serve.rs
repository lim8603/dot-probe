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

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}

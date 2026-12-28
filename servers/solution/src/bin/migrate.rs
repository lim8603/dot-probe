//! Apply the Solution-server schema migrations against `DATABASE_URL`.
//!
//! ```bash
//! export DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! cargo run -p probe-solution-server --bin solution-migrate
//! ```

use anyhow::Context as _;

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

    tracing::info!("applying Solution-server migrations");
    probe_solution_server::connect_and_migrate(&database_url)
        .await
        .context("failed to apply migrations")?;
    tracing::info!("migrations applied successfully");

    Ok(())
}

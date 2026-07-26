//! Run the Solution-server REST API — **the shipping binary**.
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
//! cargo run -p probe-solution-server --bin solution-serve   # listens on 0.0.0.0:8080
//! ```
//!
//! For local E2E use the sibling `solution-serve-test` binary instead — it carries the
//! forced-delete routes the suite needs (see [`probe_solution_server::serve`]).

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    probe_solution_server::serve::run().await
}

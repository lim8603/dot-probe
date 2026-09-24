//! Run the Solution-server REST API — **the shipping binary**.
//!
//! Applies pending migrations on startup, then serves the REST API over HTTP plus the
//! agent and Fleet gRPC surfaces.
//!
//! ```bash
//! export DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! export OTA_PUBLIC_KEY=<64 hex chars, Ed25519 public key>   # required; a list while rotating
//! export JWT_SECRET=<≥ 32-byte HMAC secret>                  # required
//! cargo run -p probe-solution-server --bin solution-serve   # listens on 0.0.0.0:8080
//! ```
//!
//! | variable | default | what |
//! |---|---|---|
//! | `DATABASE_URL` | required | `PostgreSQL` connection string |
//! | `JWT_SECRET` | required (≥ 32 bytes) | token HMAC key; `AUTH_*` overrides in `AuthConfig` |
//! | `OTA_PUBLIC_KEY` | required | trusted Ed25519 public keys, 64 hex chars each, comma- or space-separated |
//! | `BIND_ADDR` | `0.0.0.0:8080` | HTTP listener (API, and the console when served) |
//! | `OTA_STORAGE_ROOT` | `./storages/ota` | uploaded package files |
//! | `MAP_STORAGE_ROOT` | `./storages/map` | background (map) sources and tiles |
//! | `BOOTSTRAP_ADMIN_USERNAME` / `_PASSWORD` | `admin` / `admin` | administrator seat |
//! | `BOOTSTRAP_DEVELOPER_USERNAME` / `_PASSWORD` | `developer` / `developer` | developer seat |
//! | `SOLUTION_AGENT_GRPC_ADDR` | `0.0.0.0:27420` | agent surface (health, release delivery) |
//! | `SOLUTION_FLEET_GRPC_ADDR` | `0.0.0.0:27421` | Fleet update-ready signal surface |
//! | `FLEET_GRPC_URL` | unset = no fleet | Fleet to commission and sync |
//! | `ORDER_SIM_GRPC_URL` | unset = no simulator | order simulator to sync scenarios to |
//! | `PROBE_CONSOLE_DIR` | unset = API only | built console (`client/dist`) to serve |
//!
//! TLS comes from the `PROBE_TLS_*` variables (ADR-041); agent discovery from
//! `PROBE_AGENT_DISCOVERY_*`.
//!
//! For local E2E use the sibling `solution-serve-test` binary instead — it carries the
//! forced-delete routes the suite needs (see [`probe_solution_server::serve`]).

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    probe_solution_server::serve::run().await
}

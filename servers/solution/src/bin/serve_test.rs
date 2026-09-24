//! Run the Solution-server REST API **with the test-only forced-delete routes**.
//!
//! Identical to `solution-serve` except for what the `test-support` feature compiles in.
//! `Cargo.toml` marks this target `required-features = ["test-support"]`, so a
//! default `cargo build` / `cargo test` skips it — which is the whole point: the
//! two binaries occupy different filenames and different feature sets and can
//! never overwrite one another.
//!
//! ```bash
//! cargo run -p probe-solution-server --bin solution-serve-test --features test-support
//! ```
//!
//! Never deploy this. It bypasses the logical delete, the single-live
//! protection and the organization reference guard, and it can insert World
//! Packs without a promotion. It says so in its own startup log.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    probe_solution_server::serve::run().await
}

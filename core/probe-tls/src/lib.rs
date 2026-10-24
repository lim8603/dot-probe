//! Transport security for Probe servers: TLS material loading, mTLS policy and
//! site CA issuance.
//!
//! Every listener goes through this crate so they all make the same decision. Separate
//! copies drift, and the one that drifts is the one that ends up listening in plaintext.
//!
//! # Usage
//!
//! Listener side (axum):
//!
//! ```no_run
//! # async fn demo(app: axum::Router, addr: std::net::SocketAddr) -> anyhow::Result<()> {
//! match probe_tls::server_transport()? {
//!     probe_tls::ServerTransport::Tls(material) => {
//!         let config = probe_tls::rustls_server_config(&material)?;
//!         let listener = probe_tls::TlsListener::bind(addr, config).await?;
//!         axum::serve(listener, app).await?;
//!     }
//!     probe_tls::ServerTransport::Plaintext => {
//!         let listener = tokio::net::TcpListener::bind(addr).await?;
//!         axum::serve(listener, app).await?;
//!     }
//! }
//! # Ok(()) }
//! ```
//!
//! [`ServerTransport::Plaintext`] cannot be produced by any input unless the
//! `insecure-plaintext` feature is on: the only function that returns it sits
//! behind that feature. The match arm still compiles everywhere, so servers carry
//! no `cfg`, yet no misconfiguration can fall back to plaintext.

#[cfg(feature = "grpc")]
pub mod caller;
pub mod expiry;
#[cfg(feature = "grpc")]
pub mod grpc;
#[cfg(feature = "issue")]
pub mod issue;
mod listener;
mod material;
pub mod role;

pub use expiry::{WARN_WITHIN_DAYS, days_until_expiry};
pub use listener::{PeerAddr, TlsListener, TlsPeer};
pub use material::{
    ClientTlsMaterial, ENV_AGENT_CLIENT_CA, ENV_CA, ENV_CERT, ENV_CLIENT_CA, ENV_CLIENT_CERT,
    ENV_CLIENT_KEY, ENV_KEY, ServerTlsMaterial, ServerTransport, check_client_role,
    client_material, env_path, require_client_ca, rustls_client_config, rustls_server_config,
    server_transport, server_transport_from_paths, server_transport_with_client_ca,
};
pub use role::{ROLE_AGENT, ROLE_FLEET, ROLE_ORDERS, ROLE_SOLUTION, carries_role, robot_tenant_of};

//! The one way this agent reaches Solution's agent surface.
//!
//! `ReportHealth` and `DownloadRelease` share that listener, so they share this endpoint
//! builder: a call that skipped the TLS material would work in plaintext and fail only once
//! the listener requires client certificates (ADR-041).

use tonic::transport::Endpoint;

/// Builds the endpoint for Solution's agent surface with the environment's TLS material.
///
/// # Errors
///
/// The URL is not a valid endpoint, the TLS material cannot be read, or TLS is configured
/// while the URL is `http://`. The message carries the whole cause chain.
pub fn endpoint(url: &str) -> Result<Endpoint, String> {
    probe_tls::grpc::endpoint(url).map_err(|e| format!("{e:#}"))
}

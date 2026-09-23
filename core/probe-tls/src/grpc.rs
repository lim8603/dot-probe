//! Client-side TLS for gRPC connections to Fleet, shared by Solution and order-sim.
//!
//! Kept in one place so both callers agree on mTLS: if only one of them presented
//! a client certificate, the other would fail silently once Fleet requires it.

use anyhow::{Context, bail};
use tonic::transport::{Certificate, ClientTlsConfig, Endpoint, Identity};

/// Builds the tonic client TLS config when the environment provides a CA, `None` otherwise.
///
/// # Errors
/// A PEM file cannot be read, or only one of the client certificate and key is set.
pub fn client_tls_config() -> anyhow::Result<Option<ClientTlsConfig>> {
    let Some(material) = crate::client_material()? else {
        return Ok(None);
    };
    let mut config = ClientTlsConfig::new().ca_certificate(Certificate::from_pem(material.ca_pem));
    if let Some((cert_pem, key_pem)) = material.identity {
        config = config.identity(Identity::from_pem(cert_pem, key_pem));
    }
    Ok(Some(config))
}

/// Picks the gRPC scheme: `https` when client TLS material exists, `http` otherwise.
///
/// Pure so the decision can be tested without reading material ([`client_material`]).
fn scheme(has_client_material: bool) -> &'static str {
    if has_client_material { "https" } else { "http" }
}

/// Builds a gRPC endpoint from a bare `host:port`; the environment's TLS material picks the scheme.
///
/// For callers that only hold an address read from a record (install, discovery,
/// signalling). A hand-written `http://` would trip [`endpoint`]'s scheme check the
/// moment mTLS is enabled, failing only that caller.
///
/// # Errors
/// TLS material cannot be read, or the resulting URL is not a valid endpoint.
pub fn endpoint_for(addr: &str) -> anyhow::Result<Endpoint> {
    let scheme = scheme(crate::client_material()?.is_some());
    endpoint(&format!("{scheme}://{addr}"))
}

/// Builds a gRPC endpoint and attaches the environment's TLS material when present.
///
/// # Errors
/// The URL is not a valid endpoint, TLS material cannot be read, or TLS is configured
/// while the URL is `http://`. The last case is rejected because it would send
/// plaintext despite the certificates being in place, with nobody noticing.
pub fn endpoint(url: &str) -> anyhow::Result<Endpoint> {
    let mut endpoint = Endpoint::from_shared(url.to_owned())
        .with_context(|| format!("`{url}` is not a valid gRPC endpoint"))?;

    if let Some(tls) = client_tls_config()? {
        if url.starts_with("http://") {
            bail!(
                "{} is set but the endpoint is `{url}` — use https:// so the connection \
                 actually negotiates TLS, or unset the TLS variables to speak plaintext \
                 deliberately.",
                crate::ENV_CA
            );
        }
        endpoint = endpoint
            .tls_config(tls)
            .context("cannot apply the client TLS configuration")?;
    }
    Ok(endpoint)
}

#[cfg(test)]
mod tests {
    use super::scheme;

    /// Tests the decision pure: reading material would race on process-global env vars.
    #[test]
    fn scheme_follows_material_presence() {
        assert_eq!(scheme(true), "https", "TLS material configured → https");
        assert_eq!(scheme(false), "http", "no material → plaintext");
    }
}

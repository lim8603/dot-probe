//! Client-side TLS for gRPC connections to Fleet.
//!
//! Kept in one place so every caller agrees on mTLS: a caller that did not present a
//! client certificate would fail silently once Fleet requires it.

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

/// The connect deadline for an endpoint that sets no `connect_timeout`.
///
/// Left to the OS that wait would be about 21 s on Windows and about two
/// minutes on Linux; one value keeps the two the same. It is close to what
/// Windows did.
pub const DEFAULT_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// Opens `endpoint`'s channel, dialling through [`probe_net::dial`] so a refusal
/// and a silent peer fail the same way on every OS. TLS and the endpoint's
/// timeouts apply as with tonic's own `connect`. See ADR-092.
///
/// # Errors
/// The connection or the TLS handshake failed. The message carries the whole
/// cause chain, so it names the reason (`refused`, `no_answer`, `unresolved`).
pub async fn connect(endpoint: &Endpoint) -> anyhow::Result<tonic::transport::Channel> {
    endpoint
        .connect_with_connector(dialer(endpoint))
        .await
        .map_err(|e| anyhow::anyhow!(chain(&e)))
}

/// [`connect`] that opens the connection on first use and again after it drops.
#[must_use]
pub fn connect_lazy(endpoint: &Endpoint) -> tonic::transport::Channel {
    endpoint.connect_with_connector_lazy(dialer(endpoint))
}

/// The connector tonic calls for each new connection to `endpoint`.
fn dialer(
    endpoint: &Endpoint,
) -> impl tower::Service<
    tonic::transport::Uri,
    Response = hyper_util::rt::TokioIo<tokio::net::TcpStream>,
    Error = probe_net::DialError,
    Future = impl Send,
> + Clone
+ Send
+ 'static {
    let deadline = endpoint
        .get_connect_timeout()
        .unwrap_or(DEFAULT_CONNECT_TIMEOUT);
    tower::service_fn(move |uri: tonic::transport::Uri| async move {
        let target = authority(&uri)?;
        let stream = probe_net::dial(&target, deadline).await?;
        // tonic's own connector sets it too: gRPC frames are small and latency-bound.
        let _ = stream.set_nodelay(true);
        Ok(hyper_util::rt::TokioIo::new(stream))
    })
}

/// `host:port` of `uri`, the port defaulting by scheme.
fn authority(uri: &tonic::transport::Uri) -> Result<String, probe_net::DialError> {
    let Some(host) = uri.host() else {
        return Err(probe_net::DialError::Unresolved {
            target: uri.to_string(),
            reason: "no host".to_owned(),
        });
    };
    let port = uri
        .port_u16()
        .unwrap_or(if uri.scheme_str() == Some("https") {
            443
        } else {
            80
        });
    Ok(format!("{host}:{port}"))
}

/// `error` and each of its sources, joined by `: `. tonic's transport error
/// displays only "transport error"; the cause (refused, handshake, unknown CA)
/// is in its sources.
fn chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        // An I/O error wrapping a TLS error displays the same text twice.
        let cause_text = cause.to_string();
        if !text.ends_with(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    text
}

/// Splits a list of endpoint URLs separated by commas, skipping blanks: the
/// addresses [`connect_first`] tries. A caller judging where a list reaches
/// splits it here so it reads the list as a connection does.
pub fn addresses(list: &str) -> impl Iterator<Item = &str> {
    list.split(',').map(str::trim).filter(|a| !a.is_empty())
}

/// Connects to the first of `list` that takes the connection, waiting at most
/// `connect_timeout` on each. `list` is one endpoint URL, or a redundant fleet
/// pair's two separated by commas: only the active fleet listens, so whichever
/// answers is the fleet.
///
/// The channel keeps that one address. A caller that loses it connects again
/// through here to reach the other.
///
/// # Errors
/// An address is not a valid endpoint, TLS material cannot be read, the list is
/// empty, or no address took the connection.
pub async fn connect_first(
    list: &str,
    connect_timeout: std::time::Duration,
) -> anyhow::Result<tonic::transport::Channel> {
    let mut failures = Vec::new();
    for url in addresses(list) {
        match connect(&endpoint(url)?.connect_timeout(connect_timeout)).await {
            Ok(channel) => return Ok(channel),
            Err(e) => failures.push(format!("{url}: {e}")),
        }
    }
    if failures.is_empty() {
        bail!("no endpoint in `{list}`");
    }
    bail!("no endpoint took the connection ({})", failures.join("; "))
}

#[cfg(test)]
mod tests {
    use super::{addresses, scheme};

    #[test]
    fn a_pair_is_two_addresses_and_blanks_are_skipped() {
        assert_eq!(
            addresses(" http://a:1 , ,http://b:1,").collect::<Vec<_>>(),
            ["http://a:1", "http://b:1"]
        );
        assert_eq!(addresses("http://a:1").count(), 1);
        assert_eq!(addresses("").count(), 0);
    }

    /// A refusal reaches the caller at once and by name through tonic's channel,
    /// not as a bare "transport error" after the OS's retries.
    #[tokio::test]
    async fn a_refused_channel_fails_at_once_and_says_refused() {
        // The near end of a held connection: nobody listens there, and no test beside this
        // one is given it. A socket only bound would not do: macOS drops the SYN to one.
        let far = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let near = std::net::TcpStream::connect(far.local_addr().unwrap()).unwrap();
        let port = near.local_addr().unwrap().port();
        let endpoint = tonic::transport::Endpoint::from_shared(format!("http://127.0.0.1:{port}"))
            .unwrap()
            .connect_timeout(std::time::Duration::from_secs(3));
        let started = std::time::Instant::now();
        let error = super::connect(&endpoint)
            .await
            .expect_err("nothing listens");
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "{error}"
        );
        assert!(error.to_string().contains("refused:"), "{error}");
    }

    /// Tests the decision pure: reading material would race on process-global env vars.
    #[test]
    fn scheme_follows_material_presence() {
        assert_eq!(scheme(true), "https", "TLS material configured → https");
        assert_eq!(scheme(false), "http", "no material → plaintext");
    }
}

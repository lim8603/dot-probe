//! Reads TLS material from the environment and decides whether a server may listen
//! in plaintext. The decision lives only here so the four servers cannot diverge.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail};

/// Certificate this process presents as a server.
pub const ENV_CERT: &str = "PROBE_TLS_CERT";
/// Private key for [`ENV_CERT`].
pub const ENV_KEY: &str = "PROBE_TLS_KEY";
/// When set, enables mTLS: clients must present a certificate signed by this CA.
pub const ENV_CLIENT_CA: &str = "PROBE_TLS_CLIENT_CA";
/// Client CA for service-to-service listeners only (agent, fleet signal).
///
/// Shares the server certificate with the browser-facing API but enforces client
/// certificates on the service listeners alone, leaving the bearer-token API
/// untouched. Read via [`server_transport_with_client_ca`].
pub const ENV_AGENT_CLIENT_CA: &str = "PROBE_TLS_AGENT_CLIENT_CA";

/// CA this process uses to verify servers it connects to.
pub const ENV_CA: &str = "PROBE_TLS_CA";
/// Certificate this process presents as a client when the server requires mTLS.
pub const ENV_CLIENT_CERT: &str = "PROBE_TLS_CLIENT_CERT";
/// Private key for [`ENV_CLIENT_CERT`].
pub const ENV_CLIENT_KEY: &str = "PROBE_TLS_CLIENT_KEY";

/// Server identity plus an optional client CA, kept as raw PEM because both rustls
/// and tonic's `Identity` consume it.
#[derive(Clone)]
pub struct ServerTlsMaterial {
    pub cert_pem: Vec<u8>,
    pub key_pem: Vec<u8>,
    /// `Some` enables mTLS.
    pub client_ca_pem: Option<Vec<u8>>,
}

impl std::fmt::Debug for ServerTlsMaterial {
    // Keeps the private key out of logs and panic messages.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerTlsMaterial")
            .field("cert_pem", &format_args!("{} bytes", self.cert_pem.len()))
            .field("key_pem", &"<redacted>")
            .field("mutual", &self.client_ca_pem.is_some())
            .finish()
    }
}

/// CA for verifying the server plus an optional client identity.
#[derive(Clone)]
pub struct ClientTlsMaterial {
    pub ca_pem: Vec<u8>,
    /// `Some` presents this certificate and key for mTLS.
    pub identity: Option<(Vec<u8>, Vec<u8>)>,
}

impl std::fmt::Debug for ClientTlsMaterial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientTlsMaterial")
            .field("ca_pem", &format_args!("{} bytes", self.ca_pem.len()))
            .field("identity", &self.identity.is_some())
            .finish()
    }
}

/// How a listener is opened.
#[derive(Debug)]
pub enum ServerTransport {
    Tls(Box<ServerTlsMaterial>),
    /// Only constructible with the `insecure-plaintext` feature.
    Plaintext,
}

impl ServerTransport {
    /// URL scheme of a listener opened with this transport.
    ///
    /// Startup banners must take the scheme from here; a hard-coded one advertises a
    /// plaintext address for a TLS server.
    #[must_use]
    pub fn http_scheme(&self) -> &'static str {
        match self {
            Self::Tls(_) => "https",
            Self::Plaintext => "http",
        }
    }

    /// WebSocket counterpart of [`Self::http_scheme`].
    #[must_use]
    pub fn ws_scheme(&self) -> &'static str {
        match self {
            Self::Tls(_) => "wss",
            Self::Plaintext => "ws",
        }
    }
}

/// Refuses a service listener the network can reach that would take callers without a
/// client certificate.
///
/// A service surface's callers are services, and the only identity they present is a
/// certificate, so TLS without a client CA takes anyone who trusts the site's CA. Loopback
/// is left to the warning the listener logs. `surface` names the listener's address
/// variable and `client_ca_env` the variable that would fix it.
///
/// # Errors
/// TLS without a client CA on an address other than loopback.
pub fn require_client_ca(
    surface: &str,
    addr: std::net::SocketAddr,
    transport: &ServerTransport,
    client_ca_env: &str,
) -> Result<(), String> {
    match transport {
        ServerTransport::Tls(material)
            if material.client_ca_pem.is_none() && !addr.ip().is_loopback() =>
        {
            Err(format!(
                "{surface} `{addr}` is reachable from the network, so it must require client \
                 certificates — set {client_ca_env}"
            ))
        }
        _ => Ok(()),
    }
}

fn read_pem(var: &str, path: &Path) -> anyhow::Result<Vec<u8>> {
    std::fs::read(path).with_context(|| format!("{var}: cannot read {}", path.display()))
}

/// The path `var` names, or `None` when it is unset or blank — the same reading
/// [`server_transport`] applies, for callers that also need the paths themselves.
#[must_use]
pub fn env_path(var: &str) -> Option<PathBuf> {
    match std::env::var(var) {
        Ok(v) if !v.trim().is_empty() => Some(PathBuf::from(v)),
        _ => None,
    }
}

/// Decides the listener transport from the environment.
///
/// # Errors
/// - Only one of certificate and key is set; a misconfiguration must not fall back to plaintext.
/// - A file cannot be read.
/// - Neither is set and the `insecure-plaintext` feature is off: a server that cannot
///   secure its listener does not start. See ADR-029.
pub fn server_transport() -> anyhow::Result<ServerTransport> {
    server_transport_with_client_ca(ENV_CLIENT_CA)
}

/// Like [`server_transport`], but reads the client CA from `client_ca_env`.
///
/// The server certificate and key still come from [`ENV_CERT`] / [`ENV_KEY`]: all
/// listeners of a process share one identity and differ only in client verification.
/// Service listeners pass [`ENV_AGENT_CLIENT_CA`]; the HTTP API keeps the default.
///
/// # Errors
/// Same as [`server_transport`].
pub fn server_transport_with_client_ca(client_ca_env: &str) -> anyhow::Result<ServerTransport> {
    server_transport_from_paths(
        env_path(ENV_CERT).as_deref(),
        env_path(ENV_KEY).as_deref(),
        env_path(client_ca_env).as_deref(),
        client_ca_env,
    )
}

/// The decision behind [`server_transport_with_client_ca`], taking the paths
/// instead of reading the environment. `client_ca_env` only names the client CA
/// in logs and errors.
///
/// # Errors
/// Same as [`server_transport`].
pub fn server_transport_from_paths(
    cert: Option<&Path>,
    key: Option<&Path>,
    client_ca: Option<&Path>,
    client_ca_env: &str,
) -> anyhow::Result<ServerTransport> {
    match (cert, key) {
        (Some(cert), Some(key)) => {
            let client_ca = client_ca.map(|p| read_pem(client_ca_env, p)).transpose()?;
            let material = ServerTlsMaterial {
                cert_pem: read_pem(ENV_CERT, cert)?,
                key_pem: read_pem(ENV_KEY, key)?,
                client_ca_pem: client_ca,
            };
            tracing::info!(
                mutual = material.client_ca_pem.is_some(),
                cert = %cert.display(),
                client_ca_env,
                "TLS enabled"
            );
            // Loading is the one place that sees the certificate, so check expiry here.
            crate::expiry::log_expiry("server certificate", &material.cert_pem);
            if let Some(ca) = &material.client_ca_pem {
                // An expired CA cannot be fixed by reissuing leaves.
                crate::expiry::log_expiry("client CA", ca);
            }
            Ok(ServerTransport::Tls(Box::new(material)))
        }
        (Some(_), None) => bail!("{ENV_CERT} is set but {ENV_KEY} is not — refusing to start"),
        (None, Some(_)) => bail!("{ENV_KEY} is set but {ENV_CERT} is not — refusing to start"),
        // A client CA only means something on a TLS listener: serving plaintext would
        // drop the client authentication the operator asked for.
        (None, None) if client_ca.is_some() => {
            bail!("{client_ca_env} is set but {ENV_CERT} and {ENV_KEY} are not — refusing to start")
        }
        (None, None) => plaintext_or_refuse(),
    }
}

// Same signature as the refusing variant, so callers need not know the feature.
#[cfg(feature = "insecure-plaintext")]
#[allow(clippy::unnecessary_wraps)]
fn plaintext_or_refuse() -> anyhow::Result<ServerTransport> {
    tracing::warn!(
        "listening WITHOUT TLS — this build has the `insecure-plaintext` feature enabled \
         and must not be shipped (set {ENV_CERT}/{ENV_KEY} to serve over TLS)"
    );
    Ok(ServerTransport::Plaintext)
}

#[cfg(not(feature = "insecure-plaintext"))]
fn plaintext_or_refuse() -> anyhow::Result<ServerTransport> {
    bail!(
        "{ENV_CERT} and {ENV_KEY} must be set — this build cannot listen without TLS. \
         Issue certificates with `probe-cert-issue`, or rebuild with the \
         `insecure-plaintext` feature for local development."
    )
}

/// Reads client TLS material from the environment.
///
/// `None` without a CA means connect in plaintext; whether that is acceptable is the
/// caller's decision.
///
/// # Errors
/// A file cannot be read, or only one of the client certificate and key is set.
pub fn client_material() -> anyhow::Result<Option<ClientTlsMaterial>> {
    let Some(ca) = env_path(ENV_CA) else {
        return Ok(None);
    };
    let identity = match (env_path(ENV_CLIENT_CERT), env_path(ENV_CLIENT_KEY)) {
        (Some(c), Some(k)) => Some((
            read_pem(ENV_CLIENT_CERT, &c)?,
            read_pem(ENV_CLIENT_KEY, &k)?,
        )),
        (None, None) => None,
        _ => bail!("{ENV_CLIENT_CERT} and {ENV_CLIENT_KEY} must be set together"),
    };
    // Our mTLS identity expires too, and then Solution silently loses Fleet.
    if let Some((cert, _)) = &identity {
        crate::expiry::log_expiry("client certificate", cert);
    }
    Ok(Some(ClientTlsMaterial {
        ca_pem: read_pem(ENV_CA, &ca)?,
        identity,
    }))
}

/// Logs an error when the client certificate this process presents does not name `role`.
///
/// Each service surface takes only its own kind of caller, so a process given another
/// kind's certificate, or one issued before roles, is refused by every surface it calls.
/// Saying so at start points at the cause; the start goes on, as with an expired
/// certificate (ADR-041 Amendment ⑧), because the refusal is the callee's to make.
pub fn check_client_role(role: &str) {
    let Ok(Some(ClientTlsMaterial {
        identity: Some((cert, _)),
        ..
    })) = client_material()
    else {
        return;
    };
    let named = rustls_pemfile::certs(&mut &cert[..])
        .next()
        .and_then(Result::ok)
        .is_some_and(|leaf| crate::carries_role(&leaf, role));
    if !named {
        tracing::error!(
            "{ENV_CLIENT_CERT} does not name {role}: every surface this process calls will \
             refuse it — give it the client pair of its kind, or reissue with \
             probe-cert-issue --reissue"
        );
    }
}

// ── rustls ──────────────────────────────────────────────────────────────

/// Picks the crypto backend explicitly; the process default depends on what other
/// crates (sqlx and others) installed.
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn parse_certs(pem: &[u8]) -> anyhow::Result<Vec<rustls::pki_types::CertificateDer<'static>>> {
    let certs: Result<Vec<_>, _> = rustls_pemfile::certs(&mut &pem[..]).collect();
    let certs = certs.context("not a valid PEM certificate chain")?;
    anyhow::ensure!(!certs.is_empty(), "PEM contained no certificates");
    Ok(certs)
}

fn parse_key(pem: &[u8]) -> anyhow::Result<rustls::pki_types::PrivateKeyDer<'static>> {
    rustls_pemfile::private_key(&mut &pem[..])
        .context("not a valid PEM private key")?
        .context("PEM contained no private key")
}

/// Builds the rustls server config, with client verification when mTLS is configured.
///
/// # Errors
/// Malformed PEM, a certificate and key that do not match, or an unusable client CA.
pub fn rustls_server_config(
    material: &ServerTlsMaterial,
) -> anyhow::Result<Arc<rustls::ServerConfig>> {
    let certs = parse_certs(&material.cert_pem)?;
    let key = parse_key(&material.key_pem)?;

    let builder = rustls::ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .context("no protocol versions available from the ring provider")?;

    let mut config = match &material.client_ca_pem {
        Some(ca_pem) => {
            let mut roots = rustls::RootCertStore::empty();
            for cert in parse_certs(ca_pem)? {
                roots
                    .add(cert)
                    .context("client CA is not a usable trust anchor")?;
            }
            let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
                roots.into(),
                provider(),
            )
            .build()
            .context("cannot build the client certificate verifier")?;
            builder
                .with_client_cert_verifier(verifier)
                .with_single_cert(certs, key)
        }
        None => builder.with_no_client_auth().with_single_cert(certs, key),
    }
    .context("certificate and private key do not form a usable identity")?;

    // Offer HTTP/2 to browsers and keep HTTP/1.1.
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// Builds a rustls client config that verifies the server with our CA and presents our
/// identity when one is set.
///
/// gRPC callers use tonic's `ClientTlsConfig` instead; this is for tests and non-gRPC clients.
///
/// # Errors
/// Malformed PEM or a CA that cannot be a trust anchor.
pub fn rustls_client_config(
    material: &ClientTlsMaterial,
) -> anyhow::Result<Arc<rustls::ClientConfig>> {
    let mut roots = rustls::RootCertStore::empty();
    for cert in parse_certs(&material.ca_pem)? {
        roots.add(cert).context("CA is not a usable trust anchor")?;
    }

    let builder = rustls::ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .context("no protocol versions available from the ring provider")?
        .with_root_certificates(roots);

    let config = match &material.identity {
        Some((cert_pem, key_pem)) => builder
            .with_client_auth_cert(parse_certs(cert_pem)?, parse_key(key_pem)?)
            .context("client certificate and key do not form a usable identity")?,
        None => builder.with_no_client_auth(),
    };
    Ok(Arc::new(config))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The transport decision reads process-global env vars, which parallel tests would
    // race on, so only the pure parts (PEM parsing, config assembly) are unit-tested.

    #[test]
    fn empty_pem_is_rejected_rather_than_yielding_an_empty_chain() {
        let err = parse_certs(b"").unwrap_err().to_string();
        assert!(err.contains("no certificates"), "{err}");
    }

    /// A client CA only means something on a TLS listener. Without the server pair it
    /// is half a configuration, refused in every build rather than served in plaintext.
    #[test]
    fn a_client_ca_without_the_server_pair_refuses_to_start() {
        let err = server_transport_from_paths(None, None, Some(Path::new("ca.crt")), ENV_CLIENT_CA)
            .expect_err("half a configuration")
            .to_string();
        assert!(
            err.contains(ENV_CLIENT_CA) && err.contains(ENV_CERT),
            "{err}"
        );
    }

    #[test]
    fn key_material_is_never_rendered_in_debug_output() {
        let m = ServerTlsMaterial {
            cert_pem: b"cert".to_vec(),
            key_pem: b"SUPER-SECRET-KEY".to_vec(),
            client_ca_pem: None,
        };
        let rendered = format!("{m:?}");
        assert!(!rendered.contains("SUPER-SECRET-KEY"), "{rendered}");
        assert!(rendered.contains("redacted"), "{rendered}");
    }
}

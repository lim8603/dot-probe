//! TLS 재료를 환경에서 읽고, 평문으로 뜰지 말지를 판정한다.
//!
//! 판정은 **한 곳에만** 있다. 네 서버가 각자 "인증서가 있으면 TLS" 를 구현하면
//! 언젠가 한 곳이 조금 다르게 판단하고, 그 한 곳이 평문으로 뜬다.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail};

/// 이 프로세스가 **서버로서** 제시할 신원.
pub const ENV_CERT: &str = "PROBE_TLS_CERT";
/// [`ENV_CERT`] 의 개인키.
pub const ENV_KEY: &str = "PROBE_TLS_KEY";
/// **있으면 mTLS**: 접속하는 클라이언트의 인증서를 이 CA 로 검증하고, 인증서가
/// 없는 연결은 거절한다. 없으면 클라이언트 인증을 요구하지 않는다.
pub const ENV_CLIENT_CA: &str = "PROBE_TLS_CLIENT_CA";
/// 서비스 간 표면(agent·fleet-signal)의 **전용** 클라이언트 CA (F2). 브라우저가
/// 붙는 HTTP API 와 같은 서버 인증서·키를 쓰지만 client-CA 는 이 env 로 따로 받아,
/// bearer 인증인 HTTP API 를 mTLS 로 끌어들이지 않고 서비스 표면만 클라 인증서를
/// 강제한다. [`server_transport_with_client_ca`] 로 소비한다.
pub const ENV_AGENT_CLIENT_CA: &str = "PROBE_TLS_AGENT_CLIENT_CA";

/// 이 프로세스가 **클라이언트로서** 상대 서버를 검증할 CA.
pub const ENV_CA: &str = "PROBE_TLS_CA";
/// 이 프로세스가 **클라이언트로서** 제시할 신원(상대가 mTLS 를 요구할 때).
pub const ENV_CLIENT_CERT: &str = "PROBE_TLS_CLIENT_CERT";
/// [`ENV_CLIENT_CERT`] 의 개인키.
pub const ENV_CLIENT_KEY: &str = "PROBE_TLS_CLIENT_KEY";

/// 서버 신원 + (선택) 클라이언트 검증 CA. PEM 원문을 들고 있다 — rustls 로도,
/// tonic 의 `Identity` 로도 가야 해서 파싱된 형태로 고정하지 않는다.
#[derive(Clone)]
pub struct ServerTlsMaterial {
    pub cert_pem: Vec<u8>,
    pub key_pem: Vec<u8>,
    /// `Some` 이면 mTLS.
    pub client_ca_pem: Option<Vec<u8>>,
}

impl std::fmt::Debug for ServerTlsMaterial {
    // 개인키가 로그·패닉 메시지로 새지 않게 한다.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerTlsMaterial")
            .field("cert_pem", &format_args!("{} bytes", self.cert_pem.len()))
            .field("key_pem", &"<redacted>")
            .field("mutual", &self.client_ca_pem.is_some())
            .finish()
    }
}

/// 상대 서버를 검증할 CA + (선택) 우리 신원.
#[derive(Clone)]
pub struct ClientTlsMaterial {
    pub ca_pem: Vec<u8>,
    /// `Some` 이면 mTLS 로 우리 신원을 제시한다.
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

/// 수신 표면을 어떻게 열 것인가.
#[derive(Debug)]
pub enum ServerTransport {
    Tls(Box<ServerTlsMaterial>),
    /// `insecure-plaintext` feature 없이는 **만들어질 수 없다**.
    Plaintext,
}

impl ServerTransport {
    /// 이 전송으로 열린 표면의 URL 스킴.
    ///
    /// 기동 배너는 스킴을 따로 적지 말고 여기서 받아야 한다 — 배너에 박아 두면
    /// **TLS 로 뜬 서버가 평문 주소를 안내한다**(#130 실측: fleet 이
    /// `ws://…/ws` 를 찍고 있었다). 판정이 한 곳이면 안내도 한 곳이다.
    #[must_use]
    pub fn http_scheme(&self) -> &'static str {
        match self {
            Self::Tls(_) => "https",
            Self::Plaintext => "http",
        }
    }

    /// [`Self::http_scheme`] 의 WebSocket 판.
    #[must_use]
    pub fn ws_scheme(&self) -> &'static str {
        match self {
            Self::Tls(_) => "wss",
            Self::Plaintext => "ws",
        }
    }
}

fn read_pem(var: &str, path: &Path) -> anyhow::Result<Vec<u8>> {
    std::fs::read(path).with_context(|| format!("{var}: cannot read {}", path.display()))
}

fn env_path(var: &str) -> Option<PathBuf> {
    match std::env::var(var) {
        Ok(v) if !v.trim().is_empty() => Some(PathBuf::from(v)),
        _ => None,
    }
}

/// 환경을 읽어 수신 전송을 판정한다.
///
/// # Errors
/// - 인증서와 키 중 **하나만** 설정된 경우 — 설정 실수는 조용히 평문으로 내려가면 안 된다.
/// - 파일을 읽을 수 없는 경우.
/// - 둘 다 없고 `insecure-plaintext` feature 가 꺼진 경우 — ADR-029 가
///   `JWT_SECRET` 부재에 대해 정한 것과 같은 규율(검증할 수 없으면 기동하지 않는다).
pub fn server_transport() -> anyhow::Result<ServerTransport> {
    server_transport_with_client_ca(ENV_CLIENT_CA)
}

/// [`server_transport`] 와 같되, 클라이언트 CA 를 기본 [`ENV_CLIENT_CA`] 가 아니라
/// `client_ca_env` 가 가리키는 env 에서 읽는다.
///
/// 서버 인증서·키는 여전히 [`ENV_CERT`]/[`ENV_KEY`] 공용이다 — 한 프로세스의 여러
/// 표면이 같은 신원을 제시하되 **클라이언트 검증 정책만 표면별로** 가르기 위해서다.
/// 서비스 간 표면(agent·fleet-signal)은 [`ENV_AGENT_CLIENT_CA`] 를 넘겨 클라 인증서를
/// 강제하고, bearer 인증인 HTTP API 는 기본 env 를 그대로 써서 영향을 받지 않는다 (F2).
///
/// # Errors
/// [`server_transport`] 와 동일.
pub fn server_transport_with_client_ca(client_ca_env: &str) -> anyhow::Result<ServerTransport> {
    match (env_path(ENV_CERT), env_path(ENV_KEY)) {
        (Some(cert), Some(key)) => {
            let client_ca = env_path(client_ca_env)
                .map(|p| read_pem(client_ca_env, &p))
                .transpose()?;
            let material = ServerTlsMaterial {
                cert_pem: read_pem(ENV_CERT, &cert)?,
                key_pem: read_pem(ENV_KEY, &key)?,
                client_ca_pem: client_ca,
            };
            tracing::info!(
                mutual = material.client_ca_pem.is_some(),
                cert = %cert.display(),
                client_ca_env,
                "TLS enabled"
            );
            // 인증서를 적재하는 자리가 만료를 볼 수 있는 유일한 자리다 (B31 ⓐ).
            crate::expiry::log_expiry("server certificate", &material.cert_pem);
            if let Some(ca) = &material.client_ca_pem {
                // CA 가 죽으면 잎사귀를 아무리 다시 발급해도 살아나지 않는다.
                crate::expiry::log_expiry("client CA", ca);
            }
            Ok(ServerTransport::Tls(Box::new(material)))
        }
        (Some(_), None) => bail!("{ENV_CERT} is set but {ENV_KEY} is not — refusing to start"),
        (None, Some(_)) => bail!("{ENV_KEY} is set but {ENV_CERT} is not — refusing to start"),
        (None, None) => plaintext_or_refuse(),
    }
}

// 시그니처는 거절 판과 같아야 한다 — 호출부가 feature 를 알 필요가 없다.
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

/// 환경을 읽어 **클라이언트** TLS 재료를 만든다. CA 가 없으면 `None` —
/// 즉 평문으로 접속한다는 뜻이고, 그 판단은 호출부가 자기 표면의 규칙으로 한다.
///
/// # Errors
/// 파일을 읽을 수 없거나, 클라이언트 인증서와 키 중 하나만 설정된 경우.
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
    // 우리가 mTLS 로 제시하는 신원도 만료된다. 이쪽이 죽으면 화면이 아니라
    // **Solution → Fleet 이 끊긴다** — 증상이 더 조용하므로 더 말해 두어야 한다.
    if let Some((cert, _)) = &identity {
        crate::expiry::log_expiry("client certificate", cert);
    }
    Ok(Some(ClientTlsMaterial {
        ca_pem: read_pem(ENV_CA, &ca)?,
        identity,
    }))
}

// ── rustls ──────────────────────────────────────────────────────────────

/// 암호 백엔드를 **명시적으로** 고른다. 프로세스 기본 provider 에 기대면 다른
/// 크레이트(sqlx 등)가 무엇을 설치했는지에 따라 결과가 달라진다.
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

/// mTLS 인지 아닌지까지 반영한 rustls 서버 설정.
///
/// # Errors
/// PEM 이 깨졌거나, 인증서·키가 짝이 맞지 않거나, 클라이언트 CA 가 유효하지 않은 경우.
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

    // 브라우저가 HTTP/2 를 쓸 수 있게 알리고, HTTP/1.1 도 남긴다.
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// 상대 서버를 우리 CA 로 검증하는 rustls 클라이언트 설정. 신원이 있으면 제시한다.
///
/// tonic 은 자기 타입(`ClientTlsConfig`)으로 같은 일을 하므로 gRPC 호출부는 그쪽을
/// 쓴다. 이 함수는 **TLS 를 직접 말해야 하는 자리**(테스트·비-gRPC 클라이언트)용이다.
///
/// # Errors
/// PEM 이 깨졌거나 CA 가 신뢰 앵커로 쓸 수 없는 경우.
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

    // 판정 함수는 프로세스 환경을 읽으므로 테스트가 서로를 오염시킨다.
    // 순수한 부분(PEM 파싱·설정 조립)만 단위로 검증하고, 환경 판정은
    // `tests/policy.rs` 가 프로세스를 나눠 확인한다.

    #[test]
    fn empty_pem_is_rejected_rather_than_yielding_an_empty_chain() {
        let err = parse_certs(b"").unwrap_err().to_string();
        assert!(err.contains("no certificates"), "{err}");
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

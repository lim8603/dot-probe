//! gRPC 클라이언트가 Fleet 에 붙을 때의 TLS — Solution 과 order-sim 이 공유한다.
//!
//! 두 곳에 복제하면 언젠가 한 곳만 mTLS 를 쓰고 다른 한 곳은 안 쓰게 되고,
//! 그 상태에서 Fleet 이 클라이언트 인증서를 요구하면 **한쪽이 조용히 죽는다**.
//! B23(JWT 검증이 세 곳에 복제된 것)이 같은 실패의 앞선 사례다.

use anyhow::{Context, bail};
use tonic::transport::{Certificate, ClientTlsConfig, Endpoint, Identity};

/// 환경이 CA 를 주면 tonic 의 클라이언트 TLS 설정을, 아니면 `None` 을 만든다.
///
/// # Errors
/// PEM 파일을 읽을 수 없거나, 클라이언트 인증서와 키 중 하나만 설정된 경우.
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

/// gRPC 엔드포인트를 만들고, 환경이 TLS 재료를 주면 붙인다.
///
/// # Errors
/// URL 이 엔드포인트로 쓸 수 없거나, TLS 재료를 읽을 수 없거나, **TLS 를 설정해
/// 두고 `http://` 로 접속하려는 경우** — 후자를 통과시키면 인증서를 갖춰 놓고
/// 평문으로 나가면서 아무도 그 사실을 모른다.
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

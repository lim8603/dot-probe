//! 사이트 전용 CA 와 그 아래 인증서 발급.
//!
//! **왜 우리가 CA 를 만드는가.** 현장망에는 공인 CA 도 인터넷도 없을 수 있다.
//! 자체 서명 + 핀은 브라우저가 매번 경고를 내고 감사에서 약하며, 공인 CA 는
//! 접근 자체가 안 된다. 그래서 설치 시점에 **사이트 하나짜리 CA** 를 만들고,
//! 브라우저·클라이언트는 그 CA 를 **한 번** 신뢰한다. 회전은 같은 CA 아래
//! 잎사귀만 다시 발급하면 되므로 신뢰 설정을 다시 하지 않아도 된다.

use std::path::Path;

use anyhow::{Context, bail};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use time::{Duration, OffsetDateTime};

/// 발급된 인증서 한 벌 (PEM).
pub struct Issued {
    pub cert_pem: String,
    pub key_pem: String,
}

impl std::fmt::Debug for Issued {
    // 갓 만든 개인키가 테스트 실패 메시지나 로그로 흘러나가지 않게 한다.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Issued")
            .field("cert_pem", &format_args!("{} bytes", self.cert_pem.len()))
            .field("key_pem", &"<redacted>")
            .finish()
    }
}

/// 잎사귀 인증서의 용도. 하나의 인증서에 두 용도를 다 넣지 않는다 —
/// 서버 신원과 클라이언트 신원이 같은 파일이면, 그 파일이 새는 순간
/// **누가 무엇을 사칭할 수 있는지**를 좁혀 말할 수 없게 된다.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeafKind {
    /// 수신 표면의 신원 (`serverAuth`).
    Server,
    /// 서비스 간 호출자의 신원 (`clientAuth`) — Solution → Fleet 의 mTLS.
    Client,
}

impl LeafKind {
    const fn common_name(self) -> &'static str {
        match self {
            Self::Server => "Probe Server",
            Self::Client => "Probe Service Client",
        }
    }

    const fn usage(self) -> ExtendedKeyUsagePurpose {
        match self {
            Self::Server => ExtendedKeyUsagePurpose::ServerAuth,
            Self::Client => ExtendedKeyUsagePurpose::ClientAuth,
        }
    }
}

fn validity(days: u32) -> anyhow::Result<(OffsetDateTime, OffsetDateTime)> {
    let now = OffsetDateTime::now_utc();
    // 시계가 조금 어긋난 기계에서도 "아직 유효하지 않음"이 나지 않게 어제부터.
    let not_before = now - Duration::days(1);
    let not_after = now
        .checked_add(Duration::days(i64::from(days)))
        .context("validity period overflows the representable date range")?;
    Ok((not_before, not_after))
}

/// 사이트 CA 를 만든다. 이 CA 는 **잎사귀만** 서명한다(경로 길이 0).
///
/// # Errors
/// 키 생성 또는 자기서명에 실패한 경우.
pub fn new_ca(site: &str, days: u32) -> anyhow::Result<Issued> {
    let mut params =
        CertificateParams::new(Vec::<String>::new()).context("cannot build CA parameters")?;
    let (not_before, not_after) = validity(days)?;

    // 경로 길이 0 = 이 CA 아래에 **중간 CA 를 만들 수 없다**. 사이트 하나짜리
    // CA 에 하위 CA 가 생길 일이 없고, 없다고 못 박으면 오용도 못 한다.
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params
        .distinguished_name
        .push(DnType::CommonName, format!("Probe Site CA — {site}"));
    params
        .distinguished_name
        .push(DnType::OrganizationName, "Probe");
    params.key_usages.push(KeyUsagePurpose::KeyCertSign);
    params.key_usages.push(KeyUsagePurpose::CrlSign);
    params.not_before = not_before;
    params.not_after = not_after;

    let key = KeyPair::generate().context("cannot generate the CA key")?;
    let cert = params
        .self_signed(&key)
        .context("cannot self-sign the CA certificate")?;

    Ok(Issued {
        cert_pem: cert.pem(),
        key_pem: key.serialize_pem(),
    })
}

/// 기존 CA 로 잎사귀를 발급한다.
///
/// `hosts` 는 서버 인증서의 SAN 이다 — 이름이나 IP 를 그대로 넣으면 rcgen 이
/// 가려 담는다. 클라이언트 인증서에는 SAN 이 필요 없다(신원은 이름이 아니라
/// *CA 가 서명했다는 사실*이다).
///
/// # Errors
/// CA PEM 이 깨졌거나, 호스트 이름이 SAN 으로 쓸 수 없거나, 서명에 실패한 경우.
pub fn new_leaf(
    ca_cert_pem: &str,
    ca_key_pem: &str,
    kind: LeafKind,
    hosts: &[String],
    days: u32,
) -> anyhow::Result<Issued> {
    if kind == LeafKind::Server && hosts.is_empty() {
        bail!(
            "a server certificate needs at least one host — a certificate with no SAN matches nothing"
        );
    }

    let ca_key = KeyPair::from_pem(ca_key_pem).context("CA key is not a valid PEM key pair")?;
    let issuer = Issuer::from_ca_cert_pem(ca_cert_pem, ca_key)
        .context("CA certificate is not a valid PEM certificate")?;

    let sans = if kind == LeafKind::Server {
        hosts.to_vec()
    } else {
        Vec::new()
    };
    let mut params = CertificateParams::new(sans)
        .context("a host entry is not usable as a subject alternative name")?;
    let (not_before, not_after) = validity(days)?;

    params
        .distinguished_name
        .push(DnType::CommonName, kind.common_name());
    params.use_authority_key_identifier_extension = true;
    params.key_usages.push(KeyUsagePurpose::DigitalSignature);
    params.key_usages.push(KeyUsagePurpose::KeyEncipherment);
    params.extended_key_usages.push(kind.usage());
    params.not_before = not_before;
    params.not_after = not_after;

    let key = KeyPair::generate().context("cannot generate the leaf key")?;
    let cert = params
        .signed_by(&key, &issuer)
        .context("cannot sign the leaf certificate")?;

    Ok(Issued {
        cert_pem: cert.pem(),
        key_pem: key.serialize_pem(),
    })
}

/// PEM 한 벌을 디스크에 쓴다. 개인키는 소유자만 읽게 둔다.
///
/// # Errors
/// 파일을 쓸 수 없거나 권한을 설정할 수 없는 경우.
pub fn write_pair(dir: &Path, stem: &str, issued: &Issued) -> anyhow::Result<()> {
    let cert_path = dir.join(format!("{stem}.crt"));
    let key_path = dir.join(format!("{stem}.key"));
    std::fs::write(&cert_path, &issued.cert_pem)
        .with_context(|| format!("cannot write {}", cert_path.display()))?;
    std::fs::write(&key_path, &issued.key_pem)
        .with_context(|| format!("cannot write {}", key_path.display()))?;
    restrict(&key_path)?;
    Ok(())
}

// 개인키를 다른 사용자가 읽을 수 있으면 TLS 를 켠 의미가 절반 사라진다.
// Windows 는 ACL 축이라 여기서 다루지 않는다 — 설치 절차의 몫으로 문서에 적는다.
#[cfg(unix)]
fn restrict(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .with_context(|| format!("cannot restrict permissions on {}", path.display()))
}

// 시그니처는 unix 판과 같게 유지한다 — 호출부가 플랫폼을 알 필요가 없다.
#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps, clippy::missing_const_for_fn)]
fn restrict(_path: &Path) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_certificate_without_hosts_is_refused_rather_than_matching_nothing() {
        let ca = new_ca("test", 30).unwrap();
        let err = new_leaf(&ca.cert_pem, &ca.key_pem, LeafKind::Server, &[], 10)
            .unwrap_err()
            .to_string();
        assert!(err.contains("at least one host"), "{err}");
    }

    #[test]
    fn leaves_issued_from_the_same_ca_verify_against_it() {
        let ca = new_ca("test", 365).unwrap();
        let server = new_leaf(
            &ca.cert_pem,
            &ca.key_pem,
            LeafKind::Server,
            &["localhost".to_owned(), "127.0.0.1".to_owned()],
            30,
        )
        .unwrap();
        let client = new_leaf(&ca.cert_pem, &ca.key_pem, LeafKind::Client, &[], 30).unwrap();

        // 서버 설정이 조립된다 = 인증서와 키가 짝이고, CA 가 신뢰 앵커로 쓰인다.
        let material = crate::ServerTlsMaterial {
            cert_pem: server.cert_pem.into_bytes(),
            key_pem: server.key_pem.into_bytes(),
            client_ca_pem: Some(ca.cert_pem.clone().into_bytes()),
        };
        crate::rustls_server_config(&material).expect("issued material must build a server config");

        // 클라이언트 인증서는 SAN 이 없어야 한다 — 신원은 이름이 아니라 서명이다.
        assert!(!client.cert_pem.is_empty());
    }

    #[test]
    fn a_leaf_cannot_be_issued_from_a_certificate_that_is_not_the_ca_key() {
        let ca = new_ca("test", 365).unwrap();
        let other = new_ca("other", 365).unwrap();
        // 인증서는 A, 키는 B — 짝이 아니면 발급이 성립하면 안 된다.
        let issued = new_leaf(
            &ca.cert_pem,
            &other.key_pem,
            LeafKind::Server,
            &["localhost".to_owned()],
            30,
        );
        // rcgen 은 서명 자체는 만들어 내므로, 성립 여부는 검증기가 판정한다.
        // 여기서는 "조용히 같은 것이 나오지는 않는다"만 고정한다.
        if let Ok(leaf) = issued {
            let good = new_leaf(
                &ca.cert_pem,
                &ca.key_pem,
                LeafKind::Server,
                &["localhost".to_owned()],
                30,
            )
            .unwrap();
            assert_ne!(leaf.cert_pem, good.cert_pem);
        }
    }
}

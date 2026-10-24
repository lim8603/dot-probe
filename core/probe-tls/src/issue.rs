//! Issues a per-site CA and the certificates under it.
//!
//! Site networks may have neither internet nor a public CA, and self-signed pinned
//! certificates trigger browser warnings and fare poorly in audits. So installation
//! creates a CA for the one site, browsers and clients trust it once, and rotation
//! only reissues leaves under the same CA without touching trust settings.

use std::path::Path;

use anyhow::{Context, bail};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose, SanType,
};
use time::{Duration, OffsetDateTime};

/// An issued certificate and its private key, as PEM.
pub struct Issued {
    pub cert_pem: String,
    pub key_pem: String,
}

impl std::fmt::Debug for Issued {
    // Keeps a fresh private key out of test failure messages and logs.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Issued")
            .field("cert_pem", &format_args!("{} bytes", self.cert_pem.len()))
            .field("key_pem", &"<redacted>")
            .finish()
    }
}

/// Purpose of a leaf certificate.
///
/// A leaf never carries both purposes: if one file held both identities, a leak would
/// no longer tell who could impersonate what.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeafKind {
    /// Identity of a listener (`serverAuth`).
    Server,
    /// A service caller (`clientAuth`) that names no role. No service surface takes it;
    /// it stays for what only needs the site's signature.
    Client,
    /// A Solution server: `clientAuth` plus [`crate::ROLE_SOLUTION`].
    SolutionClient,
    /// A fleet server: `clientAuth` plus [`crate::ROLE_FLEET`].
    FleetClient,
    /// A host agent: `clientAuth` plus [`crate::ROLE_AGENT`].
    AgentClient,
    /// An order source: `clientAuth` plus [`crate::ROLE_ORDERS`].
    OrderClient,
}

impl LeafKind {
    const fn common_name(self) -> &'static str {
        match self {
            Self::Server => "Probe Server",
            Self::Client => "Probe Service Client",
            Self::SolutionClient => "Probe Solution Client",
            Self::FleetClient => "Probe Fleet Client",
            Self::AgentClient => "Probe Agent Client",
            Self::OrderClient => "Probe Order Client",
        }
    }

    /// The role a service caller's certificate names.
    const fn role(self) -> Option<&'static str> {
        match self {
            Self::Server | Self::Client => None,
            Self::SolutionClient => Some(crate::ROLE_SOLUTION),
            Self::FleetClient => Some(crate::ROLE_FLEET),
            Self::AgentClient => Some(crate::ROLE_AGENT),
            Self::OrderClient => Some(crate::ROLE_ORDERS),
        }
    }

    const fn usage(self) -> ExtendedKeyUsagePurpose {
        match self {
            Self::Server => ExtendedKeyUsagePurpose::ServerAuth,
            Self::Client
            | Self::SolutionClient
            | Self::FleetClient
            | Self::AgentClient
            | Self::OrderClient => ExtendedKeyUsagePurpose::ClientAuth,
        }
    }
}

fn validity(days: u32) -> anyhow::Result<(OffsetDateTime, OffsetDateTime)> {
    let now = OffsetDateTime::now_utc();
    // Start yesterday so slightly skewed clocks do not see "not yet valid".
    let not_before = now - Duration::days(1);
    let not_after = now
        .checked_add(Duration::days(i64::from(days)))
        .context("validity period overflows the representable date range")?;
    Ok((not_before, not_after))
}

/// Creates the site CA, which signs leaves only (path length 0).
///
/// # Errors
/// Key generation or self-signing fails.
pub fn new_ca(site: &str, days: u32) -> anyhow::Result<Issued> {
    let mut params =
        CertificateParams::new(Vec::<String>::new()).context("cannot build CA parameters")?;
    let (not_before, not_after) = validity(days)?;

    // Path length 0 forbids intermediate CAs; a site CA never needs one.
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

/// Issues a leaf certificate from an existing CA.
///
/// `hosts` become the SANs of a server certificate (names or IPs; rcgen sorts them).
/// Client certificates carry no host: their identity is the CA signature plus the role
/// their kind names.
///
/// # Errors
/// The CA PEM is malformed, a host is not a valid SAN, or signing fails.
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

    let sans = if kind == LeafKind::Server {
        hosts.to_vec()
    } else {
        Vec::new()
    };
    let mut params = CertificateParams::new(sans)
        .context("a host entry is not usable as a subject alternative name")?;
    if let Some(role) = kind.role() {
        params.subject_alt_names.push(SanType::URI(
            role.try_into().context("the role is not an IA5 string")?,
        ));
    }
    params
        .distinguished_name
        .push(DnType::CommonName, kind.common_name());

    sign_leaf(ca_cert_pem, ca_key_pem, params, kind.usage(), days)
}

/// The broker tenant of a robot: its UUID as 32 lowercase hex digits.
///
/// The conduit broker takes only alphanumeric tenant ids, so the hyphens of the usual
/// spelling go.
///
/// # Errors
/// `robot_id` is not a UUID.
pub fn robot_tenant(robot_id: &str) -> anyhow::Result<String> {
    let tenant: String = robot_id
        .trim()
        .chars()
        .filter(|c| *c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if tenant.len() != 32 || !tenant.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("`{robot_id}` is not a robot id — expected a UUID");
    }
    Ok(tenant)
}

/// Issues the client certificate of one robot, naming its broker tenant as the subject
/// Organization.
///
/// Every site service shares the CA, so a CA signature alone would let any robot read and
/// write the topics of every other. The conduit broker reads the Organization of a client
/// certificate and keeps the connection inside `/tenants/{organization}/`; a certificate
/// without one is refused. The tenant is [`robot_tenant`] of `robot_id`.
///
/// # Errors
/// `robot_id` is not a UUID, the CA PEM is malformed, or signing fails.
pub fn new_robot_leaf(
    ca_cert_pem: &str,
    ca_key_pem: &str,
    robot_id: &str,
    days: u32,
) -> anyhow::Result<Issued> {
    let tenant = robot_tenant(robot_id)?;
    let mut params = CertificateParams::new(Vec::<String>::new())
        .context("cannot build the robot certificate parameters")?;
    params
        .distinguished_name
        .push(DnType::CommonName, "Probe Robot");
    params
        .distinguished_name
        .push(DnType::OrganizationName, tenant);

    sign_leaf(
        ca_cert_pem,
        ca_key_pem,
        params,
        ExtendedKeyUsagePurpose::ClientAuth,
        days,
    )
}

/// Signs `params` as a leaf under the CA, for one extended key usage.
fn sign_leaf(
    ca_cert_pem: &str,
    ca_key_pem: &str,
    mut params: CertificateParams,
    usage: ExtendedKeyUsagePurpose,
    days: u32,
) -> anyhow::Result<Issued> {
    let ca_key = KeyPair::from_pem(ca_key_pem).context("CA key is not a valid PEM key pair")?;
    // rcgen signs with whatever key it is given; a mismatched key yields a leaf
    // no verifier accepts.
    let (_, ca_block) = x509_parser::pem::parse_x509_pem(ca_cert_pem.as_bytes())
        .context("CA certificate is not a valid PEM certificate")?;
    let ca_cert = ca_block
        .parse_x509()
        .context("CA certificate is not a valid X.509 certificate")?;
    if ca_cert.public_key().subject_public_key.data.as_ref() != ca_key.public_key_raw() {
        bail!("the CA key does not match the CA certificate");
    }
    let issuer = Issuer::from_ca_cert_pem(ca_cert_pem, ca_key)
        .context("CA certificate is not a valid PEM certificate")?;

    let (not_before, not_after) = validity(days)?;
    params.use_authority_key_identifier_extension = true;
    params.key_usages.push(KeyUsagePurpose::DigitalSignature);
    params.key_usages.push(KeyUsagePurpose::KeyEncipherment);
    params.extended_key_usages.push(usage);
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

/// Writes `<stem>.crt` and `<stem>.key` to `dir`, with the key readable by the owner only.
///
/// # Errors
/// A file cannot be written or its permissions cannot be set.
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

// A key readable by other users defeats half the point of TLS. Windows uses ACLs,
// which the installation procedure handles instead.
#[cfg(unix)]
fn restrict(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .with_context(|| format!("cannot restrict permissions on {}", path.display()))
}

// Same signature as the unix variant, so callers need not know the platform.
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

    fn der(pem: &str) -> rustls::pki_types::CertificateDer<'static> {
        rustls_pemfile::certs(&mut pem.as_bytes())
            .next()
            .expect("one certificate")
            .expect("valid PEM certificate")
    }

    /// Full path validation (signature, validity, key usage) of `leaf` under `ca`.
    fn verify_chain(ca: &Issued, leaf: &Issued, kind: LeafKind) -> Result<(), rustls::Error> {
        use rustls::client::danger::ServerCertVerifier;

        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let mut roots = rustls::RootCertStore::empty();
        roots.add(der(&ca.cert_pem))?;
        let roots = std::sync::Arc::new(roots);
        let now = rustls::pki_types::UnixTime::now();
        let end_entity = der(&leaf.cert_pem);
        if kind == LeafKind::Server {
            let verifier =
                rustls::client::WebPkiServerVerifier::builder_with_provider(roots, provider)
                    .build()
                    .expect("server verifier");
            let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
            verifier
                .verify_server_cert(&end_entity, &[], &name, &[], now)
                .map(|_| ())
        } else {
            let verifier =
                rustls::server::WebPkiClientVerifier::builder_with_provider(roots, provider)
                    .build()
                    .expect("client verifier");
            verifier
                .verify_client_cert(&end_entity, &[], now)
                .map(|_| ())
        }
    }

    #[test]
    fn issued_leaves_chain_to_their_ca_and_not_to_another() {
        let ca = new_ca("test", 365).unwrap();
        let other = new_ca("other", 365).unwrap();
        let hosts = ["localhost".to_owned()];
        for kind in [
            LeafKind::Server,
            LeafKind::Client,
            LeafKind::SolutionClient,
            LeafKind::FleetClient,
            LeafKind::AgentClient,
            LeafKind::OrderClient,
        ] {
            let leaf = new_leaf(&ca.cert_pem, &ca.key_pem, kind, &hosts, 30).unwrap();
            verify_chain(&ca, &leaf, kind).expect("leaf must chain to its CA");
            assert!(
                verify_chain(&other, &leaf, kind).is_err(),
                "{kind:?} leaf must not chain to an unrelated CA"
            );
        }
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

        // Building a server config proves the key matches and the CA works as a trust anchor.
        let material = crate::ServerTlsMaterial {
            cert_pem: server.cert_pem.into_bytes(),
            key_pem: server.key_pem.into_bytes(),
            client_ca_pem: Some(ca.cert_pem.clone().into_bytes()),
        };
        crate::rustls_server_config(&material).expect("issued material must build a server config");

        assert!(!client.cert_pem.is_empty());
    }

    /// The first Organization of the certificate's subject, as the broker reads it.
    fn organization(pem: &str) -> Option<String> {
        let (_, block) = x509_parser::pem::parse_x509_pem(pem.as_bytes()).expect("PEM");
        let cert = block.parse_x509().expect("X.509");
        cert.subject()
            .iter_organization()
            .next()
            .map(|org| org.as_str().expect("printable").to_owned())
    }

    #[test]
    fn a_robot_certificate_names_its_tenant_as_the_organization() {
        let ca = new_ca("test", 365).unwrap();
        let robot = new_robot_leaf(
            &ca.cert_pem,
            &ca.key_pem,
            "3F2A1B4C-5D6E-4F70-8A9B-0C1D2E3F4A5B",
            30,
        )
        .unwrap();

        assert_eq!(
            organization(&robot.cert_pem).as_deref(),
            Some("3f2a1b4c5d6e4f708a9b0c1d2e3f4a5b"),
            "the tenant is the id without hyphens, in lower case"
        );
        verify_chain(&ca, &robot, LeafKind::Client).expect("a robot leaf is a client certificate");
    }

    #[test]
    fn the_shared_client_certificate_names_no_tenant() {
        let ca = new_ca("test", 365).unwrap();
        let client = new_leaf(&ca.cert_pem, &ca.key_pem, LeafKind::Client, &[], 30).unwrap();
        assert_eq!(organization(&client.cert_pem), None);
    }

    #[test]
    fn a_robot_certificate_is_refused_for_an_id_that_is_not_a_uuid() {
        let ca = new_ca("test", 365).unwrap();
        for id in [
            "",
            "AMR-07",
            "3f2a1b4c5d6e4f708a9b0c1d2e3f4a5",
            "3f2a1b4c/5d6e4f708a9b0c1d2e3f4a5b",
        ] {
            let err = new_robot_leaf(&ca.cert_pem, &ca.key_pem, id, 30)
                .unwrap_err()
                .to_string();
            assert!(err.contains("not a robot id"), "{id:?}: {err}");
        }
    }

    #[test]
    fn a_leaf_cannot_be_issued_from_a_certificate_that_is_not_the_ca_key() {
        let ca = new_ca("test", 365).unwrap();
        let other = new_ca("other", 365).unwrap();
        // Certificate from one CA, key from another.
        let err = new_leaf(
            &ca.cert_pem,
            &other.key_pem,
            LeafKind::Server,
            &["localhost".to_owned()],
            30,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("does not match"), "{err}");
    }
}

//! Roles a client certificate carries, as URI subject alternative names.
//!
//! Every site service shares the CA, so a CA signature says only "one of ours". A caller
//! allowed to do more than the rest — a Solution server enrolling an agent — is told apart
//! by a role its certificate names.

use x509_parser::extensions::GeneralName;
use x509_parser::prelude::{FromDer as _, X509Certificate};

/// A Solution server: the one caller that commands agents and drives fleets.
pub const ROLE_SOLUTION: &str = "urn:probe:role:solution";
/// A fleet server: what calls the other fleet of its pair and Solution's fleet-signal
/// and witness surfaces.
pub const ROLE_FLEET: &str = "urn:probe:role:fleet";
/// A host agent: what reports its host's health to Solution and takes releases from it.
pub const ROLE_AGENT: &str = "urn:probe:role:agent";
/// An order source, such as the site's upstream system: what submits and cancels orders
/// at a fleet.
pub const ROLE_ORDERS: &str = "urn:probe:role:orders";

/// Whether the DER certificate names `role` among its URI subject alternative names.
/// Anything unparsable carries no role.
#[must_use]
pub fn carries_role(cert_der: &[u8], role: &str) -> bool {
    let Ok((_, cert)) = X509Certificate::from_der(cert_der) else {
        return false;
    };
    let Ok(Some(san)) = cert.subject_alternative_name() else {
        return false;
    };
    san.value
        .general_names
        .iter()
        .any(|name| matches!(name, GeneralName::URI(uri) if *uri == role))
}

/// The robot a DER client certificate belongs to: its broker tenant, the subject
/// Organization a robot certificate names (`issue::new_robot_leaf`). `None` for a
/// certificate that names no robot, such as a service caller's, and for anything
/// unparsable.
///
/// Reads the first Organization, as the conduit broker does, so the two never
/// take one certificate for different robots.
#[must_use]
pub fn robot_tenant_of(cert_der: &[u8]) -> Option<String> {
    let (_, cert) = X509Certificate::from_der(cert_der).ok()?;
    let tenant = cert.subject().iter_organization().next()?.as_str().ok()?;
    let is_tenant = tenant.len() == 32
        && tenant
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
    is_tenant.then(|| tenant.to_owned())
}

#[cfg(all(test, feature = "issue"))]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]
    use super::*;
    use crate::issue::{LeafKind, new_ca, new_leaf, new_robot_leaf};

    #[test]
    fn a_robot_certificate_names_its_tenant_and_no_other_does() {
        let ca = new_ca("test", 30).unwrap();
        let robot = new_robot_leaf(
            &ca.cert_pem,
            &ca.key_pem,
            "1B4E28BA-2FA1-11D2-883F-0016D3CCA427",
            7,
        )
        .unwrap();
        assert_eq!(
            robot_tenant_of(&der(&robot.cert_pem)).as_deref(),
            Some("1b4e28ba2fa111d2883f0016d3cca427")
        );
        for kind in [LeafKind::Client, LeafKind::SolutionClient, LeafKind::Server] {
            let other = new_leaf(
                &ca.cert_pem,
                &ca.key_pem,
                kind,
                &["localhost".to_owned()],
                7,
            )
            .unwrap();
            assert_eq!(robot_tenant_of(&der(&other.cert_pem)), None, "{kind:?}");
        }
        assert_eq!(robot_tenant_of(b"not a certificate"), None);
    }

    #[test]
    fn an_organization_that_is_not_a_tenant_names_no_robot() {
        let with = |organization: &str| {
            let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
            params
                .distinguished_name
                .push(rcgen::DnType::OrganizationName, organization);
            let key = rcgen::KeyPair::generate().unwrap();
            params.self_signed(&key).unwrap().der().to_vec()
        };
        let tenant = "1b4e28ba2fa111d2883f0016d3cca427";
        assert_eq!(robot_tenant_of(&with(tenant)).as_deref(), Some(tenant));
        assert_eq!(robot_tenant_of(&with("Probe Site")), None);
        assert_eq!(
            robot_tenant_of(&with("1B4E28BA2FA111D2883F0016D3CCA427")),
            None,
            "a tenant is lowercase"
        );
        assert_eq!(robot_tenant_of(&with(&tenant[..31])), None);
    }

    fn der(pem: &str) -> Vec<u8> {
        x509_parser::pem::parse_x509_pem(pem.as_bytes())
            .expect("PEM")
            .1
            .contents
    }

    #[test]
    fn each_service_client_carries_its_own_role_and_no_other() {
        let ca = new_ca("test", 30).unwrap();
        let issue = |kind| {
            new_leaf(
                &ca.cert_pem,
                &ca.key_pem,
                kind,
                &["localhost".to_owned()],
                7,
            )
        };
        let roles = [
            (LeafKind::SolutionClient, ROLE_SOLUTION),
            (LeafKind::FleetClient, ROLE_FLEET),
            (LeafKind::AgentClient, ROLE_AGENT),
            (LeafKind::OrderClient, ROLE_ORDERS),
        ];
        for (kind, role) in roles {
            let leaf = der(&issue(kind).unwrap().cert_pem);
            for (_, other) in roles {
                assert_eq!(
                    carries_role(&leaf, other),
                    other == role,
                    "{kind:?} {other}"
                );
            }
        }
        for kind in [LeafKind::Client, LeafKind::Server] {
            let other = der(&issue(kind).unwrap().cert_pem);
            for (_, role) in roles {
                assert!(!carries_role(&other, role), "{kind:?}");
            }
        }
        assert!(!carries_role(b"not a certificate", ROLE_SOLUTION));
    }
}

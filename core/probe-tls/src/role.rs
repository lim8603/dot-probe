//! Roles a client certificate carries, as URI subject alternative names.
//!
//! Every site service shares the CA, so a CA signature says only "one of ours". A caller
//! allowed to do more than the rest — a Solution server enrolling an agent — is told apart
//! by a role its certificate names.

use x509_parser::extensions::GeneralName;
use x509_parser::prelude::{FromDer as _, X509Certificate};

/// A Solution server: the one caller an agent takes an enrollment from.
pub const ROLE_SOLUTION: &str = "urn:probe:role:solution";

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

#[cfg(all(test, feature = "issue"))]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]
    use super::*;
    use crate::issue::{LeafKind, new_ca, new_leaf};

    fn der(pem: &str) -> Vec<u8> {
        x509_parser::pem::parse_x509_pem(pem.as_bytes())
            .expect("PEM")
            .1
            .contents
    }

    #[test]
    fn only_the_solution_client_carries_the_solution_role() {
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
        let solution = issue(LeafKind::SolutionClient).unwrap();
        assert!(carries_role(&der(&solution.cert_pem), ROLE_SOLUTION));
        for kind in [LeafKind::Client, LeafKind::Server] {
            let other = issue(kind).unwrap();
            assert!(
                !carries_role(&der(&other.cert_pem), ROLE_SOLUTION),
                "{kind:?}"
            );
        }
        assert!(!carries_role(b"not a certificate", ROLE_SOLUTION));
    }
}

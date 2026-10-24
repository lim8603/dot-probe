//! Who a gRPC surface takes calls from, judged by the certificate the caller presented.
//!
//! Every site certificate comes from the same CA — robots' too — so a completed mTLS
//! handshake says only "one of ours". A surface that only some callers may use says which
//! here, and every surface judges the same way.

use tonic::transport::server::{TcpConnectInfo, TlsConnectInfo};
use tonic::{Request, Status};

/// The callers a gRPC surface takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callers {
    /// Only a Solution server: its certificate names [`crate::ROLE_SOLUTION`]. For the
    /// surfaces that command hosts and fleets.
    Solution,
    /// Any service, never a robot. A robot speaks through the conduit broker and fetches
    /// bundles; on a service surface its certificate would let one robot's leaked key
    /// order the site about.
    Services,
}

/// The certificate a request's caller presented, as the connection saw it.
enum Presented<'a> {
    /// No TLS on the connection (a development build): nothing to judge.
    Plaintext,
    /// TLS without a client certificate: a loopback surface with no client CA.
    Nothing,
    /// The leaf certificate, DER.
    Leaf(&'a [u8]),
}

/// Why `presented` is not among `callers`, or `None` when it is.
fn judge(presented: &Presented<'_>, callers: Callers) -> Option<String> {
    match (callers, presented) {
        (_, Presented::Plaintext) | (Callers::Services, Presented::Nothing) => None,
        (Callers::Solution, Presented::Nothing) => Some(format!(
            "only a Solution server calls this surface: the caller presented no certificate \
             naming {}",
            crate::ROLE_SOLUTION
        )),
        (Callers::Solution, Presented::Leaf(leaf)) => {
            (!crate::carries_role(leaf, crate::ROLE_SOLUTION)).then(|| {
                format!(
                    "only a Solution server calls this surface: the caller's certificate does \
                     not name {}",
                    crate::ROLE_SOLUTION
                )
            })
        }
        (Callers::Services, Presented::Leaf(leaf)) => crate::robot_tenant_of(leaf).map(|tenant| {
            format!("a robot's certificate (tenant {tenant}) does not call service surfaces")
        }),
    }
}

/// `PERMISSION_DENIED` when `request`'s caller is not among `callers`. Over plaintext (a
/// development build) there is no certificate to judge and every call passes.
#[must_use]
pub fn refusal<T>(request: &Request<T>, callers: Callers) -> Option<Status> {
    let Some(tls) = request.extensions().get::<TlsConnectInfo<TcpConnectInfo>>() else {
        return judge(&Presented::Plaintext, callers).map(Status::permission_denied);
    };
    let certs = tls.peer_certs();
    let presented = match certs.as_deref().and_then(|certs| certs.first()) {
        Some(leaf) => Presented::Leaf(leaf.as_ref()),
        None => Presented::Nothing,
    };
    judge(&presented, callers).map(Status::permission_denied)
}

/// [`refusal`] as an interceptor, for
/// `tonic::service::interceptor::InterceptedService::new(service, admit(callers))`: every
/// method of the service is judged, including ones added later.
pub fn admit(
    callers: Callers,
) -> impl FnMut(Request<()>) -> Result<Request<()>, Status> + Clone + Send + Sync + 'static {
    #[allow(
        clippy::result_large_err,
        reason = "tonic's interceptor signature returns a bare Status"
    )]
    move |request: Request<()>| match refusal(&request, callers) {
        Some(status) => {
            tracing::warn!(?callers, reason = status.message(), "gRPC call refused");
            Err(status)
        }
        None => Ok(request),
    }
}

#[cfg(all(test, feature = "issue"))]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::{Callers, Presented, judge};
    use crate::issue::{LeafKind, new_ca, new_leaf, new_robot_leaf};

    const ROBOT: &str = "1B4E28BA-2FA1-11D2-883F-0016D3CCA427";

    fn der(pem: &str) -> Vec<u8> {
        rustls_pemfile::certs(&mut pem.as_bytes())
            .next()
            .unwrap()
            .unwrap()
            .to_vec()
    }

    #[test]
    fn solution_surfaces_take_only_the_solution_certificate() {
        let ca = new_ca("test", 30).unwrap();
        let leaf = |kind| {
            der(&new_leaf(&ca.cert_pem, &ca.key_pem, kind, &[], 30)
                .unwrap()
                .cert_pem)
        };
        let solution = leaf(LeafKind::SolutionClient);
        let client = leaf(LeafKind::Client);
        let robot = der(&new_robot_leaf(&ca.cert_pem, &ca.key_pem, ROBOT, 30)
            .unwrap()
            .cert_pem);
        assert_eq!(judge(&Presented::Leaf(&solution), Callers::Solution), None);
        assert!(judge(&Presented::Leaf(&client), Callers::Solution).is_some());
        assert!(judge(&Presented::Leaf(&robot), Callers::Solution).is_some());
        assert!(judge(&Presented::Nothing, Callers::Solution).is_some());
        assert_eq!(judge(&Presented::Plaintext, Callers::Solution), None);
    }

    #[test]
    fn service_surfaces_refuse_only_robots() {
        let ca = new_ca("test", 30).unwrap();
        for kind in [LeafKind::Client, LeafKind::SolutionClient] {
            let service = der(&new_leaf(&ca.cert_pem, &ca.key_pem, kind, &[], 30)
                .unwrap()
                .cert_pem);
            assert_eq!(
                judge(&Presented::Leaf(&service), Callers::Services),
                None,
                "{kind:?}"
            );
        }
        let robot = der(&new_robot_leaf(&ca.cert_pem, &ca.key_pem, ROBOT, 30)
            .unwrap()
            .cert_pem);
        let refused = judge(&Presented::Leaf(&robot), Callers::Services).unwrap();
        assert!(
            refused.contains("1b4e28ba2fa111d2883f0016d3cca427"),
            "{refused}"
        );
        assert_eq!(judge(&Presented::Nothing, Callers::Services), None);
        assert_eq!(judge(&Presented::Plaintext, Callers::Services), None);
    }
}

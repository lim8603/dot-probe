//! Who a gRPC surface takes calls from, judged by the certificate the caller presented.
//!
//! Every site certificate comes from the same CA — robots' too — so a completed mTLS
//! handshake says only "one of ours". Each service surface takes one kind of caller, told
//! apart by the role its certificate names (a URI subject alternative name), and every
//! surface judges the same way. A leaked key then speaks only for its own kind: a robot
//! PC's agent key reports health, it does not submit orders or beat for a fleet.

use tonic::transport::server::{TcpConnectInfo, TlsConnectInfo};
use tonic::{Request, Status};

/// The one kind of caller a gRPC surface takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callers {
    /// A Solution server ([`crate::ROLE_SOLUTION`]): what commands hosts and drives fleets.
    Solution,
    /// A fleet server ([`crate::ROLE_FLEET`]): the other fleet of a pair, and what signals
    /// Solution and holds its witness lease.
    Fleet,
    /// A host agent ([`crate::ROLE_AGENT`]): what reports health and takes releases.
    Agent,
    /// An order source ([`crate::ROLE_ORDERS`]): what submits and cancels orders.
    Orders,
}

impl Callers {
    const fn role(self) -> &'static str {
        match self {
            Self::Solution => crate::ROLE_SOLUTION,
            Self::Fleet => crate::ROLE_FLEET,
            Self::Agent => crate::ROLE_AGENT,
            Self::Orders => crate::ROLE_ORDERS,
        }
    }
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
    let role = callers.role();
    match presented {
        Presented::Plaintext => None,
        Presented::Nothing => Some(format!(
            "this surface takes only a certificate naming {role}: the caller presented none"
        )),
        Presented::Leaf(leaf) if crate::carries_role(leaf, role) => None,
        Presented::Leaf(leaf) => Some(match crate::robot_tenant_of(leaf) {
            Some(tenant) => format!(
                "this surface takes only a certificate naming {role}: the caller's is robot \
                 {tenant}'s"
            ),
            None => format!(
                "this surface takes only a certificate naming {role}: the caller's does not \
                 (a certificate issued before roles is reissued with probe-cert-issue --reissue)"
            ),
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

    /// Each surface takes its own kind of caller and no other: not another role, not a
    /// certificate without one, not a robot's, not a connection without a certificate.
    #[test]
    fn each_surface_takes_only_the_role_it_names() {
        let ca = new_ca("test", 30).unwrap();
        let leaf = |kind| {
            der(&new_leaf(&ca.cert_pem, &ca.key_pem, kind, &[], 30)
                .unwrap()
                .cert_pem)
        };
        let surfaces = [
            (Callers::Solution, LeafKind::SolutionClient),
            (Callers::Fleet, LeafKind::FleetClient),
            (Callers::Agent, LeafKind::AgentClient),
            (Callers::Orders, LeafKind::OrderClient),
        ];
        let robot = der(&new_robot_leaf(&ca.cert_pem, &ca.key_pem, ROBOT, 30)
            .unwrap()
            .cert_pem);
        let roleless = leaf(LeafKind::Client);
        for (callers, own) in surfaces {
            for (_, kind) in surfaces {
                let presented = leaf(kind);
                assert_eq!(
                    judge(&Presented::Leaf(&presented), callers).is_none(),
                    kind == own,
                    "{callers:?} given {kind:?}"
                );
            }
            let refused = judge(&Presented::Leaf(&robot), callers).unwrap();
            assert!(
                refused.contains("1b4e28ba2fa111d2883f0016d3cca427"),
                "{refused}"
            );
            let refused = judge(&Presented::Leaf(&roleless), callers).unwrap();
            assert!(refused.contains("--reissue"), "{refused}");
            assert!(judge(&Presented::Nothing, callers).is_some());
            assert_eq!(judge(&Presented::Plaintext, callers), None);
        }
    }
}

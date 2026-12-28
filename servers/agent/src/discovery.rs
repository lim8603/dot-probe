//! Discovery: deciding what to answer.
//!
//! The sockets are in `crate::net`. Only the decisions, testable without a network, are
//! here.
//!
//! # Who judges
//!
//! The agent answers any query it can read, even when the query's protocol version differs
//! from its own. It puts its own version in the reply and leaves the receiver to decide
//! whether to accept it.
//!
//! The other way round (the agent ignoring versions it does not know), a new Solution would
//! never see an old agent, and the old agent is exactly the one that needs updating.
//! Leaving the judgement to the newer side avoids that dead end.
//!
//! Only unreadable queries are dropped; there is not even a nonce to echo then.

use crate::identity::AgentIdentity;

/// What this host sends back in answer to a query.
///
/// The conversion to proto is in `crate::net`, so this type builds without protoc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    /// Identity of this host.
    pub identity: AgentIdentity,
    /// Echoed unchanged from the query. Empty on the mDNS path, which has no query.
    pub nonce: String,
    /// Version of the discovery contract this agent speaks.
    pub protocol_version: u32,
}

/// A query that was read successfully.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// The contract version the querier speaks. It does not decide whether to answer (see the
    /// module docs).
    pub protocol_version: u32,
    /// Marker for this round.
    pub nonce: String,
}

/// Builds the reply to one query.
#[must_use]
pub fn answer(identity: &AgentIdentity, probe: &Probe) -> Announcement {
    Announcement {
        identity: identity.clone(),
        nonce: probe.nonce.clone(),
        protocol_version: crate::PROTOCOL_VERSION,
    }
}

/// Builds an unsolicited announcement (mDNS). There is no nonce to echo.
#[must_use]
pub fn advertise(identity: &AgentIdentity) -> Announcement {
    Announcement {
        identity: identity.clone(),
        nonce: String::new(),
        protocol_version: crate::PROTOCOL_VERSION,
    }
}

/// Service type advertised over mDNS.
pub const SERVICE_TYPE: &str = "_probe-agent._tcp.local.";

/// Keys of the mDNS TXT record.
///
/// Keys are human-readable. Folding the same content into one protobuf field would rule out
/// drift entirely, but then site tools such as `dns-sd -B` would show only opaque bytes, and
/// the tooling that ADR-047 counts as a strength of mDNS would be lost at exactly that point.
///
/// These constants are duplicated on the Solution side (`entities::agent_discovery`) to
/// avoid a runtime dependency between server crates. Solution's suite reads this module as
/// a dev-dependency and asserts the values match, so the copy stays but cannot diverge.
pub mod txt {
    /// Identifier persisted on the host.
    pub const AGENT_ID: &str = "id";
    /// Name an operator recognises.
    pub const HOST_NAME: &str = "host";
    /// Version of the agent binary.
    pub const AGENT_VERSION: &str = "ver";
    /// Platform.
    pub const OS: &str = "os";
    /// Version of the discovery contract.
    pub const PROTOCOL_VERSION: &str = "proto";
}

/// Converts an announcement to TXT properties.
#[must_use]
pub fn to_txt(a: &Announcement) -> Vec<(&'static str, String)> {
    vec![
        (txt::AGENT_ID, a.identity.agent_id.to_string()),
        (txt::HOST_NAME, a.identity.host_name.clone()),
        (txt::AGENT_VERSION, a.identity.agent_version.clone()),
        (txt::OS, a.identity.os.clone()),
        (txt::PROTOCOL_VERSION, a.protocol_version.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::{Probe, advertise, answer};
    use crate::PROTOCOL_VERSION;
    use crate::identity::AgentIdentity;
    use uuid::Uuid;

    fn identity() -> AgentIdentity {
        AgentIdentity::new(Uuid::nil(), "host-a".to_owned(), 47412)
    }

    #[test]
    fn the_nonce_comes_back_unchanged() {
        let probe = Probe {
            protocol_version: PROTOCOL_VERSION,
            nonce: "round-7".to_owned(),
        };
        assert_eq!(answer(&identity(), &probe).nonce, "round-7");
    }

    #[test]
    fn an_unknown_probe_version_still_gets_an_answer() {
        // If an old agent is invisible to a new Solution, the side that needs the update is
        // never found. The receiver does the judging.
        let probe = Probe {
            protocol_version: PROTOCOL_VERSION + 99,
            nonce: "future".to_owned(),
        };
        let reply = answer(&identity(), &probe);
        assert_eq!(reply.nonce, "future");
        assert_eq!(
            reply.protocol_version, PROTOCOL_VERSION,
            "the reply must carry our version so the receiver can judge"
        );
    }

    #[test]
    fn advertising_carries_no_nonce() {
        assert!(advertise(&identity()).nonce.is_empty());
    }
}

//! `probe-agent`: the delegate that runs once on every host.
//!
//! A delegate, not an errand runner. Upward it takes delegation from Solution; downward it
//! commands and queries the software it manages on the strength of that delegation. Three
//! business rules already state that character: it never proceeds when safety is not met
//! (BR-AGT-01, a veto), it rolls back on its own when a health check fails (BR-AGT-02), and
//! it re-verifies the signature itself right before installing (ADR-047: it installs because
//! the signature is valid, not because it trusts the sender).
//!
//! So it finishes what it was delegated even when the link upward drops: if Solution
//! disappears mid-install, the agent still completes the rollback and reports later.
//!
//! # Discovery is only the entrance
//!
//! The body of this crate is the coordination layer; discovery is how a host gets into it.
//! If discovery were all, `systemd` would have been enough.
//!
//! # Layers
//!
//! The pure modules (and the decision parts of [`identity`] and [`discovery`]) build
//! without the `serve` feature: no sockets, no protoc. tonic, UDP and process launch all sit
//! behind the feature, so *which queries to answer* is testable without a network.

#![deny(missing_docs)]

pub mod autostart;
pub mod discovery;
pub mod enrollment;
#[cfg(feature = "serve")]
pub mod exec;
pub mod files;
pub mod health;
pub mod hostinfo;
pub mod identity;
#[cfg(feature = "serve")]
pub mod install;
pub mod manifest;
pub mod oom;
pub mod peers;
#[cfg(feature = "serve")]
pub mod reporting;
pub mod restart;
#[cfg(feature = "serve")]
pub mod spawn_busy;
pub mod store;
pub mod supervise;
pub mod timesvc;
pub mod trust;

#[cfg(feature = "serve")]
pub mod control;
#[cfg(feature = "serve")]
pub mod mdns;
#[cfg(feature = "serve")]
pub mod net;
#[cfg(feature = "serve")]
pub mod solution_link;
#[cfg(feature = "serve")]
pub mod stage;

/// Contract version of the discovery payload.
///
/// A receiver uses it to keep a reply it cannot read, with the reason, instead of dropping
/// it silently: a host that is not seen and a host that cannot be read are entirely
/// different events for an operator.
pub const PROTOCOL_VERSION: u32 = 1;

/// Default UDP port the agent listens on for discovery queries.
///
/// Below the ephemeral range (49152 and up, and 32768 and up on Linux). Overridable by
/// environment because site firewalls sometimes open only a narrow range. See ADR-057.
pub const DEFAULT_DISCOVERY_PORT: u16 = 27411;

/// Default port `AgentControlService` listens on.
pub const DEFAULT_CONTROL_PORT: u16 = 27412;

/// Upper bound on a UDP payload. A discovery reply larger than this gets fragmented,
/// and some sites silently drop fragments; the bound makes growth fail where it happens.
pub const MAX_DATAGRAM_BYTES: usize = 1200;

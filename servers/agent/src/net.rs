//! Sockets and proto, behind the `serve` feature.
//!
//! [`crate::discovery`] decides *what to answer*; this module puts it on the wire.

use std::io;
use std::net::SocketAddr;

use probe_proto::agent as pb;
use prost::Message as _;
use tokio::net::UdpSocket;

use crate::discovery::{Announcement, Probe, answer};
use crate::enrollment::Enrollment;
use crate::identity::AgentIdentity;
use crate::{MAX_DATAGRAM_BYTES, PROTOCOL_VERSION};

/// Converts a discovery reply to its wire form.
#[must_use]
pub fn announcement_to_proto(a: &Announcement) -> pb::AgentAnnouncement {
    pb::AgentAnnouncement {
        agent_id: a.identity.agent_id.to_string(),
        host_name: a.identity.host_name.clone(),
        control_port: u32::from(a.identity.control_port),
        agent_version: a.identity.agent_version.clone(),
        os: a.identity.os.clone(),
        protocol_version: a.protocol_version,
        nonce: a.nonce.clone(),
        owner_server_id: String::new(),
        owner_server_name: String::new(),
    }
}

/// Reads a query. `None` when unreadable; there is not even a nonce to echo then.
#[must_use]
pub fn probe_from_bytes(bytes: &[u8]) -> Option<Probe> {
    pb::AgentProbe::decode(bytes).ok().map(|p| Probe {
        protocol_version: p.protocol_version,
        nonce: p.nonce,
    })
}

/// Builds a query, as the discovering side sends it.
#[must_use]
pub fn probe_bytes(nonce: &str) -> Vec<u8> {
    pb::AgentProbe {
        protocol_version: PROTOCOL_VERSION,
        nonce: nonce.to_owned(),
    }
    .encode_to_vec()
}

/// Listens for UDP discovery queries and answers them. Never returns normally.
///
/// # Errors
///
/// When the socket cannot be opened. Read and write failures do not end the loop: if one
/// ICMP rejection made the agent invisible for good, someone would have to go on site to
/// fix it.
pub async fn serve_discovery(
    identity: AgentIdentity,
    enrollment: std::sync::Arc<Enrollment>,
    port: u16,
) -> io::Result<()> {
    let socket = bind_discovery(port)?;
    tracing::info!(port, "agent: listening for discovery probes");
    serve_discovery_enrolled(socket, identity, enrollment).await
}

/// Opens the discovery socket on every interface, with broadcast on.
///
/// Not inheritable: a program the agent starts would otherwise keep the port open after
/// the agent ends, and the agent could not start again while that program runs.
///
/// # Errors
///
/// When the socket cannot be opened or bound.
pub fn bind_discovery(port: u16) -> io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    // socket2 opens sockets non-inheritable on every OS.
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_broadcast(true)?;
    socket.bind(&SocketAddr::from(([0, 0, 0, 0], port)).into())?;
    socket.set_nonblocking(true)?;
    UdpSocket::from_std(socket.into())
}

/// Runs [`serve_discovery`] on a socket that is already open.
///
/// Taking the socket from outside is not only for tests: some deployments open it with
/// privileges and hand it over. And tests must be able to pick a free port so they do not
/// collide with other runs.
///
/// # Errors
///
/// Does not return. Read and write failures do not end the loop.
pub async fn serve_discovery_on(socket: UdpSocket, identity: AgentIdentity) -> io::Result<()> {
    serve_discovery_enrolled(
        socket,
        identity,
        std::sync::Arc::new(Enrollment::in_memory()),
    )
    .await
}

/// [`serve_discovery_on`], answering with the server this host is enrolled with.
///
/// # Errors
///
/// Does not return. Read and write failures do not end the loop.
pub async fn serve_discovery_enrolled(
    socket: UdpSocket,
    identity: AgentIdentity,
    enrollment: std::sync::Arc<Enrollment>,
) -> io::Result<()> {
    let mut buf = vec![0_u8; MAX_DATAGRAM_BYTES];
    loop {
        let (len, from) = match socket.recv_from(&mut buf).await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(error = %e, "agent: discovery recv failed");
                continue;
            }
        };
        let Some(probe) = probe_from_bytes(&buf[..len]) else {
            tracing::debug!(%from, len, "agent: unreadable discovery probe, ignored");
            continue;
        };
        let mut reply = announcement_to_proto(&answer(&identity, &probe));
        if let Some(owner) = enrollment.owner() {
            reply.owner_server_id = owner.server_id;
            reply.owner_server_name = owner.server_name;
        }
        let payload = reply.encode_to_vec();
        if payload.len() > MAX_DATAGRAM_BYTES {
            // Fragmented replies vanish silently on some sites; log it where it happens.
            tracing::error!(
                bytes = payload.len(),
                limit = MAX_DATAGRAM_BYTES,
                "agent: discovery reply exceeds the datagram budget"
            );
        }
        if let Err(e) = socket.send_to(&payload, from).await {
            tracing::warn!(%from, error = %e, "agent: discovery reply failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{announcement_to_proto, probe_bytes, probe_from_bytes};
    use crate::discovery::{advertise, answer};
    use crate::identity::AgentIdentity;
    use crate::{MAX_DATAGRAM_BYTES, PROTOCOL_VERSION};
    use prost::Message as _;
    use uuid::Uuid;

    fn identity() -> AgentIdentity {
        AgentIdentity::new(
            Uuid::new_v4(),
            "a-rather-long-host-name-01".to_owned(),
            47412,
        )
    }

    #[test]
    fn a_probe_survives_the_round_trip() {
        let parsed = probe_from_bytes(&probe_bytes("round-1")).expect("readable");
        assert_eq!(parsed.nonce, "round-1");
        assert_eq!(parsed.protocol_version, PROTOCOL_VERSION);
    }

    #[test]
    fn garbage_is_not_a_probe() {
        // Protobuf is lenient and can read short garbage as an empty message. These bytes are
        // not a valid message; for the rest, the receiver filters by nonce.
        assert!(probe_from_bytes(&[0xff, 0xff, 0xff, 0xff]).is_none());
    }

    #[test]
    fn a_reply_fits_in_one_datagram() {
        let probe = super::Probe {
            protocol_version: PROTOCOL_VERSION,
            nonce: "x".repeat(64),
        };
        let bytes = announcement_to_proto(&answer(&identity(), &probe)).encode_to_vec();
        assert!(
            bytes.len() <= MAX_DATAGRAM_BYTES,
            "discovery reply is {} bytes; fragmented replies vanish silently on some sites",
            bytes.len()
        );
    }

    #[test]
    fn advertising_encodes_without_a_nonce() {
        let wire = announcement_to_proto(&advertise(&identity()));
        assert!(wire.nonce.is_empty());
        assert_eq!(wire.control_port, 47412);
    }
}

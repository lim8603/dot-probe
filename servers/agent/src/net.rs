//! 소켓과 proto — `serve` feature 뒤.
//!
//! [`crate::discovery`] 가 *무엇을 답할지* 정하고, 여기서 *그것을 전선에 올린다*.

use std::io;
use std::net::SocketAddr;

use probe_proto::agent as pb;
use prost::Message as _;
use tokio::net::UdpSocket;

use crate::discovery::{Announcement, Probe, answer};
use crate::identity::AgentIdentity;
use crate::{MAX_DATAGRAM_BYTES, PROTOCOL_VERSION};

/// 발견 응답을 전선 형식으로.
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
    }
}

/// 질의를 읽는다. 읽을 수 없으면 `None` — 그때는 되돌릴 nonce 조차 없다.
#[must_use]
pub fn probe_from_bytes(bytes: &[u8]) -> Option<Probe> {
    pb::AgentProbe::decode(bytes).ok().map(|p| Probe {
        protocol_version: p.protocol_version,
        nonce: p.nonce,
    })
}

/// 질의를 만든다 — 발견하는 쪽(Solution)과 통합 테스트가 쓴다.
#[must_use]
pub fn probe_bytes(nonce: &str) -> Vec<u8> {
    pb::AgentProbe {
        protocol_version: PROTOCOL_VERSION,
        nonce: nonce.to_owned(),
    }
    .encode_to_vec()
}

/// UDP 발견 질의를 듣고 답한다. 반환하지 않는다.
///
/// # Errors
///
/// 소켓을 열 수 없을 때. 읽기·쓰기 실패는 **루프를 끝내지 않는다** — 한 번의
/// ICMP 거부로 agent 가 영영 안 보이게 되면, 고치러 사람이 현장에 가야 한다.
pub async fn serve_discovery(identity: AgentIdentity, port: u16) -> io::Result<()> {
    let socket = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], port))).await?;
    socket.set_broadcast(true)?;
    tracing::info!(port, "agent: listening for discovery probes");
    serve_discovery_on(socket, identity).await
}

/// 이미 열린 소켓 위에서 [`serve_discovery`] 를 돈다.
///
/// 포트를 밖에서 정할 수 있어야 하는 이유는 시험 때문만이 아니다 — 현장에서
/// 소켓을 특권으로 열어 넘겨주는 배치가 있다. 그리고 시험은 **비어 있는 포트를
/// 고를 수 있어야** 다른 실행과 부딪히지 않는다.
///
/// # Errors
///
/// 되돌아오지 않는다. 읽기·쓰기 실패는 루프를 끝내지 않는다.
pub async fn serve_discovery_on(socket: UdpSocket, identity: AgentIdentity) -> io::Result<()> {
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
        let payload = announcement_to_proto(&answer(&identity, &probe)).encode_to_vec();
        if payload.len() > MAX_DATAGRAM_BYTES {
            // 단편화된 응답은 일부 현장에서 조용히 사라진다. 커지려 할 때
            // 그 자리에서 보이게 남긴다.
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
        // 프로토버프는 관대해서 짧은 쓰레기를 빈 메시지로 읽을 수 있다. 여기서
        // 지키는 것은 "터지지 않는다"이고, 걸러 내는 판단은 받는 쪽이 nonce 로 한다.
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
            "발견 응답 {}바이트 — 단편화되면 일부 현장에서 조용히 사라진다",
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

//! The network between a simulated robot and its fleet's broker, which the simulator
//! can cut: `fleet_link_lost`, a cause on the link rather than in the robot. See
//! ADR-101.
//!
//! The robot dials a relay on the broker's own loopback host at another port, and
//! the relay passes the bytes through untouched, mutual TLS included: the robot's
//! fleet link is the product's, with nothing in it that knows it is simulated.
//! While the robot's [`LinkCause`] reads disconnected, the relay drops every
//! connection it carries and closes each new one as it comes, as a cut cable does;
//! the robot's own reconnects find their way again once the link is fixed.
//!
//! Only a broker on a loopback host is relayed: the robot checks the broker's
//! certificate against the host it dials, and the relay can stand in on that host
//! only when it is this machine's.

use std::time::Duration;

use probe_device_link_virtual::{LinkCause, LinkState};
use tokio::net::{TcpListener, TcpStream};

/// How often a carried connection looks at the link.
const WATCH: Duration = Duration::from_millis(100);

/// Whether `host` names this machine, so a relay can stand in on it.
#[must_use]
pub fn is_loopback(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}

/// Starts relaying a listener on `host` to `upstream`, cut while `link` reads
/// disconnected. Returns the port it listens on.
///
/// # Errors
/// The listener cannot be bound.
pub async fn start(host: &str, upstream: (String, u16), link: LinkCause) -> std::io::Result<u16> {
    let listener = TcpListener::bind((host.trim_matches(['[', ']']), 0)).await?;
    let port = listener.local_addr()?.port();
    tokio::spawn(async move {
        loop {
            let Ok((inbound, _)) = listener.accept().await else {
                continue;
            };
            if link.state() == LinkState::Disconnected {
                drop(inbound);
                continue;
            }
            tokio::spawn(carry(inbound, upstream.clone(), link.clone()));
        }
    });
    Ok(port)
}

/// Passes one connection through until either side closes it or the link is cut.
async fn carry(mut inbound: TcpStream, (host, port): (String, u16), link: LinkCause) {
    let Ok(mut outbound) = TcpStream::connect((host.as_str(), port)).await else {
        return;
    };
    let cut = async {
        while link.state() != LinkState::Disconnected {
            tokio::time::sleep(WATCH).await;
        }
    };
    tokio::select! {
        _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound) => {}
        () = cut => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// An upstream that echoes each connection back.
    async fn echo() -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0_u8; 64];
                    while let Ok(n) = stream.read(&mut buf).await {
                        if n == 0 || stream.write_all(&buf[..n]).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
        port
    }

    /// Whether a round trip through `port` comes back.
    async fn round_trip(stream: &mut TcpStream) -> bool {
        if stream.write_all(b"ping").await.is_err() {
            return false;
        }
        let mut buf = [0_u8; 4];
        matches!(
            tokio::time::timeout(Duration::from_secs(2), stream.read_exact(&mut buf)).await,
            Ok(Ok(_))
        ) && &buf == b"ping"
    }

    #[tokio::test]
    async fn a_relay_carries_the_link_and_a_cut_drops_it_until_fixed() {
        let upstream = echo().await;
        let link = LinkCause::default();
        let port = start("127.0.0.1", ("127.0.0.1".into(), upstream), link.clone())
            .await
            .unwrap();

        let mut carried = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert!(round_trip(&mut carried).await, "carried");

        link.set(LinkState::Disconnected);
        tokio::time::sleep(WATCH * 3).await;
        assert!(!round_trip(&mut carried).await, "dropped by the cut");
        let mut refused = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert!(!round_trip(&mut refused).await, "no new link gets through");

        link.set(LinkState::Up);
        let mut again = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert!(round_trip(&mut again).await, "through again once fixed");
    }

    #[test]
    fn only_this_machine_is_relayed() {
        for host in ["localhost", "127.0.0.1", "::1", "[::1]"] {
            assert!(is_loopback(host), "{host}");
        }
        for host in ["10.0.0.5", "fleet-a.site", "0.0.0.0"] {
            assert!(!is_loopback(host), "{host}");
        }
    }
}

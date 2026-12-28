//! The network between a simulated robot and its fleet's broker, which the simulator
//! can cut: `fleet_link_lost`, a cause on the link rather than in the robot. See
//! ADR-101.
//!
//! The robot dials a relay on the broker's own loopback host at another port, and
//! the relay passes the bytes through untouched, mutual TLS included: the robot's
//! fleet link is the product's, with nothing in it that knows it is simulated.
//! While the robot's [`LinkCause`] reads disconnected, the relay drops every
//! connection it carries and closes each new one as it comes, as a cut cable does;
//! the robot's own reconnects find their way again once the link is fixed. While
//! it reads silent, the relay keeps every connection and takes new ones but passes
//! nothing either way, as a wireless link that fades does. While only its way down
//! to the robot reads silent, the robot's own bytes pass and the broker's are held.
//!
//! Only a broker on a loopback host is relayed: the robot checks the broker's
//! certificate against the host it dials, and the relay can stand in on that host
//! only when it is this machine's.

use std::time::Duration;

use probe_device_link_virtual::{LinkCause, LinkState};
use probe_robot_server::causes::FleetLink;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};

/// How often a carried connection looks at the link.
const WATCH: Duration = Duration::from_millis(100);

/// Whether `host` names this machine, so a relay can stand in on it.
#[must_use]
pub fn is_loopback(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}

/// Starts relaying a listener on `host` to `upstream`, as the worse of `link`, the
/// causes put on it, and `radio`, the wireless field where the robot stands, reads.
/// Returns the port it listens on.
///
/// # Errors
/// The listener cannot be bound.
pub async fn start(
    host: &str,
    upstream: (String, u16),
    link: FleetLink,
    radio: LinkCause,
) -> std::io::Result<u16> {
    let listener = TcpListener::bind((host.trim_matches(['[', ']']), 0)).await?;
    let port = listener.local_addr()?.port();
    tokio::spawn(async move {
        loop {
            let Ok((inbound, _)) = listener.accept().await else {
                continue;
            };
            let link = Links {
                link: link.clone(),
                radio: radio.clone(),
            };
            if link.up() == LinkState::Disconnected {
                drop(inbound);
                continue;
            }
            tokio::spawn(carry(inbound, upstream.clone(), link));
        }
    });
    Ok(port)
}

/// What a relayed link reads: the causes put on it, then the wireless field.
#[derive(Clone)]
struct Links {
    link: FleetLink,
    radio: LinkCause,
}

impl Links {
    /// What the way up to the broker reads.
    fn up(&self) -> LinkState {
        worse(self.link.both.state(), self.radio.state())
    }

    /// What the way down to the robot reads: the way up's state, then the cause
    /// on the way down alone.
    fn down(&self) -> LinkState {
        worse(self.up(), self.link.down.state())
    }
}

/// The worse of two link states: a cut over a silence, a silence over a link up.
fn worse(a: LinkState, b: LinkState) -> LinkState {
    match (a, b) {
        (LinkState::Disconnected, _) | (_, LinkState::Disconnected) => LinkState::Disconnected,
        (LinkState::Silent, _) | (_, LinkState::Silent) => LinkState::Silent,
        (LinkState::Up, LinkState::Up) => LinkState::Up,
    }
}

/// Passes one connection through until either side closes it or the link is cut.
async fn carry(inbound: TcpStream, (host, port): (String, u16), link: Links) {
    let Ok(outbound) = TcpStream::connect((host.as_str(), port)).await else {
        return;
    };
    let (mut from_robot, mut to_robot) = inbound.into_split();
    let (mut from_broker, mut to_broker) = outbound.into_split();
    tokio::select! {
        () = pump(&mut from_robot, &mut to_broker, || link.up()) => {}
        () = pump(&mut from_broker, &mut to_robot, || link.down()) => {}
    }
}

/// Copies `from` to `to` until either side closes or the way, as `state` reads
/// it, is cut.
///
/// While the way is silent nothing is read, so what is held back passes intact
/// once it is up again, as TCP's retransmits carry it over a wireless link that
/// faded and came back; the robot finds the silence by its own keep-alive. Bytes
/// are never dropped from the middle of a stream: that would break the stream in
/// a way no real link does.
///
/// A read begun while the way was up can end after it went silent: what it brought
/// is held until the way is up again, as bytes the link had not yet carried.
async fn pump(from: &mut OwnedReadHalf, to: &mut OwnedWriteHalf, state: impl Fn() -> LinkState) {
    let mut buf = vec![0_u8; 16 * 1024];
    loop {
        if !until_up(&state).await {
            return;
        }
        // A read still waiting after a watch is let go to look at the link again:
        // a TCP read is cancel-safe, so nothing is lost by it.
        let Ok(read) = tokio::time::timeout(WATCH, from.read(&mut buf)).await else {
            continue;
        };
        match read {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if !until_up(&state).await || to.write_all(&buf[..n]).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// Waits while the way, as `state` reads it, is silent: true once it is up, false
/// once it is cut.
async fn until_up(state: &impl Fn() -> LinkState) -> bool {
    loop {
        match state() {
            LinkState::Disconnected => return false,
            LinkState::Silent => tokio::time::sleep(WATCH).await,
            LinkState::Up => return true,
        }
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
        let link = FleetLink::default();
        let port = start(
            "127.0.0.1",
            ("127.0.0.1".into(), upstream),
            link.clone(),
            LinkCause::default(),
        )
        .await
        .unwrap();

        let mut carried = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert!(round_trip(&mut carried).await, "carried");

        link.both.set(LinkState::Disconnected);
        tokio::time::sleep(WATCH * 3).await;
        assert!(!round_trip(&mut carried).await, "dropped by the cut");
        let mut refused = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert!(!round_trip(&mut refused).await, "no new link gets through");

        link.both.set(LinkState::Up);
        let mut again = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert!(round_trip(&mut again).await, "through again once fixed");
    }

    #[tokio::test]
    async fn a_silent_link_holds_the_bytes_back_and_passes_them_intact_once_up() {
        let upstream = echo().await;
        let link = FleetLink::default();
        let port = start(
            "127.0.0.1",
            ("127.0.0.1".into(), upstream),
            link.clone(),
            LinkCause::default(),
        )
        .await
        .unwrap();
        let mut carried = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert!(round_trip(&mut carried).await, "carried");

        link.both.set(LinkState::Silent);
        tokio::time::sleep(WATCH * 3).await;
        carried.write_all(b"held").await.unwrap();
        let mut buf = [0_u8; 4];
        assert!(
            tokio::time::timeout(WATCH * 5, carried.read_exact(&mut buf))
                .await
                .is_err(),
            "nothing passes while silent"
        );
        let mut taken = TcpStream::connect(("127.0.0.1", port)).await.unwrap();

        link.both.set(LinkState::Up);
        tokio::time::timeout(Duration::from_secs(2), carried.read_exact(&mut buf))
            .await
            .expect("held bytes pass once up")
            .unwrap();
        assert_eq!(&buf, b"held");
        assert!(
            round_trip(&mut taken).await,
            "a connection taken while silent"
        );
    }

    /// An upstream that hands each byte it receives to the test, and echoes it.
    async fn recorder() -> (u16, tokio::sync::mpsc::UnboundedReceiver<u8>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let tx = tx.clone();
                tokio::spawn(async move {
                    let mut buf = [0_u8; 64];
                    while let Ok(n) = stream.read(&mut buf).await {
                        if n == 0 {
                            break;
                        }
                        for byte in &buf[..n] {
                            let _ = tx.send(*byte);
                        }
                        if stream.write_all(&buf[..n]).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
        (port, rx)
    }

    #[tokio::test]
    async fn a_deaf_link_passes_the_robots_bytes_and_holds_the_brokers_until_up() {
        let (upstream, mut heard) = recorder().await;
        let link = FleetLink::default();
        let port = start(
            "127.0.0.1",
            ("127.0.0.1".into(), upstream),
            link.clone(),
            LinkCause::default(),
        )
        .await
        .unwrap();
        let mut carried = TcpStream::connect(("127.0.0.1", port)).await.unwrap();

        link.down.set(LinkState::Silent);
        tokio::time::sleep(WATCH * 3).await;
        carried.write_all(b"held").await.unwrap();
        let mut up = Vec::new();
        while up.len() < 4 {
            let byte = tokio::time::timeout(Duration::from_secs(2), heard.recv())
                .await
                .expect("the robot's bytes reach the broker");
            up.push(byte.unwrap());
        }
        assert_eq!(up, b"held");
        let mut buf = [0_u8; 4];
        assert!(
            tokio::time::timeout(WATCH * 5, carried.read_exact(&mut buf))
                .await
                .is_err(),
            "nothing reaches the robot while deaf"
        );

        link.down.set(LinkState::Up);
        tokio::time::timeout(Duration::from_secs(2), carried.read_exact(&mut buf))
            .await
            .expect("held bytes pass once up")
            .unwrap();
        assert_eq!(&buf, b"held");
    }

    /// Both ends of one loopback connection: the one dialled, the one accepted.
    async fn connected() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let dialled = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (accepted, _) = listener.accept().await.unwrap();
        (dialled, accepted)
    }

    #[tokio::test]
    async fn bytes_a_waiting_read_brings_after_the_way_goes_silent_are_held_until_up() {
        let (mut broker, broker_side) = connected().await;
        let (mut robot, robot_side) = connected().await;
        let state = std::sync::Arc::new(std::sync::Mutex::new(LinkState::Up));
        let read_state = state.clone();
        tokio::spawn(async move {
            let (mut from, _keep_from) = broker_side.into_split();
            let (_keep_to, mut to) = robot_side.into_split();
            pump(&mut from, &mut to, move || *read_state.lock().unwrap()).await;
        });
        // The pump is inside a read begun while the way was up.
        tokio::time::sleep(WATCH / 2).await;

        *state.lock().unwrap() = LinkState::Silent;
        broker.write_all(b"cancel").await.unwrap();
        let mut buf = [0_u8; 6];
        assert!(
            tokio::time::timeout(WATCH * 5, robot.read_exact(&mut buf))
                .await
                .is_err(),
            "nothing reaches the robot while the way down is silent"
        );

        *state.lock().unwrap() = LinkState::Up;
        tokio::time::timeout(Duration::from_secs(2), robot.read_exact(&mut buf))
            .await
            .expect("held bytes pass once up")
            .unwrap();
        assert_eq!(&buf, b"cancel");
        let mut more = [0_u8; 1];
        assert!(
            tokio::time::timeout(WATCH * 3, robot.read(&mut more))
                .await
                .is_err(),
            "they pass once"
        );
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

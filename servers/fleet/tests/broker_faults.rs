//! Connections that break off while they are being made, on the fleet's embedded
//! broker with the fleet's own settings: whatever one of them does, every other
//! robot still gets in.

#![cfg(feature = "serve")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use probe_fleet_interface_conduit::test_port::loopback_test_port;
use probe_fleet_server::conduit_broker::{MAX_CONNECTIONS, router_config};
use probe_tls::ClientTlsMaterial;
use probe_tls::issue::{
    Issued, LeafKind, new_ca, new_leaf, new_robot_leaf, robot_tenant, write_pair,
};
use rumqttd::local::{LinkRx, LinkTx};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;
use uuid::Uuid;

/// How long the broker may take to answer a robot, far past what it takes.
const PATIENCE: Duration = Duration::from_secs(5);
/// How far behind its CONNECT a dial is reset: the broker has read it by then.
const CUT_AFTER: Duration = Duration::from_millis(2);
/// Topic filters and publishes that keep the broker's router at work past
/// [`CUT_AFTER`], each publish being matched against each filter.
const BUSY_FILTERS: usize = 2_000;
const BUSY_PUBLISHES: usize = 20;
/// How long the broker may take to accept one dial. Its accept loop sleeps between
/// two dials, for as long as the shortest sleep of the host's timer.
const ACCEPT: Duration = Duration::from_millis(20);

/// The topic a robot says on whether it is there, as its will does for it.
const LIFE: &str = "life";

/// A site's CA with the broker's certificate, as the files the broker reads.
struct Site {
    dir: PathBuf,
    ca: Issued,
}

impl Site {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("broker-faults-{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let ca = new_ca("test", 1).unwrap();
        let broker = new_leaf(
            &ca.cert_pem,
            &ca.key_pem,
            LeafKind::Server,
            &["localhost".to_owned()],
            1,
        )
        .unwrap();
        write_pair(&dir, "ca", &ca).unwrap();
        write_pair(&dir, "broker", &broker).unwrap();
        Self { dir, ca }
    }

    fn broker_tls(&self) -> rumqttd::TlsConfig {
        let file = |name: &str| self.dir.join(name).to_string_lossy().into_owned();
        rumqttd::TlsConfig::Rustls {
            capath: Some(file("ca.crt")),
            certpath: file("broker.crt"),
            keypath: file("broker.key"),
        }
    }

    /// A TLS client holding the certificate of `robot`.
    fn robot(&self, robot: Uuid) -> TlsConnector {
        let leaf =
            new_robot_leaf(&self.ca.cert_pem, &self.ca.key_pem, &robot.to_string(), 1).unwrap();
        let config = probe_tls::rustls_client_config(&ClientTlsMaterial {
            ca_pem: self.ca.cert_pem.clone().into_bytes(),
            identity: Some((leaf.cert_pem.into_bytes(), leaf.key_pem.into_bytes())),
        })
        .unwrap();
        TlsConnector::from(config)
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        // What stays behind is in the OS's temporary folder.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// What a test sets on its broker; the rest is the fleet's.
struct Setup {
    tls: Option<rumqttd::TlsConfig>,
    /// How long the broker waits for a connection to be made.
    patience: Duration,
    /// What the fleet's own link hears.
    filter: &'static str,
    /// Places on the broker that are taken from the start.
    seated: usize,
    /// Speaks MQTT 5 instead of 3.1.1.
    v5: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            tls: None,
            patience: Duration::from_secs(10),
            filter: "none",
            seated: 0,
            v5: false,
        }
    }
}

/// A broker with the fleet's settings and a link of its own that hears `filter`.
struct Fleet {
    port: u16,
    sends: LinkTx,
    hears: LinkRx,
    /// Robots that hold a place on the broker and say nothing.
    _seated: Vec<(LinkTx, LinkRx)>,
}

impl Fleet {
    async fn new(setup: Setup) -> Self {
        let Setup {
            tls,
            patience,
            filter,
            seated,
            v5,
        } = setup;
        let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
        let port = loopback_test_port();
        let server = rumqttd::ServerSettings {
            name: "robots".to_owned(),
            listen: format!("127.0.0.1:{port}").parse().unwrap(),
            tls,
            next_connection_delay_ms: 0,
            connections: rumqttd::ConnectionSettings {
                connection_timeout_ms: u16::try_from(patience.as_millis()).unwrap(),
                max_payload_size: probe_fleet_interface_conduit::MAX_PACKET_BYTES,
                max_inflight_count: 100,
                auth: None,
                external_auth: None,
                dynamic_filters: false,
            },
        };
        let servers = HashMap::from([("robots".to_owned(), server)]);
        let mut broker = rumqttd::Broker::new(rumqttd::Config {
            id: 0,
            router: router_config(),
            v4: (!v5).then(|| servers.clone()),
            v5: v5.then_some(servers),
            ..Default::default()
        });
        let (mut sends, hears) = broker.link("fleet").unwrap();
        sends.subscribe(filter).unwrap();
        let seated = (0..seated)
            .map(|n| broker.link(&format!("seated-{n}")).unwrap())
            .collect();
        std::thread::spawn(move || {
            // A broker that cannot listen shows as one that never answers.
            let _ = broker.start();
        });
        let deadline = Instant::now() + PATIENCE;
        while TcpStream::connect(("127.0.0.1", port)).await.is_err() {
            assert!(Instant::now() < deadline, "the broker never listened");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Self {
            port,
            sends,
            hears,
            _seated: seated,
        }
    }

    async fn dial(&self) -> TcpStream {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        stream.set_nodelay(true).unwrap();
        stream
    }

    /// Whether the broker takes `client` in.
    async fn answers(&self, client: &str) -> bool {
        accepted(&mut self.dial().await, client).await
    }

    /// Gives the router the filters [`Self::cut`] keeps it busy with.
    fn load(&mut self) {
        for n in 0..BUSY_FILTERS {
            self.sends.subscribe(format!("busy/{n}")).unwrap();
        }
        self.sends.subscribe("echo").unwrap();
    }

    /// Connects as each of `clients` in turn and resets the connection once the
    /// broker has taken it in and before it answers, which is where a cut does harm.
    /// An idle broker answers within microseconds, so its router is given work first.
    async fn cut(&mut self, clients: &[String]) {
        let mut streams = Vec::with_capacity(clients.len());
        for _ in clients {
            let stream = self.dial().await;
            stream.set_zero_linger().unwrap();
            streams.push(stream);
            tokio::time::sleep(ACCEPT).await;
        }
        for (mut stream, client) in streams.into_iter().zip(clients) {
            self.connect_behind_work(&mut stream, client).await;
            drop(stream);
            self.caught_up().await;
        }
    }

    /// Sends the CONNECT of `client` on `stream` while the router is busy, and
    /// returns once the broker has read it and before the router has got to it. The
    /// broker's network thread stands still until it has.
    async fn connect_behind_work(&mut self, stream: &mut TcpStream, client: &str) {
        for _ in 0..BUSY_PUBLISHES {
            self.sends.publish("busy/none", "").unwrap();
        }
        stream.write_all(&connect(client)).await.unwrap();
        let sent = Instant::now();
        while sent.elapsed() < CUT_AFTER {
            std::hint::spin_loop();
        }
    }

    /// Returns once the router is through with all it was given before.
    async fn caught_up(&mut self) {
        self.sends.publish("echo", "").unwrap();
        self.hear().await.expect("the router runs");
    }

    /// [`Self::hear`] as text, "nothing" when nothing comes.
    async fn heard(&mut self) -> String {
        let payload = self.hear().await.unwrap_or_else(|| b"nothing".to_vec());
        String::from_utf8(payload).unwrap()
    }

    /// What the broker keeps on [`LIFE`] for one who subscribes only now.
    async fn retained(&self) -> String {
        let mut late = self.dial().await;
        let client = format!("late-{}", Uuid::new_v4().simple());
        assert!(accepted(&mut late, &client).await);
        let mut body = vec![0, 1];
        body.extend(text(LIFE));
        body.push(0);
        late.write_all(&packet(0x82, &body)).await.unwrap();
        // The SUBACK and the retained PUBLISH, in either order.
        for _ in 0..2 {
            let mut head = [0; 2];
            timeout(PATIENCE, late.read_exact(&mut head))
                .await
                .expect("a retained message")
                .unwrap();
            let mut body = vec![0; head[1].into()];
            late.read_exact(&mut body).await.unwrap();
            if head[0] >> 4 == 3 {
                return String::from_utf8(body.split_off(2 + LIFE.len())).unwrap();
            }
        }
        panic!("no retained message");
    }

    /// The payload of the next message heard, `None` when none comes.
    async fn hear(&mut self) -> Option<Vec<u8>> {
        timeout(PATIENCE, async {
            loop {
                if let Some(rumqttd::Notification::Forward(f)) = self.hears.next().await.unwrap() {
                    return f.publish.payload.to_vec();
                }
            }
        })
        .await
        .ok()
    }
}

fn text(s: &str) -> Vec<u8> {
    let mut out = u16::try_from(s.len()).unwrap().to_be_bytes().to_vec();
    out.extend(s.as_bytes());
    out
}

fn packet(first: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![first, u8::try_from(body.len()).unwrap()];
    assert!(out[1] < 128, "one length byte is all this writes");
    out.extend(body);
    out
}

/// An MQTT 3.1.1 CONNECT with a clean session.
fn connect(client: &str) -> Vec<u8> {
    let mut body = text("MQTT");
    body.extend([4, 0b10, 0, 60]);
    body.extend(text(client));
    packet(0x10, &body)
}

/// The CONNECT of `client` with a retained will that says `will` on [`LIFE`].
fn connect_with_will(client: &str, clean: bool, will: &str) -> Vec<u8> {
    let mut body = text("MQTT");
    body.extend([4, 0b10_0100 | u8::from(clean) << 1, 0, 60]);
    body.extend(text(client));
    body.extend(text(LIFE));
    body.extend(text(will));
    packet(0x10, &body)
}

/// An MQTT 5 CONNECT of `client` that takes its session up again, with a will on
/// [`LIFE`] to be published `delay` seconds after the connection is lost.
fn connect_with_delayed_will(client: &str, delay: u8, will: &str) -> Vec<u8> {
    let mut body = text("MQTT");
    body.extend([5, 0b100, 0, 60]);
    // The session outlives the connection by 60 s.
    body.extend([5, 0x11, 0, 0, 0, 60]);
    body.extend(text(client));
    body.extend([5, 0x18, 0, 0, 0, delay]);
    body.extend(text(LIFE));
    body.extend(text(will));
    packet(0x10, &body)
}

/// A retained publish of `what` on [`LIFE`].
fn tell(what: &str) -> Vec<u8> {
    let mut body = text(LIFE);
    body.extend(what.as_bytes());
    packet(0x31, &body)
}

/// Whether the broker answers `client`'s CONNECT on `stream` with an accepting CONNACK.
async fn accepted(stream: &mut (impl AsyncRead + AsyncWrite + Unpin), client: &str) -> bool {
    stream.write_all(&connect(client)).await.is_ok() && acknowledged(stream).await
}

/// Whether what the broker sends next on `stream` is an accepting CONNACK.
async fn acknowledged(stream: &mut (impl AsyncRead + Unpin)) -> bool {
    let mut ack = [0; 4];
    matches!(
        timeout(PATIENCE, stream.read_exact(&mut ack)).await,
        Ok(Ok(_))
    ) && matches!(ack, [0x20, _, _, 0])
}

/// Whether the broker answers a ping on `stream`, as it does while it holds the
/// connection.
async fn pinged(stream: &mut TcpStream) -> bool {
    let mut pong = [0; 2];
    stream.write_all(&packet(0xC0, &[])).await.is_ok()
        && matches!(
            timeout(PATIENCE, stream.read_exact(&mut pong)).await,
            Ok(Ok(_))
        )
        && pong == [0xD0, 0]
}

/// One robot whose link breaks as it connects, again and again.
#[tokio::test]
async fn a_robot_cut_off_as_it_connects_leaves_the_broker_open() {
    let mut fleet = Fleet::new(Setup::default()).await;
    fleet.load();
    assert!(fleet.answers("robot-b").await);
    for cut in 1..=60 {
        fleet.cut(&["robot-a".to_owned()]).await;
        assert!(
            fleet.answers("robot-b").await,
            "robot-b was refused after robot-a was cut off {cut} times"
        );
    }
    assert!(fleet.answers("robot-a").await);
}

/// More broken dials than the broker has places left, each under a name of its own
/// so that no later one takes an earlier one's place over.
#[tokio::test]
async fn dials_cut_off_as_they_connect_give_their_places_back() {
    const LEFT: usize = 40;
    let mut fleet = Fleet::new(Setup {
        seated: MAX_CONNECTIONS - LEFT,
        ..Default::default()
    })
    .await;
    fleet.load();
    assert!(fleet.answers("robot-b").await);
    let clients: Vec<String> = (0..LEFT * 3).map(|n| format!("cut-{n}")).collect();
    fleet.cut(&clients).await;
    assert!(fleet.answers("robot-b").await);
}

/// A robot that loses its radio in the TLS handshake leaves a connection that
/// says nothing and never closes.
#[tokio::test]
async fn silent_handshakes_neither_hold_a_robot_up_nor_stay() {
    // Five of these one after another outlast what the robot below waits.
    let patience = Duration::from_secs(3);
    let site = Site::new();
    let fleet = Fleet::new(Setup {
        tls: Some(site.broker_tls()),
        patience,
        ..Default::default()
    })
    .await;
    let mut silent = Vec::new();
    for _ in 0..5 {
        silent.push(fleet.dial().await);
    }
    let robot = Uuid::new_v4();
    let connector = site.robot(robot);
    let tcp = fleet.dial().await;
    let name = ServerName::try_from("localhost").unwrap();
    let mut tls = timeout(PATIENCE, connector.connect(name, tcp))
        .await
        .expect("the robot waited behind the silent handshakes")
        .unwrap();
    assert!(accepted(&mut tls, "robot").await);

    for mut stream in silent {
        let end = timeout(patience + PATIENCE, stream.read(&mut [0; 1])).await;
        assert!(
            matches!(end, Ok(Ok(0) | Err(_))),
            "a silent handshake was left open"
        );
    }
}

/// The broker keeps each robot inside the topics its certificate names.
#[tokio::test]
async fn a_robot_reaches_only_its_own_topics() {
    let site = Site::new();
    let mut fleet = Fleet::new(Setup {
        tls: Some(site.broker_tls()),
        filter: "/tenants/+/conduit/state",
        ..Default::default()
    })
    .await;
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let connector = site.robot(robot);
    let state = |robot: Uuid, payload: &str| {
        let tenant = robot_tenant(&robot.to_string()).unwrap();
        let mut body = text(&format!("/tenants/{tenant}/conduit/state"));
        body.extend(payload.as_bytes());
        packet(0x30, &body)
    };
    let name = ServerName::try_from("localhost").unwrap();
    for (topic_of, payload, ends) in [(other, "forged", true), (robot, "own", false)] {
        let mut tls = connector
            .connect(name.clone(), fleet.dial().await)
            .await
            .unwrap();
        assert!(accepted(&mut tls, "robot").await);
        tls.write_all(&state(topic_of, payload)).await.unwrap();
        if ends {
            let end = timeout(PATIENCE, tls.read(&mut [0; 1])).await;
            assert!(
                matches!(end, Ok(Ok(0) | Err(_))),
                "a robot stayed on after publishing as another"
            );
        } else {
            assert_eq!(fleet.hear().await.as_deref(), Some(payload.as_bytes()));
        }
    }
}

/// How a robot's earlier connection stands when the robot connects anew.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Earlier {
    /// Still open: the robot lost its radio and the broker has not noticed.
    Open,
    /// Breaking off at the same moment.
    Breaking,
    /// Ended by a DISCONNECT, which takes the will back.
    SaidGoodbye,
}

/// The will of a robot that connects anew is its own: the earlier connection's
/// comes out first, once, and never in its stead.
#[tokio::test]
async fn a_robot_that_connects_anew_keeps_its_will() {
    let mut fleet = Fleet::new(Setup {
        filter: LIFE,
        ..Default::default()
    })
    .await;
    let cases = [Earlier::Open, Earlier::Breaking, Earlier::SaidGoodbye];
    for round in 0..10 {
        for (earlier, clean) in cases.into_iter().flat_map(|e| [(e, true), (e, false)]) {
            let case = format!("{earlier:?}, clean session {clean}, round {round}");
            let robot = format!("robot-{earlier:?}-{clean}-{round}");
            let mut first = fleet.dial().await;
            let will = connect_with_will(&robot, clean, "first lost");
            first.write_all(&will).await.unwrap();
            assert!(acknowledged(&mut first).await, "{case}");
            first.write_all(&tell("first here")).await.unwrap();
            assert_eq!(fleet.heard().await, "first here", "{case}");

            if earlier == Earlier::SaidGoodbye {
                first.write_all(&packet(0xE0, &[])).await.unwrap();
            }
            let mut second = fleet.dial().await;
            let will = connect_with_will(&robot, clean, "second lost");
            second.write_all(&will).await.unwrap();
            if earlier == Earlier::Breaking {
                first.set_zero_linger().unwrap();
                drop(first);
            }
            assert!(acknowledged(&mut second).await, "{case}");
            second.write_all(&tell("second here")).await.unwrap();
            if earlier != Earlier::SaidGoodbye {
                assert_eq!(fleet.heard().await, "first lost", "{case}");
            }
            assert_eq!(fleet.heard().await, "second here", "{case}");
            assert_eq!(fleet.retained().await, "second here", "{case}");

            drop(second);
            assert_eq!(fleet.heard().await, "second lost", "{case}");
            assert_eq!(fleet.retained().await, "second lost", "{case}");
        }
    }
}

/// The broker numbers its connections and gives a number out again as soon as it
/// is free. The word that an earlier connection has ended may come late, when the
/// number is the next connection's.
#[tokio::test]
async fn the_end_of_one_connection_does_not_end_the_next() {
    let mut fleet = Fleet::new(Setup::default()).await;
    fleet.load();
    // Which of its two ends the earlier connection notices first is chance.
    for round in 0..60 {
        let mut first = fleet.dial().await;
        assert!(accepted(&mut first, "robot").await);
        first.set_zero_linger().unwrap();
        let mut second = fleet.dial().await;
        let mut other = fleet.dial().await;
        tokio::time::sleep(ACCEPT * 2).await;
        // The broker comes upon the new connection and the broken one together.
        fleet.connect_behind_work(&mut other, "other").await;
        second.write_all(&connect("robot")).await.unwrap();
        drop(first);
        assert!(acknowledged(&mut second).await, "round {round}");
        fleet.caught_up().await;
        tokio::time::sleep(ACCEPT).await;
        assert!(
            pinged(&mut second).await,
            "the new connection was ended in round {round}"
        );
    }
}

/// A connection that fell behind asks the router for more once it has caught up,
/// and by then its number may be nobody's.
#[tokio::test]
async fn a_robot_that_falls_behind_and_is_gone_does_not_stop_the_broker() {
    let mut fleet = Fleet::new(Setup {
        filter: "echo",
        ..Default::default()
    })
    .await;
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    let address = format!("127.0.0.1:{}", fleet.port).parse().unwrap();
    let mut first = socket.connect(address).await.unwrap();
    assert!(accepted(&mut first, "robot").await);
    let mut body = vec![0, 1];
    body.extend(text("flood"));
    body.push(0);
    first.write_all(&packet(0x82, &body)).await.unwrap();
    first.read_exact(&mut [0; 5]).await.unwrap();
    // More than the sockets hold, and then more than the router keeps for a robot.
    for _ in 0..100 {
        for _ in 0..100 {
            fleet.sends.publish("flood", vec![0; 2048]).unwrap();
        }
        fleet.caught_up().await;
    }

    let mut second = fleet.dial().await;
    assert!(accepted(&mut second, "robot").await);
    second.write_all(&packet(0xE0, &[])).await.unwrap();
    assert!(matches!(second.read(&mut [0; 1]).await, Ok(0) | Err(_)));
    let mut read = vec![0; 65536];
    while matches!(timeout(PATIENCE, first.read(&mut read)).await, Ok(Ok(1..))) {}
    assert!(fleet.answers("robot-b").await, "the router has stopped");
}

/// A will is settled by a connection that takes its client's place, and not by one
/// the broker has no room for.
#[tokio::test]
async fn a_robot_turned_away_still_has_its_will_published() {
    // The fleet's own link takes a place too, which leaves one.
    let mut fleet = Fleet::new(Setup {
        filter: LIFE,
        seated: MAX_CONNECTIONS - 2,
        v5: true,
        ..Default::default()
    })
    .await;
    let will = connect_with_delayed_will("robot", 2, "lost");
    let mut robot = fleet.dial().await;
    robot.write_all(&will).await.unwrap();
    assert!(acknowledged(&mut robot).await);
    drop(robot);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut other = fleet.dial().await;
    let other_will = connect_with_delayed_will("other", 0, "other lost");
    other.write_all(&other_will).await.unwrap();
    assert!(acknowledged(&mut other).await);

    let mut again = fleet.dial().await;
    again.write_all(&will).await.unwrap();
    assert!(!acknowledged(&mut again).await, "there was room after all");
    assert_eq!(fleet.heard().await, "lost");
}

/// More clients that go silent as they connect than the broker attends to at once.
/// A robot gets in once they are given up.
#[tokio::test]
async fn a_crowd_of_silent_clients_lets_a_robot_in_after_a_while() {
    let fleet = Fleet::new(Setup {
        patience: Duration::from_secs(2),
        ..Default::default()
    })
    .await;
    let mut silent = Vec::new();
    for _ in 0..300 {
        silent.push(fleet.dial().await);
    }
    let mut dials = 0;
    while !fleet.answers("robot").await {
        dials += 1;
        assert!(dials < 4, "the robot never got in");
    }
    drop(silent);
}

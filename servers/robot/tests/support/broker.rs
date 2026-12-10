//! A plaintext MQTT broker in the test process, for the robot's and the
//! simulator's link tests.
// Each test crate that includes this file uses a part of it.
#![allow(dead_code, clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The settings a test broker listens on `port` by.
pub fn config(port: u16) -> rumqttd::Config {
    let server = rumqttd::ServerSettings {
        name: "v4".to_owned(),
        listen: format!("127.0.0.1:{port}").parse().unwrap(),
        tls: None,
        next_connection_delay_ms: 0,
        connections: rumqttd::ConnectionSettings {
            connection_timeout_ms: 10_000,
            max_payload_size: probe_fleet_interface_conduit::MAX_PACKET_BYTES,
            max_inflight_count: 100,
            auth: None,
            external_auth: None,
            dynamic_filters: false,
        },
    };
    rumqttd::Config {
        id: 0,
        router: rumqttd::RouterConfig {
            max_connections: 100,
            max_outgoing_packet_count: 200,
            max_segment_size: 104_857_600,
            max_segment_count: 10,
            ..Default::default()
        },
        v4: Some(HashMap::from([("v4".to_owned(), server)])),
        ..Default::default()
    }
}

/// How many free ports a test broker tries before the suite fails.
const ATTEMPTS: usize = 5;

/// The topic a probe publishes to over TCP to tell a broker is this process's own.
const OWNER_TOPIC: &str = "probe-test/broker-owner";

/// Starts a plaintext MQTT broker of this test process on a free loopback port and
/// returns the port.
///
/// A free port is let go before the broker binds it, and another test process
/// running meanwhile may take it: the broker then cannot bind and ends at once,
/// while a connection to the port reaches the other process's broker, which goes
/// away with that process. So a port counts only once a message published to it
/// over TCP reaches this broker's own router; otherwise another port is tried.
pub fn broker() -> u16 {
    broker_with(|_| ()).0
}

/// [`broker`], with `attach` given the broker before it starts, as a fleet's hub
/// links to its own: returns the port and what `attach` made of the broker that
/// came up.
pub fn broker_with<T>(mut attach: impl FnMut(&rumqttd::Broker) -> T) -> (u16, T) {
    for _ in 0..ATTEMPTS {
        let port = probe_fleet_interface_conduit::test_port::loopback_test_port();
        if let Some(attached) = start_on_with(port, &mut attach) {
            return (port, attached);
        }
    }
    panic!("no broker of this process came up on {ATTEMPTS} free ports");
}

/// Starts a broker on `port` and returns whether the port is its own: a message
/// published to the port reaches it.
pub fn start_on(port: u16) -> bool {
    start_on_with(port, &mut |_| ()).is_some()
}

/// [`start_on`], with `attach` given the broker before it starts; `None` when
/// the port is not the broker's own.
fn start_on_with<T>(port: u16, attach: &mut impl FnMut(&rumqttd::Broker) -> T) -> Option<T> {
    let mut broker = rumqttd::Broker::new(config(port));
    let attached = attach(&broker);
    // The router runs from `new`, so the subscription stands before the port is
    // listened on.
    let (mut owner, mut heard) = broker
        .link("probe-test-owner")
        .expect("a local link to the broker");
    owner
        .subscribe(OWNER_TOPIC)
        .expect("the owner's subscription");
    std::thread::spawn(move || {
        let _ = broker.start();
    });
    let token = uuid::Uuid::new_v4().simple().to_string();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !publish(port, &token) {
        if Instant::now() > deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let heard_by = Instant::now() + Duration::from_secs(2);
    loop {
        match heard.recv_deadline(heard_by) {
            Ok(Some(rumqttd::Notification::Forward(forward)))
                if forward.publish.payload.as_ref() == token.as_bytes() =>
            {
                return Some(attached);
            }
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

/// Publishes `token` to [`OWNER_TOPIC`] on the broker at `port`, as an MQTT 3.1.1
/// client does at `QoS` 0, and returns whether the broker took the connection. The
/// packets are written out here so a test crate needs no client of its own.
fn publish(port: u16, token: &str) -> bool {
    use std::io::{Read as _, Write as _};

    let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", port)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    // A length-prefixed UTF-8 string, as MQTT encodes one.
    let string = |s: &str| {
        let len = u16::try_from(s.len()).expect("a short string");
        let mut out = len.to_be_bytes().to_vec();
        out.extend_from_slice(s.as_bytes());
        out
    };
    // A packet whose remaining length fits one byte, as these all do.
    let packet = |kind: u8, body: Vec<u8>| {
        let mut out = vec![kind, u8::try_from(body.len()).expect("a short packet")];
        out.extend(body);
        out
    };
    // Protocol name and level 4, a clean session, a 60 s keep-alive, then the id.
    let mut connect = string("MQTT");
    connect.extend_from_slice(&[4, 0x02, 0, 60]);
    connect.extend(string(&format!("probe-{token}")));
    let mut publish = string(OWNER_TOPIC);
    publish.extend_from_slice(token.as_bytes());
    let mut connack = [0u8; 4];
    stream.write_all(&packet(0x10, connect)).is_ok()
        && stream.read_exact(&mut connack).is_ok()
        && connack == [0x20, 0x02, 0x00, 0x00]
        && stream.write_all(&packet(0x30, publish)).is_ok()
        && stream.write_all(&packet(0xE0, Vec::new())).is_ok()
}

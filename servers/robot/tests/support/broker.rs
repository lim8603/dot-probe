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
            max_payload_size: 1024 * 1024,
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

/// Starts a plaintext MQTT broker on a free loopback port and returns the port.
pub fn broker() -> u16 {
    let port = probe_fleet_interface_conduit::test_port::loopback_test_port();
    assert!(start_on(port), "the broker did not come up");
    port
}

/// Starts a broker on `port` and returns whether it came up.
pub fn start_on(port: u16) -> bool {
    let mut broker = rumqttd::Broker::new(config(port));
    std::thread::spawn(move || {
        let _ = broker.start();
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

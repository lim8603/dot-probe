//! The test broker the link tests share comes up as this process's own, not as
//! another test process's that took the port it picked.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "support/broker.rs"]
mod test_broker;

use std::time::{Duration, Instant};

/// A port another broker listens on, as another test process's may on a port this
/// one picked and let go, is not taken for this process's broker: that broker
/// cannot bind, and the other goes away with its process.
#[test]
fn a_port_another_broker_listens_on_is_not_taken_for_this_one() {
    let port = probe_fleet_interface_conduit::test_port::loopback_test_port();
    let mut other = rumqttd::Broker::new(test_broker::config(port));
    std::thread::spawn(move || {
        let _ = other.start();
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(
            Instant::now() <= deadline,
            "the other broker did not come up"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    assert!(
        !test_broker::start_on(port),
        "a port the other broker holds is not this broker's"
    );
    assert_ne!(
        test_broker::broker(),
        port,
        "this broker comes up on a port of its own"
    );
}

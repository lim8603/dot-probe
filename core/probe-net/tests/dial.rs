//! The connect rule of ADR-092, measured on whichever OS runs the suite.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::time::{Duration, Instant};

use probe_net::{ATTEMPT, DialError, dial};

/// A local port nobody listens on, for as long as what comes with it is held: one let go may
/// be given to a test that runs beside this one. It is the near end of a connection, since a
/// SYN to a socket that is only bound is refused on Linux and Windows but dropped on macOS.
fn closed_port() -> (impl Sized, u16) {
    let far = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let near = std::net::TcpStream::connect(far.local_addr().unwrap()).unwrap();
    let port = near.local_addr().unwrap().port();
    ((far, near), port)
}

/// A refusal fails at once on every OS. Windows would take about two seconds
/// on its own, re-sending the SYN after the RST.
#[tokio::test]
async fn a_refusal_fails_at_once() {
    let (_held, port) = closed_port();
    let started = Instant::now();
    let error = dial(&format!("127.0.0.1:{port}"), Duration::from_secs(3))
        .await
        .expect_err("nothing listens");
    let took = started.elapsed();
    assert!(error.is_refused(), "{error}");
    assert!(error.to_string().starts_with("refused:"), "{error}");
    assert!(took < Duration::from_millis(300), "took {took:?}");
}

/// A name with several addresses (`localhost` = `::1` and `127.0.0.1`) is
/// refused at once too: each address refuses without the OS's retries.
#[tokio::test]
async fn a_name_whose_addresses_all_refuse_fails_at_once() {
    let (_held, port) = closed_port();
    let started = Instant::now();
    let error = dial(&format!("localhost:{port}"), Duration::from_secs(3))
        .await
        .expect_err("nothing listens");
    let took = started.elapsed();
    assert!(error.is_refused(), "{error}");
    assert!(took < Duration::from_millis(300), "took {took:?}");
}

#[tokio::test]
async fn a_listening_port_connects() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let stream = dial(&address.to_string(), Duration::from_secs(3))
        .await
        .expect("connects");
    assert_eq!(stream.peer_addr().unwrap(), address);
}

/// A peer that never answers is tried once per second until the deadline, then
/// fails as `no_answer`. TEST-NET-1 (RFC 5737) is never routed: depending on the
/// network the SYN is dropped or the route is refused at once, and both must
/// read the same, so the attempt count is asserted, not only the time.
#[tokio::test]
async fn silence_is_tried_each_second_until_the_deadline() {
    let deadline = Duration::from_millis(2500);
    let started = Instant::now();
    let error = dial("192.0.2.1:9", deadline)
        .await
        .expect_err("never answers");
    let took = started.elapsed();
    let DialError::NoAnswer { attempts, .. } = &error else {
        panic!("expected no_answer, got {error}");
    };
    assert!(error.to_string().starts_with("no_answer:"), "{error}");
    assert_eq!(*attempts, 3, "{error}");
    assert!(
        took + Duration::from_millis(100) >= deadline && took < deadline + ATTEMPT,
        "took {took:?}"
    );
}

#[tokio::test]
async fn a_name_that_does_not_resolve_says_so() {
    let error = dial("no-such-host.invalid:80", Duration::from_secs(3))
        .await
        .expect_err("RFC 6761 reserves .invalid");
    assert!(error.to_string().starts_with("unresolved:"), "{error}");
}

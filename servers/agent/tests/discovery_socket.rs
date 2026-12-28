//! The discovery socket does not outlive the agent in the programs it starts.
//!
//! The child is this test binary itself (`linger`), so every OS runs it the same way.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::time::Duration;

use probe_agent_server::net::bind_discovery;

/// Stand-in for a managed program: stays up a while, holding whatever it inherited.
#[test]
#[ignore = "helper — spawned as a child below, not run on its own"]
fn linger() {
    std::thread::sleep(Duration::from_secs(5));
}

/// An agent restarted while its programs run must get its discovery port back.
///
/// Between the drop and the rebind the port is free to any process on the host, and a
/// busy runner can take it. Only a port that the child's end frees is the child's.
#[tokio::test]
async fn a_started_program_does_not_hold_the_discovery_port() {
    for _ in 0..3 {
        let socket = bind_discovery(0).expect("bind");
        let port = socket.local_addr().unwrap().port();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "linger"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("child");
        drop(socket);
        let again = bind_discovery(port);
        let _ = child.kill();
        let _ = child.wait();
        let Err(held) = again else {
            return;
        };
        assert!(
            bind_discovery(port).is_err(),
            "port {port} was held by the child: {held:?}"
        );
    }
    panic!("another process took the freed port three times in a row");
}

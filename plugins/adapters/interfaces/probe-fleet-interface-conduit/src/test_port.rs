//! Loopback ports for tests that stand up a broker, or another listener the test
//! does not bind itself.
//!
//! A port found by binding `:0` and released for a broker to bind can be taken in
//! between by another test's `bind(":0")`, since the OS hands that range out. The
//! broker then fails to bind and only logs it, and a check that dials the port
//! reaches the other test's listener instead, so the test talks to the wrong
//! server. The ports here come from below every OS's ephemeral range, which
//! `bind(":0")` never hands out.

use std::sync::atomic::{AtomicU32, Ordering};

/// The first port of the span, below the Linux (32768) and Windows (49152)
/// ephemeral ranges.
const FIRST: u32 = 20_000;
/// How many ports the span holds.
const SPAN: u32 = 10_000;

/// A free loopback port below the ephemeral range. Each call in a process gets
/// the next one, from a start spread by the process id, so test processes that
/// run side by side seldom meet; a port something else holds is skipped.
///
/// # Panics
/// When no port in the span is free.
#[must_use]
pub fn loopback_test_port() -> u16 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let start = std::process::id().wrapping_mul(7_919) % SPAN;
    for _ in 0..SPAN {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let Ok(port) = u16::try_from(FIRST + (start + n) % SPAN) else {
            continue;
        };
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
    panic!("no free loopback port in {FIRST}..{}", FIRST + SPAN);
}

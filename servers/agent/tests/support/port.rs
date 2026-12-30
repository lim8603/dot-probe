//! The port a test gives to a program it is about to start.

use std::sync::atomic::{AtomicU16, Ordering};

/// A free port for a child to open, below the range every OS hands ports out from. One let go in
/// there may be given to a test beside this one, or to a connection out, before the child has it.
/// None is given twice in a run, and runs side by side begin far apart.
pub fn free_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let start = 20_000 + u16::try_from(std::process::id().wrapping_mul(7_919) % 10_000).unwrap();
    loop {
        let port = start + NEXT.fetch_add(1, Ordering::Relaxed);
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
}

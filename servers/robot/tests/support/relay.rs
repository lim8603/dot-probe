//! A TCP relay a test puts between a robot and its broker, to cut and fade the link
//! as a wireless one does.
// Each test crate that includes this file uses a part of it.
#![allow(dead_code, clippy::expect_used, clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A TCP relay from a loopback port to a broker, which a test cuts as a wireless
/// link drops: cutting closes every connection through it and refuses new ones
/// until it is mended.
pub struct Relay {
    pub port: u16,
    cut: Arc<AtomicBool>,
    /// Whether the next connection is lost just after the broker accepted it.
    lose_next: Arc<AtomicBool>,
    through: Arc<Mutex<Vec<TcpStream>>>,
    /// Whether what comes through is lost, both ways, on connections that stay open.
    faded: Arc<AtomicBool>,
    /// What the robot sent on each connection the relay carried, lost or not, in the
    /// order of the connections. A broker keeps one client's order within a topic
    /// only, so which message went out before which is read here.
    said: Arc<Mutex<Vec<Vec<u8>>>>,
}

/// How long a connection the relay loses stays open after the broker accepted it.
const LOST_AFTER: Duration = Duration::from_millis(500);

impl Relay {
    pub fn to(broker: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let cut = Arc::new(AtomicBool::new(false));
        let lose_next = Arc::new(AtomicBool::new(false));
        let through = Arc::new(Mutex::new(Vec::new()));
        let (cutting, losing, holding) = (
            Arc::clone(&cut),
            Arc::clone(&lose_next),
            Arc::clone(&through),
        );
        let faded = Arc::new(AtomicBool::new(false));
        let said = Arc::new(Mutex::new(Vec::new()));
        let (fading, hearing) = (Arc::clone(&faded), Arc::clone(&said));
        std::thread::spawn(move || {
            for robot in listener.incoming().flatten() {
                if cutting.load(Ordering::Acquire) {
                    continue;
                }
                let Ok(broker) = TcpStream::connect(("127.0.0.1", broker)) else {
                    continue;
                };
                if losing.swap(false, Ordering::AcqRel) {
                    lose(robot, broker);
                    continue;
                }
                let connection = {
                    let mut said = hearing.lock().unwrap();
                    said.push(Vec::new());
                    said.len() - 1
                };
                let pipe = |mut from: TcpStream, mut to: TcpStream, robots: bool| {
                    let (fading, hearing) = (Arc::clone(&fading), Arc::clone(&hearing));
                    std::thread::spawn(move || {
                        let mut buf = [0; 4096];
                        while let Ok(n @ 1..) = from.read(&mut buf) {
                            // Read before it is heard: what is heard once the relay
                            // faded is lost.
                            let lost = fading.load(Ordering::Acquire);
                            if robots {
                                hearing.lock().unwrap()[connection].extend_from_slice(&buf[..n]);
                            }
                            if !lost && to.write_all(&buf[..n]).is_err() {
                                break;
                            }
                        }
                        let _ = to.shutdown(Shutdown::Both);
                    });
                };
                pipe(
                    robot.try_clone().unwrap(),
                    broker.try_clone().unwrap(),
                    true,
                );
                pipe(
                    broker.try_clone().unwrap(),
                    robot.try_clone().unwrap(),
                    false,
                );
                holding.lock().unwrap().extend([robot, broker]);
            }
        });
        Self {
            port,
            cut,
            lose_next,
            through,
            faded,
            said,
        }
    }

    pub fn cut(&self) {
        self.cut.store(true, Ordering::Release);
        for stream in self.through.lock().unwrap().drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    pub fn mend(&self) {
        self.faded.store(false, Ordering::Release);
        self.cut.store(false, Ordering::Release);
    }

    /// Loses what comes through from now on while the connections stay open, as a link
    /// that went silent does before either end finds it down. Cut the relay for the
    /// ends to find it, then mend it.
    pub fn fade(&self) {
        self.faded.store(true, Ordering::Release);
    }

    /// What the robot sent on each connection so far, lost or not.
    pub fn said(&self) -> Vec<Vec<u8>> {
        self.said.lock().unwrap().clone()
    }

    /// Mends the relay with the first connection through it lost as a fading link
    /// loses one: see [`lose`].
    pub fn mend_losing_the_first_connection(&self) {
        self.lose_next.store(true, Ordering::Release);
        self.mend();
    }
}

/// Relays one connection as a link that fades again just after it came back: the
/// robot's connect reaches the broker and the broker's answer reaches the robot,
/// but nothing the robot sends after that answer arrives, and the connection
/// closes [`LOST_AFTER`] the answer.
fn lose(robot: TcpStream, broker: TcpStream) {
    let answered = Arc::new(AtomicBool::new(false));
    let (mut from_broker, mut to_robot) = (broker.try_clone().unwrap(), robot.try_clone().unwrap());
    let answering = Arc::clone(&answered);
    std::thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n @ 1..) = from_broker.read(&mut buf) {
            // Set before the robot can read the answer, so all it sends after is lost.
            answering.store(true, Ordering::Release);
            if to_robot.write_all(&buf[..n]).is_err() {
                break;
            }
        }
    });
    let (mut from_robot, mut to_broker) = (robot.try_clone().unwrap(), broker.try_clone().unwrap());
    let swallowing = Arc::clone(&answered);
    std::thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n @ 1..) = from_robot.read(&mut buf) {
            if !swallowing.load(Ordering::Acquire) && to_broker.write_all(&buf[..n]).is_err() {
                break;
            }
        }
    });
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !answered.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(LOST_AFTER);
        let _ = robot.shutdown(Shutdown::Both);
        let _ = broker.shutdown(Shutdown::Both);
    });
}

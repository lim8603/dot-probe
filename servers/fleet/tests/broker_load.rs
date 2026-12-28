//! What the fleet's embedded broker costs as the fleet grows: the router's work
//! to match each publish against the subscriptions it holds, measured with a few
//! hundred robots on it.
//!
//! A measurement, not a pass/fail test. Run it by hand, in release, on Linux (the
//! threads' CPU time comes from `/proc/self/task/*/schedstat`; elsewhere only
//! wall times print):
//!
//! ```text
//! BROKER_LOAD_ROBOTS=50,100,200,300,600 cargo test --release -p probe-fleet-server \
//!     --features serve --test broker_load -- --ignored --nocapture
//! ```
//!
//! Each robot is a local link, so the router does what it does for a robot on the
//! network once the packet is read; the network and TLS are left out. Local links
//! publish at quality of service 0, so the router's ack bookkeeping for a robot's
//! quality-of-service-1 publish is left out as well. The fleet's side is the real
//! [`ConduitHub`].

#![cfg(feature = "serve")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a hand-run measurement that prints its figures; counts and nanoseconds stay far inside f64 and u64"
)]

use std::collections::HashSet;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use probe_fleet_interface::FleetInterfacePort;
use probe_fleet_interface::state::RobotStateUpdated;
use probe_fleet_interface::types::Capabilities;
use probe_fleet_interface_conduit::{
    ConduitHub, HubConduitAdapter, command_filters, counters_topic, state_topic,
};
use rumqttd::local::{LinkRx, LinkTx};
use rumqttd::protocol::{Packet, Publish};
use uuid::Uuid;

/// Robots whose state reports are timed from publish to the adapter's channel.
/// The others' channels are dropped: the hub still decodes their reports.
const TIMED: usize = 8;
/// A moving robot reports at most this often (the robot link's change poll).
const REPORT_EVERY: Duration = Duration::from_millis(100);
/// How long every robot keeps reporting in the steady phase.
const STEADY: Duration = Duration::from_secs(10);
/// Rounds of counters every robot publishes in the counters phase.
const COUNTER_ROUNDS: usize = 10;

struct Robot {
    id: Uuid,
    tx: LinkTx,
    /// Held so the router keeps the link.
    _rx: LinkRx,
}

/// The ids of this process's threads named `name`.
fn threads_named(name: &str) -> HashSet<String> {
    let Ok(dir) = std::fs::read_dir("/proc/self/task") else {
        return HashSet::new();
    };
    dir.filter_map(Result::ok)
        .filter_map(|e| {
            let tid = e.file_name().into_string().ok()?;
            let comm = std::fs::read_to_string(e.path().join("comm")).ok()?;
            (comm.trim() == name).then_some(tid)
        })
        .collect()
}

/// CPU time the threads `tids` have run, in nanoseconds; `None` off Linux or
/// when no thread was found.
fn cpu_ns(tids: &HashSet<String>) -> Option<u64> {
    if tids.is_empty() {
        return None;
    }
    let mut total = 0;
    for tid in tids {
        let s = std::fs::read_to_string(format!("/proc/self/task/{tid}/schedstat")).ok()?;
        total += s.split_whitespace().next()?.parse::<u64>().ok()?;
    }
    Some(total)
}

/// A `RobotState` of about the size a robot sends while it runs a task. `x`
/// carries the send time, nanoseconds since the run began.
///
/// Encoded by hand: the fleet does not link `prost`, and only length-delimited
/// strings and one double are needed. Field numbers are those of `RobotState` in
/// `conduit.proto`, all below 16 so each key fits in one byte.
fn report(robot: Uuid, sent_ns: u64) -> Vec<u8> {
    fn string(out: &mut Vec<u8>, field: u8, s: &str) {
        out.push(field << 3 | 2);
        out.push(u8::try_from(s.len()).expect("a short string"));
        out.extend_from_slice(s.as_bytes());
    }
    let uuid = || Uuid::new_v4().to_string();
    let mut out = Vec::with_capacity(640);
    string(&mut out, 1, &robot.to_string());
    out.push(2 << 3 | 1);
    out.extend_from_slice(&(sent_ns as f64).to_le_bytes());
    string(&mut out, 5, &uuid());
    string(&mut out, 6, &uuid());
    for _ in 0..10 {
        string(&mut out, 7, &uuid());
    }
    string(&mut out, 11, &uuid());
    string(&mut out, 12, &uuid());
    out
}

/// Publishes with the retain flag the robot's MQTT client sets, which
/// `LinkTx::publish` always clears.
fn publish(rt: &tokio::runtime::Runtime, tx: &mut LinkTx, topic: String, payload: Vec<u8>) {
    rt.block_on(tx.send(Packet::Publish(
        Publish::new(topic.into_bytes(), payload, true),
        None,
    )))
    .expect("the router runs");
}

/// The `p` quantile of `sorted` nanoseconds, in microseconds.
fn quantile_us(sorted: &[u64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let i = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[i] as f64 / 1e3
}

/// The router's and the hub's CPU time, read together.
struct Cpu {
    router: HashSet<String>,
    hub: HashSet<String>,
}

impl Cpu {
    fn read(&self) -> (Option<u64>, Option<u64>) {
        (cpu_ns(&self.router), cpu_ns(&self.hub))
    }

    /// Prints one phase: its wall time and each thread's CPU, in all and per
    /// publish.
    fn line(
        &self,
        phase: &str,
        n: usize,
        wall: Duration,
        publishes: usize,
        from: (Option<u64>, Option<u64>),
    ) {
        let to = self.read();
        let fmt = |a: Option<u64>, b: Option<u64>| match (a, b) {
            (Some(a), Some(b)) => format!(
                "{:8.1} ms {:7.2} us/pub",
                (b - a) as f64 / 1e6,
                (b - a) as f64 / 1e3 / publishes.max(1) as f64
            ),
            _ => "n/a".to_owned(),
        };
        println!(
            "{n:5} {phase:<8} wall {:8.1} ms  pubs {publishes:6}  router {}  hub {}",
            wall.as_secs_f64() * 1e3,
            fmt(from.0, to.0),
            fmt(from.1, to.1),
        );
    }
}

/// Opens the fleet's channel to every robot (five subscriptions each, each served
/// the robot's retained state) and waits until every retained state is in.
fn open(
    hub: &ConduitHub,
    robots: &[Robot],
) -> (
    Vec<HubConduitAdapter>,
    Vec<mpsc::Receiver<RobotStateUpdated>>,
) {
    let adapters: Vec<HubConduitAdapter> = robots
        .iter()
        .map(|r| hub.adapter(r.id, Capabilities::new()).expect("adapter"))
        .collect();
    let states: Vec<_> = adapters
        .iter()
        .map(FleetInterfacePort::subscribe_state)
        .collect();
    for s in &states {
        s.recv_timeout(Duration::from_secs(30))
            .expect("the retained state reaches the adapter");
    }
    (adapters, states)
}

/// Every robot moving: one report each [`REPORT_EVERY`], the robots spread evenly
/// over it, the reports of `timed` robots timed to their adapter's channel.
fn steady(
    rt: &tokio::runtime::Runtime,
    robots: &mut [Robot],
    timed: Vec<mpsc::Receiver<RobotStateUpdated>>,
    cpu: &Cpu,
    since_base: impl Fn() -> u64 + Copy + Send + 'static,
) {
    let n = robots.len();
    let collectors: Vec<_> = timed
        .into_iter()
        .map(|s| {
            std::thread::spawn(move || {
                let mut lat = Vec::new();
                while let Ok(state) = s.recv_timeout(Duration::from_secs(2)) {
                    let sent = state.x as u64;
                    lat.push((sent, since_base().saturating_sub(sent)));
                }
                lat
            })
        })
        .collect();
    let rounds = (STEADY.as_millis() / REPORT_EVERY.as_millis()) as u32;
    let slot = REPORT_EVERY / u32::try_from(n).unwrap();
    let from = cpu.read();
    let t = Instant::now();
    let begun = since_base();
    let mut late = Duration::ZERO;
    for round in 0..rounds {
        for (i, r) in (0_u32..).zip(robots.iter_mut()) {
            let due = t + REPORT_EVERY * round + slot * i;
            let now = Instant::now();
            if now < due {
                std::thread::sleep(due - now);
            } else {
                late = late.max(now - due);
            }
            let id = r.id;
            publish(rt, &mut r.tx, state_topic(id), report(id, since_base()));
        }
    }
    let wall = t.elapsed();
    let timed: Vec<(usize, u64, u64)> = collectors
        .into_iter()
        .enumerate()
        .flat_map(|(robot, c)| {
            c.join()
                .unwrap()
                .into_iter()
                .map(move |(sent, lat)| (robot, sent, lat))
        })
        .collect();
    let mut lat: Vec<u64> = timed.iter().map(|&(_, _, lat)| lat).collect();
    lat.sort_unstable();
    // Whether a slow report stood alone or every timed robot's report sent then
    // was held up with it.
    for &(robot, sent, lat) in timed.iter().filter(|&&(_, _, lat)| lat > 10_000_000) {
        println!(
            "{n:5} {:<8} slow: robot {robot} sent at {:.1} ms into the phase, took {:.1} ms",
            "",
            sent.saturating_sub(begun) as f64 / 1e6,
            lat as f64 / 1e6,
        );
    }
    // The collectors wait out their two-second timeout before the CPU is read;
    // the router is idle in that time.
    cpu.line("steady", n, wall, rounds as usize * n, from);
    println!(
        "{n:5} {:<8} report to adapter: p50 {:.0} us  p99 {:.0} us  max {:.0} us  ({} timed)  publisher late by at most {:.1} ms",
        "",
        quantile_us(&lat, 0.5),
        quantile_us(&lat, 0.99),
        quantile_us(&lat, 1.0),
        lat.len(),
        late.as_secs_f64() * 1e3,
    );
}

fn run(n: usize) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    // Earlier runs' brokers keep their threads, under the same names.
    let old_router = threads_named("router-0");
    let old_hub = threads_named("conduit-hub");
    let broker = rumqttd::Broker::new(rumqttd::Config {
        id: 0,
        router: probe_fleet_server::conduit_broker::router_config(),
        ..Default::default()
    });
    let hub = ConduitHub::attach(&broker).expect("hub");
    let cpu = Cpu {
        router: &threads_named("router-0") - &old_router,
        hub: &threads_named("conduit-hub") - &old_hub,
    };
    let base = Instant::now();
    let since_base = move || u64::try_from(base.elapsed().as_nanos()).unwrap();

    // Robots dial in, subscribe to their commands and leave their state and
    // counters retained, as a robot does before the fleet opens its channel.
    let from = cpu.read();
    let t = Instant::now();
    let mut robots: Vec<Robot> = (0..n)
        .map(|i| {
            let id = Uuid::new_v4();
            let (mut tx, rx) = broker.link(&format!("robot-{i}")).expect("link");
            for filter in command_filters(id) {
                tx.subscribe(filter.path).expect("subscribe");
            }
            Robot { id, tx, _rx: rx }
        })
        .collect();
    for r in &mut robots {
        let id = r.id;
        publish(&rt, &mut r.tx, state_topic(id), report(id, 0));
        publish(&rt, &mut r.tx, counters_topic(id), vec![0_u8; 200]);
    }
    cpu.line("dial", n, t.elapsed(), 2 * n, from);

    let from = cpu.read();
    let t = Instant::now();
    let (adapters, mut states) = open(&hub, &robots);
    cpu.line("open", n, t.elapsed(), n, from);

    states.truncate(TIMED);
    steady(&rt, &mut robots, states, &cpu, since_base);

    // Counters are retained and nothing subscribes to them, so the router matches
    // each one against every filter it holds.
    let from = cpu.read();
    let t = Instant::now();
    for _ in 0..COUNTER_ROUNDS {
        for r in &mut robots {
            let id = r.id;
            publish(&rt, &mut r.tx, counters_topic(id), vec![0_u8; 200]);
        }
    }
    let wall = t.elapsed();
    // The router works through the queue after the last send returns.
    std::thread::sleep(Duration::from_millis(500));
    cpu.line("counters", n, wall, COUNTER_ROUNDS * n, from);

    // The fleet opens every channel again while the old ones still stand, as when
    // every robot reconnects at once.
    let from = cpu.read();
    let t = Instant::now();
    let (again, _states) = open(&hub, &robots);
    drop(adapters);
    cpu.line("reopen", n, t.elapsed(), n, from);
    drop(again);
}

#[test]
#[ignore = "a measurement, run by hand in release"]
fn embedded_broker_load() {
    let sizes: Vec<usize> = std::env::var("BROKER_LOAD_ROBOTS")
        .unwrap_or_else(|_| "50,100,200,300".to_owned())
        .split(',')
        .map(|s| s.trim().parse().expect("robot counts"))
        .collect();
    for n in sizes {
        run(n);
    }
}

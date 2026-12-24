//! Virtual robots on a broker in the test process: what a fleet control sees of
//! their connection, over plaintext and mutual TLS.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use probe_vda_robot::link::Link;
use probe_vda_robot::robot::Robot;
use probe_vda_robot::roster::Roster;
use rumqttd::local::{LinkRx, LinkTx};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::task::JoinHandle;

#[path = "support/schema.rs"]
mod schema;

const ID: &str = "11111111-1111-1111-1111-111111111111";
/// How long a message may take to come, far past what any takes.
const PATIENCE: Duration = Duration::from_secs(20);

/// A certificate, its key and the CA that signed them, as files.
struct Pki {
    dir: PathBuf,
}

impl Pki {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("vda-robot-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let ca = probe_tls::issue::new_ca("test", 1).unwrap();
        let broker = probe_tls::issue::new_leaf(
            &ca.cert_pem,
            &ca.key_pem,
            probe_tls::issue::LeafKind::Server,
            &["127.0.0.1".to_owned()],
            1,
        )
        .unwrap();
        let robot = probe_tls::issue::new_robot_leaf(&ca.cert_pem, &ca.key_pem, ID, 1).unwrap();
        for (stem, issued) in [("ca", ca), ("broker", broker), ("robot", robot)] {
            probe_tls::issue::write_pair(&dir, stem, &issued).unwrap();
        }
        Self { dir }
    }

    fn file(&self, name: &str) -> String {
        self.dir.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Pki {
    fn drop(&mut self) {
        // A file left behind is in the OS's temporary folder.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A broker with the fleet's end of the robot's topics linked to it.
struct Fleet {
    port: u16,
    sends: LinkTx,
    hears: LinkRx,
}

impl Fleet {
    fn new(pki: Option<&Pki>) -> Self {
        // rumqttd takes the process's provider; an earlier test may have set it.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let port = free_port();
        let settings = rumqttd::ServerSettings {
            name: "v4".to_owned(),
            listen: format!("127.0.0.1:{port}").parse().unwrap(),
            tls: pki.map(|p| rumqttd::TlsConfig::Rustls {
                capath: Some(p.file("ca.crt")),
                certpath: p.file("broker.crt"),
                keypath: p.file("broker.key"),
            }),
            next_connection_delay_ms: 0,
            connections: rumqttd::ConnectionSettings {
                connection_timeout_ms: 5_000,
                max_payload_size: 1024 * 1024,
                max_inflight_count: 100,
                auth: None,
                external_auth: None,
                dynamic_filters: false,
            },
        };
        let mut broker = rumqttd::Broker::new(rumqttd::Config {
            id: 0,
            router: rumqttd::RouterConfig {
                max_connections: 10,
                max_outgoing_packet_count: 200,
                max_segment_size: 1024 * 1024,
                max_segment_count: 10,
                ..Default::default()
            },
            v4: Some(HashMap::from([("v4".to_owned(), settings)])),
            ..Default::default()
        });
        let (mut sends, hears) = broker.link("fleet").unwrap();
        for name in ["connection", "state", "factsheet"] {
            sends.subscribe(topic(name)).unwrap();
        }
        std::thread::spawn(move || {
            // A broker that cannot listen shows as one that never answers.
            let _ = broker.start();
        });
        // A robot refused here would dial again, and its record would say so.
        let deadline = Instant::now() + PATIENCE;
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(Instant::now() < deadline, "the broker never listened");
            std::thread::sleep(Duration::from_millis(20));
        }
        Self { port, sends, hears }
    }

    fn send(&mut self, name: &str, message: &Value) {
        schema::check(name, message);
        self.sends
            .publish(topic(name), message.to_string())
            .unwrap();
    }

    /// The next message on `name` that is `wanted`; the test fails without one.
    async fn hear(&mut self, name: &str, wanted: impl Fn(&Value) -> bool) -> Value {
        let topic = topic(name);
        let deadline = Instant::now() + PATIENCE;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Ok(heard) = tokio::time::timeout(left, self.hears.next()).await else {
                panic!("no such message on {name}");
            };
            let heard = heard.unwrap();
            if let Some(rumqttd::Notification::Forward(forward)) = heard
                && forward.publish.topic == topic.as_bytes()
            {
                let message: Value = serde_json::from_slice(&forward.publish.payload).unwrap();
                schema::check(name, &message);
                if wanted(&message) {
                    return message;
                }
            }
        }
    }

    async fn connection(&mut self, state: &str) -> Value {
        self.hear("connection", |m| m["connectionState"] == state)
            .await
    }
}

/// A free port below every OS's ephemeral range. Processes started one after another
/// begin far apart, so that test runs side by side do not meet on one broker.
fn free_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let start = 20_000 + u16::try_from(std::process::id().wrapping_mul(7_919) % 10_000).unwrap();
    loop {
        let port = start + NEXT.fetch_add(1, Ordering::Relaxed);
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
}

fn topic(name: &str) -> String {
    format!("/tenants/{}/vda5050/{name}", ID.replace('-', ""))
}

struct Running {
    stop: watch::Sender<bool>,
    link: JoinHandle<()>,
    recorded: std::sync::mpsc::Receiver<String>,
}

/// Runs a robot at the origin of map `m` with `more` keys in its roster.
fn run(port: u16, pki: Option<&Pki>, more: &str) -> Running {
    let ca = pki.map_or(String::new(), |p| format!("ca = {:?}", p.file("ca.crt")));
    let own = pki.map_or(String::new(), |p| {
        format!(
            "cert = {:?}\nkey = {:?}",
            p.file("robot.crt"),
            p.file("robot.key")
        )
    });
    let roster = Roster::parse(
        &format!(
            "[fleet]\nbroker = \"127.0.0.1:{port}\"\n{ca}\n[[robots]]\nid = \"{ID}\"\n\
             serial_number = \"V1\"\nstart = {{ x = 0.0, y = 0.0, map = \"m\" }}\n\
             maps = [{{ id = \"m\", version = \"1\" }}]\n{own}\n{more}\n"
        ),
        Path::new("."),
    )
    .unwrap();
    let robot = roster.robots[0].clone();
    let tls = roster.fleet.tls_for(&robot).unwrap();
    let (stop, stopping) = watch::channel(false);
    let (record, recorded) = std::sync::mpsc::channel();
    let link = Link::new(Robot::new(robot), roster.fleet.address().unwrap(), tls).recorded(record);
    Running {
        stop,
        link: tokio::spawn(link.run(stopping)),
        recorded,
    }
}

fn header() -> Value {
    json!({
        "headerId": 0, "timestamp": "2026-01-01T00:00:00.000Z", "version": "3.0.1",
        "manufacturer": "Probe", "serialNumber": "V1",
    })
}

fn order(id: &str, length: f64) -> Value {
    let node = |sequence: u32, id: &str, x: f64| {
        json!({
            "nodeId": id, "sequenceId": sequence, "released": true, "actions": [],
            "nodePosition": { "x": x, "y": 0.0, "mapId": "m" },
        })
    };
    let mut order = header();
    order["orderId"] = json!(id);
    order["orderUpdateId"] = json!(0);
    order["nodes"] = json!([node(0, "A", 0.0), node(2, "B", length)]);
    order["edges"] = json!([{ "edgeId": "e", "sequenceId": 1, "released": true, "actions": [] }]);
    order
}

async fn drives_an_order_and_leaves(pki: Option<&Pki>) {
    let mut fleet = Fleet::new(pki);
    let robot = run(fleet.port, pki, "");
    let online = fleet.connection("ONLINE").await;
    assert_eq!(
        (&online["version"], &online["serialNumber"]),
        (&json!("3.0.1"), &json!("V1"))
    );
    let sheet = fleet.hear("factsheet", |_| true).await;
    assert_eq!(sheet["physicalParameters"]["maximumSpeed"], 1.5);

    fleet.send("order", &order("o1", 1.0));
    let taken = fleet.hear("state", |s| s["orderId"] == "o1").await;
    assert_eq!(taken["nodeStates"][0]["nodeId"], "B");
    let there = fleet.hear("state", |s| s["lastNodeId"] == "B").await;
    assert!(there["headerId"].as_u64() > taken["headerId"].as_u64());
    assert_eq!(there["mobileRobotPosition"]["x"], 1.0);

    let mut asked = header();
    asked["actions"] =
        json!([{ "actionId": "f", "actionType": "factsheetRequest", "blockingType": "NONE" }]);
    fleet.send("instantActions", &asked);
    let again = fleet.hear("factsheet", |_| true).await;
    assert!(again["headerId"].as_u64() > sheet["headerId"].as_u64());

    robot.stop.send(true).unwrap();
    robot.link.await.unwrap();
    fleet.connection("OFFLINE").await;

    // The record has both sides of it, in order, and no state without news.
    let lines: Vec<Value> = robot
        .recorded
        .try_iter()
        .map(|line| serde_json::from_str(&line).unwrap())
        .collect();
    let told: Vec<_> = lines
        .iter()
        .filter(|l| l["topic"] != "state")
        .map(|l| (l["way"].as_str().unwrap(), l["topic"].as_str().unwrap()))
        .collect();
    assert_eq!(
        told,
        [
            ("out", "connection"),
            ("out", "factsheet"),
            ("in", "order"),
            ("in", "instantActions"),
            ("out", "factsheet"),
            ("out", "connection"),
        ]
    );
    assert!(lines.iter().all(|l| l["robot"] == "V1" && l["at"].is_i64()));
    let states: Vec<_> = lines.iter().filter(|l| l["topic"] == "state").collect();
    let last = &states[states.len() - 1]["message"];
    assert_eq!(last["lastNodeId"], "B");
    let news = |state: &Value| {
        let mut news = state["message"].clone();
        for (part, key) in [
            ("", "headerId"),
            ("", "timestamp"),
            ("", "mobileRobotPosition"),
            ("", "velocity"),
            ("", "distanceSinceLastNode"),
            ("/powerSupply", "stateOfCharge"),
        ] {
            let part = news.pointer_mut(part).unwrap().as_object_mut().unwrap();
            part.remove(key).unwrap();
        }
        news
    };
    assert!(states.windows(2).all(|two| news(two[0]) != news(two[1])));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_robot_comes_online_drives_and_goes_offline() {
    drives_an_order_and_leaves(None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_robot_does_so_over_mutual_tls_with_its_own_certificate() {
    drives_an_order_and_leaves(Some(&Pki::new())).await;
}

/// A fleet that comes up after the robot still learns that it is there and what it
/// is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_later_subscriber_gets_the_connection_and_the_factsheet() {
    let mut fleet = Fleet::new(None);
    let _robot = run(fleet.port, None, "");
    fleet.hear("state", |_| true).await;

    let mut options = rumqttc::MqttOptions::new("late", "127.0.0.1", fleet.port);
    options.set_max_packet_size(1024 * 1024, 1024 * 1024);
    let (client, mut events) = rumqttc::AsyncClient::new(options, 8);
    for name in ["connection", "factsheet"] {
        client
            .subscribe(topic(name), rumqttc::QoS::AtLeastOnce)
            .await
            .unwrap();
    }
    let mut kept = HashMap::new();
    tokio::time::timeout(PATIENCE, async {
        while kept.len() < 2 {
            if let rumqttc::Event::Incoming(rumqttc::Packet::Publish(p)) =
                events.poll().await.unwrap()
            {
                kept.insert(p.topic.clone(), p.payload.clone());
            }
        }
    })
    .await
    .expect("both are kept by the broker");
    let connection: Value = serde_json::from_slice(&kept[&topic("connection")]).unwrap();
    assert_eq!(connection["connectionState"], "ONLINE");
}

/// The link goes without a word: the broker says so for the robot, which drives on
/// to the end of its base meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_robot_is_reported_broken_and_comes_back_further_on() {
    let mut fleet = Fleet::new(None);
    let _robot = run(
        fleet.port,
        None,
        "drop_link = { after_s = 1.0, for_s = 3.0 }",
    );
    fleet.connection("ONLINE").await;
    fleet.send("order", &order("o1", 1.0));
    fleet.hear("state", |s| s["orderId"] == "o1").await;
    fleet.connection("CONNECTION_BROKEN").await;
    fleet.connection("ONLINE").await;
    let back = fleet.hear("state", |_| true).await;
    assert_eq!(back["lastNodeId"], "B", "it finished what was released");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_order_leaves_no_trace_until_it_is_sent_again() {
    let mut fleet = Fleet::new(None);
    let _robot = run(fleet.port, None, "lose_order_every = 1");
    fleet.connection("ONLINE").await;
    fleet.send("order", &order("o1", 1.0));
    // Heard after the order, this is answered.
    let mut asked = header();
    asked["actions"] =
        json!([{ "actionId": "s", "actionType": "stateRequest", "blockingType": "NONE" }]);
    fleet.send("instantActions", &asked);
    let state = fleet
        .hear("state", |s| s["instantActionStates"][0]["actionId"] == "s")
        .await;
    assert_eq!(
        (&state["orderId"], &state["errors"]),
        (&json!(""), &json!([]))
    );

    let mut fleet = Fleet::new(None);
    let _robot = run(fleet.port, None, "lose_order_every = 2");
    fleet.connection("ONLINE").await;
    fleet.send("order", &order("o1", 0.5));
    fleet
        .hear("state", |s| s["lastNodeId"] == "B" && s["driving"] == false)
        .await;
    let mut next = order("o2", 1.0);
    next["nodes"][0]["nodePosition"]["x"] = json!(0.5);
    fleet.send("order", &next);
    fleet.send("order", &next);
    fleet.hear("state", |s| s["orderId"] == "o2").await;
}

/// A robot that speaks every 30 s still says every event at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sparse_robot_speaks_at_events_only() {
    let mut fleet = Fleet::new(None);
    let _robot = run(fleet.port, None, "state_interval_s = 30.0");
    fleet.connection("ONLINE").await;
    fleet.send("order", &order("o1", 2.0));
    let taken = fleet.hear("state", |s| s["orderId"] == "o1").await;
    let there = fleet
        .hear("state", |s| s["lastNodeId"] == "B" && s["driving"] == false)
        .await;
    let sent = there["headerId"].as_u64().unwrap() - taken["headerId"].as_u64().unwrap();
    assert!(sent <= 4, "{sent} states for one edge");
}

/// A robot whose shortest interval is its longest speaks at no event: what changed
/// in between is told with the next state, and asking brings none sooner.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_robot_on_a_fixed_interval_speaks_at_no_event() {
    let mut fleet = Fleet::new(None);
    let _robot = run(
        fleet.port,
        None,
        "state_interval_s = 3.0\nminimum_state_interval_s = 3.0",
    );
    let sheet = fleet.hear("factsheet", |_| true).await;
    assert_eq!(
        sheet["protocolLimits"]["timing"]["minimumStateInterval"],
        3.0
    );
    let first = fleet.hear("state", |_| true).await;
    fleet.send("order", &order("o1", 0.5));
    let mut asked = header();
    asked["actions"] =
        json!([{ "actionId": "s", "actionType": "stateRequest", "blockingType": "NONE" }]);
    fleet.send("instantActions", &asked);
    let began = Instant::now();
    let next = fleet.hear("state", |_| true).await;
    assert!(
        began.elapsed() > Duration::from_secs(2),
        "a state after {:?}",
        began.elapsed()
    );
    assert_eq!(
        next["headerId"].as_u64().unwrap(),
        first["headerId"].as_u64().unwrap() + 1
    );
    assert_eq!(
        (
            &next["orderId"],
            &next["instantActionStates"][0]["actionId"]
        ),
        (&json!("o1"), &json!("s"))
    );
}

/// A broker that takes its time to answer is dialled once, not over and over.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slow_dial_is_waited_for() {
    let broker = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let robot = run(broker.local_addr().unwrap().port(), None, "");
    let (first, _) = broker.accept().await.unwrap();
    // Twenty ticks of the robot go by with its CONNECT unanswered.
    let again = tokio::time::timeout(Duration::from_secs(1), broker.accept()).await;
    assert!(
        again.is_err(),
        "it gave the first dial up and dialled again"
    );
    drop(first);
    robot.stop.send(true).unwrap();
    robot.link.await.unwrap();
}

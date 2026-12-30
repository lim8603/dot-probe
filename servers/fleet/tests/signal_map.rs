//! The signal map from the robots' reports to the ledger and out over REST (ADR-110): every
//! note counts once whatever the writes are cut by, a layout redrawn on its map goes on with it,
//! another map is kept apart, and what is past its keep goes.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test` database) or skip, and
//! `PROBE_REQUIRE_DB` turns a skip into a failure. Each test writes under a map of its own.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use probe_fleet_interface::{Capabilities, LinkMedium, LinkSample, capability};
use probe_fleet_server::RobotSession;
use probe_fleet_server::comms_config::{CommsConfig, LinkNotes};
use probe_fleet_server::fleet_core::WorldParts;
use probe_fleet_server::ledger::{Intake, Ledger, pool_options};
use probe_fleet_server::link_drops::LinkDrop;
use probe_fleet_server::runtime::WorldInstall;
use probe_fleet_server::serve::{ReplaySources, RunInfo, ServerCommand, ws_router};
use probe_fleet_server::signal_map::keeper::{self, DEAD_ZONE_CODE, KeeperLinks, SignalFeed};
use probe_fleet_server::signal_map::store::{Asked, SignalBatch, SignalMap, SignalSettings};
use probe_fleet_server::signal_map::{
    CellSum, Gathered, SignalMedium, SignalNote, SignalSaid, day_of,
};
use probe_fleet_server::ws_auth::WsAuth;
use probe_router_astar::AstarRouter;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{broadcast, mpsc, watch};
use uuid::Uuid;

use common::auth::{SECRET, token_as};
use common::conduit::{branch_runtime, drive_until};
use common::db::database_url;
use common::scripted::scripted_port;
use common::world::line_world;

const CELL_MM: i32 = 2_000;

async fn ledger() -> Option<Ledger> {
    let url = database_url()?;
    Some(Ledger::connect(&url).await.expect("connect + migrate"))
}

/// A map no other test writes under.
fn floor() -> Arc<str> {
    format!("t-signal-{}", Uuid::new_v4()).into()
}

fn now_ms() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(now.as_millis()).unwrap()
}

fn heard(map: &Arc<str>, wall_ms: i64, x: f64, signal_dbm: Option<i32>) -> SignalNote {
    SignalNote {
        robot_id: Uuid::new_v4(),
        wall_ms,
        map: Arc::clone(map),
        at: (x, 1.0),
        medium: SignalMedium::Wifi,
        said: SignalSaid::Heard {
            signal_dbm,
            quality_db: Some(12),
        },
    }
}

fn batch(notes: &[SignalNote]) -> SignalBatch {
    let mut gathered = Gathered::new(CELL_MM);
    for note in notes {
        gathered.add(note);
    }
    SignalBatch::new(gathered.take())
}

/// Everything the ledger holds of `map`, in the order of the cells.
async fn held(ledger: &Ledger, map: &Arc<str>) -> Vec<CellSum> {
    let asked = Asked {
        map: Arc::clone(map),
        from_day: 0,
    };
    let mut cells = ledger.signal_cells(&asked, CELL_MM).await.unwrap();
    cells.sort_by_key(|cell| (cell.medium, cell.cell));
    cells
}

async fn rows_of(ledger: &Ledger, map: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ledger.signal_cells WHERE map_id = $1")
        .bind(map)
        .fetch_one(ledger.pool())
        .await
        .unwrap()
}

/// A write, then a restart, then another of the same day: one row, with both in it.
#[tokio::test]
async fn two_writes_of_a_day_are_added_up_in_one_row() {
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let now = now_ms();
    let before = batch(&[
        heard(&map, now, 1.0, Some(-61)),
        heard(&map, now, 1.0, Some(-88)),
    ]);
    ledger.add_signal(&before, CELL_MM).await.unwrap();

    let again = Ledger::from_pool(ledger.pool().clone());
    let mut drop = heard(&map, now + 5, 1.0, None);
    drop.said = SignalSaid::Dropped { ms: 4_000 };
    let after = batch(&[heard(&map, now + 5, 1.0, Some(-61)), drop]);
    again.add_signal(&after, CELL_MM).await.unwrap();

    assert_eq!(rows_of(&ledger, &map).await, 1);
    let cells = held(&ledger, &map).await;
    assert_eq!(cells.len(), 1);
    let cell = &cells[0];
    assert_eq!((cell.samples, cell.drops, cell.drop_ms), (3, 1, 4_000));
    assert_eq!((cell.signal[10], cell.signal[15]), (1, 2));
    assert_eq!(cell.quality.iter().sum::<u64>(), 3);
    assert_eq!((cell.first_ms, cell.last_ms), (now, now + 5));
}

/// A NUL in the name of the map is no text to the database: it holds no row back.
#[tokio::test]
async fn a_nul_in_the_name_of_a_map_holds_nothing_back() {
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let named: Arc<str> = format!("{map}\0-1").into();
    let write = batch(&[heard(&named, now_ms(), 1.0, Some(-61))]);
    ledger.add_signal(&write, CELL_MM).await.unwrap();
    assert_eq!(rows_of(&ledger, &format!("{map}-1")).await, 1);
}

/// The ledger took a write and its answer was lost: sent again, it adds nothing.
#[tokio::test]
async fn a_write_sent_again_counts_once() {
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let batch = batch(&[
        heard(&map, now_ms(), 1.0, Some(-61)),
        heard(&map, now_ms(), 5.0, Some(-61)),
    ]);
    // As where only part of it was taken.
    let mut part = batch.clone();
    part.rows.retain(|key, _| key.cell.0 == 0);
    ledger.add_signal(&part, CELL_MM).await.unwrap();
    for _ in 0..2 {
        ledger.add_signal(&batch, CELL_MM).await.unwrap();
    }
    let samples: Vec<u64> = held(&ledger, &map)
        .await
        .iter()
        .map(|cell| cell.samples)
        .collect();
    assert_eq!(samples, [1, 1]);
}

/// Around a takeover both fleets of a pair write the same day, at the same time and over the
/// same cells: neither covers the other's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_fleets_that_write_the_same_cells_both_count() {
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let now = now_ms();
    let notes: Vec<SignalNote> = (0..300)
        .map(|cell| heard(&map, now, f64::from(cell) * 2.0, Some(-61)))
        .collect();
    let mut writes = Vec::new();
    for _ in 0..2 {
        let ledger = ledger.clone();
        let notes = notes.clone();
        writes.push(tokio::spawn(async move {
            for _ in 0..10 {
                ledger.add_signal(&batch(&notes), CELL_MM).await.unwrap();
            }
        }));
    }
    for write in writes {
        write.await.unwrap();
    }
    assert_eq!(rows_of(&ledger, &map).await, 300);
    let cells = held(&ledger, &map).await;
    let short: Vec<u64> = cells
        .iter()
        .map(|cell| cell.samples)
        .filter(|samples| *samples != 20)
        .collect();
    assert_eq!(short, [0_u64; 0], "each of 10 writes of 2 fleets");
}

/// A cell of one map holds nothing of what was heard at the same coordinates of another, and
/// each has its own again when the fleet is back on it.
#[tokio::test]
async fn what_was_heard_on_another_map_is_kept_apart() {
    let Some(ledger) = ledger().await else { return };
    let (old, new) = (floor(), floor());
    let now = now_ms();
    // One write holds both sides of the swap.
    let write = batch(&[
        heard(&old, now, 1.0, Some(-88)),
        heard(&new, now + 1, 1.0, Some(-55)),
        heard(&new, now + 1, 1.0, Some(-55)),
    ]);
    ledger.add_signal(&write, CELL_MM).await.unwrap();
    let of = |cells: Vec<CellSum>| (cells.len(), cells[0].samples, cells[0].signal[10]);
    assert_eq!(of(held(&ledger, &new).await), (1, 2, 0));
    assert_eq!(of(held(&ledger, &old).await), (1, 1, 1));
    // Cells of another size are not laid over these.
    let asked = Asked {
        map: new,
        from_day: 0,
    };
    let coarser = ledger.signal_cells(&asked, 5_000).await.unwrap();
    assert_eq!(coarser, []);
}

fn drop_at(map: &Arc<str>, started_wall_ms: i64) -> LinkDrop {
    LinkDrop {
        robot_id: Uuid::new_v4(),
        started_wall_ms,
        duration: Duration::from_secs(5),
        from: (1.0, 1.0),
        to: (7.0, 1.0),
        link_before: Some(LinkSample {
            medium: LinkMedium::Wifi,
            signal_dbm: Some(-86),
            ..LinkSample::default()
        }),
        map: Some(Arc::clone(map)),
        rebooted: false,
    }
}

/// The map and the link drops go together once they are past their keep.
#[tokio::test]
async fn what_is_past_its_keep_is_deleted() {
    const DAY_MS: i64 = 86_400_000;
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let now = now_ms();
    for days in [0, 89, 91, 400] {
        let at = now - days * DAY_MS;
        let write = batch(&[heard(&map, at, 1.0, Some(-61))]);
        ledger.add_signal(&write, CELL_MM).await.unwrap();
        let drop = drop_at(&map, at);
        ledger.record_link_drop(&drop).await.unwrap();
    }
    // How many it deleted is not told by: the keepers of the other tests sweep as well.
    ledger.prune_signal(90).await.unwrap();
    assert_eq!(rows_of(&ledger, &map).await, 2);
    let asked = Asked { map, from_day: 0 };
    let kept = ledger.signal_drops(&asked, None, 10).await.unwrap();
    let ages: Vec<i64> = kept
        .iter()
        .map(|drop| (now - drop.started_ms) / DAY_MS)
        .collect();
    assert_eq!(ages, [0, 89]);
}

/// A keeper at work, with the ends the test holds.
struct Kept {
    notes: mpsc::Sender<SignalNote>,
    ledger: watch::Sender<Option<Ledger>>,
    commands: mpsc::Receiver<ServerCommand>,
    task: tokio::task::JoinHandle<()>,
}

/// Keeps the signal map of `map` in `ledger`, adding to it every `every`.
fn keep(ledger: Option<Ledger>, map: &Arc<str>, every: Duration) -> Kept {
    let (notes, notes_rx) = mpsc::channel(1_024);
    let (ledger, reached) = watch::channel(ledger);
    let (commands_tx, commands) = mpsc::channel(16);
    let settings = SignalSettings {
        every,
        ..SignalSettings::default()
    };
    let (_, on) = watch::channel(Some(map.to_string()));
    let task = keeper::spawn(
        SignalFeed {
            notes: notes_rx,
            lost: Arc::new(AtomicU64::new(0)),
        },
        KeeperLinks {
            ledger: reached,
            map: Arc::new(SignalMap::new(settings, on)),
            comms: Arc::new(CommsConfig::default()),
            commands: commands_tx,
        },
    );
    Kept {
        notes,
        ledger,
        commands,
        task,
    }
}

async fn samples(ledger: &Ledger, map: &Arc<str>) -> u64 {
    held(ledger, map)
        .await
        .iter()
        .map(|cell| cell.samples)
        .sum()
}

/// While the ledger is not reached, and while its database refuses or does not answer, the
/// robots' notes are taken all the same; once it is there again all of them are in, once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn notes_go_on_being_taken_while_the_database_is_gone() {
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let mut kept = keep(None, &map, Duration::from_millis(50));
    let mut sent = 0_u64;
    let mut say = async |kept: &mut Kept, notes: u32| {
        for _ in 0..notes {
            let note = heard(&map, now_ms(), 1.0, Some(-61));
            let given = tokio::time::timeout(Duration::from_millis(500), kept.notes.send(note));
            given.await.expect("taken at once").unwrap();
            sent += 1;
        }
        sent
    };
    say(&mut kept, 2_000).await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    // A database that takes the connection and never says a word.
    let mute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = mute.local_addr().unwrap().port();
    let gone = pool_options()
        .acquire_timeout(Duration::from_millis(300))
        .connect_lazy(&format!("postgresql://probe:probe@127.0.0.1:{port}/x"))
        .unwrap();
    kept.ledger.send_replace(Some(Ledger::from_pool(gone)));
    for _ in 0..5 {
        say(&mut kept, 1_500).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    kept.ledger.send_replace(Some(ledger.clone()));
    let sent = say(&mut kept, 10).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while samples(&ledger, &map).await < sent && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(samples(&ledger, &map).await, sent);
    assert_eq!(rows_of(&ledger, &map).await, 1);
}

/// The fleet stops between two writes: what was gathered since the last goes in as it ends.
#[tokio::test]
async fn what_was_gathered_last_is_written_as_the_fleet_stops() {
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let kept = keep(Some(ledger.clone()), &map, Duration::from_hours(1));
    for _ in 0..3 {
        let note = heard(&map, now_ms(), 1.0, Some(-61));
        kept.notes.send(note).await.unwrap();
    }
    drop(kept.notes);
    let ended = tokio::time::timeout(Duration::from_secs(10), kept.task).await;
    ended.expect("it ends with its robots").unwrap();
    assert_eq!(samples(&ledger, &map).await, 3);
}

/// A dead zone that is there as the fleet starts is not told of; one that comes to be is, once,
/// as an event and not an alarm.
#[tokio::test]
async fn a_new_dead_zone_is_told_of_once() {
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let there = batch(&[heard(&map, now_ms(), 1.0, Some(-110))]);
    ledger.add_signal(&there, CELL_MM).await.unwrap();

    let mut kept = keep(Some(ledger.clone()), &map, Duration::from_millis(50));
    for (x, signal_dbm) in [(1.0, -110), (41.0, -110), (81.0, -60), (43.0, -110)] {
        let note = heard(&map, now_ms(), x, Some(signal_dbm));
        kept.notes.send(note).await.unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    drop(kept.notes);
    kept.task.await.unwrap();
    let mut told = Vec::new();
    while let Some(command) = kept.commands.recv().await {
        let ServerCommand::FleetEvent { event, .. } = command else {
            panic!("not an event");
        };
        told.push((event.0, event.2["x"].clone(), event.2["medium"].clone()));
    }
    let new = (DEAD_ZONE_CODE, "41.0".to_owned(), "wifi".to_owned());
    assert_eq!(told, [new]);
}

/// From a robot's reports to the ledger. A layout redrawn on the same map goes on with what was
/// gathered there: a cell is a place on the map, wherever the nodes are. One on another map has
/// a signal map of its own, though the robot says it stands at the same coordinates.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_redrawn_layout_goes_on_with_its_map_and_another_map_has_its_own() {
    let Some(ledger) = ledger().await else { return };
    let mut rt = branch_runtime();
    let (notes, lost) = rt.take_signal_notes_rx().expect("not taken yet");
    assert!(rt.take_signal_notes_rx().is_none(), "taken once");
    let map = Arc::new(SignalMap::new(SignalSettings::default(), rt.map_told()));
    let (commands, _commands) = mpsc::channel(4);
    let (_reached, reached) = watch::channel(Some(ledger.clone()));
    let task = keeper::spawn(
        SignalFeed {
            notes,
            lost: Arc::clone(&lost),
        },
        KeeperLinks {
            ledger: reached,
            map: Arc::clone(&map),
            comms: rt.comms(),
            commands,
        },
    );
    let robot = Uuid::new_v4();
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let (port, handles) = scripted_port(robot, caps);
    rt.register_robot(RobotSession::new(Box::new(port)));
    let link = LinkSample {
        medium: LinkMedium::Cellular,
        signal_dbm: Some(-97),
        ..LinkSample::default()
    };
    // Maps no other run of this test drew on.
    let [floor, upper] = [(); 2].map(|()| format!("t-signal-{}", Uuid::new_v4()));
    let mut hashes = Vec::new();
    for (name, redrawn, map) in [
        ("one", false, &floor),
        ("two", true, &floor),
        ("three", true, &upper),
    ] {
        let (mut graph, zones) = line_world();
        if redrawn {
            graph = branch_graph();
        }
        rt.install_world(WorldInstall {
            hash: Some(name.to_owned()),
            parts: WorldParts {
                planner: Box::new(AstarRouter::new(graph.clone())),
                graph,
                zones,
                ports: Vec::new(),
                equipments: Vec::new(),
                protocols: Vec::new(),
                map: map.clone(),
                chargers: Vec::new(),
            },
        });
        hashes.push(rt.layout().expect("a layout").hash.clone());
        drive_until(&mut rt, Duration::from_millis(1_500), |_| {
            handles.state_over(robot, 1.0, 1.0, link.clone());
            false
        })
        .await;
    }
    assert_ne!(hashes[0], hashes[1], "the same map, drawn anew");
    assert!(handles.interrupts.lock().unwrap().is_empty());
    rt.shutdown().await;
    task.await.unwrap();
    assert_eq!(lost.load(Ordering::Relaxed), 0);
    for (map, at_least, at_most) in [(&floor, 2, 6), (&upper, 1, 3)] {
        let rows: Vec<(String, i32, i32, i32)> = sqlx::query_as(
            "SELECT medium, cx, samples, signal[9] FROM ledger.signal_cells WHERE map_id = $1",
        )
        .bind(map)
        .fetch_all(ledger.pool())
        .await
        .unwrap();
        assert_eq!(rows.len(), 1, "one row of the cell: {rows:?}");
        let (medium, cx, samples, at_97) = &rows[0];
        assert_eq!((medium.as_str(), *cx), ("cellular", 0));
        assert_eq!(samples, at_97);
        assert!(
            (at_least..=at_most).contains(samples),
            "a sample a second: {samples}"
        );
    }
}

/// Another network than [`line_world`]'s.
fn branch_graph() -> probe_world::RouteGraph {
    use common::world::{link, node};
    probe_world::RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0), node("B", 20.0)],
        &link("AB", "A", "B"),
    )
}

/// Serves the REST surface over `intake` for the signal map of `map`.
async fn serve(intake: Intake, map: Option<Arc<str>>, notes: LinkNotes) -> u16 {
    let (frames, _) = broadcast::channel(4);
    let (commands, _commands) = mpsc::channel(4);
    let comms = Arc::new(CommsConfig::default());
    comms.apply_link_notes(notes).unwrap();
    let on = watch::channel(map.map(|map| map.to_string())).1;
    let app = ws_router(
        frames,
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        commands,
        intake,
        RunInfo {
            comms,
            signal_map: Arc::new(SignalMap::new(SignalSettings::default(), on)),
            ..RunInfo::default()
        },
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    port
}

async fn get(port: u16, path: &str) -> (u16, serde_json::Value) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let bearer = token_as("Operator");
    // HTTP/1.0: the body comes whole, not in chunks.
    let request = format!("GET {path} HTTP/1.0\r\nAuthorization: Bearer {bearer}\r\n\r\n");
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8(raw).unwrap();
    let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body = text.split_once("\r\n\r\n").unwrap().1;
    (status, serde_json::from_str(body).unwrap())
}

/// The cells, the zones and the drops, over one medium or all, and of today or longer back.
#[tokio::test]
async fn the_map_is_read_by_medium_and_days() {
    const DAY_MS: i64 = 86_400_000;
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let now = now_ms();
    let mut notes = vec![
        heard(&map, now, 1.0, Some(-61)),
        heard(&map, now, 3.0, None),
        heard(&map, now - 3 * DAY_MS, 21.0, Some(-61)),
        heard(&map, now - 20 * DAY_MS, 31.0, Some(-61)),
    ];
    notes.push(SignalNote {
        medium: SignalMedium::Cellular,
        ..heard(&map, now, 1.0, Some(-112))
    });
    for n in 0..4 {
        let drop = LinkDrop {
            // Two robots, and one gap in which its robot was off.
            robot_id: Uuid::from_u128(n % 2),
            rebooted: n == 3,
            from: (11.0, 1.0),
            ..drop_at(&map, now - i64::try_from(n).unwrap())
        };
        ledger.record_link_drop(&drop).await.unwrap();
        notes.extend(SignalNote::of_drop(&drop));
    }
    ledger.add_signal(&batch(&notes), CELL_MM).await.unwrap();

    let port = serve(
        Intake::Ledger(ledger),
        Some(Arc::clone(&map)),
        LinkNotes::default(),
    )
    .await;
    let cells = async |query: &str| {
        let (status, body) = get(port, &format!("/signal/cells{query}")).await;
        assert_eq!(status, 200, "{body}");
        let cells = body["cells"].as_array().unwrap().iter();
        let told: Vec<String> = cells
            .map(|cell| format!("{} {} {}", cell["x"], cell["medium"], cell["grade"]))
            .map(|cell| cell.replace('"', ""))
            .collect();
        assert_eq!(body["total_cells"], told.len());
        told
    };
    let week = [
        "11.0 wifi dead",
        "1.0 cellular weak",
        "3.0 wifi unknown",
        "1.0 wifi good",
        "21.0 wifi good",
    ];
    assert_eq!(cells("").await, week);
    assert_eq!(cells("?medium=cellular").await, [week[1]]);
    assert_eq!(
        cells("?days=1&medium=wifi").await,
        [week[0], week[2], week[3]]
    );
    assert_eq!(cells("?days=9999").await.len(), 6);

    let (_, body) = get(port, "/signal/cells?days=9999").await;
    assert_eq!(body["window"]["days"], 90);
    assert_eq!(body["window"]["map_id"], *map);
    assert_eq!(body["window"]["cell_m"], 2.0);
    let (_, body) = get(port, "/signal/cells").await;
    let unknown = &body["cells"][2];
    assert!(unknown["median_dbm"].is_null() && unknown["low_dbm"].is_null());
    assert_eq!(unknown["samples"], 1);
    assert_eq!(body["cells"][3]["median_dbm"], -63);

    let (_, body) = get(port, "/signal/zones").await;
    assert_eq!(body["total_zones"], 1);
    let zone = &body["zones"][0];
    assert_eq!((&zone["x"], &zone["area_m2"]), (&11.0.into(), &4.0.into()));
    assert_eq!((&zone["drops"], &zone["robots"]), (&3.into(), &2.into()));
    assert_eq!(zone["drop_ms"], 15_000);
    let (_, body) = get(port, "/signal/zones?medium=cellular").await;
    assert_eq!(body["zones"], serde_json::json!([]));

    let (_, body) = get(port, "/signal/drops?limit=2").await;
    assert_eq!(
        (&body["more"], body["drops"].as_array().unwrap().len()),
        (&true.into(), 2)
    );
    assert_eq!(body["drops"][0]["signal_dbm"], -86);
    let (_, body) = get(port, "/signal/drops").await;
    assert_eq!(
        (&body["more"], body["drops"].as_array().unwrap().len()),
        (&false.into(), 3)
    );

    assert_eq!(get(port, "/signal/cells?medium=radio").await.0, 400);
}

/// What is told of one medium is of that one: the window of a request for it is its own, and
/// how often its zones drop the link is counted from when it was first heard, whatever else
/// was heard on the map before.
#[tokio::test]
async fn a_medium_is_told_of_by_its_own_time() {
    const HOUR_MS: i64 = 3_600_000;
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let now = now_ms();
    let since = now - 2 * HOUR_MS;
    let over_cellular = |note: SignalNote| SignalNote {
        medium: SignalMedium::Cellular,
        ..note
    };
    let mut notes = vec![
        heard(&map, now - 72 * HOUR_MS, 1.0, Some(-61)),
        heard(&map, now, 1.0, Some(-61)),
        over_cellular(heard(&map, since, 11.0, Some(-80))),
    ];
    for n in 0..4 {
        let drop = drop_at(&map, now - 60_000 - n);
        let began = SignalNote::of_drop(&drop).map(over_cellular);
        notes.extend(began.map(|note| SignalNote {
            at: (11.0, 1.0),
            ..note
        }));
    }
    ledger.add_signal(&batch(&notes), CELL_MM).await.unwrap();
    let port = serve(
        Intake::Ledger(ledger),
        Some(Arc::clone(&map)),
        LinkNotes::default(),
    )
    .await;

    let (_, body) = get(port, "/signal/cells?medium=cellular").await;
    assert_eq!(body["window"]["observed_since_ms"], since);
    assert_eq!(body["window"]["last_ms"], now - 60_000);
    let (_, body) = get(port, "/signal/cells?medium=unknown").await;
    assert_eq!(body["total_cells"], 0);
    let window = &body["window"];
    assert!(
        window["observed_since_ms"].is_null() && window["last_ms"].is_null(),
        "nothing was heard over it: {window}"
    );
    let (_, body) = get(port, "/signal/cells").await;
    assert_eq!(body["window"]["observed_since_ms"], now - 72 * HOUR_MS);

    for query in ["?medium=cellular", ""] {
        let (_, body) = get(port, &format!("/signal/zones{query}")).await;
        assert_eq!(body["total_zones"], 1, "{query}");
        let zone = &body["zones"][0];
        assert_eq!(
            (&zone["medium"], &zone["drops"]),
            (&"cellular".into(), &4.into())
        );
        let rate = zone["drops_per_hour"].as_f64().unwrap();
        assert!((1.9..=2.0).contains(&rate), "{query}: {rate} an hour");
    }
}

/// A site larger than one answer holds: the worst cells are in it, and how many there are.
#[tokio::test]
async fn an_answer_holds_no_more_cells_than_its_limit() {
    let Some(ledger) = ledger().await else { return };
    let map = floor();
    let now = now_ms();
    let mut signal = [0_i32; 24];
    signal[16] = 1;
    sqlx::query(
        "INSERT INTO ledger.signal_cells \
         (map_id, cell_mm, day, medium, cx, cy, signal, quality, samples, drops, \
          drop_ms, first_at, last_at, last_batch) \
         SELECT $1, $2, DATE '1970-01-01' + $3, 'wifi', n, 0, $4, \
                array_fill(0, ARRAY[16]), 1, 0, 0, now(), now(), gen_random_uuid() \
           FROM generate_series(1, 20005) AS n",
    )
    .bind(&*map)
    .bind(CELL_MM)
    .bind(day_of(now))
    .bind(signal)
    .execute(ledger.pool())
    .await
    .unwrap();
    let weak = batch(&[heard(&map, now, -1.0, Some(-79))]);
    ledger.add_signal(&weak, CELL_MM).await.unwrap();
    let port = serve(
        Intake::Ledger(ledger.clone()),
        Some(map.clone()),
        LinkNotes::default(),
    )
    .await;
    let (_, body) = get(port, "/signal/cells").await;
    assert_eq!(body["total_cells"], 20_006);
    assert_eq!(body["cells"].as_array().unwrap().len(), 20_000);
    assert_eq!(body["cells"][0]["grade"], "weak");
    sqlx::query("DELETE FROM ledger.signal_cells WHERE map_id = $1")
        .bind(&*map)
        .execute(ledger.pool())
        .await
        .unwrap();
}

/// No ledger is an error to try again; no layout yet is an empty map.
#[tokio::test]
async fn a_fleet_with_no_ledger_or_no_layout_says_so() {
    let port = serve(Intake::Volatile, Some(floor()), LinkNotes::default()).await;
    for path in ["/signal/cells", "/signal/zones", "/signal/drops"] {
        let (status, body) = get(port, path).await;
        assert_eq!(status, 503, "{path}");
        assert_eq!(body["reason_code"], "fleet.ledger_not_reached", "{path}");
    }
    let Some(ledger) = ledger().await else { return };
    let port = serve(Intake::Ledger(ledger), None, LinkNotes::default()).await;
    for (path, list) in [
        ("/signal/cells", "cells"),
        ("/signal/zones", "zones"),
        ("/signal/drops", "drops"),
    ] {
        let (status, body) = get(port, path).await;
        assert_eq!(
            (status, &body[list]),
            (200, &serde_json::json!([])),
            "{path}"
        );
    }
}

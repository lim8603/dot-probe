//! The bench ledger against the database it stands in for: handed the same, both have a
//! next fleet run restore from the same.
//!
//! Skipped with no `TEST_FLEET_DATABASE_URL`, unless `PROBE_REQUIRE_DB` is set: it fails
//! then, as a skip reads as passed.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostInterfacePort, HostOrder, HostOrderStep, HostStepKind, HostSystem};
use serde_json::{Value, json};
use uuid::Uuid;

use super::ledger::Taped;
use super::scenes::line_with_a_spur;
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Cut, Log};
use crate::host_queue::QueuedHost;
use crate::ids::MissionId;
use crate::ledger::{Ledger, Withdrawal};
use crate::order_manager::OrderRecord;
use crate::persist::FleetPersistSnapshot;
use crate::runtime::Unwritten;
use crate::{ledger_outbox, ledger_restore};

const PATIENCE: Duration = Duration::from_mins(4);
/// How long the database may take to hold a commit.
const WRITES: Duration = Duration::from_secs(20);
/// Begins the upstream's id of every order of this test.
const PREFIX: &str = "t-linked-bench-";
const HOST: &str = "mes";

/// What was handed to the ledger by several fleet runs, each cut off with something in it
/// that only the ledger keeps: work done and under way, a payload left aboard, an order
/// and a withdrawal no tick took up, a dispatch awaiting its answer, a payload held, a
/// withdrawal refused whose robot has yet to stop for it, work taken away from a robot not
/// heard, a withdrawn payload on its way to a new destination and yet to turn to another.
/// Returns that, and the robots of it.
async fn taped() -> (Vec<Taped>, Vec<Uuid>) {
    let id = |name: &str| format!("{PREFIX}{}-{name}", Uuid::new_v4().simple());
    let log = Log::new();
    let robot = |serial, at| {
        let spec = VdaSpec {
            // Longer than a tick, so one ends with the answer to a dispatch still out.
            lag: Duration::from_millis(300),
            ..VdaSpec::new(serial, at)
        };
        VdaRobot::new(&spec, &log)
    };
    let (carrier, other) = (robot("VDA-A", (-5.0, 0.0)), robot("VDA-B", (10.0, 5.0)));
    let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(carrier.clone()), Arc::new(other.clone())];
    let mut bench = Bench::new(line_with_a_spur(), robots, Arc::clone(&log));
    bench.site.policy = r#"{"payload_hold": {"on_cancel": "refuse_wait"}}"#;
    bench.ledger.tape = Some(Vec::new());
    let for_carrier = |order: HostOrder| order.pinned_to(Some("VDA-A".to_owned()));
    let step = |kind, at: &str| vec![HostOrderStep::new(kind, at)];

    bench.start_fleet().await;
    let (pick, waits) = (id("pick"), id("waits"));
    let order = HostOrder::new(&pick, "M", "M", "pallet").with_steps(step(HostStepKind::Pick, "M"));
    bench.submit(for_carrier(order));
    bench
        .until(PATIENCE, "it takes the payload on", |_| {
            let actions = carrier.events().action_states;
            actions.iter().any(|action| !action.action_status.ended())
        })
        .await;
    bench.withdraw(&pick);
    bench
        .until(PATIENCE, "it is refused, and to wait", |b| {
            b.is_refused(&pick)
        })
        .await;
    bench.cut_fleet();

    bench.site.policy = super::HOLDS_WHEN_WITHDRAWN;
    bench.start_fleet().await;
    bench
        .until(PATIENCE, "a payload is aboard", |b| b.is_completed(&pick))
        .await;
    bench.submit(HostOrder::moving(&waits, "X").pinned_to(Some("VDA-B".to_owned())));
    bench.cut_fleet();

    bench.start_fleet().await;
    bench
        .until(PATIENCE, "a dispatch awaits its answer", |b| {
            let kept = b.ledger.fleet_state(other.id(), "unanswered");
            kept.is_some() && !b.is_completed(&waits)
        })
        .await;
    bench.cut_fleet();

    bench.start_fleet().await;
    let drop = id("drop");
    let order = HostOrder::new(&drop, "M", "P", "pallet").with_steps(step(HostStepKind::Drop, "P"));
    bench.submit(for_carrier(order));
    bench
        .until(PATIENCE, "the payload is on its way", |_| {
            carrier.standing().0 < -1.0
        })
        .await;
    bench.withdraw(&drop);
    bench
        .until(PATIENCE, "it is held", |b| !b.held().is_empty())
        .await;
    bench
        .until(PATIENCE, "the other order is done", |b| {
            b.is_completed(&waits)
        })
        .await;
    bench.submit(HostOrder::moving(id("next"), "D").pinned_to(Some("VDA-B".to_owned())));
    bench.cut_fleet_at(Cut::Answered).await;

    bench.start_fleet().await;
    let last = bench.orders.keys().find(|order| order.ends_with("next"));
    let last = last.expect("handed in").clone();
    bench.withdraw(&last);
    bench.cut_fleet();

    other.lose_reach();
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(2)).await;
    bench.cut_fleet();

    bench.start_fleet().await;
    let sent = bench.send_elsewhere(&drop, "M");
    sent.expect("its payload is known to be aboard");
    bench
        .until(PATIENCE, "the payload is on its way back", |_| {
            carrier.standing().0 > -3.0
        })
        .await;
    let sent = bench.send_elsewhere(&drop, "D");
    sent.expect("it is on its way");
    bench.tick().await;
    bench.cut_fleet();
    let robots = vec![carrier.id(), other.id()];
    (bench.ledger.tape.take().expect("the tape"), robots)
}

/// The test database, or `None` where a run without it may pass.
fn database_url() -> Option<String> {
    let url = std::env::var("TEST_FLEET_DATABASE_URL").ok();
    if url.is_none() {
        let required = std::env::var("PROBE_REQUIRE_DB").is_ok();
        assert!(!required, "TEST_FLEET_DATABASE_URL is not set");
        eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
    }
    let name = |url: &String| {
        let path = url.split('?').next().unwrap_or_default().to_owned();
        assert!(
            path.ends_with("_test"),
            "the test writes to `{path}` for real"
        );
    };
    url.inspect(name)
}

/// Lets go of all this test wrote, now or in a run that failed.
async fn clean(ledger: &Ledger, robots: &[Uuid]) {
    for (sql, by_robot) in [
        (
            "DELETE FROM ledger.robot_payload WHERE robot_id = ANY($1)",
            true,
        ),
        (
            "DELETE FROM ledger.fleet_state WHERE robot_id = ANY($1)",
            true,
        ),
        ("DELETE FROM ledger.orders WHERE external_id LIKE $1", false),
    ] {
        let query = sqlx::query(sql);
        let query = if by_robot {
            query.bind(robots)
        } else {
            query.bind(format!("{PREFIX}%"))
        };
        query.execute(ledger.pool()).await.expect(sql);
    }
}

/// `holds` field by field, in an order of its own where the ledger promises none. Other
/// tests leave rows in the database: only those of `orders` and `robots` are kept.
fn shown(
    holds: &FleetPersistSnapshot,
    orders: &BTreeMap<Uuid, String>,
    robots: &[Uuid],
    tasks: &BTreeSet<Uuid>,
) -> BTreeMap<&'static str, Value> {
    fn sorted<K: ToString, V: ToString>(pairs: impl IntoIterator<Item = (K, V)>) -> Value {
        let pairs = pairs
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()));
        json!(pairs.collect::<BTreeMap<String, String>>())
    }
    let of_ours = |robots_read: &[Uuid]| -> Value {
        let ours = robots_read.iter().filter(|robot| robots.contains(robot));
        json!(ours.collect::<BTreeSet<_>>())
    };
    let ids = orders.values().collect::<Vec<_>>();
    BTreeMap::from([
        ("received_order", json!(holds.received_order)),
        ("orders", json!(holds.orders)),
        ("missions", json!(holds.missions)),
        ("task_robot", sorted(&holds.task_robot)),
        (
            "mission_robot",
            sorted(holds.mission_robot.iter().map(|(m, r)| (m.as_uuid(), r))),
        ),
        (
            "named",
            sorted(holds.named.iter().map(|(m, r)| (m.as_uuid(), r))),
        ),
        (
            "to_wait",
            json!(
                holds
                    .to_wait
                    .iter()
                    .map(MissionId::as_uuid)
                    .collect::<Vec<_>>()
            ),
        ),
        (
            "to_turn",
            json!(
                holds
                    .to_turn
                    .iter()
                    .map(MissionId::as_uuid)
                    .collect::<Vec<_>>()
            ),
        ),
        ("holds", json!(format!("{:?}", holds.holds))),
        ("winding_up", json!(format!("{:?}", holds.winding_up))),
        ("redirects", json!(format!("{:?}", holds.redirects))),
        (
            "withdrawn",
            sorted(holds.withdrawn.iter().map(|(m, w)| (m.as_uuid(), w))),
        ),
        (
            "given_again",
            sorted(holds.given_again.iter().map(|(m, g)| (m.as_uuid(), g))),
        ),
        ("endings", json!(holds.endings)),
        ("received", json!(format!("{:?}", holds.received))),
        (
            "withdrawals",
            json!(
                holds
                    .withdrawals
                    .iter()
                    .filter(|request| ids.contains(&&request.external_id))
                    .collect::<Vec<_>>()
            ),
        ),
        (
            "ended_tasks",
            json!(
                holds
                    .ended_tasks
                    .iter()
                    .filter(|task| tasks.contains(task))
                    .collect::<BTreeSet<_>>()
            ),
        ),
        ("laden", of_ours(&holds.laden)),
        ("confirmed_empty", of_ours(&holds.confirmed_empty)),
        (
            "fleet_state",
            json!(
                holds
                    .fleet_state
                    .iter()
                    .filter(|row| robots.contains(&row.robot_id))
                    .map(|row| (format!("{} {}", row.robot_id, row.kind), &row.body))
                    .collect::<BTreeMap<_, _>>()
            ),
        ),
    ])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_reads_from_the_bench_ledger_what_it_reads_from_the_database() {
    let Some(url) = database_url() else { return };
    // The fleet runs are on a paused clock, which the database would not wait on.
    let bench = tokio::task::spawn_blocking(|| {
        let mut runtime = tokio::runtime::Builder::new_current_thread();
        let runtime = runtime.enable_all().start_paused(true).build();
        runtime.expect("a runtime").block_on(taped())
    });
    let (tape, robots) = bench.await.expect("the fleet runs");
    let ledger = Ledger::connect(&url).await.expect("the test database");
    clean(&ledger, &robots).await;

    let mut run = None;
    let mut orders = BTreeMap::new();
    let mut tasks = BTreeSet::new();
    let mut held_some: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in tape {
        match entry {
            Taped::Connected => {
                let host = QueuedHost::new(HOST, HostSystem::Mes);
                run = Some(ledger_outbox::spawn(&ledger, host));
            }
            Taped::Received(order) => {
                let written = ledger.record_order(&order, HOST, HOST, None).await;
                written.expect("the order is written");
                orders.insert(order.order_id.expect("its id"), order.external_id);
            }
            Taped::Withdrawn(request) => {
                let message = request.message_id.unwrap_or_default();
                let written = ledger.record_withdrawal(HOST, &request.external_id, &message);
                let written = written.await;
                assert_eq!(written.expect("it is written"), Withdrawal::Recorded);
            }
            Taped::Committed { reports, offer } => {
                let (host, outbox) = run.as_mut().expect("a run is connected");
                let written = offer.rows.iter();
                tasks.extend(written.flat_map(|row| super::ledger::tasks_of(&row.missions)));
                for report in &reports {
                    host.report_status(report).expect("the writer listens");
                }
                let unwritten = outbox.settle_stamped(offer, WRITES).await;
                assert_eq!(unwritten, Unwritten::default(), "not written");
            }
            Taped::Gone(bench_holds) => {
                let (host, outbox) = run.take().expect("a run is connected");
                drop(host);
                outbox.closed().await;
                let (mut read, _) = ledger_restore::load(&ledger, HOST).await.expect("a load");
                read.retain_orders(&orders);
                let bench = shown(&bench_holds, &orders, &robots, &tasks);
                let database = shown(&read, &orders, &robots, &tasks);
                for (field, value) in &bench {
                    assert_eq!(value, &database[field], "{field}, bench first");
                    let empty = [json!([]), json!({}), json!("{}"), json!("[]")];
                    *held_some.entry(field).or_default() += usize::from(!empty.contains(value));
                }
            }
        }
    }
    clean(&ledger, &robots).await;
    // Nobody's word, a payload sent on, an order of several missions and work that breaks
    // off before its pickup are not on the bench.
    let never = ["confirmed_empty", "redirects", "endings", "given_again"];
    for (field, runs) in held_some {
        assert_eq!(runs == 0, never.contains(&field), "{field}: in {runs} runs");
    }
}

impl FleetPersistSnapshot {
    /// Leaves out the unfinished orders of others.
    fn retain_orders(&mut self, ours: &BTreeMap<Uuid, String>) {
        self.received_order.retain(|id| ours.contains_key(id));
        self.orders
            .retain(|record| ours.contains_key(&record.order().id().as_uuid()));
        let missions: BTreeSet<Uuid> = self
            .orders
            .iter()
            .flat_map(OrderRecord::missions)
            .map(MissionId::as_uuid)
            .collect();
        self.missions
            .retain(|m| missions.contains(&m.id().as_uuid()));
        let tasks: BTreeSet<Uuid> = self
            .missions
            .iter()
            .flat_map(|m| m.dag().tasks())
            .map(|task| task.id().as_uuid())
            .collect();
        self.task_robot.retain(|task, _| tasks.contains(task));
        self.mission_robot
            .retain(|m, _| missions.contains(&m.as_uuid()));
        self.named.retain(|m, _| missions.contains(&m.as_uuid()));
        self.to_wait.retain(|m| missions.contains(&m.as_uuid()));
        self.to_turn.retain(|m| missions.contains(&m.as_uuid()));
        self.winding_up
            .retain(|m, _| missions.contains(&m.as_uuid()));
        self.holds.retain(|m, _| missions.contains(&m.as_uuid()));
        self.redirects
            .retain(|m, _| missions.contains(&m.as_uuid()));
        self.withdrawn
            .retain(|(m, _)| missions.contains(&m.as_uuid()));
        self.given_again
            .retain(|(m, _)| missions.contains(&m.as_uuid()));
        self.endings.retain(|(order, _)| ours.contains_key(order));
        self.received
            .retain(|(_, order)| order.order_id.is_some_and(|id| ours.contains_key(&id)));
    }
}

use std::collections::BTreeSet;

use probe_fleet_interface::handover::ReclaimVerdict;
use probe_fleet_interface::{
    CHARGE_ENDED, EquipmentStep, HandoverReport, ROUTE_UNKNOWN, ScanMoment,
};
use probe_world::LayoutBundle;
use serde_json::{Value, json};

use super::*;
use crate::messages::Order;

const HASH: &str = "h1";

/// A - B - C along y = 0, 10 m apart; C to D is a curve.
fn bundle() -> Vec<u8> {
    let node = |id: &str, x: f64, y: f64| {
        json!({"id": id, "x": x, "y": y, "theta": 0.0, "constraints": [],
               "service_point": false, "enabled": true})
    };
    let link = |id: &str, from: &str, to: &str| {
        json!({"id": id, "from": from, "to": to, "speed_limit": null, "cost": null,
               "enabled": true})
    };
    let mut bend = link("CD", "C", "D");
    bend["trajectory"] = json!({
        "degree": 2, "knot_vector": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        "control_points": [{"x": 20.0, "y": 0.0}, {"x": 30.0, "y": 0.0}, {"x": 30.0, "y": 10.0}]
    });
    let bundle = json!({
        "format": probe_world::LAYOUT_FORMAT, "map": "floor-1", "frame": "cad",
        "node_arrival_radius": 0.2,
        "nodes": [node("A", 0.0, 0.0), node("B", 10.0, 0.0), node("C", 20.0, 0.0),
                  node("D", 30.0, 10.0)],
        "links": [link("AB", "A", "B"), link("BC", "B", "C"), bend,
                  link("AD", "A", "D"), link("DC", "D", "C")],
    });
    let bundle: LayoutBundle = serde_json::from_value(bundle).unwrap();
    bundle.to_bytes()
}

fn layout_ref() -> LayoutRef {
    LayoutRef {
        map: "floor-1".into(),
        hash: HASH.into(),
    }
}

fn notice(hash: &str) -> BundleNotice {
    BundleNotice {
        kind: "layout".into(),
        map: "floor-1".into(),
        hash: hash.into(),
        size: 1,
        url: String::new(),
    }
}

/// The fleet's side of one channel, with a robot the test speaks for.
struct Bench {
    link: RobotLink,
    now: Now,
    state: Value,
    /// Everything that came out and was not taken yet.
    out: Vec<Out>,
}

impl Bench {
    fn new() -> Self {
        let layouts: Layouts = Arc::new(|_: &str| Some(Arc::from(bundle())));
        let mut state: Value =
            serde_json::from_str(include_str!("../../tests/least_state.json")).unwrap();
        state["mobileRobotPosition"] =
            json!({"x": 0.0, "y": 0.0, "theta": 0.0, "mapId": "floor-1", "localized": true});
        state["paused"] = json!(false);
        Self {
            link: RobotLink::new(Uuid::from_u128(1), "VR-001", layouts),
            now: Now {
                at: Instant::now(),
                wall_ms: 1_766_577_600_000,
            },
            state,
            out: Vec::new(),
        }
    }

    /// With a robot that does not say whether it is paused.
    fn with_pause_unsaid() -> Self {
        let mut bench = Self::new();
        bench.leaves_pause_out();
        bench
    }

    fn leaves_pause_out(&mut self) {
        self.state.as_object_mut().unwrap().remove("paused");
    }

    /// A robot that connected, said what it can do and took the fleet's handover.
    fn ready() -> Self {
        Self::new().made_ready()
    }

    /// One whose cancelOrder takes no order id, on its way from A to C.
    fn on_an_order_it_is_not_told_the_id_of() -> (Self, TaskSpec, Order) {
        let mut bench = Self::new();
        bench.connect();
        bench.factsheet_without_order_id();
        bench.say();
        bench.init(|_| {});
        let work = task(&["A", "B", "C"], 2);
        let _ = bench.dispatch(&work);
        let order = bench.orders().remove(0);
        bench.hold(&order, 0);
        bench.out.clear();
        (bench, work, order)
    }

    fn made_ready(self) -> Self {
        let mut bench = self;
        bench.connect();
        bench.factsheet(&["order.edges.trajectory"]);
        bench.say();
        bench.init(|_| {});
        bench.out.clear();
        bench
    }

    fn hear(&mut self, topic: &str, message: &Value) {
        let out = self
            .link
            .hear(topic, message.to_string().as_bytes(), self.now);
        self.out.extend(out);
    }

    fn connection(&mut self, state: &str) {
        let message = json!({
            "headerId": 1, "timestamp": "2026-12-24T12:00:00.000Z", "version": "3.0.1",
            "manufacturer": "Maker", "serialNumber": "VR-001", "connectionState": state,
        });
        self.hear("connection", &message);
    }

    fn connect(&mut self) {
        self.connection("ONLINE");
    }

    fn factsheet(&mut self, reads: &[&str]) {
        self.factsheet_with(reads, |_| {});
    }

    /// The factsheet of a robot whose cancelOrder takes no order id.
    fn factsheet_without_order_id(&mut self) {
        self.factsheet_with(&["order.edges.trajectory"], |sheet| {
            let actions = &mut sheet["protocolFeatures"]["mobileRobotActions"];
            let actions = actions.as_array_mut().unwrap().iter_mut();
            for action in actions.filter(|a| a["actionType"] == "cancelOrder") {
                action["actionParameters"] = json!([]);
            }
        });
    }

    fn factsheet_with(&mut self, reads: &[&str], change: impl FnOnce(&mut Value)) {
        let reads: Vec<Value> = reads
            .iter()
            .map(|p| json!({"parameter": p, "support": "SUPPORTED"}))
            .collect();
        let act = |name: &str, scope: &str| json!({"actionType": name, "actionScopes": [scope]});
        let mut sheet = json!({
            "headerId": 1, "timestamp": "2026-12-24T12:00:00.000Z", "version": "3.0.1",
            "manufacturer": "Maker", "serialNumber": "VR-001",
            "typeSpecification": {"seriesName": "Mover", "mobileRobotKinematics": "DIFFERENTIAL",
                                  "maximumLoadMass": 100.0},
            "physicalParameters": {"maximumSpeed": 1.5, "maximumAcceleration": 0.5,
                                   "maximumDeceleration": 0.5, "width": 0.6, "length": 0.9},
            "protocolFeatures": {"optionalParameters": reads, "mobileRobotActions": [
                act("pick", "NODE"), act("drop", "NODE"), act("clearInstantActions", "INSTANT"),
                act("startCharging", "NODE"), act("stopCharging", "INSTANT"),
                {"actionType": "cancelOrder", "actionScopes": ["INSTANT"],
                 "actionParameters": [{"key": "orderId", "valueDataType": "STRING"}]},
            ]},
        });
        change(&mut sheet);
        self.hear("factsheet", &sheet);
    }

    /// The robot publishes its state as it stands.
    fn say(&mut self) {
        let state = self.state.clone();
        self.hear("state", &state);
    }

    fn init(&mut self, change: impl FnOnce(&mut InitRobot)) {
        let mut init = InitRobot {
            robot_id: Uuid::from_u128(1),
            boot_id: self.link.boot_id.clone(),
            fleet_epoch: "run-1".into(),
            reclaim: Vec::new(),
            layout_current: Some(notice(HASH)),
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 1,
            robot_settings: None,
            robot_settings_generation: 0,
            robot_settings_hash: String::new(),
        };
        change(&mut init);
        let out = self.link.init(&init, self.now);
        self.out.extend(out);
    }

    fn pass(&mut self, time: Duration) {
        self.now.at += time;
        self.now.wall_ms += i64::try_from(time.as_millis()).unwrap();
        let out = self.link.tick(self.now);
        self.out.extend(out);
    }

    /// Time passes with the robot saying each second how it stands.
    fn stay(&mut self, time: Duration) {
        for _ in 0..time.as_secs() {
            self.pass(Duration::from_secs(1));
            self.say();
        }
    }

    fn dispatch(&mut self, task: &TaskSpec) -> DispatchReceipt {
        let (receipt, out) = self.link.dispatch(task, self.now);
        self.out.extend(out);
        receipt
    }

    fn interrupt(&mut self, interrupt: &Interrupt) -> bool {
        let (ack, out) = self.link.interrupt(interrupt, self.now);
        self.out.extend(out);
        ack.is_accepted()
    }

    fn release(&mut self) {
        let out = self.link.release_stop(self.now);
        self.out.extend(out);
    }

    fn orders(&mut self) -> Vec<Order> {
        self.take(|out| match out {
            Out::Order(payload) => Some(serde_json::from_slice(payload).unwrap()),
            _ => None,
        })
    }

    /// The instant actions sent, as their type and id.
    fn instants(&mut self) -> Vec<(String, String)> {
        let sent: Vec<InstantActions> = self.take(|out| match out {
            Out::Instant(payload) => Some(serde_json::from_slice(payload).unwrap()),
            _ => None,
        });
        sent.into_iter()
            .flat_map(|m| m.actions)
            .map(|a| (a.action_type, a.action_id))
            .collect()
    }

    /// The ids of the cancels sent, none of which names an order.
    fn unnamed_cancels(&mut self) -> Vec<String> {
        let sent: Vec<InstantActions> = self.take(|out| match out {
            Out::Instant(payload) => Some(serde_json::from_slice(payload).unwrap()),
            _ => None,
        });
        let sent = sent.into_iter().flat_map(|m| m.actions);
        sent.filter(|a| a.action_type == "cancelOrder")
            .map(|a| {
                assert!(a.action_parameters.is_empty(), "{a:?}");
                a.action_id
            })
            .collect()
    }

    fn instant_of(&mut self, action: &str) -> String {
        let sent = self.instants();
        let found = sent.iter().find(|(kind, _)| kind == action);
        found
            .unwrap_or_else(|| panic!("no {action} in {sent:?}"))
            .1
            .clone()
    }

    fn events(&mut self) -> Vec<RobotTaskEvent> {
        self.take(|out| match out {
            Out::Event(event) => Some(event.clone()),
            _ => None,
        })
    }

    /// The error of the one task that ended other than well.
    fn failure(&mut self) -> String {
        match &self.events()[..] {
            [RobotTaskEvent::TaskFailed { error, .. }] => error.clone(),
            other => panic!("{other:?}"),
        }
    }

    /// The latest report, and forgets those before it.
    fn report(&mut self) -> RobotStateUpdated {
        let mut all = self.take(|out| match out {
            Out::State(state) => Some((**state).clone()),
            _ => None,
        });
        all.pop().expect("a report")
    }

    fn take<T>(&mut self, pick: impl Fn(&Out) -> Option<T>) -> Vec<T> {
        let taken = self.out.iter().filter_map(&pick).collect();
        self.out.retain(|out| pick(out).is_none());
        taken
    }

    /// The robot takes `order` and has traversed its node numbered `at`.
    fn hold(&mut self, order: &Order, at: u32) {
        let node = order.nodes.iter().find(|n| n.sequence_id == at);
        self.state["orderId"] = json!(order.order_id);
        self.state["orderUpdateId"] = json!(order.order_update_id);
        if let Some(node) = node {
            self.state["lastNodeId"] = json!(node.node_id);
            self.state["lastNodeSequenceId"] = json!(at);
        }
        let left = |sequence: u32| sequence > at;
        self.state["nodeStates"] = order
            .nodes
            .iter()
            .filter(|n| left(n.sequence_id))
            .map(|n| json!({"nodeId": n.node_id, "sequenceId": n.sequence_id, "released": n.released}))
            .collect();
        self.state["edgeStates"] = order
            .edges
            .iter()
            .filter(|e| left(e.sequence_id))
            .map(|e| json!({"edgeId": e.edge_id, "sequenceId": e.sequence_id, "released": e.released}))
            .collect();
        self.state["actionStates"] = order
            .nodes
            .iter()
            .flat_map(|n| &n.actions)
            .map(|a| json!({"actionId": a.action_id, "actionType": a.action_type, "actionStatus": "WAITING"}))
            .collect();
        self.say();
    }

    /// The robot gives its order up and says so.
    fn clear_order(&mut self) {
        self.state["nodeStates"] = json!([]);
        self.state["edgeStates"] = json!([]);
        self.state["actionStates"] = json!([]);
        self.say();
    }

    fn lists(&mut self, action: &str, id: &str, status: &str) {
        let entry = json!({"actionId": id, "actionType": action, "actionStatus": status});
        self.state["instantActionStates"]
            .as_array_mut()
            .unwrap()
            .push(entry);
    }
}

fn task(route: &[&str], released: u32) -> TaskSpec {
    let mut task = TaskSpec::new(Uuid::from_u128(7), "navigate");
    task.route = route.iter().map(|id| (*id).to_owned()).collect();
    task.layout = Some(layout_ref());
    task.released_until = Some(released);
    task.attempt = 1;
    task
}

/// Work at a port reached from `node`.
fn contact(node: &str) -> EquipmentStep {
    EquipmentStep {
        equipment_id: "EQ-1".into(),
        port: "P-1".into(),
        contact_node: node.into(),
        level: None,
        contact_offset: None,
        dock_tolerance: None,
        direction: None,
        protocol: None,
        comm_id: None,
        retries: 0,
        slot: None,
        midway: false,
        already_docked: false,
    }
}

fn release(task: &TaskSpec, revision: u32, until: u32) -> Interrupt {
    Interrupt::Release {
        task_id: task.task_id,
        attempt: task.attempt,
        revision,
        released_until: until,
        released_beyond_mm: 0,
        route_hash: route_hash(task.layout.as_ref(), false, false, &task.route),
    }
}

fn accepted(receipt: &mut DispatchReceipt) -> Option<bool> {
    receipt
        .try_take()
        .map(|answer| answer.expect("an answer").is_accepted())
}

fn reason(receipt: DispatchReceipt) -> String {
    match receipt.wait().unwrap() {
        AdapterAck::Rejected { reason } => reason,
        other => panic!("{other:?}"),
    }
}

fn codes(robot: &RobotStateUpdated) -> BTreeSet<&str> {
    robot.alarms.iter().map(|a| a.code.as_str()).collect()
}

/// The adapter announces the robot once it knows what it can do, and reports the
/// handover taken as the robot's.
#[test]
fn a_robot_that_connects_is_announced_and_takes_the_handover() {
    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet(&["order.edges.trajectory"]);
    let announced = bench.take(|out| match out {
        Out::Announce(announce) => Some((**announce).clone()),
        _ => None,
    });
    let [announce] = &announced[..] else {
        panic!("{announced:?}")
    };
    assert!(announce.speaks_contract());
    assert_eq!(announce.capabilities, ["load_handling", "charge_contactor"]);
    let drive = announce.drive.as_ref().unwrap();
    assert!(drive.follows_curves && !drive.takes_speed_caps && !drive.stops_on_links);

    bench.say();
    assert_eq!(bench.report().handover.handover_boot_id, None);
    bench.init(|_| {});
    let HandoverReport {
        boot_id,
        handover_boot_id,
        layout_active,
        wall_clock_ms,
        ..
    } = bench.report().handover;
    assert_eq!(boot_id.as_deref(), Some(announce.boot_id.as_str()));
    assert_eq!(handover_boot_id, boot_id);
    assert_eq!(layout_active.unwrap().layout, Some(layout_ref()));
    assert!(wall_clock_ms.is_some());
}

/// The standard gives a robot no word for having restarted. What looks like it is counted,
/// and nothing else: a robot that says little, or was out of reach for a moment, did not.
#[test]
fn what_may_have_been_a_boot_is_counted() {
    type Meanwhile = fn(&mut Bench);
    let out_for = |bench: &mut Bench, time: Duration| {
        bench.connection("CONNECTION_BROKEN");
        bench.pass(time);
        bench.connect();
    };
    for (time, boots) in [(UNHEARD, 1), (UNHEARD / 2, 0)] {
        let mut bench = Bench::ready();
        bench.say();
        out_for(&mut bench, time);
        bench.say();
        assert_eq!(bench.report().handover.untold_boots, boots, "{time:?}");
    }
    let cases: [(&str, Meanwhile, u32); 4] = [
        ("it says little", |b| b.pass(Duration::from_mins(2)), 0),
        ("it goes on", |b| b.state["headerId"] = json!(8), 0),
        ("it counts anew", |b| b.state["headerId"] = json!(0), 1),
        (
            "it starts up",
            |b| b.state["operatingMode"] = json!("STARTUP"),
            1,
        ),
    ];
    for (why, meanwhile, boots) in cases {
        let mut bench = Bench::ready();
        bench.state["headerId"] = json!(7);
        bench.say();
        let before = bench.report().handover;
        meanwhile(&mut bench);
        for _ in 0..3 {
            bench.say();
        }
        let after = bench.report().handover;
        assert_eq!(after.untold_boots - before.untold_boots, boots, "{why}");
        assert_eq!(after.boot_id, before.boot_id, "{why}");
    }
}

/// Lost on the way, an order goes out again with the same content until the robot
/// says it holds it, and only then is the dispatch answered.
#[test]
fn an_order_goes_out_again_until_the_robot_says_it_holds_it() {
    let mut bench = Bench::ready();
    let mut receipt = bench.dispatch(&task(&["A", "B", "C"], 1));
    let first = bench.orders().remove(0);
    let released: Vec<bool> = first.nodes.iter().map(|n| n.released).collect();
    assert_eq!(released, [true, true, false]);
    bench.pass(AGAIN_AFTER);
    let again = bench.orders().remove(0);
    assert_eq!((&again.nodes, &again.edges), (&first.nodes, &first.edges));
    assert_eq!(again.order_update_id, 0);
    assert_eq!(accepted(&mut receipt), None, "the robot has said nothing");

    bench.hold(&again, 0);
    assert_eq!(accepted(&mut receipt), Some(true));
    let robot = bench.report();
    assert_eq!(robot.executing_task, Some(Uuid::from_u128(7)));
    assert_eq!(robot.route_next, Some(1));
    assert_eq!(robot.release.unwrap().until, 1);
    bench.pass(AGAIN_AFTER);
    assert!(bench.orders().is_empty(), "nothing is owed");
}

/// An answer the fleet waited for in vain is not chased for ever, and the next
/// dispatch takes the order's place.
#[test]
fn an_order_nobody_answers_is_let_go() {
    let mut bench = Bench::ready();
    let _ = bench.dispatch(&task(&["A", "B"], 1));
    bench.pass(ANSWER_WITHIN);
    bench.orders();
    bench.pass(AGAIN_AFTER);
    assert!(bench.orders().is_empty());
    let mut other = task(&["A", "B"], 1);
    other.task_id = Uuid::from_u128(8);
    let _ = bench.dispatch(&other);
    assert_eq!(bench.orders().len(), 1);
}

/// A release reaches the robot as an update from the end of what it holds. The fleet
/// is told of it once the robot says it holds it.
#[test]
fn a_release_grows_the_order_and_counts_once_held() {
    let mut bench = Bench::ready();
    let work = task(&["A", "B", "C"], 1);
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    assert!(bench.interrupt(&release(&work, 3, 2)));
    let update = bench.orders().remove(0);
    assert_eq!(update.order_update_id, 1);
    assert_eq!(update.nodes[0].node_id, "B");
    assert!(update.nodes.iter().all(|n| n.released));
    bench.say();
    let held = bench.report().release.unwrap();
    assert_eq!((held.until, held.revision), (1, 0), "not held yet");
    bench.hold(&update, 2);
    let robot = bench.report();
    let held = robot.release.unwrap();
    assert_eq!((held.until, held.revision), (2, 3));
    assert_eq!(robot.route_next, Some(2));
}

/// A release that names another route or try is left, as the contract has it.
#[test]
fn a_release_of_another_route_is_left() {
    let mut bench = Bench::ready();
    let work = task(&["A", "B", "C"], 1);
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    let mut other = work.clone();
    other.route = vec!["A".into(), "B".into()];
    bench.interrupt(&release(&other, 1, 2));
    other = work;
    other.attempt = 2;
    bench.interrupt(&release(&other, 1, 2));
    assert!(bench.orders().is_empty());
}

#[test]
fn a_finished_order_is_reported_as_the_task_done() {
    let mut bench = Bench::ready();
    let _ = bench.dispatch(&task(&["A", "B"], 1));
    let order = bench.orders().remove(0);
    bench.hold(&order, 2);
    let robot = bench.report();
    assert_eq!(robot.completed_tasks, [Uuid::from_u128(7)]);
    assert_eq!(robot.executing_task, None);
    assert!(bench.events().is_empty());
}

/// Standing off the route's first node, a robot refuses an order that starts there.
/// It is led in from where it stands, and the fleet's indices do not shift.
#[test]
fn a_robot_off_its_first_node_is_led_in() {
    let mut bench = Bench::ready();
    bench.state["mobileRobotPosition"]["x"] = json!(-2.0);
    bench.say();
    let work = task(&["A", "B", "C"], 0);
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    let start = order.nodes[0].node_position.as_ref().unwrap();
    assert_eq!((start.x, start.y), (-2.0, 0.0));
    let ways: Vec<(&str, bool)> = order
        .nodes
        .iter()
        .map(|n| (n.node_id.as_str(), n.released))
        .collect();
    assert_eq!(
        ways,
        [("before.A", true), ("A", true), ("B", false), ("C", false)]
    );
    bench.hold(&order, 0);
    let robot = bench.report();
    assert_eq!(robot.route_next, Some(0), "on its way to the first node");
    assert_eq!(robot.release.unwrap().until, 0);
    bench.interrupt(&release(&work, 1, 1));
    let update = bench.orders().remove(0);
    assert_eq!(update.nodes[0].node_id, "A");
    bench.hold(&update, 2);
    assert_eq!(bench.report().route_next, Some(1));
}

#[test]
fn work_the_robot_cannot_take_is_refused_with_the_reason() {
    let mut bench = Bench::ready();
    let mut other = task(&["A", "B"], 1);
    other.layout = None;
    let answer = bench.dispatch(&other);
    assert_eq!(reason(answer), LAYOUT_MISMATCH);
    let mut lift = task(&["A"], 0);
    lift.task_type = "scan".into();
    let answer = bench.dispatch(&lift);
    assert!(reason(answer).contains("scan"));
    bench.factsheet(&[]);
    let answer = bench.dispatch(&task(&["C", "D"], 1));
    assert!(reason(answer).contains("curve"));
    assert!(bench.orders().is_empty());

    let mut bench = Bench::new();
    let (answer, _) = bench.link.dispatch(&task(&["A"], 0), bench.now);
    assert!(matches!(answer.wait(), Err(AdapterError::NotConnected(_))));
}

/// An order of its maker's or another fleet's is not taken from the robot.
#[test]
fn a_robot_on_an_order_of_others_is_busy() {
    let mut bench = Bench::ready();
    bench.state["orderId"] = json!("theirs");
    bench.state["nodeStates"] = json!([{"nodeId": "x", "sequenceId": 2, "released": true}]);
    bench.say();
    let answer = bench.dispatch(&task(&["A", "B"], 1));
    assert_eq!(reason(answer), BUSY);
}

/// The robot's refusal of a new order answers the dispatch; one of an update leaves
/// the robot driving what it holds, so the order is called off before the fleet
/// hears that the task ended.
#[test]
fn a_refused_order_answers_and_a_refused_update_is_called_off() {
    let refusal = |bench: &mut Bench, order: &Order| {
        bench.state["errors"] = json!([{
            "errorType": "VALIDATION_FAILURE", "errorLevel": "WARNING",
            "errorReferences": [
                {"referenceKey": "orderId", "referenceValue": order.order_id},
                {"referenceKey": "orderUpdateId",
                 "referenceValue": order.order_update_id.to_string()}],
        }]);
        bench.say();
    };
    let mut bench = Bench::ready();
    let receipt = bench.dispatch(&task(&["A", "B"], 1));
    let order = bench.orders().remove(0);
    refusal(&mut bench, &order);
    assert!(reason(receipt).starts_with("VALIDATION_FAILURE"));

    let mut bench = Bench::ready();
    let work = task(&["A", "B", "C"], 1);
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    bench.interrupt(&release(&work, 1, 2));
    let update = bench.orders().remove(0);
    refusal(&mut bench, &update);
    bench.instant_of("cancelOrder");
    assert!(bench.events().is_empty(), "it still drives");
    bench.clear_order();
    assert_eq!(bench.failure(), PATH_REFUSED);
}

/// A cancel is told until the robot has given the order up, as one action, and one
/// left unanswered stands as an alarm.
#[test]
fn a_cancel_is_told_again_until_the_robot_stands_without_the_order() {
    let mut bench = Bench::ready();
    let work = task(&["A", "B", "C"], 1);
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    let cancel = Interrupt::CancelTask {
        task_id: work.task_id,
    };
    assert!(bench.interrupt(&cancel));
    let id = bench.instant_of("cancelOrder");
    bench.pass(AGAIN_AFTER);
    assert_eq!(bench.instant_of("cancelOrder"), id);
    bench.pass(CANCEL_WITHIN);
    bench.say();
    assert!(codes(&bench.report()).contains(CANCEL_UNANSWERED));
    bench.clear_order();
    assert_eq!(bench.failure(), CANCELLED);
    assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED));
    let other = Interrupt::CancelTask {
        task_id: Uuid::from_u128(99),
    };
    assert!(!bench.interrupt(&other), "it holds no such task");
}

/// The standard has a robot refuse an action with a parameter it does not list. A cancel that
/// names no order ends whichever the robot has when it comes, so each is told apart, and the
/// robot gets no other order until it is through with the last: done as the first was on its
/// way, it would have the next one ended by that.
#[test]
fn a_cancel_that_names_no_order_cannot_end_the_next() {
    let (mut bench, work, order) = Bench::on_an_order_it_is_not_told_the_id_of();
    assert!(bench.interrupt(&Interrupt::CancelTask {
        task_id: work.task_id,
    }));
    let first = bench.unnamed_cancels();
    assert_eq!(first.len(), 1);
    bench.hold(&order, 4);
    assert!(bench.report().completed_tasks.contains(&work.task_id));
    let next = {
        let mut next = task(&["C", "D"], 1);
        next.task_id = Uuid::from_u128(8);
        next
    };
    assert_eq!(reason(bench.dispatch(&next)), BUSY);
    bench.pass(AGAIN_AFTER);
    let second = bench.unnamed_cancels();
    assert_eq!(second.len(), 1);
    assert_ne!(first, second);
    bench.lists("cancelOrder", &first[0], "FAILED");
    bench.say();
    assert_eq!(
        reason(bench.dispatch(&next)),
        BUSY,
        "the second may come yet"
    );
    bench.lists("cancelOrder", &second[0], "FAILED");
    bench.say();
    assert!(bench.events().is_empty(), "it was done, not cancelled");
    bench.pass(CANCEL_WITHIN);
    assert_eq!(bench.unnamed_cancels(), Vec::<String>::new());
    let _ = bench.dispatch(&next);
    assert_eq!(bench.orders().len(), 1);
}

/// The work ends for the fleet as soon as the robot says so, whatever becomes of the cancel.
/// A robot that a person has is asked nothing, and once it is given back it has to be through
/// with the last cancel before it gets work.
#[test]
fn a_person_at_the_robot_keeps_no_end_of_work_back() {
    let (mut bench, work, _) = Bench::on_an_order_it_is_not_told_the_id_of();
    bench.interrupt(&Interrupt::CancelTask {
        task_id: work.task_id,
    });
    assert_eq!(bench.unnamed_cancels().len(), 1);
    bench.state["operatingMode"] = json!("MANUAL");
    bench.clear_order();
    assert_eq!(bench.failure(), CANCELLED);
    bench.stay(CANCEL_WITHIN * 2);
    assert_eq!(bench.unnamed_cancels(), Vec::<String>::new());
    assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED));

    bench.state["operatingMode"] = json!("AUTOMATIC");
    bench.say();
    bench.pass(AGAIN_AFTER);
    let id = bench.unnamed_cancels().remove(0);
    let mut next = task(&["A", "B"], 1);
    next.task_id = Uuid::from_u128(8);
    assert_eq!(reason(bench.dispatch(&next)), BUSY);
    bench.stay(CANCEL_WITHIN);
    assert!(codes(&bench.report()).contains(CANCEL_UNANSWERED));
    let last = bench.unnamed_cancels().pop().unwrap_or(id);
    bench.lists("cancelOrder", &last, "FAILED");
    bench.say();
    assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED));
    let _ = bench.dispatch(&next);
    assert_eq!(bench.orders().len(), 1);
}

/// One that drives on to its next node first is not asked again meanwhile, and the work ends
/// as cancelled once it stands.
#[test]
fn a_robot_at_a_cancel_that_names_no_order_is_not_asked_again() {
    let (mut bench, work, _) = Bench::on_an_order_it_is_not_told_the_id_of();
    bench.interrupt(&Interrupt::CancelTask {
        task_id: work.task_id,
    });
    let id = bench.unnamed_cancels().remove(0);
    bench.pass(AGAIN_AFTER);
    let again = bench.unnamed_cancels().remove(0);
    bench.lists("cancelOrder", &id, "RUNNING");
    bench.lists("cancelOrder", &again, "FAILED");
    bench.state["driving"] = json!(true);
    bench.say();
    bench.stay(CANCEL_WITHIN * 2);
    bench.interrupt(&Interrupt::CancelTask {
        task_id: work.task_id,
    });
    assert_eq!(bench.unnamed_cancels(), Vec::<String>::new());
    bench.state["driving"] = json!(false);
    bench.state["instantActionStates"] = json!([]);
    bench.lists("cancelOrder", &id, "FINISHED");
    bench.clear_order();
    assert_eq!(bench.failure(), CANCELLED);
}

/// Through with the last but still at one before, it would have its next order ended by that.
#[test]
fn a_robot_still_at_an_earlier_cancel_gets_no_next_order() {
    let (mut bench, work, order) = Bench::on_an_order_it_is_not_told_the_id_of();
    bench.interrupt(&Interrupt::CancelTask {
        task_id: work.task_id,
    });
    let first = bench.unnamed_cancels().remove(0);
    bench.pass(AGAIN_AFTER);
    let last = bench.unnamed_cancels().remove(0);
    bench.lists("cancelOrder", &first, "RUNNING");
    bench.lists("cancelOrder", &last, "FAILED");
    bench.hold(&order, 4);
    assert!(bench.report().completed_tasks.contains(&work.task_id));
    let mut next = task(&["C", "D"], 1);
    next.task_id = Uuid::from_u128(8);
    assert_eq!(reason(bench.dispatch(&next)), BUSY);
    bench.stay(CANCEL_WITHIN);
    assert_eq!(
        bench.unnamed_cancels(),
        Vec::<String>::new(),
        "it is at one"
    );

    bench.state["instantActionStates"] = json!([]);
    bench.lists("cancelOrder", &first, "FINISHED");
    bench.lists("cancelOrder", &last, "FAILED");
    bench.say();
    let _ = bench.dispatch(&next);
    assert_eq!(bench.orders().len(), 1);
}

/// The end of an order is told once: a later ask for it the robot comes to afterwards does
/// not have the fleet take the order up again, nor ask for its end anew.
#[test]
fn a_late_cancel_does_not_bring_back_an_order_that_is_over() {
    for says in ["WAITING", "RUNNING"] {
        let (mut bench, work, _) = Bench::on_an_order_it_is_not_told_the_id_of();
        let cancel = Interrupt::CancelTask {
            task_id: work.task_id,
        };
        bench.interrupt(&cancel);
        let first = bench.unnamed_cancels().remove(0);
        bench.pass(AGAIN_AFTER);
        let last = bench.unnamed_cancels().remove(0);
        bench.lists("cancelOrder", &first, "FINISHED");
        bench.clear_order();
        assert_eq!(bench.failure(), CANCELLED);

        bench.lists("cancelOrder", &last, says);
        bench.say();
        assert_eq!(bench.report().executing_task, None, "{says}");
        assert!(!bench.interrupt(&cancel), "{says}: it holds no such task");
        bench.stay(CANCEL_WITHIN);
        assert_eq!(bench.unnamed_cancels(), Vec::<String>::new(), "{says}");
        bench.state["instantActionStates"] = json!([]);
        bench.lists("cancelOrder", &last, "FAILED");
        bench.say();
        assert!(bench.events().is_empty(), "{says}: its end was told");
        let mut next = task(&["A", "B"], 1);
        next.task_id = Uuid::from_u128(8);
        let _ = bench.dispatch(&next);
        assert_eq!(bench.orders().len(), 1, "{says}");
    }
}

/// The next fleet run sent none of the cancels it finds in the robot's list. The order one was
/// sent for may be done, and the robot still at it would end its next order by it.
#[test]
fn a_cancel_of_the_run_before_that_names_no_order_cannot_end_the_next() {
    let (mut before, work, order) = Bench::on_an_order_it_is_not_told_the_id_of();
    before.interrupt(&Interrupt::CancelTask {
        task_id: work.task_id,
    });
    let id = before.unnamed_cancels().remove(0);
    before.lists("cancelOrder", &id, "RUNNING");
    before.hold(&order, 4);

    let mut bench = Bench::new();
    bench.state = before.state;
    bench.connect();
    bench.factsheet_without_order_id();
    bench.say();
    bench.init(|_| {});
    assert!(bench.report().completed_tasks.contains(&work.task_id));
    let mut next = task(&["C", "D"], 1);
    next.task_id = Uuid::from_u128(8);
    assert_eq!(reason(bench.dispatch(&next)), BUSY);
    bench.stay(CANCEL_WITHIN / 2);
    assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED));
    bench.stay(CANCEL_WITHIN);
    let told = bench.report();
    let alarm = told.alarms.iter().find(|a| a.code == CANCEL_UNANSWERED);
    let alarm = alarm.expect("a robot that gets no work for it is told of");
    assert_eq!(alarm.params["task"], work.task_id.to_string());
    assert_eq!(bench.unnamed_cancels(), Vec::<String>::new());

    bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
    bench.say();
    assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED));
    let _receipt = bench.dispatch(&next);
    assert_eq!(bench.orders().len(), 1);
}

/// Two orders of this fleet, each with a cancel that names none: the later order was told to end
/// before the robot was heard to start the earlier one late. Through with the cancel of the one
/// it was on, the robot is still at the other's.
#[test]
fn a_cancel_of_another_order_that_names_none_cannot_end_the_next() {
    let (mut bench, work, order) = Bench::on_an_order_it_is_not_told_the_id_of();
    bench.hold(&order, 4);
    let on_to_d = |id| {
        let mut next = work.clone();
        next.task_id = Uuid::from_u128(id);
        next.route = vec!["C".into(), "D".into()];
        next.released_until = Some(1);
        next
    };
    let calls_off = |bench: &mut Bench, id| {
        assert!(bench.interrupt(&Interrupt::CancelTask {
            task_id: Uuid::from_u128(id),
        }));
        bench.unnamed_cancels().remove(0)
    };
    let _ = bench.dispatch(&on_to_d(8));
    let late = bench.orders().remove(0);
    let refused = calls_off(&mut bench, 8);
    bench.lists("cancelOrder", &refused, "FAILED");
    bench.say();
    assert_eq!(bench.failure(), CANCELLED);

    let _ = bench.dispatch(&on_to_d(9));
    assert_eq!(bench.orders().len(), 1);
    let of_the_lost = calls_off(&mut bench, 9);
    bench.hold(&late, 0);
    assert_eq!(bench.failure(), CANCELLED);
    bench.say();
    assert_eq!(bench.report().executing_task, Some(Uuid::from_u128(8)));
    let of_the_late = calls_off(&mut bench, 8);
    bench.lists("cancelOrder", &of_the_lost, "RUNNING");
    bench.clear_order();
    bench.lists("cancelOrder", &of_the_late, "FAILED");
    bench.say();
    let _ = bench.events();
    assert_eq!(reason(bench.dispatch(&on_to_d(10))), BUSY);
    bench.stay(CANCEL_WITHIN);
    assert!(codes(&bench.report()).contains(CANCEL_UNANSWERED));

    bench.state["instantActionStates"] = json!([]);
    bench.lists("cancelOrder", &of_the_lost, "FINISHED");
    bench.say();
    assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED));
    let _ = bench.dispatch(&on_to_d(10));
    assert_eq!(bench.orders().len(), 1);
}

/// A cancel that names its order cannot end another: a robot that takes the id gets its next
/// order whatever cancel it lists, and the end of the one before is told once.
#[test]
fn a_late_cancel_by_name_does_not_bring_back_an_order_that_is_over() {
    for (says, done) in [
        ("WAITING", false),
        ("RUNNING", false),
        ("WAITING", true),
        ("RUNNING", true),
    ] {
        let case = format!("{says}, done: {done}");
        let mut bench = Bench::ready();
        let work = task(&["A", "B", "C"], 2);
        let _ = bench.dispatch(&work);
        let order = bench.orders().remove(0);
        bench.hold(&order, 0);
        let cancel = Interrupt::CancelTask {
            task_id: work.task_id,
        };
        bench.interrupt(&cancel);
        let id = bench.instant_of("cancelOrder");
        if done {
            bench.hold(&order, 4);
            assert!(bench.report().completed_tasks.contains(&work.task_id));
        } else {
            bench.clear_order();
            assert_eq!(bench.failure(), CANCELLED);
        }

        bench.lists("cancelOrder", &id, says);
        // Moved by a person, it names no node: nothing tells any more that it was done.
        bench.state["lastNodeId"] = json!("");
        bench.say();
        assert_eq!(bench.report().executing_task, None, "{case}");
        assert!(!bench.interrupt(&cancel), "{case}: it holds no such task");
        bench.stay(CANCEL_WITHIN);
        assert!(
            !codes(&bench.report()).contains(CANCEL_UNANSWERED),
            "{case}"
        );
        let mut next = task(if done { &["C", "D"] } else { &["A", "B"] }, 1);
        next.task_id = Uuid::from_u128(8);
        let _ = bench.dispatch(&next);
        assert_eq!(bench.orders().len(), 1, "{case}");
        bench.state["instantActionStates"][0]["actionStatus"] = json!("FAILED");
        bench.say();
        assert!(bench.events().is_empty(), "{case}: its end was told");
    }
}

/// The end of an order is told once, whatever becomes of the ones after it: one that never got
/// to the robot and is called off leaves it naming the order before, and at a cancel of that
/// one it comes to late.
#[test]
fn an_order_lost_on_its_way_does_not_have_the_end_before_it_told_again() {
    for lost in [1, 3, 12] {
        let mut bench = Bench::ready();
        let work = task(&["A", "B", "C"], 2);
        let _ = bench.dispatch(&work);
        let order = bench.orders().remove(0);
        bench.hold(&order, 0);
        bench.interrupt(&Interrupt::CancelTask {
            task_id: work.task_id,
        });
        let id = bench.instant_of("cancelOrder");
        bench.clear_order();
        assert_eq!(bench.failure(), CANCELLED);

        for n in 0..lost {
            let mut next = task(&["A", "B"], 1);
            next.task_id = Uuid::from_u128(8 + n);
            let _ = bench.dispatch(&next);
            assert_eq!(bench.orders().len(), 1);
            bench.interrupt(&Interrupt::CancelTask {
                task_id: next.task_id,
            });
            let refused = bench.instant_of("cancelOrder");
            bench.lists("cancelOrder", &refused, "FAILED");
            bench.say();
            let ended: Vec<Uuid> = bench.events().iter().map(RobotTaskEvent::task_id).collect();
            assert_eq!(ended, [next.task_id], "the end of the one before was told");
        }

        bench.lists("cancelOrder", &id, "RUNNING");
        bench.say();
        assert_eq!(bench.report().executing_task, None);
        bench.state["instantActionStates"] = json!([]);
        bench.say();
        assert!(bench.events().is_empty());
    }
}

/// An order that is called off and over for the fleet is taken up all the same when the robot
/// starts it late, with the cancel it is at by then.
#[test]
fn an_order_over_for_the_fleet_is_taken_up_when_the_robot_starts_it_late() {
    let (mut bench, work, order) = Bench::on_an_order_it_is_not_told_the_id_of();
    bench.hold(&order, 4);
    let mut next = work;
    next.task_id = Uuid::from_u128(8);
    next.route = vec!["C".into(), "D".into()];
    next.released_until = Some(1);
    let _ = bench.dispatch(&next);
    let late = bench.orders().remove(0);
    bench.interrupt(&Interrupt::CancelTask {
        task_id: next.task_id,
    });
    let id = bench.unnamed_cancels().remove(0);
    bench.lists("cancelOrder", &id, "FAILED");
    bench.say();
    assert_eq!(bench.failure(), CANCELLED);
    bench.lists(
        "cancelOrder",
        &format!("{}.cancel.9", late.order_id),
        "RUNNING",
    );
    bench.hold(&late, 0);
    assert_eq!(bench.report().executing_task, Some(next.task_id));
}

/// An order kept back for the interval the robot asks for goes out to none that came to a
/// cancel meanwhile, and one lost on its way is not sent again until the robot is through.
#[test]
fn an_order_does_not_go_out_to_a_robot_that_came_to_a_cancel_meanwhile() {
    let foreign = "theirs.7";
    let (mut bench, work, order) = Bench::on_an_order_it_is_not_told_the_id_of();
    bench.hold(&order, 4);
    let mut next = work;
    next.task_id = Uuid::from_u128(8);
    next.route = vec!["C".into(), "D".into()];
    next.released_until = Some(1);
    let mut receipt = bench.dispatch(&next);
    assert_eq!(bench.orders().len(), 1);
    bench.lists("cancelOrder", foreign, "RUNNING");
    bench.say();
    bench.stay(AGAIN_AFTER * 2);
    assert!(bench.orders().is_empty(), "the cancel would end it");
    bench.state["instantActionStates"] = json!([]);
    bench.say();
    bench.stay(AGAIN_AFTER);
    let sent = bench.orders();
    assert!(!sent.is_empty());
    bench.hold(&sent[0], 0);
    assert_eq!(accepted(&mut receipt), Some(true));

    // One the robot holds already is no next order.
    bench.lists("cancelOrder", foreign, "RUNNING");
    bench.say();
    assert_eq!(accepted(&mut bench.dispatch(&next)), Some(true));

    bench.state["instantActionStates"] = json!([]);
    let end = sent[0].nodes.last().expect("a node").sequence_id;
    bench.hold(&sent[0], end);
    bench.factsheet_with(&["order.edges.trajectory"], |sheet| {
        sheet["protocolLimits"] = json!({"timing": {"minimumOrderInterval": 5.0,
                                                    "minimumStateInterval": 1.0}});
        let actions = &mut sheet["protocolFeatures"]["mobileRobotActions"];
        let actions = actions.as_array_mut().unwrap();
        actions.retain(|a| a["actionType"] != "cancelOrder");
    });
    let mut last = task(&["D", "C"], 1);
    last.task_id = Uuid::from_u128(9);
    bench.state["mobileRobotPosition"]["x"] = json!(30.0);
    bench.state["mobileRobotPosition"]["y"] = json!(10.0);
    bench.say();
    let mut receipt = bench.dispatch(&last);
    assert_eq!(accepted(&mut receipt), None);
    assert!(bench.orders().is_empty(), "it is kept back");
    bench.lists("cancelOrder", foreign, "RUNNING");
    bench.say();
    assert_eq!(reason(receipt), BUSY);
    bench.stay(Duration::from_secs(8));
    assert!(bench.orders().is_empty());
}

/// The time a robot has for a cancel it lists runs while that alone keeps it from work: not
/// while a person has it, nor on its way to its next node. One of others is named by its id,
/// and one of this fleet is known by that with its type left out.
#[test]
fn a_cancel_in_the_robots_list_is_told_of_once_it_alone_keeps_work_from_it() {
    let (before, ..) = Bench::on_an_order_it_is_not_told_the_id_of();
    let ours = format!("{}.cancel.2", before.state["orderId"].as_str().unwrap());
    for id in ["theirs.7", &ours] {
        let mut bench = Bench::new();
        bench.connect();
        bench.factsheet_without_order_id();
        bench.lists("cancelOrder", id, "RUNNING");
        if id == ours {
            let listed = bench.state["instantActionStates"][0].as_object_mut();
            listed.unwrap().remove("actionType");
        }
        bench.say();
        bench.init(|_| {});
        bench.state["driving"] = json!(true);
        bench.stay(CANCEL_WITHIN * 2);
        assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED), "{id}");
        assert_eq!(reason(bench.dispatch(&task(&["A", "B"], 1))), BUSY);
        bench.state["driving"] = json!(false);
        bench.state["operatingMode"] = json!("MANUAL");
        bench.stay(CANCEL_WITHIN * 2);
        assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED), "{id}");
        bench.state["operatingMode"] = json!("AUTOMATIC");
        bench.stay(CANCEL_WITHIN + Duration::from_secs(1));
        let told = bench.report();
        let alarm = told.alarms.iter().find(|a| a.code == CANCEL_UNANSWERED);
        let params = &alarm.expect("nothing else keeps it").params;
        if id == ours {
            assert!(params.contains_key("task"));
        } else {
            assert_eq!(params["cancel"], id);
        }
    }
}

/// Each ask is one more the robot has to be through with, so they go out further and further
/// apart: a robot whose word takes longer than that between two would never be through.
#[test]
fn cancels_that_name_no_order_leave_a_slow_robot_time_to_answer() {
    let (mut bench, work, _) = Bench::on_an_order_it_is_not_told_the_id_of();
    bench.interrupt(&Interrupt::CancelTask {
        task_id: work.task_id,
    });
    let mut sent = bench.unnamed_cancels().len();
    let mut at = vec![0];
    for second in 1..=30 {
        bench.pass(Duration::from_secs(1));
        let now = bench.unnamed_cancels().len();
        sent += now;
        at.extend((now > 0).then_some(second));
    }
    assert_eq!(sent, at.len());
    assert_eq!(at, [0, 2, 6, 14, 22, 30]);
}

/// A robot that never said it took the order, and is on one of others by now, is not told a
/// cancel that names none: it would end that one.
#[test]
fn a_cancel_that_names_no_order_does_not_go_to_a_robot_on_an_order_of_others() {
    let (mut bench, work, order) = Bench::on_an_order_it_is_not_told_the_id_of();
    bench.hold(&order, 4);
    let mut next = work;
    next.task_id = Uuid::from_u128(8);
    next.route = vec!["C".into(), "D".into()];
    next.released_until = Some(1);
    let _ = bench.dispatch(&next);
    assert_eq!(bench.orders().len(), 1);
    bench.state["orderId"] = json!("theirs");
    bench.state["nodeStates"] = json!([{"nodeId": "x", "sequenceId": 2, "released": true}]);
    bench.say();
    assert!(bench.interrupt(&Interrupt::CancelTask {
        task_id: next.task_id,
    }));
    bench.stay(CANCEL_WITHIN);
    assert_eq!(bench.unnamed_cancels(), Vec::<String>::new());
    bench.state["nodeStates"] = json!([]);
    bench.say();
    bench.pass(AGAIN_AFTER);
    let id = bench.unnamed_cancels().remove(0);
    bench.lists("cancelOrder", &id, "FAILED");
    bench.say();
    assert_eq!(bench.failure(), CANCELLED);
}

/// Two orders of this fleet: the first is told to end before it gets to the robot, which starts
/// it late, with the second lost on its way. Called off, the second is over, and the robot is
/// told to give up the first.
#[test]
fn an_order_the_robot_is_not_on_ends_where_it_starts_an_earlier_one_late() {
    let (mut bench, work, order) = Bench::on_an_order_it_is_not_told_the_id_of();
    bench.hold(&order, 4);
    let sends = |bench: &mut Bench, id| {
        let mut next = work.clone();
        next.task_id = Uuid::from_u128(id);
        next.route = vec!["C".into(), "D".into()];
        next.released_until = Some(1);
        let receipt = bench.dispatch(&next);
        (receipt, bench.orders().remove(0))
    };
    let calls_off = |bench: &mut Bench, id| {
        bench.interrupt(&Interrupt::CancelTask {
            task_id: Uuid::from_u128(id),
        })
    };
    let (_first, late) = sends(&mut bench, 8);
    assert!(calls_off(&mut bench, 8));
    let id = bench.unnamed_cancels().remove(0);
    bench.lists("cancelOrder", &id, "FAILED");
    bench.say();
    assert_eq!(bench.failure(), CANCELLED);

    let (_second, _lost) = sends(&mut bench, 9);
    bench.hold(&late, 0);
    assert!(bench.events().is_empty(), "the second may come yet");
    assert!(calls_off(&mut bench, 9));
    assert_eq!(bench.unnamed_cancels(), Vec::<String>::new());
    bench.say();
    assert_eq!(bench.failure(), CANCELLED);
    bench.say();
    assert_eq!(bench.report().executing_task, Some(Uuid::from_u128(8)));

    assert!(calls_off(&mut bench, 8));
    let id = bench.unnamed_cancels().remove(0);
    bench.lists("cancelOrder", &id, "FINISHED");
    bench.clear_order();
    let _ = bench.events();
    let (_third, _) = sends(&mut bench, 10);
}

/// A pause goes out until the robot lists it, and its end does not lift a pause a
/// person set.
#[test]
fn a_pause_is_asked_for_until_the_robot_lists_it() {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let id = bench.instant_of("startPause");
    bench.pass(AGAIN_AFTER);
    assert_eq!(bench.instant_of("startPause"), id);
    bench.lists("startPause", &id, "FINISHED");
    bench.state["paused"] = json!(true);
    bench.say();
    bench.instants();
    bench.pass(AGAIN_AFTER);
    assert!(
        bench
            .instants()
            .iter()
            .all(|(kind, _)| kind != "startPause")
    );

    // The fleet came back and holds the robot for nothing: its own pause goes.
    bench.connect();
    bench.init(|init| init.fleet_epoch = "run-2".into());
    bench.say();
    bench.instant_of("stopPause");

    let mut bench = Bench::ready();
    bench.state["paused"] = json!(true);
    bench.say();
    bench.connect();
    bench.init(|init| init.fleet_epoch = "run-2".into());
    assert!(bench.instants().iter().all(|(kind, _)| kind != "stopPause"));
}

/// The standard has no emergency stop to ask for. The robot is paused and its order
/// called off, that is said, and traffic does not let it go.
#[test]
fn an_emergency_stop_pauses_and_traffic_does_not_end_it() {
    let mut bench = Bench::ready();
    let _ = bench.dispatch(&task(&["A", "B"], 1));
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let sent = bench.instants();
    let id = &sent
        .iter()
        .find(|(kind, _)| kind == "startPause")
        .unwrap()
        .1;
    assert!(sent.iter().any(|(kind, _)| kind == "cancelOrder"));
    assert!(!bench.interrupt(&Interrupt::Resume), "just told to stop");
    bench.lists("startPause", id, "FINISHED");
    bench.state["paused"] = json!(true);
    bench.clear_order();
    assert_eq!(bench.failure(), EMERGENCY_STOP);
    let robot = bench.report();
    assert!(codes(&robot).contains(STOPPED_BY_PAUSE));
    assert_eq!(robot.fault, probe_fleet_interface::RobotFaultState::None);
    assert!(!bench.interrupt(&Interrupt::Resume));
    bench.connect();
    bench.init(|init| init.fleet_epoch = "run-2".into());
    assert!(bench.instants().iter().all(|(kind, _)| kind != "stopPause"));

    bench.state["paused"] = json!(false);
    bench.say();
    assert!(!codes(&bench.report()).contains(STOPPED_BY_PAUSE));
}

/// A robot lists the pause while it still brakes and stands in it only later.
/// Traffic does not take the stop's place by then, and a fleet that comes back ends
/// a pause of traffic's that far along.
#[test]
fn a_pause_the_robot_still_brakes_for_counts_as_one() {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let id = bench.instant_of("startPause");
    bench.lists("startPause", &id, "RUNNING");
    bench.say();
    assert!(!bench.interrupt(&Interrupt::Resume));
    assert!(bench.interrupt(&Interrupt::Pause));
    let sent = bench.instants();
    assert!(sent.iter().all(|(kind, _)| !kind.ends_with("Pause")));

    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let id = bench.instant_of("startPause");
    bench.lists("startPause", &id, "RUNNING");
    bench.say();
    bench.connect();
    bench.init(|init| init.fleet_epoch = "run-2".into());
    bench.say();
    bench.instant_of("stopPause");
}

/// The type of an action is optional in a report, and the standard promises no order
/// of the list: neither lets traffic end the stop, in this fleet run or the next.
#[test]
fn an_emergency_stop_is_known_however_the_robot_lists_it() {
    let entry = |id: &str| json!({"actionId": id, "actionStatus": "FINISHED"});
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let stop = bench.instant_of("startPause");
    bench.state["instantActionStates"] = json!([entry(&stop), entry(&hold)]);
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    assert!(!bench.interrupt(&Interrupt::Resume));

    let mut next = Bench::new();
    next.state = bench.state.clone();
    next.connect();
    next.factsheet(&[]);
    next.say();
    next.init(|init| init.fleet_epoch = "run-2".into());
    assert!(!next.interrupt(&Interrupt::Resume));
    let sent = next.instants();
    assert!(sent.iter().all(|(kind, _)| kind != "stopPause"), "{sent:?}");
}

/// The list is not cleared while the robot brakes for a stop. While it stands in one, it
/// is once it has grown long: the stop stands without it. Once that is over it is cleared
/// at once, so that the next fleet run does not take the stop for one that stands.
#[test]
fn the_list_that_names_an_emergency_stop_is_cleared_once_not_needed() {
    let mut bench = Bench::ready();
    for i in 0..CLEAR_AFTER {
        bench.lists("stateRequest", &format!("x.ask.{i}"), "FINISHED");
    }
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let id = bench.instant_of("startPause");
    bench.lists("startPause", &id, "RUNNING");
    bench.say();
    bench.pass(ASK_FACTS_AFTER);
    let clears = |bench: &mut Bench| {
        let sent = bench.instants();
        sent.iter().any(|(kind, _)| kind == "clearInstantActions")
    };
    assert!(!clears(&mut bench));

    let last = bench.state["instantActionStates"].as_array().unwrap().len() - 1;
    bench.state["instantActionStates"][last]["actionStatus"] = json!("FINISHED");
    bench.state["paused"] = json!(true);
    bench.say();
    bench.pass(ASK_FACTS_AFTER);
    assert!(clears(&mut bench), "it may stand for hours");
    bench.state["instantActionStates"] = json!([]);
    bench.say();
    assert!(codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    bench.state["instantActionStates"] =
        json!([{"actionId": id, "actionType": "startPause", "actionStatus": "FINISHED"}]);
    bench.state["paused"] = json!(false);
    bench.say();
    bench.pass(ASK_FACTS_AFTER);
    assert!(clears(&mut bench), "the stop is over");
}

/// Told to stop before it said what it carries out, the robot gives that order up
/// too: a person who ends the pause must not set it off again. Nor is it given
/// another while the stop stands.
#[test]
fn an_emergency_stop_ends_an_order_heard_of_only_after_it() {
    let mut before = Bench::ready();
    let _ = before.dispatch(&task(&["A", "B"], 1));
    let order = before.orders().remove(0);
    before.hold(&order, 0);

    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet(&[]);
    bench.init(|init| init.emergency_stop = true);
    bench.instant_of("startPause");
    bench.state = before.state.clone();
    bench.say();
    bench.instant_of("cancelOrder");
    bench.clear_order();
    assert_eq!(bench.failure(), EMERGENCY_STOP);
    assert_eq!(
        reason(bench.dispatch(&task(&["A", "B"], 1))),
        EMERGENCY_STOP
    );
}

/// The end of traffic's pause and the stop pass each other on the way: what the robot
/// says before it lists the stop tells nothing of it, and it is asked again.
#[test]
fn a_stop_the_robot_has_not_listed_is_not_over() {
    let mut bench = Bench::ready();
    bench.interrupt(&Interrupt::Pause);
    let hold = bench.instant_of("startPause");
    bench.lists("startPause", &hold, "FINISHED");
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(bench.interrupt(&Interrupt::Resume));
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    bench.say();
    bench.state["paused"] = json!(false);
    bench.say();
    assert!(bench.link.stopped());
    bench.instants();
    bench.pass(AGAIN_AFTER);
    let stop = bench.instant_of("startPause");
    bench.lists("startPause", &stop, "FINISHED");
    bench.state["paused"] = json!(true);
    bench.say();
    // The fleet's stop still stands as the robot connects again: it stands in it
    // already, and is not asked twice, or a person would have to end it twice.
    bench.connect();
    bench.say();
    bench.init(|init| init.emergency_stop = true);
    let sent = bench.instants();
    assert!(
        sent.iter().all(|(kind, _)| kind != "startPause"),
        "{sent:?}"
    );
    bench.state["paused"] = json!(false);
    bench.say();
    assert!(!codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    bench.pass(AGAIN_AFTER);
    let sent = bench.instants();
    assert!(
        sent.iter().all(|(kind, _)| kind != "startPause"),
        "{sent:?}"
    );
}

/// A restarted fleet hears first what the robot kept from before the stop, and only
/// then that it stands in one. A stop that was over by then stays over.
#[test]
fn a_restarted_fleet_learns_of_a_stop_from_a_later_report() {
    let listed = json!([
        {"actionId": "old.stop.7", "actionType": "startPause", "actionStatus": "FINISHED"}
    ]);
    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|_| {});
    bench.state["instantActionStates"] = listed.clone();
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    assert!(!bench.interrupt(&Interrupt::Resume));

    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet(&[]);
    bench.state["instantActionStates"] = listed;
    bench.say();
    bench.init(|_| {});
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(!codes(&bench.report()).contains(STOPPED_BY_PAUSE));
}

/// Who paused the robot last is told by the number in the id, not by the place in the
/// list: traffic's pause was ended, and a person set the one that stands.
#[test]
fn a_restarted_fleet_leaves_a_pause_a_person_set_after_traffics() {
    let entry = |id: &str| json!({"actionId": id, "actionStatus": "FINISHED"});
    let mut bench = Bench::new();
    bench.state["instantActionStates"] = json!([entry("old.go.2"), entry("old.hold.1")]);
    bench.state["paused"] = json!(true);
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|_| {});
    let sent = bench.instants();
    assert!(sent.iter().all(|(kind, _)| kind != "stopPause"), "{sent:?}");
}

/// A person may have ended a pause of the fleet's and set another while no fleet ran. A
/// restarted fleet leaves the robot standing, whatever its list says, and calls for one.
#[test]
fn a_restarted_fleet_ends_no_pause_it_finds() {
    for (id, code) in [
        ("old.hold.3", PAUSED_AT_ROBOT),
        ("old.stop.3", STOPPED_BY_PAUSE),
    ] {
        for by_init in [true, false] {
            let mut bench = Bench::new();
            bench.connect();
            bench.factsheet(&[]);
            bench.init(|init| init.paused = !by_init);
            if !by_init {
                assert!(bench.interrupt(&Interrupt::Resume));
            }
            bench.state["instantActionStates"] =
                json!([{"actionId": id, "actionStatus": "FINISHED"}]);
            bench.state["paused"] = json!(true);
            bench.say();
            bench.stay(CANCEL_WITHIN);
            bench.interrupt(&Interrupt::Resume);
            assert_eq!(pauses(&bench.instants()), [""; 0], "{id} {by_init}");
            assert!(codes(&bench.report()).contains(code), "{id} {by_init}");
        }
    }
}

/// The id of the `number`th action a fleet run asked for as `why`.
fn asked_by(run: Uuid, why: &str, number: u32) -> String {
    format!("{run}.{why}.{number}")
}

/// A person pauses the robot after a pause of traffic's is over, whichever fleet run
/// asked for that one and for its end. Only a person ends it.
#[test]
fn a_pause_a_person_set_is_left_standing() {
    let runs = [Uuid::now_v7(), Uuid::now_v7()];
    let of_two_runs = [asked_by(runs[0], "hold", 5), asked_by(runs[1], "go", 1)];
    let of_one_run = [asked_by(runs[0], "hold", 1), asked_by(runs[0], "go", 2)];
    let of_none_to_end_it = [asked_by(runs[0], "hold", 1), String::new()];
    for (ids, hears_it_drive) in [
        (&of_two_runs, false),
        (&of_two_runs, true),
        (&of_one_run, false),
        (&of_none_to_end_it, true),
    ] {
        let mut bench = Bench::ready();
        for id in ids.iter().filter(|id| !id.is_empty()) {
            bench.lists("startPause", id, "FINISHED");
        }
        if hears_it_drive {
            bench.say();
        }
        bench.state["paused"] = json!(true);
        bench.say();
        for ask in [Interrupt::Pause, Interrupt::Resume] {
            assert!(bench.interrupt(&ask));
            bench.pass(AGAIN_AFTER);
            bench.say();
        }
        let sent = bench.instants();
        let pauses = sent.iter().filter(|(kind, _)| kind.ends_with("Pause"));
        assert_eq!(pauses.count(), 0, "{ids:?} {hears_it_drive}: {sent:?}");
    }
}

/// A robot a person or the emergency stop has standing is held for traffic once that is
/// over, if traffic still wants it to stand.
#[test]
fn traffic_holds_the_robot_once_another_pause_is_over() {
    for (stopped, resumed) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut bench = Bench::ready();
        if stopped {
            assert!(bench.interrupt(&Interrupt::EmergencyStop));
            let id = bench.instant_of("startPause");
            bench.lists("startPause", &id, "FINISHED");
        }
        bench.state["paused"] = json!(true);
        bench.say();
        bench.interrupt(&Interrupt::Resume);
        assert!(bench.interrupt(&Interrupt::Pause));
        if resumed {
            bench.interrupt(&Interrupt::Resume);
        }
        let early = bench.instants();
        assert!(
            early.iter().all(|(kind, _)| !kind.ends_with("Pause")),
            "{early:?}"
        );
        bench.state["paused"] = json!(false);
        bench.say();
        let sent = bench.instants();
        let held = sent.iter().any(|(kind, _)| kind == "startPause");
        assert_eq!(held, !resumed, "stopped {stopped}: {sent:?}");
        assert!(sent.iter().all(|(kind, _)| kind != "stopPause"), "{sent:?}");
    }
}

/// The link breaks with a pause or its end on the way, and a person pauses the robot
/// meanwhile. Neither goes out again before the robot has said how it stands; a stop
/// does.
#[test]
fn what_traffic_asked_before_the_link_broke_waits_for_the_robot() {
    for (ask, kind) in [
        (Interrupt::Pause, "startPause"),
        (Interrupt::Resume, "stopPause"),
        (Interrupt::EmergencyStop, "startPause"),
    ] {
        let mut bench = Bench::ready();
        if kind == "stopPause" {
            assert!(bench.interrupt(&Interrupt::Pause));
            let hold = bench.instant_of("startPause");
            bench.lists("startPause", &hold, "RUNNING");
            bench.say();
        }
        assert!(bench.interrupt(&ask));
        let id = bench.instant_of(kind);
        bench.connection("CONNECTION_BROKEN");
        bench.connect();
        bench.pass(AGAIN_AFTER);
        let again = bench.instants().iter().any(|(_, sent)| *sent == id);
        let stops = matches!(ask, Interrupt::EmergencyStop);
        assert_eq!(again, stops, "{ask:?}");
        if stops {
            continue;
        }
        if kind == "stopPause" {
            bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
            bench.say();
        }
        bench.state["paused"] = json!(true);
        bench.say();
        bench.pass(AGAIN_AFTER);
        let sent = bench.instants();
        let pauses = sent.iter().filter(|(kind, _)| kind.ends_with("Pause"));
        assert_eq!(pauses.count(), 0, "{ask:?}: {sent:?}");
    }
}

/// What the robot refused changed nothing: a stop asked for twice stands though the
/// second was refused, a pause whose end was refused is ended again in a while, and a
/// refused pause is not why the robot stands.
#[test]
fn a_refused_pause_or_end_of_one_counts_for_nothing() {
    let before = Uuid::now_v7();
    let mut bench = Bench::ready();
    bench.lists("startPause", &asked_by(before, "stop", 1), "FINISHED");
    bench.lists("startPause", &asked_by(before, "stop", 2), "FAILED");
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(bench.link.stopped());

    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    bench.lists("startPause", &hold, "FINISHED");
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    bench.lists("stopPause", &go, "FAILED");
    bench.say();
    let sent = bench.instants();
    assert!(sent.iter().all(|(kind, _)| kind != "stopPause"), "{sent:?}");
    bench.pass(AGAIN_AFTER);
    assert_ne!(bench.instant_of("stopPause"), go);

    let mut bench = Bench::ready();
    bench.lists("startPause", &asked_by(before, "hold", 1), "FAILED");
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(bench.interrupt(&Interrupt::Resume));
    let sent = bench.instants();
    assert!(sent.iter().all(|(kind, _)| kind != "stopPause"), "{sent:?}");
}

/// The pauses and ends of one among what was sent.
fn pauses(sent: &[(String, String)]) -> Vec<&str> {
    let kinds = sent.iter().map(|(kind, _)| kind.as_str());
    kinds.filter(|kind| kind.ends_with("Pause")).collect()
}

/// The robot stands in a pause of traffic's, which it lists.
fn held() -> (Bench, String) {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    bench.lists("startPause", &hold, "FINISHED");
    bench.state["paused"] = json!(true);
    bench.say();
    (bench, hold)
}

/// A pause of traffic's that the robot never listed is no reason to end the one it stands
/// in, which a person may have set since it last spoke. It is told no more, and ended
/// should it turn up after all.
#[test]
fn a_pause_the_robot_has_not_listed_is_not_ended_before_it_turns_up() {
    for (person, late) in [(false, false), (true, false), (false, true)] {
        let mut bench = Bench::ready();
        assert!(bench.interrupt(&Interrupt::Pause));
        let hold = bench.instant_of("startPause");
        assert!(bench.interrupt(&Interrupt::Resume));
        bench.pass(AGAIN_AFTER);
        assert_eq!(pauses(&bench.instants()), [""; 0], "before it spoke");
        if late {
            bench.lists("startPause", &hold, "FINISHED");
        }
        bench.state["paused"] = json!(person || late);
        bench.say();
        bench.pass(AGAIN_AFTER);
        let sent = bench.instants();
        assert_eq!(pauses(&sent).contains(&"stopPause"), late, "{sent:?}");
    }
}

/// The end of a pause got to the robot, which did not say so yet, and a pause after it
/// did not. Told the end again as another action, the robot would end a pause a person set
/// meanwhile.
#[test]
fn an_end_of_a_pause_that_may_have_got_there_is_told_as_the_same_action() {
    let (mut bench, _) = held();
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    assert!(bench.interrupt(&Interrupt::Pause));
    bench.instant_of("startPause");
    assert!(bench.interrupt(&Interrupt::Resume));
    assert_eq!(bench.instant_of("stopPause"), go);
}

/// The robot drives, and the end of traffic's pause is not listed: there is nothing left
/// for it to end but a pause a person sets next.
#[test]
fn the_end_of_a_pause_is_told_no_more_once_the_robot_left_it() {
    let (mut bench, _) = held();
    assert!(bench.interrupt(&Interrupt::Resume));
    bench.instant_of("stopPause");
    bench.state["paused"] = json!(false);
    bench.say();
    bench.pass(AGAIN_AFTER);
    let sent = bench.instants();
    assert_eq!(pauses(&sent), [""; 0], "{sent:?}");
}

/// A person may have paused the robot just before the pause of traffic's it brakes for as
/// the fleet restarts.
#[test]
fn a_restarted_fleet_ends_no_pause_the_robot_brakes_for() {
    let mut bench = Bench::new();
    bench.lists("startPause", "old.hold.3", "RUNNING");
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|_| {});
    bench.stay(AGAIN_AFTER);
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
    bench.state["paused"] = json!(true);
    bench.stay(AGAIN_AFTER);
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    assert!(codes(&bench.report()).contains(PAUSED_AT_ROBOT));
}

/// The robot never comes to the end of that braking, or of any begun while nobody heard it.
/// Nothing the fleet does ends it, and a person is called.
#[test]
fn a_robot_that_goes_on_braking_for_a_pause_found_is_told_of() {
    let mut restarted = Bench::new();
    restarted.lists("startPause", "old.hold.3", "RUNNING");
    restarted.connect();
    restarted.factsheet(&[]);
    restarted.say();
    restarted.init(|_| {});

    let mut unheard = Bench::ready();
    assert!(unheard.interrupt(&Interrupt::Pause));
    let hold = unheard.instant_of("startPause");
    unheard.pass(UNHEARD);
    unheard.lists("startPause", &hold, "RUNNING");
    assert!(unheard.interrupt(&Interrupt::Resume));
    unheard.say();

    for mut bench in [restarted, unheard] {
        assert!(!codes(&bench.report()).contains(PAUSED_AT_ROBOT));
        bench.stay(CANCEL_WITHIN);
        assert!(codes(&bench.report()).contains(PAUSED_AT_ROBOT));
        assert_eq!(pauses(&bench.instants()), [""; 0]);
        let last = bench.state["instantActionStates"].as_array().unwrap().len() - 1;
        bench.state["instantActionStates"][last]["actionStatus"] = json!("FAILED");
        bench.say();
        assert!(!codes(&bench.report()).contains(PAUSED_AT_ROBOT));
    }
}

/// The standard leaves it to the robot whether it says that it is paused. What became of the
/// pauses asked for says so as well: it stands in one that it is through with until it is
/// through with the end of one, or drives.
#[test]
fn a_robot_that_does_not_say_it_is_paused_is_known_by_its_list() {
    let mut bench = Bench::with_pause_unsaid().made_ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    bench.lists("startPause", &hold, "RUNNING");
    bench.say();
    assert!(!bench.report().paused, "it brakes");
    bench.state["instantActionStates"] = json!([]);
    bench.lists("startPause", &hold, "FINISHED");
    bench.stay(CANCEL_WITHIN);
    let robot = bench.report();
    assert!(robot.paused);
    assert_eq!(codes(&robot), BTreeSet::new());
    // Read once, it is known with the list cleared.
    bench.state["instantActionStates"] = json!([]);
    bench.say();
    assert!(bench.report().paused);
    bench.instants();
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    bench.lists("stopPause", &go, "FAILED");
    bench.stay(CANCEL_WITHIN);
    let told = bench.report();
    assert!(told.paused && codes(&told).contains(PAUSE_NOT_ENDED));
    let again = bench.instant_of("stopPause");
    bench.lists("stopPause", &again, "FINISHED");
    bench.say();
    let gone = bench.report();
    assert!(!gone.paused && codes(&gone).is_empty());

    // Someone else had it go on: it drives.
    let hold = |bench: &mut Bench| {
        assert!(bench.interrupt(&Interrupt::Pause));
        let hold = bench.instant_of("startPause");
        bench.lists("startPause", &hold, "FINISHED");
        bench.say();
    };
    hold(&mut bench);
    assert!(bench.report().paused);
    for drives in [true, false] {
        bench.state["driving"] = json!(drives);
        bench.say();
        assert!(!bench.report().paused);
    }

    // Leaving it out may be how a robot says that it is not.
    bench.state["paused"] = json!(true);
    hold(&mut bench);
    bench.leaves_pause_out();
    bench.say();
    assert!(!bench.report().paused);
}

/// So is the fleet's emergency stop on it, which nothing but its release ends.
#[test]
fn a_robot_that_does_not_say_it_is_paused_stands_in_the_stop() {
    let mut bench = Bench::with_pause_unsaid().made_ready();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let stop = bench.instant_of("startPause");
    bench.lists("startPause", &stop, "FINISHED");
    bench.stay(CANCEL_WITHIN);
    assert!(codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    assert_eq!(pauses(&bench.instants()), [""; 0], "it has it");
    bench.release();
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    bench.lists("stopPause", &go, "FINISHED");
    bench.say();
    assert_eq!(codes(&bench.report()), BTreeSet::new());
}

/// Found in a pause after a restart, such a robot is a person's to let go. That they did
/// does not show: they turn its key off automatic and back.
#[test]
fn a_robot_that_does_not_say_it_is_paused_is_let_go_by_its_key() {
    let mut bench = Bench::with_pause_unsaid();
    bench.lists("startPause", "old.hold.3", "FINISHED");
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|_| {});
    bench.stay(CANCEL_WITHIN);
    let told = bench.report();
    let alarm = told.alarms.iter().find(|a| a.code == PAUSED_AT_ROBOT);
    assert_eq!(alarm.expect("it is told").params["variant"], "unsaid");
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    for (mode, stands) in [("MANUAL", true), ("AUTOMATIC", false)] {
        bench.state["operatingMode"] = json!(mode);
        bench.stay(AGAIN_AFTER);
        let told = bench.report();
        assert_eq!(told.paused, stands, "{mode}");
        assert_eq!(codes(&told).contains(PAUSED_AT_ROBOT), stands, "{mode}");
    }
}

/// The link drops while traffic holds the robot. After a dead spot traffic lets it go; a
/// robot long unheard may stand in a pause of a person's by then.
#[test]
fn a_robot_found_standing_after_long_is_left_to_a_person() {
    for (away, ends) in [(UNHEARD / 2, true), (UNHEARD, false)] {
        for link_drops in [true, false] {
            let (mut bench, _) = held();
            if link_drops {
                bench.connection("CONNECTION_BROKEN");
            }
            assert!(bench.interrupt(&Interrupt::Pause));
            bench.pass(away);
            if link_drops {
                bench.connect();
            }
            assert!(bench.interrupt(&Interrupt::Resume));
            bench.say();
            bench.stay(AGAIN_AFTER);
            let sent = bench.instants();
            assert_eq!(pauses(&sent).contains(&"stopPause"), ends, "{sent:?}");
            assert_eq!(codes(&bench.report()).contains(PAUSED_AT_ROBOT), !ends);
        }
    }
}

/// The last will of an earlier connection comes after the robot said it is back. What the
/// robot lists of what it was asked since shows that it is there.
#[test]
fn a_will_that_comes_late_does_not_leave_the_robot_standing() {
    let (mut bench, _) = held();
    bench.connect();
    bench.connection("CONNECTION_BROKEN");
    assert!(bench.interrupt(&Interrupt::Resume));
    bench.say();
    bench.pass(AGAIN_AFTER);
    let sent = bench.instants();
    assert_eq!(pauses(&sent), [""; 0], "{sent:?}");
    let asked = sent.iter().find(|(kind, _)| kind == "stateRequest");
    bench.lists("stateRequest", &asked.expect("a question").1, "FINISHED");
    bench.say();
    bench.instant_of("stopPause");
}

/// Some of traffic asks for its pause again each tick until the robot stands. That is one
/// pause. A robot that refuses it is asked again in a while, and is said to.
#[test]
fn a_pause_of_traffics_is_asked_for_once_and_again_when_refused() {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    assert!(bench.interrupt(&Interrupt::Pause));
    bench.lists("startPause", &hold, "RUNNING");
    bench.say();
    assert!(bench.interrupt(&Interrupt::Pause));
    assert_eq!(pauses(&bench.instants()), [""; 0]);

    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    bench.lists("startPause", &hold, "FAILED");
    bench.say();
    assert!(bench.interrupt(&Interrupt::Pause));
    assert_eq!(pauses(&bench.instants()), [""; 0], "not at once");
    bench.stay(AGAIN_AFTER);
    assert_ne!(bench.instant_of("startPause"), hold);
    assert!(!codes(&bench.report()).contains(PAUSE_NOT_TAKEN));
    bench.stay(CANCEL_WITHIN);
    assert!(codes(&bench.report()).contains(PAUSE_NOT_TAKEN));
    assert!(bench.interrupt(&Interrupt::Resume));
    bench.say();
    assert!(!codes(&bench.report()).contains(PAUSE_NOT_TAKEN));
}

/// The stop goes out once more just before the fleet gives it up. The robot said of a
/// later request before that one got there, which tells nothing of it.
#[test]
fn a_stop_sent_again_is_not_taken_for_lost() {
    let (mut bench, _) = held();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    bench.pass(AGAIN_AFTER);
    let sent = bench.instants();
    let asked = sent.iter().find(|(kind, _)| kind == "stateRequest");
    bench.lists("stateRequest", &asked.expect("a question").1, "FINISHED");
    bench.say();
    bench.connection("CONNECTION_BROKEN");
    bench.pass(STOP_LAPSES);
    bench.connect();
    bench.init(|init| init.fleet_epoch = "run-2".into());
    bench.say();
    assert!(!bench.interrupt(&Interrupt::Resume));
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    // A robot that lists no requests: no message is on its way for so long.
    bench.stay(IN_FLIGHT);
    assert!(pauses(&bench.instants()).contains(&"stopPause"));
}

/// The fleet asks nothing of a robot it does not hear, which is no word that the stop is
/// over.
#[test]
fn a_stop_does_not_lapse_while_the_robot_is_away() {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let stop = bench.instant_of("startPause");
    bench.connection("CONNECTION_BROKEN");
    bench.say();
    for _ in 0..10 {
        bench.pass(Duration::from_secs(1));
    }
    bench.instants();
    bench.connect();
    bench.pass(AGAIN_AFTER);
    assert_eq!(bench.instant_of("startPause"), stop);
}

/// A robot a person paused may stand for hours, and lists each request for its state.
#[test]
fn the_list_of_a_robot_a_person_paused_is_cleared() {
    let mut bench = Bench::ready();
    for i in 0..CLEAR_AFTER {
        bench.lists("stateRequest", &format!("x.ask.{i}"), "FINISHED");
    }
    bench.state["paused"] = json!(true);
    bench.say();
    bench.pass(ASK_FACTS_AFTER);
    bench.instant_of("clearInstantActions");
}

/// A stop of an earlier run the robot was still braking for, and then refused, does not
/// stand.
#[test]
fn a_stop_refused_after_it_began_does_not_stand() {
    let mut bench = Bench::ready();
    bench.lists("startPause", "old.stop.3", "RUNNING");
    bench.say();
    assert!(bench.link.stopped());
    bench.state["instantActionStates"][0]["actionStatus"] = json!("FAILED");
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(!bench.link.stopped());
    assert!(!codes(&bench.report()).contains(STOPPED_BY_PAUSE));
}

/// A stop was over if a later fleet run held the robot for traffic since, which none does
/// while a stop stands. A pause of traffic's from before the stop tells nothing of it.
#[test]
fn a_stop_of_a_run_before_the_one_that_holds_the_robot_is_over() {
    let runs = [Uuid::now_v7(), Uuid::now_v7()];
    let entry = |id: &String| json!({"actionId": id, "actionStatus": "FINISHED"});
    let stop_then_hold = [asked_by(runs[0], "stop", 1), asked_by(runs[1], "hold", 1)];
    let hold_then_stop = [asked_by(runs[0], "hold", 1), asked_by(runs[1], "stop", 1)];
    for (ids, code) in [
        (stop_then_hold, PAUSED_AT_ROBOT),
        (hold_then_stop, STOPPED_BY_PAUSE),
    ] {
        for backwards in [false, true] {
            let mut listed: Vec<Value> = ids.iter().map(entry).collect();
            if backwards {
                listed.reverse();
            }
            let mut bench = Bench::new();
            bench.state["instantActionStates"] = json!(listed);
            bench.state["paused"] = json!(true);
            bench.connect();
            bench.factsheet(&[]);
            bench.say();
            bench.init(|_| {});
            let robot = bench.report();
            let raised = codes(&robot).into_iter();
            let raised: Vec<_> = raised.filter(|c| c.contains("PAUSE")).collect();
            assert_eq!(raised, [code], "{ids:?}");
            assert_eq!(pauses(&bench.instants()), [""; 0], "{ids:?}");
        }
    }
}

/// The robot stands in a pause of traffic's and refuses the one of the fleet's emergency
/// stop. It is not said to be stopped, traffic does not let it go, and it is asked again
/// for as long as the fleet wants it stopped.
#[test]
fn a_refused_emergency_stop_is_said_and_asked_for_again() {
    for wanted in [true, false] {
        let (mut bench, _) = held();
        assert!(bench.interrupt(&Interrupt::EmergencyStop));
        let stop = bench.instant_of("startPause");
        bench.lists("startPause", &stop, "FAILED");
        bench.say();
        let robot = bench.report();
        let raised = codes(&robot);
        assert!(raised.contains(STOP_NOT_TAKEN), "{raised:?}");
        assert!(!raised.contains(STOPPED_BY_PAUSE), "{raised:?}");
        assert!(!bench.interrupt(&Interrupt::Resume));
        assert_eq!(pauses(&bench.instants()), [""; 0]);
        if wanted {
            bench.pass(AGAIN_AFTER);
            assert!(bench.interrupt(&Interrupt::EmergencyStop));
            let again = bench.instant_of("startPause");
            assert_ne!(again, stop);
            bench.lists("startPause", &again, "FINISHED");
            bench.say();
            let robot = bench.report();
            let raised = codes(&robot);
            assert!(raised.contains(STOPPED_BY_PAUSE), "{raised:?}");
            assert!(!raised.contains(STOP_NOT_TAKEN), "{raised:?}");
        } else {
            bench.stay(STOP_LAPSES);
            assert!(!codes(&bench.report()).contains(STOP_NOT_TAKEN));
            assert!(bench.interrupt(&Interrupt::Resume));
            bench.instant_of("stopPause");
        }
    }
}

/// A robot that says nothing of the stop is not said to stand in it. The fleet asks each
/// second, and that is one stop, for a person to end once.
#[test]
fn an_unanswered_emergency_stop_is_one_stop_and_is_said() {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let mut ids = BTreeSet::from([bench.instant_of("startPause")]);
    let mut raised = false;
    for _ in 0..STOP_WITHIN.as_secs() {
        assert!(!raised, "too soon");
        bench.pass(Duration::from_secs(1));
        assert!(bench.interrupt(&Interrupt::EmergencyStop));
        let sent = bench.instants().into_iter();
        ids.extend(
            sent.filter(|(kind, _)| kind == "startPause")
                .map(|(_, id)| id),
        );
        bench.say();
        let robot = bench.report();
        assert!(!codes(&robot).contains(STOPPED_BY_PAUSE));
        raised = codes(&robot).contains(STOP_NOT_TAKEN);
    }
    assert!(raised);
    assert_eq!(ids.len(), 1, "{ids:?}");
}

/// The fleet's stop ended before the robot said a word of it: it is told no more, and a
/// robot it got to all the same stands in it until a person ends it.
#[test]
fn a_stop_the_fleet_wants_no_more_is_told_no_more() {
    for by_handover in [true, false] {
        let mut bench = Bench::ready();
        assert!(bench.interrupt(&Interrupt::EmergencyStop));
        let stop = bench.instant_of("startPause");
        if by_handover {
            bench.connection("CONNECTION_BROKEN");
            bench.connect();
            bench.init(|_| {});
        } else {
            // From its first word on.
            bench.stay(STOP_LAPSES + Duration::from_secs(1));
        }
        bench.instants();
        bench.pass(AGAIN_AFTER);
        let sent = bench.instants();
        assert_eq!(pauses(&sent), [""; 0], "{sent:?}");
        // It may stand in the stop: it is given no work and not let go.
        bench.say();
        assert!(!bench.interrupt(&Interrupt::Resume));
        assert_eq!(
            reason(bench.dispatch(&task(&["A", "B"], 1))),
            EMERGENCY_STOP
        );
        let asked = sent.iter().find(|(kind, _)| kind == "stateRequest");
        let (_, asked) = asked.expect("asked for a word sent after the stop").clone();
        let mut got_there = bench.state["instantActionStates"].clone();
        bench.lists("stateRequest", &asked, "FINISHED");
        bench.say();
        assert!(bench.interrupt(&Interrupt::Resume), "it never got there");
        got_there.as_array_mut().unwrap().push(
            json!({"actionId": stop, "actionType": "startPause", "actionStatus": "FINISHED"}),
        );
        bench.state["instantActionStates"] = got_there;
        bench.state["paused"] = json!(true);
        bench.say();
        assert!(codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    }
}

/// A robot back on the broker first sends what it kept while it was away, and only then
/// that it is there. What it kept is no word of how it stands now.
#[test]
fn what_a_robot_kept_while_away_ends_no_pause() {
    let (mut bench, _) = held();
    bench.connection("CONNECTION_BROKEN");
    assert!(bench.interrupt(&Interrupt::Resume));
    bench.say();
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    bench.state["paused"] = json!(false);
    bench.say();
    bench.state["paused"] = json!(true);
    bench.say();
    bench.connect();
    bench.say();
    bench.pass(AGAIN_AFTER);
    assert_eq!(pauses(&bench.instants()), [""; 0], "a person set it");
}

/// The fleet comes back while it is not known whether a stop it wants no more got to the
/// robot. What its handover says of traffic holds once that is known.
#[test]
fn a_handover_during_a_stop_says_what_traffic_wants_after_it() {
    let (mut bench, _) = held();
    bench.connection("CONNECTION_BROKEN");
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    bench.connect();
    bench.init(|init| init.fleet_epoch = "run-2".into());
    bench.instants();
    bench.pass(AGAIN_AFTER);
    let sent = bench.instants();
    assert_eq!(pauses(&sent), [""; 0], "{sent:?}");
    let asked = sent.iter().find(|(kind, _)| kind == "stateRequest");
    let (_, asked) = asked.expect("asked for a word sent after the stop");
    bench.lists("stateRequest", asked, "FINISHED");
    bench.say();
    bench.instant_of("stopPause");
}

/// Traffic lets the robot go while the link is down. What it said before tells nothing of
/// the pause it stands in by the time it is back.
#[test]
fn the_end_of_a_pause_waits_for_a_robot_off_the_broker() {
    let (mut bench, _) = held();
    bench.connection("CONNECTION_BROKEN");
    assert!(bench.interrupt(&Interrupt::Resume));
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    bench.connect();
    bench.say();
    bench.instant_of("stopPause");
}

/// A pause taken back may have got to the robot. Its list is not cleared before that is
/// known: it would stand with nothing to say why.
#[test]
fn the_list_is_not_cleared_while_a_pause_taken_back_may_be_on_it() {
    let mut bench = Bench::ready();
    for i in 0..CLEAR_AFTER {
        bench.lists("stateRequest", &format!("x.ask.{i}"), "FINISHED");
    }
    bench.say();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    assert!(bench.interrupt(&Interrupt::Resume));
    let clears = |bench: &mut Bench| {
        let sent = bench.instants();
        sent.iter().any(|(kind, _)| kind == "clearInstantActions")
    };
    bench.say();
    bench.pass(ASK_STATE_AFTER);
    assert!(!clears(&mut bench), "{hold} may be there");
    let later = format!("{}.ask.99", bench.link.boot_id);
    bench.lists("stateRequest", &later, "FINISHED");
    bench.say();
    bench.pass(ASK_STATE_AFTER);
    assert!(clears(&mut bench), "it never got there");
}

/// A stop refused over and over was let go, and the fleet stops the robot again: that goes
/// out at once.
#[test]
fn a_new_stop_does_not_wait_for_the_refusals_of_one_before() {
    let mut bench = Bench::ready();
    for _ in 0..40 {
        assert!(bench.interrupt(&Interrupt::EmergencyStop));
        for (kind, id) in bench.instants() {
            if kind == "startPause" {
                bench.lists("startPause", &id, "FAILED");
            }
        }
        bench.stay(Duration::from_secs(1));
    }
    bench.stay(STOP_LAPSES);
    assert!(!bench.link.stopped());
    bench.instants();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    bench.instant_of("startPause");
    assert!(bench.link.stopped());
}

/// The robot braking for the fleet's stop does not stand yet: a person is not told that it
/// does, and is called to it when it goes on for long.
#[test]
fn a_robot_that_only_begins_to_stop_is_not_said_to_stand() {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let stop = bench.instant_of("startPause");
    bench.lists("startPause", &stop, "RUNNING");
    bench.state["driving"] = json!(true);
    bench.say();
    let robot = bench.report();
    assert!(!codes(&robot).contains(STOPPED_BY_PAUSE));
    assert!(!codes(&robot).contains(STOP_NOT_TAKEN));
    assert!(bench.link.stopped(), "it is given no work meanwhile");
    bench.stay(STOP_WITHIN);
    assert!(codes(&bench.report()).contains(STOP_NOT_TAKEN));
    bench.state["paused"] = json!(true);
    bench.state["driving"] = json!(false);
    bench.say();
    let robot = bench.report();
    assert!(codes(&robot).contains(STOPPED_BY_PAUSE));
    assert!(!codes(&robot).contains(STOP_NOT_TAKEN));
}

/// So with a pause of traffic's that the robot never comes to stand in.
#[test]
fn a_robot_that_only_begins_to_stand_for_traffic_is_said_not_to() {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    bench.lists("startPause", &hold, "RUNNING");
    bench.state["driving"] = json!(true);
    bench.stay(CANCEL_WITHIN + Duration::from_secs(1));
    assert!(codes(&bench.report()).contains(PAUSE_NOT_TAKEN));
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(!codes(&bench.report()).contains(PAUSE_NOT_TAKEN));
}

/// However often the robot refused the stop, it is asked for at the same pace: what kept it
/// from it may be over at any time.
#[test]
fn a_refused_stop_is_asked_for_at_the_same_pace() {
    let mut bench = Bench::ready();
    let mut asked = 0;
    for _ in 0..40 {
        assert!(bench.interrupt(&Interrupt::EmergencyStop));
        for (kind, id) in bench.instants() {
            if kind == "startPause" {
                asked += 1;
                bench.lists("startPause", &id, "FAILED");
            }
        }
        bench.stay(Duration::from_secs(1));
    }
    assert!(asked >= 12, "{asked} in 40 s");
}

/// A robot a person took over is not told to leave traffic's pause: they may stand by it.
/// It is once its key is back on automatic, without the wait its refusals had earned.
#[test]
fn the_end_of_a_pause_waits_for_automatic() {
    let (mut bench, _) = held();
    bench.state["operatingMode"] = json!("MANUAL");
    bench.say();
    bench.interrupt(&Interrupt::Resume);
    bench.stay(CANCEL_WITHIN + Duration::from_secs(1));
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    assert!(!codes(&bench.report()).contains(PAUSE_NOT_ENDED));
    bench.state["operatingMode"] = json!("AUTOMATIC");
    bench.say();
    bench.instant_of("stopPause");
}

/// Nor is it told again what it did not list before the person took it over, whether it was
/// on its way then or a pause had taken its place. That goes out, the same, once the key is
/// back.
#[test]
fn an_end_of_a_pause_on_its_way_is_not_told_again_to_a_robot_a_person_has() {
    for replaced in [false, true] {
        let (mut bench, _) = held();
        assert!(bench.interrupt(&Interrupt::Resume));
        let go = bench.instant_of("stopPause");
        bench.state["operatingMode"] = json!("MANUAL");
        bench.say();
        if replaced {
            assert!(bench.interrupt(&Interrupt::Pause));
            assert!(bench.interrupt(&Interrupt::Resume));
            bench.instants();
        }
        bench.stay(CANCEL_WITHIN + Duration::from_secs(1));
        assert_eq!(pauses(&bench.instants()), [""; 0], "replaced: {replaced}");
        assert!(!codes(&bench.report()).contains(PAUSE_NOT_ENDED));
        bench.state["operatingMode"] = json!("AUTOMATIC");
        bench.say();
        bench.pass(AGAIN_AFTER);
        assert_eq!(bench.instant_of("stopPause"), go, "replaced: {replaced}");
        bench.stay(CANCEL_WITHIN + Duration::from_secs(1));
        assert!(codes(&bench.report()).contains(PAUSE_NOT_ENDED));
    }
}

/// A robot that refused to leave a pause is asked at once when its mode changes: the wait
/// that its refusals had earned was for the mode it was in.
#[test]
fn the_refusals_of_one_mode_do_not_count_in_another() {
    let (mut bench, _) = held();
    assert!(bench.interrupt(&Interrupt::Resume));
    let mut refused = bench.instant_of("stopPause");
    for _ in 0..4 {
        bench.lists("stopPause", &refused, "FAILED");
        bench.say();
        let asked = |bench: &mut Bench| {
            bench.stay(Duration::from_secs(1));
            let mut sent = bench.instants().into_iter();
            sent.find(|(kind, _)| kind == "stopPause")
        };
        let again = (0..60).find_map(|_| asked(&mut bench));
        refused = again.expect("it is asked again").1;
    }
    bench.lists("stopPause", &refused, "FAILED");
    bench.say();
    bench.stay(AGAIN_AFTER * 2);
    assert_eq!(pauses(&bench.instants()), [""; 0], "it refused often");
    bench.state["operatingMode"] = json!("SEMIAUTOMATIC");
    bench.stay(AGAIN_AFTER);
    bench.instant_of("stopPause");
}

/// Traffic may hold a robot for long, and each request for its state is one more line of
/// its list. The list is cleared, and the pause is still known for traffic's.
#[test]
fn the_list_of_a_robot_traffic_holds_is_cleared() {
    let (mut bench, _) = held();
    for i in 0..CLEAR_AFTER {
        bench.lists("stateRequest", &format!("x.ask.{i}"), "FINISHED");
    }
    bench.say();
    bench.pass(ASK_FACTS_AFTER);
    bench.instant_of("clearInstantActions");
    bench.state["instantActionStates"] = json!([]);
    bench.say();
    assert!(!codes(&bench.report()).contains(PAUSED_AT_ROBOT));
    assert!(bench.interrupt(&Interrupt::Resume));
    bench.say();
    bench.instant_of("stopPause");
}

/// A robot says how long its list may grow: it is cleared before it is full, or the robot
/// may take no more, the stop included.
#[test]
fn a_list_the_robot_keeps_short_is_cleared_sooner() {
    let mut bench = Bench::ready();
    bench.factsheet_with(&[], |sheet| {
        sheet["protocolLimits"]["maximumArrayLengths"] = json!({"state.instantActionStates": 8});
    });
    for i in 0..4 {
        bench.lists("stateRequest", &format!("x.ask.{i}"), "FINISHED");
    }
    bench.say();
    bench.pass(ASK_FACTS_AFTER);
    bench.instant_of("clearInstantActions");
}

/// A move of the fleet's own is sent again under its id when no answer came, by whatever
/// way is clear by then. A robot already driving the first is not taken to drive the
/// second: the fleet would keep the wrong nodes free.
#[test]
fn an_order_sent_again_by_another_way_is_not_taken_for_the_first() {
    let mut bench = Bench::ready();
    let first = task(&["A", "B", "C"], 2);
    let _ = bench.dispatch(&first);
    let taken = bench.orders().remove(0);
    bench.pass(ANSWER_WITHIN);
    bench.pass(ANSWER_WITHIN);
    let again = task(&["A", "D", "C"], 2);
    let receipt = bench.dispatch(&again);
    assert_eq!(bench.orders()[0].order_id, taken.order_id);
    bench.hold(&taken, 0);
    assert_eq!(reason(receipt), ROUTE_DIFFERS);
    let robot = bench.report();
    assert_eq!(robot.executing_task, Some(first.task_id));
    let said = robot.held_route.and_then(|held| held.route);
    assert!(said.is_none(), "{said:?}");
}

/// Past where the two ways part, only the end they share is left of the nodes. The edge the
/// robot is on still tells them apart.
#[test]
fn another_way_is_told_by_its_edge_past_where_the_two_part() {
    let mut bench = Bench::ready();
    let _ = bench.dispatch(&task(&["A", "B", "C"], 2));
    let taken = bench.orders().remove(0);
    bench.pass(ANSWER_WITHIN);
    bench.pass(ANSWER_WITHIN);
    let receipt = bench.dispatch(&task(&["A", "D", "C"], 2));
    assert_eq!(bench.orders()[0].order_id, taken.order_id);
    bench.hold(&taken, 2);
    assert_eq!(reason(receipt), ROUTE_DIFFERS);
    let said = bench.report().held_route.and_then(|held| held.route);
    assert!(said.is_none(), "{said:?}");
}

/// The robot would drive into the dock before the equipment let it: such work is refused,
/// and it is not said to have the signals, whatever the roster gives it.
#[test]
fn work_at_a_port_with_a_signal_protocol_is_refused() {
    let mut bench = Bench::ready();
    let mut drive = task(&["A", "B", "C"], 2);
    let mut step = contact("C");
    let body = serde_json::from_value(json!({})).unwrap();
    let medium = "IR".to_owned();
    let pinned = probe_world::protocol::PinnedProtocol::new("p-1".into(), 1, medium, false, body);
    step.protocol = Some(pinned);
    drive.equipment = Some(step);
    let mut receipt = bench.dispatch(&drive);
    assert_ne!(accepted(&mut receipt), Some(true));
    assert!(bench.orders().is_empty());
}

/// A fleet that comes back to a robot still at a cancel takes the order up, though the robot
/// drove none of it: its last node is one of a longer order before.
#[test]
fn an_order_called_off_before_its_first_node_is_taken_up() {
    let mut before = Bench::ready();
    let work = task(&["A", "B", "C"], 1);
    let _ = before.dispatch(&work);
    let order = before.orders().remove(0);
    before.hold(&order, 0);
    before.clear_order();

    let mut bench = Bench::new();
    bench.state = before.state.clone();
    bench.state["lastNodeId"] = json!("D");
    bench.state["lastNodeSequenceId"] = json!(8);
    let cancel = format!("{}.cancel", order.order_id);
    bench.lists("cancelOrder", &cancel, "RUNNING");
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|_| {});
    assert_eq!(bench.report().executing_task, Some(work.task_id));
    let task_id = work.task_id;
    assert!(bench.interrupt(&Interrupt::CancelTask { task_id }));
    bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
    bench.say();
    assert!(bench.report().completed_tasks.is_empty());
    assert_eq!(bench.failure(), CANCELLED);
}

/// A robot that never named a node has not reached the end of an order of one node.
#[test]
fn an_order_of_one_node_called_off_is_not_done() {
    let mut before = Bench::ready();
    let work = task(&["A"], 0);
    let _ = before.dispatch(&work);
    let order = before.orders().remove(0);
    before.hold(&order, 0);
    before.clear_order();

    let mut bench = Bench::new();
    bench.state = before.state.clone();
    bench.state["lastNodeId"] = json!("");
    bench.state["lastNodeSequenceId"] = json!(0);
    let cancel = format!("{}.cancel", order.order_id);
    bench.lists("cancelOrder", &cancel, "RUNNING");
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|_| {});
    bench.say();
    assert!(bench.report().completed_tasks.is_empty());
}

/// The robot refused the cancel of the run before and went on, and its work failed. That is
/// told as it is, not as the fleet's cancel: where the payload is, a person says.
#[test]
fn work_that_failed_after_a_refused_cancel_is_told_as_failed() {
    let mut before = Bench::ready();
    let mut work = task(&["A", "B", "C"], 2);
    work.task_type = "pick".into();
    work.equipment = Some(contact("C"));
    let _ = before.dispatch(&work);
    let order = before.orders().remove(0);
    before.hold(&order, 0);

    let mut bench = Bench::new();
    bench.state = before.state.clone();
    let cancel = format!("{}.cancel", order.order_id);
    bench.lists("cancelOrder", &cancel, "FAILED");
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|_| {});
    bench.state["actionStates"][0]["actionStatus"] = json!("FAILED");
    bench.state["nodeStates"] = json!([]);
    bench.state["edgeStates"] = json!([]);
    bench.say();
    assert_ne!(bench.failure(), CANCELLED);
}

/// The end of one pause of traffic's is lost, and another pause stands by the time it is
/// told again: the robot lists that one as the last. It is ended by an end of its own.
#[test]
fn an_end_told_after_a_later_pause_ends_none_a_person_sets() {
    // The later pause was heard of.
    let (mut bench, _) = held();
    assert!(bench.interrupt(&Interrupt::Resume));
    let lost = bench.instant_of("stopPause");
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    bench.lists("startPause", &hold, "FINISHED");
    bench.say();
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    assert_ne!(go, lost);
    bench.lists("stopPause", &go, "FINISHED");
    bench.say();
    bench.pass(AGAIN_AFTER);
    assert_eq!(pauses(&bench.instants()), [""; 0], "a person set it since");

    // It was not.
    let (mut bench, _) = held();
    assert!(bench.interrupt(&Interrupt::Resume));
    bench.instants();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    bench.lists("startPause", &hold, "FINISHED");
    bench.lists("stopPause", &go, "FINISHED");
    bench.say();
    bench.pass(AGAIN_AFTER);
    assert_eq!(pauses(&bench.instants()), [""; 0], "a person set it since");
    assert!(codes(&bench.report()).contains(PAUSED_AT_ROBOT));
}

/// The link drops while the robot stands in a stop, and a person ends it meanwhile. The
/// stop is over with the robot's first word, and is not asked for behind its back.
#[test]
fn a_stop_ended_while_the_robot_was_away_is_over() {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let stop = bench.instant_of("startPause");
    bench.lists("startPause", &stop, "FINISHED");
    bench.state["paused"] = json!(true);
    bench.say();
    bench.connection("CONNECTION_BROKEN");
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    bench.connect();
    bench.state["paused"] = json!(false);
    bench.say();
    assert!(!codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    bench.pass(AGAIN_AFTER);
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    // The fleet still wants it stopped.
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    assert_ne!(bench.instant_of("startPause"), stop);
}

/// Traffic wants the robot to stand again while the link is down. The end of its pause
/// that was on its way is not told once more.
#[test]
fn an_end_of_a_pause_is_not_told_once_traffic_holds_again() {
    let (mut bench, _) = held();
    assert!(bench.interrupt(&Interrupt::Resume));
    bench.connection("CONNECTION_BROKEN");
    assert!(bench.interrupt(&Interrupt::Pause));
    bench.instants();
    bench.pass(AGAIN_AFTER);
    bench.connect();
    bench.say();
    bench.pass(AGAIN_AFTER);
    let sent = bench.instants();
    assert!(!pauses(&sent).contains(&"stopPause"), "{sent:?}");
}

/// A robot that speaks seldom is asked for the stop no more while it is silent. That is no
/// word that the stop is over; the first seconds after it speaks are.
#[test]
fn a_stop_of_a_robot_that_speaks_seldom_does_not_lapse_in_its_silence() {
    let mut bench = Bench::ready();
    for _ in 0..10 {
        assert!(bench.interrupt(&Interrupt::EmergencyStop));
        bench.pass(Duration::from_secs(1));
    }
    let stop = bench.instant_of("startPause");
    for _ in 0..20 {
        bench.pass(Duration::from_secs(1));
    }
    assert!(bench.instants().iter().any(|(_, id)| *id == stop));
    assert!(bench.link.stopped());
    bench.stay(STOP_LAPSES);
    bench.stay(Duration::from_secs(1));
    bench.instants();
    bench.pass(AGAIN_AFTER);
    assert_eq!(pauses(&bench.instants()), [""; 0], "wanted no more");
}

/// A robot that refuses the stop for hours lists each refusal and each request for its
/// state.
#[test]
fn the_list_of_a_robot_that_refuses_the_stop_is_cleared_in_the_end() {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let stop = bench.instant_of("startPause");
    bench.lists("startPause", &stop, "FAILED");
    for i in 0..CLEAR_ANYWAY {
        let sent = bench.instants();
        assert!(sent.iter().all(|(kind, _)| kind != "clearInstantActions"));
        bench.lists("stateRequest", &format!("x.ask.{i}"), "FINISHED");
    }
    bench.say();
    bench.pass(Duration::from_millis(200));
    bench.instant_of("clearInstantActions");
    bench.state["instantActionStates"] = json!([]);
    bench.say();
    assert!(codes(&bench.report()).contains(STOP_NOT_TAKEN));
}

/// A stop the fleet took back may be on its way while the robot leaves one of a run
/// before. It gets no work until that is known.
#[test]
fn a_stop_taken_back_outlives_one_of_a_run_before() {
    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet(&[]);
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    bench.init(|_| {});
    bench.lists("startPause", "old.stop.3", "FINISHED");
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    bench.state["paused"] = json!(false);
    bench.say();
    assert_eq!(
        reason(bench.dispatch(&task(&["A", "B"], 1))),
        EMERGENCY_STOP
    );
}

/// The robot at a charger is done with `order` and says whether it charges, and how full
/// it is.
fn at_charger(bench: &mut Bench, order: &Order, charging: bool, percent: f64) {
    bench.state["powerSupply"] = json!({"stateOfCharge": percent, "charging": charging});
    let end = order.nodes.last().unwrap();
    bench.state["lastNodeId"] = json!(end.node_id);
    bench.state["lastNodeSequenceId"] = json!(end.sequence_id);
    bench.state["orderId"] = json!(order.order_id);
    bench.state["orderUpdateId"] = json!(order.order_update_id);
    bench.state["nodeStates"] = json!([]);
    bench.state["edgeStates"] = json!([]);
    bench.state["actionStates"] =
        json!([{"actionId": end.actions[0].action_id, "actionStatus": "FINISHED"}]);
    bench.say();
}

/// A charge at a charger the fleet commands, on `node`.
fn charge_at(node: &str) -> TaskSpec {
    let mut task = TaskSpec::new(Uuid::from_u128(7), "charge")
        .with_target(probe_world::TaskBinding::node(node));
    task.layout = Some(layout_ref());
    task
}

/// The robot charges for the fleet's task, which it was sent as an order.
fn charging() -> (Bench, TaskSpec, Order) {
    let mut bench = Bench::ready();
    bench.state["lastNodeId"] = json!("A");
    bench.say();
    let task = charge_at("A");
    let mut receipt = bench.dispatch(&task);
    let order = bench.orders().remove(0);
    let ends: Vec<_> = order.nodes.iter().map(|n| n.node_id.as_str()).collect();
    assert_eq!(ends, ["A"], "where it stands");
    let actions = &order.nodes[0].actions;
    assert_eq!(actions[0].action_type, "startCharging");
    assert!(actions[0].action_parameters.is_empty());
    at_charger(&mut bench, &order, true, 40.0);
    assert_eq!(accepted(&mut receipt), Some(true));
    (bench, task, order)
}

/// The robot is done with the order once it charges. The fleet's task goes on until the
/// fleet ends the charge, and only then.
#[test]
fn a_charge_lasts_until_the_fleet_ends_it() {
    let (mut bench, task, order) = charging();
    let robot = bench.report();
    assert_eq!(robot.executing_task, Some(task.task_id));
    assert!(robot.completed_tasks.is_empty());
    assert!(bench.events().is_empty());
    let next = bench.dispatch(&self::task(&["A", "B"], 1));
    assert_ne!(reason(next), "", "it charges");

    assert!(bench.interrupt(&Interrupt::CancelTask {
        task_id: task.task_id,
    }));
    let sent = bench.instants();
    let kinds: Vec<_> = sent.iter().map(|(kind, _)| kind.as_str()).collect();
    assert_eq!(kinds, ["stopCharging"]);
    bench.say();
    assert!(bench.events().is_empty(), "it charges still");
    bench.lists("stopCharging", &sent[0].1, "FINISHED");
    at_charger(&mut bench, &order, false, 80.0);
    assert_eq!(bench.failure(), CANCELLED);
    let robot = bench.report();
    assert_eq!(robot.executing_task, None);
    assert!(robot.completed_tasks.is_empty());
    let mut next = bench.dispatch(&self::task(&["A", "B"], 1));
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    assert_eq!(accepted(&mut next), Some(true));
}

/// A robot that refuses to end its charge is asked by another action.
#[test]
fn a_refused_end_of_a_charge_is_asked_for_again() {
    let (mut bench, task, _) = charging();
    assert!(bench.interrupt(&Interrupt::CancelTask {
        task_id: task.task_id,
    }));
    let stop = bench.instant_of("stopCharging");
    bench.lists("stopCharging", &stop, "FAILED");
    bench.stay(CANCEL_WITHIN + AGAIN_AFTER);
    assert!(codes(&bench.report()).contains(CANCEL_UNANSWERED));
    assert_ne!(bench.instant_of("stopCharging"), stop);
}

/// Called off by the run before on its way to the charger, a robot with a full battery has
/// not charged: its charge failed because it never got there.
#[test]
fn a_charge_called_off_on_the_way_is_not_done_for_a_full_battery() {
    let mut before = Bench::ready();
    let mut work = charge_at("C");
    work.route = task(&["A", "B", "C"], 2).route;
    work.released_until = Some(2);
    let _ = before.dispatch(&work);
    let order = before.orders().remove(0);
    let action = &order.nodes.last().unwrap().actions[0].action_id;
    before.hold(&order, 2);

    let mut bench = Bench::new();
    bench.state = before.state.clone();
    bench.state["nodeStates"] = json!([]);
    bench.state["edgeStates"] = json!([]);
    bench.state["actionStates"] = json!([{"actionId": action, "actionStatus": "FAILED"}]);
    bench.state["powerSupply"] = json!({"stateOfCharge": 100.0, "charging": false});
    bench.lists(
        "cancelOrder",
        &format!("{}.cancel", order.order_id),
        "RUNNING",
    );
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    assert!(bench.report().completed_tasks.is_empty());
    assert!(bench.events().is_empty(), "it is still at the cancel");
    bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
    bench.say();
    assert_eq!(bench.failure(), CANCELLED);
}

/// The charger or the robot may end the charge: with the battery full that is its end,
/// and otherwise the fleet hears that it failed.
#[test]
fn a_charge_the_robot_ends_is_told() {
    let (mut bench, task, order) = charging();
    at_charger(&mut bench, &order, false, 99.0);
    assert!(bench.events().is_empty());
    assert_eq!(bench.report().completed_tasks, [task.task_id]);

    let (mut bench, _, order) = charging();
    at_charger(&mut bench, &order, false, 50.0);
    assert_eq!(bench.failure(), CHARGE_ENDED);

    // Full as it was asked, it had nothing to begin. Full a moment later, it may be
    // through with it before the fleet hears that it charges.
    for began in ["FAILED", "FINISHED"] {
        let mut bench = Bench::ready();
        let task = charge_at("A");
        let _ = bench.dispatch(&task);
        let order = bench.orders().remove(0);
        bench.hold(&order, 0);
        at_charger(&mut bench, &order, false, 90.0);
        assert!(bench.report().completed_tasks.is_empty(), "not full");
        bench.state["powerSupply"]["stateOfCharge"] = json!(100.0);
        bench.state["actionStates"][0]["actionStatus"] = json!(began);
        bench.say();
        assert!(bench.events().is_empty());
        assert_eq!(bench.report().completed_tasks, [task.task_id], "{began}");
    }
}

/// The robot charges at the charger it stands at, whichever node it passed last: one
/// stopped as it arrived names the node before, and one moved by hand names none. Sent to
/// that node it would drive off with no way kept clear for it.
#[test]
fn a_robot_is_not_driven_off_its_charger_to_charge() {
    for last in ["A", ""] {
        let mut bench = Bench::ready();
        bench.state["lastNodeId"] = json!(last);
        bench.state["mobileRobotPosition"]["x"] = json!(9.9);
        bench.say();
        let _ = bench.dispatch(&charge_at("B"));
        let order = bench.orders().remove(0);
        assert_eq!(order.nodes.last().unwrap().node_id, "B", "after {last:?}");
    }
    let mut bench = Bench::ready();
    bench.state["mobileRobotPosition"]["x"] = json!(9.0);
    bench.say();
    let nowhere = {
        let mut task = charge_at("B");
        task.target = None;
        task
    };
    for task in [charge_at("B"), charge_at("A"), nowhere] {
        assert_ne!(reason(bench.dispatch(&task)), "");
        assert!(bench.orders().is_empty(), "{:?}", task.target);
    }
}

/// A robot ignores an action it has refused already. A fleet that restarts asks for the end
/// of an order by a number that is new to the robot, not from the first again.
#[test]
fn a_restarted_fleet_asks_for_the_end_by_a_new_number() {
    let (before, task, order) = charging();
    let mut bench = Bench::new();
    bench.state = before.state.clone();
    let first = format!("{}.uncharge", order.order_id);
    bench.lists("stopCharging", &first, "FAILED");
    bench.lists("stopCharging", &format!("{first}.1"), "FAILED");
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|init| init.fleet_epoch = "run-2".into());
    assert!(bench.interrupt(&Interrupt::CancelTask {
        task_id: task.task_id,
    }));
    assert_eq!(bench.instant_of("stopCharging"), format!("{first}.2"));
}

/// A robot that will not report more often than every half minute is within the standard,
/// and out of contact for the fleet most of the time. It is given no work, from its first
/// report on: sent out by a fleet that had just restarted, two such robots stood in the way
/// of others for ten minutes. Its alarm says why, where one for lost contact would send
/// people to its network.
#[test]
fn a_robot_that_reports_rarely_is_given_no_work() {
    for (seconds, works) in [(1.0, true), (30.0, false)] {
        let mut bench = Bench::new();
        bench.connect();
        bench.factsheet_with(&[], |sheet| {
            sheet["protocolLimits"] = json!({
                "timing": {"minimumOrderInterval": 0.0, "minimumStateInterval": seconds},
            });
        });
        bench.say();
        let robot = bench.report();
        let alarm = robot.alarms.iter().find(|a| a.code == REPORTS_RARELY);
        assert_eq!(alarm.is_none(), works, "every {seconds} s");
        if let Some(alarm) = alarm {
            assert_eq!(alarm.params["seconds"], "30");
            assert_eq!(alarm.blocks_work, Some(true));
        }
        bench.init(|_| {});
        let answer = bench.dispatch(&task(&["A", "B"], 1));
        assert_eq!(bench.orders().len(), usize::from(works));
        if !works {
            assert_eq!(reason(answer), REPORTS_RARELY);
        }
    }
}

/// Where the fleet takes a robot for lost sooner than after ten seconds, one that leaves as
/// long between two reports is lost and back again and again. It is given no work there and
/// its alarm names the limit, from its next report and without connecting again. A longer
/// threshold takes no robot that reports more rarely than every ten seconds.
#[test]
fn how_rarely_a_robot_may_report_goes_by_when_the_fleet_takes_it_for_lost() {
    let limit = |offline_after: u64, seconds: f64| {
        let mut bench = Bench::new();
        bench.connect();
        bench.factsheet_with(&[], |sheet| {
            sheet["protocolLimits"] = json!({
                "timing": {"minimumOrderInterval": 0.0, "minimumStateInterval": seconds},
            });
        });
        bench.say();
        bench.init(|_| {});
        bench.out.clear();
        let threshold = Duration::from_secs(offline_after);
        bench.link.set_offline_after(threshold);
        bench.say();
        let robot = bench.report();
        let alarm = robot.alarms.iter().find(|a| a.code == REPORTS_RARELY);
        let limit = alarm.map(|alarm| alarm.params["limit"].clone());
        let answer = bench.dispatch(&task(&["A", "B"], 1));
        assert_eq!(bench.orders().is_empty(), limit.is_some());
        if limit.is_some() {
            assert_eq!(reason(answer), REPORTS_RARELY);
        }
        limit
    };
    assert_eq!(limit(10, 5.0), None);
    assert_eq!(limit(3, 5.0).as_deref(), Some("3"));
    assert_eq!(limit(3, 2.0), None);
    assert_eq!(limit(5, 5.0).as_deref(), Some("5"), "as long is too long");
    assert_eq!(limit(60, 30.0).as_deref(), Some("10"));
    assert_eq!(limit(60, 9.0), None);
}

/// The fleet called an order off and stopped before it heard that the robot had let it go.
/// The next run is told: it holds the work until it is, and fails the order when nobody
/// says anything of it.
#[test]
fn an_order_given_up_unheard_is_told_to_the_next_fleet() {
    let mut before = Bench::ready();
    let work = task(&["A", "B", "C"], 1);
    let _ = before.dispatch(&work);
    let order = before.orders().remove(0);
    before.hold(&order, 0);
    before.clear_order();
    let gone = before.state.clone();
    let cancel = format!("{}.cancel", order.order_id);

    let hear = |change: &dyn Fn(&mut Bench)| {
        let mut bench = Bench::new();
        bench.state = gone.clone();
        change(&mut bench);
        bench.connect();
        bench.factsheet(&[]);
        bench.say();
        bench.say();
        bench
    };
    let told = |bench: &mut Bench| match &bench.events()[..] {
        [] => None,
        [
            RobotTaskEvent::TaskFailed {
                task_id,
                error,
                attempt,
                ..
            },
        ] => {
            assert_eq!((*task_id, *attempt), (work.task_id, work.attempt));
            Some(error.clone())
        }
        other => panic!("told more than once: {other:?}"),
    };
    let mut bench = hear(&|bench| bench.lists("cancelOrder", &cancel, "FINISHED"));
    assert_eq!(told(&mut bench).as_deref(), Some(CANCELLED));
    let mut bench = hear(&|bench| bench.lists("cancelOrder", &format!("{cancel}.2"), "FINISHED"));
    assert_eq!(told(&mut bench).as_deref(), Some(CANCELLED));
    // Refused, and the order is gone all the same: the fleet wanted it back either way.
    let mut bench = hear(&|bench| bench.lists("cancelOrder", &cancel, "FAILED"));
    assert_eq!(told(&mut bench).as_deref(), Some(CANCELLED));
    // Unless it went on after that, and its work failed: where the payload is, a person says.
    let mut bench = hear(&|bench| {
        bench.lists("cancelOrder", &cancel, "FAILED");
        let id = format!("{}.0", order.order_id);
        bench.state["actionStates"] = json!([{"actionId": id, "actionStatus": "FAILED"}]);
    });
    assert_eq!(told(&mut bench).as_deref(), Some(PATH_DROPPED));
    // Unless it names no last node besides: it was moved by hand, and let the order go for
    // that person.
    let mut bench = hear(&|bench| {
        bench.lists("cancelOrder", &cancel, "FAILED");
        let id = format!("{}.0", order.order_id);
        bench.state["actionStates"] = json!([{"actionId": id, "actionStatus": "FAILED"}]);
        bench.state["lastNodeId"] = json!("");
    });
    assert_eq!(told(&mut bench).as_deref(), Some(TAKEN_OVER));
    // Not through with it yet, it is not judged before it is. The next run asks for the
    // cancel once more, and forgets why it was sent when it is refused.
    let mut bench = hear(&|bench| bench.lists("cancelOrder", &cancel, "RUNNING"));
    assert_eq!(told(&mut bench), None);
    assert_eq!(bench.report().executing_task, Some(work.task_id));
    let task_id = work.task_id;
    assert!(bench.interrupt(&Interrupt::CancelTask { task_id }));
    bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
    bench.say();
    assert_eq!(told(&mut bench).as_deref(), Some(CANCELLED));
    // Its last node is one of the order before, of the number this one's end has.
    let mut bench = hear(&|bench| {
        bench.lists("cancelOrder", &cancel, "RUNNING");
        bench.state["lastNodeId"] = json!("D");
        bench.state["lastNodeSequenceId"] = json!(4);
    });
    assert_eq!(told(&mut bench), None);
    assert!(bench.report().completed_tasks.is_empty(), "it never went");
    // Nobody told it to: a person took it over, and may have given it back since.
    for mode in ["MANUAL", "AUTOMATIC"] {
        let mut bench = hear(&|bench| bench.state["operatingMode"] = json!(mode));
        assert_eq!(told(&mut bench).as_deref(), Some(TAKEN_OVER), "{mode}");
    }
    // Still on its way to a stop, it has not given anything up yet.
    let mut bench = hear(&|bench| bench.state["driving"] = json!(true));
    assert_eq!(told(&mut bench), None);
    // Driven to its end it is done, and with its work begun nobody can tell from here.
    let end = |bench: &mut Bench| {
        bench.state["lastNodeId"] = json!("C");
        bench.state["lastNodeSequenceId"] = json!(4);
    };
    let mut bench = hear(&end);
    assert_eq!(told(&mut bench), None);
    assert_eq!(bench.report().completed_tasks, [work.task_id]);
    let mut bench = hear(&|bench| {
        end(bench);
        let id = format!("{}.0", order.order_id);
        bench.state["actionStates"] = json!([{"actionId": id, "actionStatus": "FAILED"}]);
    });
    assert_eq!(told(&mut bench), None);
    assert!(bench.report().completed_tasks.is_empty());
    // So it is for one a person drove away from there since, which names no last node.
    let mut bench = hear(&|bench| {
        end(bench);
        bench.state["lastNodeId"] = json!("");
        let id = format!("{}.0", order.order_id);
        bench.state["actionStates"] = json!([{"actionId": id, "actionStatus": "FAILED"}]);
    });
    assert_eq!(told(&mut bench), None);
}

/// A robot that a person takes over clears its order. Short of the node its work is at, it
/// has begun none of it, though it says that what it had yet to do failed: nothing is wrong
/// with the robot or the work. At that node nobody can tell. On automatic all along, as in a
/// start, no person is the reason.
#[test]
fn an_order_cleared_for_a_person_has_not_failed() {
    type Change = fn(&mut Bench);
    let mode = |bench: &mut Bench, mode: &str| bench.state["operatingMode"] = json!(mode);
    let cases: [(&str, Change, bool); 8] = [
        ("MANUAL", |_| {}, true),
        ("SERVICE", |_| {}, true),
        ("TEACH_IN", |_| {}, true),
        // It says MANUAL in between, and is on automatic by the time it is seen to have
        // cleared the order.
        (
            "AUTOMATIC",
            |bench| {
                bench.state["operatingMode"] = json!("MANUAL");
                bench.say();
            },
            true,
        ),
        // It was driven off its last node.
        (
            "AUTOMATIC",
            |bench| bench.state["lastNodeId"] = json!(""),
            true,
        ),
        // It was not heard for longer than turning a key takes.
        (
            "AUTOMATIC",
            |bench| bench.pass(Duration::from_secs(20)),
            true,
        ),
        ("AUTOMATIC", |_| {}, false),
        ("STARTUP", |_| {}, false),
    ];
    for kind in ["navigate", "pick"] {
        for (by_then, change, taken_over) in cases {
            for at in [2, 4] {
                let mut bench = Bench::ready();
                let mut work = task(&["A", "B", "C"], 2);
                work.task_type = kind.into();
                let _ = bench.dispatch(&work);
                let order = bench.orders().remove(0);
                bench.hold(&order, at);
                if kind == "navigate" && at == 4 {
                    // It is at the end, and has done all of it.
                    continue;
                }
                bench.say();
                bench.events();
                change(&mut bench);
                mode(&mut bench, by_then);
                bench.state["nodeStates"] = json!([]);
                bench.state["edgeStates"] = json!([]);
                for action in bench.state["actionStates"].as_array_mut().unwrap() {
                    action["actionStatus"] = json!("FAILED");
                }
                bench.say();
                let told = bench.failure();
                let case = format!("{kind} at {at}, {by_then}");
                assert_eq!(told == TAKEN_OVER, taken_over && at == 2, "{case}: {told}");
            }
        }
    }
}

/// The robot took an order, went out of reach before it said so, and is first heard with it
/// once it has cleared it. After long, a person may have had it meanwhile, as with an order it
/// was heard on.
#[test]
fn an_order_taken_and_cleared_out_of_reach_has_not_failed() {
    for (secs, taken_over) in [(15, true), (25, true), (5, false)] {
        let mut bench = Bench::ready();
        let _ = bench.dispatch(&task(&["A", "B", "C"], 2));
        let order = bench.orders().remove(0);
        bench.pass(Duration::from_secs(secs));
        bench.state["orderId"] = json!(order.order_id);
        bench.state["lastNodeId"] = json!("A");
        bench.state["lastNodeSequenceId"] = json!(0);
        bench.clear_order();
        let why = if taken_over { TAKEN_OVER } else { PATH_DROPPED };
        assert_eq!(bench.failure(), why, "unheard for {secs} s");
    }
}

/// What the robot says went wrong with its order as a person turns its key: until it stands
/// it says neither that it is on manual nor that the order is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wrong {
    /// What it had yet to do failed.
    Action,
    /// It refuses the update that came just then.
    Update,
}

/// The robot of a pick at `C`, past the node numbered `at`, says that `wrong`, and the fleet
/// is told nothing yet.
fn goes_wrong(wrong: Wrong, at: u32) -> (Bench, TaskSpec, Order) {
    let mut bench = Bench::ready();
    let mut work = task(&["A", "B", "C"], if wrong == Wrong::Update { 1 } else { 2 });
    work.task_type = "pick".into();
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    bench.hold(&order, at);
    match wrong {
        Wrong::Action => {
            let id = format!("{}.0", order.order_id);
            bench.state["actionStates"] = json!([{"actionId": id, "actionStatus": "FAILED"}]);
        }
        Wrong::Update => {
            assert!(bench.interrupt(&Interrupt::Release {
                task_id: work.task_id,
                attempt: work.attempt,
                revision: 1,
                released_until: 2,
                released_beyond_mm: 0,
                route_hash: route_hash(work.layout.as_ref(), false, false, &work.route),
            }));
            let update = bench.orders().remove(0);
            bench.state["errors"] = json!([{
                "errorType": "MOBILE_ROBOT_NOT_AVAILABLE", "errorLevel": "WARNING",
                "errorDescription": "in Manual",
                "errorReferences": [
                    {"referenceKey": "orderId", "referenceValue": update.order_id},
                    {"referenceKey": "orderUpdateId",
                     "referenceValue": update.order_update_id.to_string()},
                ],
            }]);
        }
    }
    bench.state["driving"] = json!(true);
    bench.say();
    bench.stay(Duration::from_secs(1));
    assert!(bench.events().is_empty(), "{wrong:?}: it still drives");
    let cancel = bench.instant_of("cancelOrder");
    bench.lists("cancelOrder", &cancel, "FAILED");
    bench.say();
    (bench, work, order)
}

/// It stands on `mode`, and nothing is left of its order.
fn lets_go(bench: &mut Bench, mode: &str) {
    bench.state["operatingMode"] = json!(mode);
    bench.state["driving"] = json!(false);
    bench.state["nodeStates"] = json!([]);
    bench.state["edgeStates"] = json!([]);
    for action in bench.state["actionStates"].as_array_mut().unwrap() {
        action["actionStatus"] = json!("FAILED");
    }
    bench.say();
}

/// Its order goes wrong as a person takes the robot over, before it says so. Nothing is wrong
/// with the work, which it let go for that person. With nobody at it, what it says went wrong
/// did.
#[test]
fn an_order_that_goes_wrong_as_a_person_takes_the_robot_over_has_not_failed() {
    for wrong in [Wrong::Action, Wrong::Update] {
        let (mut bench, ..) = goes_wrong(wrong, 2);
        lets_go(&mut bench, "MANUAL");
        assert_eq!(bench.failure(), TAKEN_OVER, "{wrong:?}");

        // The person drives it at once, and has turned the key back by the time it stands.
        let (mut bench, ..) = goes_wrong(wrong, 2);
        bench.state["nodeStates"] = json!([]);
        bench.state["edgeStates"] = json!([]);
        bench.state["operatingMode"] = json!("MANUAL");
        bench.stay(Duration::from_secs(3));
        assert!(bench.events().is_empty(), "{wrong:?}: it still drives");
        bench.state["operatingMode"] = json!("AUTOMATIC");
        bench.stay(Duration::from_secs(3));
        lets_go(&mut bench, "AUTOMATIC");
        assert_eq!(bench.failure(), TAKEN_OVER, "{wrong:?}");

        let (mut bench, ..) = goes_wrong(wrong, 2);
        lets_go(&mut bench, "AUTOMATIC");
        assert_ne!(bench.failure(), TAKEN_OVER, "{wrong:?}: nobody had it");

        // A break of the link is no word of a person.
        let (mut bench, ..) = goes_wrong(wrong, 2);
        bench.pass(Duration::from_secs(20));
        lets_go(&mut bench, "AUTOMATIC");
        assert_ne!(bench.failure(), TAKEN_OVER, "{wrong:?}: nobody was heard");
    }
}

/// So it is only short of the node its work is at.
#[test]
fn work_that_fails_at_its_node_has_failed_whoever_takes_the_robot_over_then() {
    let (mut bench, ..) = goes_wrong(Wrong::Action, 2);
    bench.state["lastNodeId"] = json!("C");
    bench.state["lastNodeSequenceId"] = json!(4);
    lets_go(&mut bench, "MANUAL");
    assert_eq!(bench.failure(), "the robot gives no reason");
}

/// The fleet calls the order off, or stops the robot, before or after it goes wrong. The
/// fleet hears its own word, and does not send out again what it wanted back.
#[test]
fn the_fleets_own_word_stands_over_a_person_who_took_the_robot_over() {
    type Ask = fn(&TaskSpec) -> Interrupt;
    let asks: [(Ask, &str); 2] = [
        (
            |work| Interrupt::CancelTask {
                task_id: work.task_id,
            },
            CANCELLED,
        ),
        (|_| Interrupt::EmergencyStop, EMERGENCY_STOP),
    ];
    for (ask, told) in asks {
        for wrong in [Wrong::Action, Wrong::Update] {
            let (mut bench, work, _) = goes_wrong(wrong, 2);
            assert!(bench.interrupt(&ask(&work)));
            bench.stay(Duration::from_secs(1));
            lets_go(&mut bench, "MANUAL");
            assert_eq!(bench.failure(), told, "{wrong:?}, asked for after");
        }
        let mut bench = Bench::ready();
        let mut work = task(&["A", "B", "C"], 2);
        work.task_type = "pick".into();
        let _ = bench.dispatch(&work);
        let order = bench.orders().remove(0);
        bench.hold(&order, 2);
        assert!(bench.interrupt(&ask(&work)));
        bench.state["driving"] = json!(true);
        bench.state["actionStates"][0]["actionStatus"] = json!("FAILED");
        bench.say();
        lets_go(&mut bench, "MANUAL");
        assert_eq!(bench.failure(), told, "asked for before");
    }
}

/// The fleet restarts while a person drives a robot that let its order go. It says nothing of
/// that before the robot stands, and takes a cancel of the order until then: refused, the
/// fleet would forget why it wanted the work back.
#[test]
fn an_order_not_yet_told_as_let_go_can_still_be_called_off() {
    let mut before = Bench::ready();
    let mut work = task(&["A", "B", "C"], 2);
    work.task_type = "pick".into();
    let _ = before.dispatch(&work);
    let order = before.orders().remove(0);
    before.hold(&order, 2);
    before.state["nodeStates"] = json!([]);
    before.state["edgeStates"] = json!([]);
    before.state["actionStates"][0]["actionStatus"] = json!("FAILED");
    before.state["operatingMode"] = json!("MANUAL");
    before.state["driving"] = json!(true);
    let cancel = |task_id| Interrupt::CancelTask { task_id };
    let restarted = |change: &dyn Fn(&mut Bench)| {
        let mut bench = Bench::new();
        bench.state = before.state.clone();
        change(&mut bench);
        bench.connect();
        bench.factsheet(&[]);
        bench.say();
        bench
    };
    for called_off in [false, true] {
        let mut bench = restarted(&|_| {});
        assert!(
            !bench.interrupt(&cancel(Uuid::from_u128(8))),
            "another task"
        );
        if called_off {
            assert!(bench.interrupt(&cancel(work.task_id)));
        }
        bench.stay(Duration::from_secs(3));
        assert!(bench.events().is_empty(), "it is still driven");
        bench.state["driving"] = json!(false);
        bench.stay(Duration::from_secs(3));
        let told = if called_off { CANCELLED } else { TAKEN_OVER };
        assert_eq!(bench.failure(), told, "told once");
        assert!(!bench.interrupt(&cancel(work.task_id)), "it is over");
    }
    // Of work that may have been begun nothing is said, now or later: a cancel is refused, or
    // the fleet would wait for the end of it for good.
    let mut bench = restarted(&|bench| {
        bench.state["lastNodeId"] = json!("C");
        bench.state["lastNodeSequenceId"] = json!(4);
    });
    assert!(!bench.interrupt(&cancel(work.task_id)));
}

/// A robot finishes its work at a port, and a person drives it away before the fleet hears:
/// it names no last node any more. Its work is done all the same, whether the same fleet
/// hears it or the next.
#[test]
fn work_done_before_a_person_drove_the_robot_away_is_done() {
    for heard_by_the_next in [false, true] {
        let mut bench = Bench::ready();
        let mut work = task(&["A", "B", "C"], 2);
        work.task_type = "drop".into();
        let _ = bench.dispatch(&work);
        let order = bench.orders().remove(0);
        bench.hold(&order, 2);
        bench.state["nodeStates"] = json!([]);
        bench.state["edgeStates"] = json!([]);
        bench.state["actionStates"][0]["actionStatus"] = json!("FINISHED");
        bench.state["lastNodeId"] = json!("");
        bench.state["lastNodeSequenceId"] = json!(4);
        bench.state["operatingMode"] = json!("MANUAL");
        if heard_by_the_next {
            let state = bench.state.clone();
            bench = Bench::new();
            bench.connect();
            bench.factsheet(&[]);
            bench.state = state;
        }
        bench.say();
        assert_eq!(bench.report().completed_tasks, [work.task_id]);
        assert!(bench.events().is_empty());
    }
}

/// Work goes out with no way once the robot has driven there. People may have
/// moved it since, and it must not come back by itself across the site.
#[test]
fn work_where_the_robot_does_not_stand_is_refused() {
    for kind in ["pick", "drop", "charge"] {
        for (x, goes) in [(9.8, true), (9.0, false)] {
            let mut bench = Bench::ready();
            bench.state["mobileRobotPosition"]["x"] = json!(x);
            bench.say();
            let mut work = TaskSpec::new(Uuid::from_u128(7), kind);
            work.layout = Some(layout_ref());
            work.equipment = Some(contact("B"));
            let receipt = bench.dispatch(&work);
            assert_eq!(bench.orders().len(), usize::from(goes), "{kind} at {x}");
            if !goes {
                assert!(reason(receipt).contains("`B`"), "it says where");
            }
        }
    }
}

/// A robot that says it is through with ending its charge and goes on with it is asked
/// again, by an action that is new to it.
#[test]
fn a_charge_that_goes_on_after_its_end_is_ended_again() {
    let (mut bench, task, _) = charging();
    assert!(bench.interrupt(&Interrupt::CancelTask {
        task_id: task.task_id,
    }));
    let stop = bench.instant_of("stopCharging");
    bench.lists("stopCharging", &stop, "FINISHED");
    bench.stay(CANCEL_WITHIN + AGAIN_AFTER);
    assert!(codes(&bench.report()).contains(CANCEL_UNANSWERED));
    assert_ne!(bench.instant_of("stopCharging"), stop);
}

/// The battery filled up while no fleet ran: the charge is over, and the charger free.
#[test]
fn a_charge_that_filled_the_battery_meanwhile_is_done() {
    let (before, task, _) = charging();
    let mut bench = Bench::new();
    bench.state = before.state.clone();
    bench.state["powerSupply"] = json!({"stateOfCharge": 100.0, "charging": false});
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    assert_eq!(bench.report().completed_tasks, [task.task_id]);
}

/// A robot that leaves out how full its battery is breaks the standard there, and is
/// heard in all the rest.
#[test]
fn a_robot_that_leaves_its_charge_out_is_heard() {
    let mut bench = Bench::ready();
    bench.state["powerSupply"] = json!({"charging": false});
    bench.say();
    let robot = bench.report();
    assert_eq!(robot.battery, None);
    assert!(robot.localized);
}

/// The order was called off before the robot charged: that is a cancel like any other.
#[test]
fn a_charge_called_off_before_it_began_is_a_cancel() {
    let mut bench = Bench::ready();
    bench.state["lastNodeId"] = json!("A");
    bench.say();
    let task = charge_at("A");
    let _ = bench.dispatch(&task);
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    let cancel = Interrupt::CancelTask {
        task_id: task.task_id,
    };
    assert!(bench.interrupt(&cancel));
    bench.instant_of("cancelOrder");
    // It crossed the beginning of the charge.
    at_charger(&mut bench, &order, true, 40.0);
    bench.pass(AGAIN_AFTER);
    bench.instant_of("stopCharging");
    at_charger(&mut bench, &order, false, 41.0);
    assert_eq!(bench.failure(), CANCELLED);
}

/// A fleet that restarts finds the robot charging with nothing left of its order. The
/// task is under way, and can be ended.
#[test]
fn a_restarted_fleet_goes_on_with_a_charge() {
    let (before, task, order) = charging();
    let mut bench = Bench::new();
    bench.state = before.state.clone();
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|init| init.fleet_epoch = "run-2".into());
    let robot = bench.report();
    assert_eq!(robot.executing_task, Some(task.task_id));
    assert!(robot.completed_tasks.is_empty());
    assert!(bench.interrupt(&Interrupt::CancelTask {
        task_id: task.task_id,
    }));
    bench.instant_of("stopCharging");
    at_charger(&mut bench, &order, false, 60.0);
    assert_eq!(bench.failure(), CANCELLED);
}

/// A charge ended while no fleet ran, short of a full battery, with nobody asking for that:
/// a person took the robot off its charger, or the robot or the charger stopped. The next
/// fleet hears so once, or it would take the robot to charge on.
#[test]
fn a_charge_that_ended_unheard_is_told_to_the_next_fleet() {
    let (before, task, order) = charging();
    let hear = |change: &dyn Fn(&mut Bench)| {
        let mut bench = Bench::new();
        bench.state = before.state.clone();
        bench.state["powerSupply"]["charging"] = json!(false);
        change(&mut bench);
        bench.connect();
        bench.factsheet(&[]);
        bench.say();
        bench.say();
        bench
    };
    let robot = hear(&|_| {}).report();
    assert_eq!(robot.executing_task, None);
    assert!(robot.completed_tasks.is_empty());
    assert_eq!(hear(&|_| {}).failure(), CHARGE_ENDED);
    for mode in ["MANUAL", "INTERVENED", "AUTOMATIC"] {
        let mut bench = hear(&|bench| {
            bench.state["operatingMode"] = json!(mode);
            bench.state["lastNodeId"] = json!("");
        });
        assert_eq!(bench.failure(), CHARGE_ENDED, "{mode}");
    }
    // Driven by hand, it is told once it stands.
    let mut bench = hear(&|bench| bench.state["driving"] = json!(true));
    assert!(bench.events().is_empty());
    bench.state["driving"] = json!(false);
    bench.say();
    assert_eq!(bench.failure(), CHARGE_ENDED);
    // The run before asked for the end.
    let uncharge = format!("{}.uncharge", order.order_id);
    let mut bench = hear(&|bench| bench.lists("stopCharging", &uncharge, "RUNNING"));
    assert!(bench.events().is_empty(), "it is still at that");
    bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
    bench.say();
    assert_eq!(bench.failure(), CANCELLED);
    // It never began.
    let mut bench = hear(&|bench| {
        bench.state["actionStates"][0]["actionStatus"] = json!("FAILED");
        bench.state["actionStates"][0]["actionResult"] = json!("no contact");
    });
    assert_eq!(bench.failure(), "no contact");
    // It says only now that it charges: the fleet can still end that.
    let mut bench = hear(&|_| {});
    assert_eq!(bench.failure(), CHARGE_ENDED);
    bench.state["powerSupply"]["charging"] = json!(true);
    bench.say();
    let task_id = task.task_id;
    assert_eq!(bench.report().executing_task, Some(task_id));
    assert!(bench.interrupt(&Interrupt::CancelTask { task_id }));
    bench.instant_of("stopCharging");
}

/// A factsheet has no field for a load sensor: that is not said to be missing. That it
/// cannot charge is, and so is what it signals with equipment over: the fleet has no way
/// yet to keep it out of a dock until the equipment lets it in.
#[test]
fn a_robot_is_announced_with_what_its_factsheet_cannot_say() {
    use probe_fleet_interface::types::capability::{
        CHARGE_CONTACTOR, LOAD_HANDLING, PAYLOAD_PRESENCE_DETECTION,
    };
    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet(&[]);
    let announced = bench.take(|out| match out {
        Out::Announce(announce) => Some((**announce).clone()),
        _ => None,
    });
    let announced = announced.last().unwrap();
    assert_eq!(announced.capabilities, [LOAD_HANDLING, CHARGE_CONTACTOR]);
    assert_eq!(announced.unsaid, [PAYLOAD_PRESENCE_DETECTION]);
}

/// The robot begins to leave traffic's pause and then refuses: that is still traffic's
/// pause. It is asked again in a while, and a robot that goes on standing is said to.
#[test]
fn an_end_of_a_pause_refused_after_it_began_is_asked_for_again() {
    let (mut bench, _) = held();
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    bench.lists("stopPause", &go, "RUNNING");
    bench.say();
    bench.pass(AGAIN_AFTER);
    assert_eq!(pauses(&bench.instants()), [""; 0], "it is at it");
    let last = bench.state["instantActionStates"].as_array().unwrap().len() - 1;
    bench.state["instantActionStates"][last]["actionStatus"] = json!("FAILED");
    bench.say();
    bench.pass(AGAIN_AFTER);
    let again = bench.instant_of("stopPause");
    assert_ne!(again, go);
    bench.lists("stopPause", &again, "FAILED");
    bench.say();
    assert!(!codes(&bench.report()).contains(PAUSE_NOT_ENDED));
    bench.stay(CANCEL_WITHIN);
    assert!(codes(&bench.report()).contains(PAUSE_NOT_ENDED));
    bench.state["paused"] = json!(false);
    bench.say();
    assert!(!codes(&bench.report()).contains(PAUSE_NOT_ENDED));
}

/// A robot that refuses to give its order up is asked by another action: it takes the same
/// one for a message sent twice.
#[test]
fn a_refused_cancel_is_asked_for_as_another_action() {
    let mut bench = Bench::ready();
    let work = task(&["A", "B", "C"], 1);
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    assert!(bench.interrupt(&Interrupt::CancelTask {
        task_id: work.task_id,
    }));
    let cancel = bench.instant_of("cancelOrder");
    bench.lists("cancelOrder", &cancel, "FAILED");
    bench.say();
    assert!(bench.events().is_empty(), "it goes on with the order");
    bench.pass(AGAIN_AFTER);
    assert!(
        bench
            .instants()
            .iter()
            .all(|(kind, _)| kind != "cancelOrder")
    );
    bench.pass(CANCEL_WITHIN);
    assert_ne!(bench.instant_of("cancelOrder"), cancel);
    bench.clear_order();
    assert_eq!(bench.failure(), CANCELLED);
}

/// The standard lets a robot stay quiet for 30 s. It is asked for its state before
/// the fleet takes it for lost, and told to clear the list the asking fills.
#[test]
fn a_quiet_robot_is_asked_for_its_state() {
    let mut bench = Bench::ready();
    bench.pass(Duration::from_secs(1));
    assert!(bench.instants().is_empty());
    let mut ids = BTreeSet::new();
    for _ in 0..CLEAR_AFTER {
        bench.pass(ASK_STATE_AFTER);
        let id = bench.instant_of("stateRequest");
        bench.lists("stateRequest", &id, "FINISHED");
        ids.insert(id);
        bench.say();
    }
    assert_eq!(ids.len(), CLEAR_AFTER, "each is a request of its own");
    bench.pass(Duration::from_millis(200));
    bench.instant_of("clearInstantActions");
}

#[test]
fn a_robot_gone_from_the_broker_is_asked_nothing() {
    let mut bench = Bench::ready();
    bench.connection("CONNECTION_BROKEN");
    bench.pass(ASK_STATE_AFTER);
    assert!(bench.out.is_empty(), "{:?}", bench.out);
    let answer = bench.dispatch(&task(&["A", "B"], 1));
    assert!(matches!(answer.wait(), Err(AdapterError::NotConnected(_))));
}

/// What keeps work from the robot is said, by the layout it reports and an alarm.
#[test]
fn a_robot_without_the_fleets_map_says_so_and_takes_no_work() {
    let mut bench = Bench::ready();
    bench.state["maps"] = json!([
        {"mapId": "floor-1", "mapVersion": "1", "mapStatus": "DISABLED"}
    ]);
    bench.say();
    let robot = bench.report();
    assert_eq!(robot.handover.layout_active.as_ref().unwrap().layout, None);
    assert!(codes(&robot).contains(MAP_NOT_ENABLED));
    let answer = bench.dispatch(&task(&["A", "B"], 1));
    assert_eq!(reason(answer), MAP_NOT_ENABLED);
}

#[test]
fn a_robot_that_sends_no_factsheet_is_asked_and_named() {
    let mut bench = Bench::new();
    bench.connect();
    bench.say();
    assert!(bench.out.is_empty(), "the factsheet may be on its way");
    bench.pass(ASK_FACTS_AFTER);
    bench.instant_of("factsheetRequest");
    bench.say();
    let robot = bench.report();
    assert!(codes(&robot).contains(NO_FACTSHEET));
    assert!(robot.alarms[0].refuses_work());
}

#[test]
fn a_robot_with_another_serial_is_shown_and_given_no_work() {
    let mut bench = Bench::ready();
    bench.state["serialNumber"] = json!("VR-999");
    bench.say();
    let robot = bench.report();
    let alarm = robot
        .alarms
        .iter()
        .find(|a| a.code == SERIAL_MISMATCH)
        .unwrap();
    assert!(alarm.refuses_work());
    assert_eq!(alarm.params["says"], "VR-999");
}

/// A new layout is switched on once the robot holds no order planned on the old one.
#[test]
fn a_new_layout_waits_for_the_order_under_way() {
    let mut bench = Bench::ready();
    let _ = bench.dispatch(&task(&["A", "B"], 1));
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    let sync = SyncRobot {
        robot_id: Uuid::from_u128(1),
        hash: "x".into(),
        scope: SyncScope::Layout {
            current: Some(notice("h2")),
            next: None,
        },
        fleet_epoch: "run-1".into(),
        generation: 2,
    };
    bench.out.extend(bench.link.sync(&sync, bench.now));
    let active = |robot: RobotStateUpdated| robot.handover.layout_active.unwrap().layout;
    assert_eq!(active(bench.report()).unwrap().hash, HASH);
    bench.hold(&order, 2);
    assert_eq!(active(bench.report()).unwrap().hash, "h2");
}

/// A restarted fleet finds the robot on its order. It follows it from the robot's
/// report, releases more of it, and counts the route as the fleet does.
#[test]
fn a_restarted_fleet_goes_on_with_the_order_the_robot_carries() {
    for from in [0.0, -2.0] {
        let mut before = Bench::ready();
        before.state["mobileRobotPosition"]["x"] = json!(from);
        before.say();
        let work = task(&["A", "B", "C", "D"], 1);
        let _ = before.dispatch(&work);
        let order = before.orders().remove(0);
        let at_a = if from == 0.0 { 0 } else { 2 };
        before.hold(&order, at_a);

        let mut bench = Bench::new();
        bench.state = before.state.clone();
        bench.connect();
        bench.factsheet(&["order.edges.trajectory"]);
        bench.say();
        let robot = bench.report();
        assert_eq!(robot.executing_task, Some(work.task_id));
        assert_eq!(robot.route_next, Some(1));
        assert_eq!(robot.release.unwrap().until, 1);
        assert_eq!(robot.held_route, None, "what lies behind is not known");
        bench.init(|_| {});
        bench.interrupt(&release(&work, 4, 3));
        let update = bench.orders().remove(0);
        assert_eq!(update.order_id, order.order_id);
        assert_eq!(update.order_update_id, 1);
        let ids: Vec<&str> = update.nodes.iter().map(|n| n.node_id.as_str()).collect();
        assert_eq!(ids, ["B", "C", "D"]);
        assert_eq!(update.nodes[0].sequence_id, at_a + 2);
        assert!(update.edges[1].trajectory.is_some());
        bench.hold(&update, at_a + 6);
        assert_eq!(bench.report().completed_tasks, [work.task_id]);
    }
}

/// The robot drove what it held while no fleet ran, and keeps the order's id with
/// nothing left of it. A fleet that starts then hears that the task is done, and
/// hears it only of an order that was: one called off leaves nothing either.
#[test]
fn an_order_finished_while_no_fleet_ran_is_reported_done() {
    for (route, at, status, done) in [
        (&["A", "B"][..], 2, "FINISHED", true),
        (&["A", "B"][..], 0, "FINISHED", false),
        (&["A", "B"][..], 2, "FAILED", false),
        (&["A"][..], 0, "FINISHED", true),
    ] {
        let mut before = Bench::ready();
        let mut work = task(route, 1);
        work.equipment = Some(contact(route[route.len() - 1]));
        work.task_type = "pick".into();
        let _ = before.dispatch(&work);
        let order = before.orders().remove(0);
        before.hold(&order, at);

        let mut bench = Bench::new();
        bench.state = before.state.clone();
        bench.state["nodeStates"] = json!([]);
        bench.state["edgeStates"] = json!([]);
        bench.state["actionStates"][0]["actionStatus"] = json!(status);
        bench.connect();
        bench.factsheet(&[]);
        bench.say();
        bench.say();
        let robot = bench.report();
        let told: &[Uuid] = if done { &[work.task_id] } else { &[] };
        assert_eq!(robot.completed_tasks, told, "{route:?} {at} {status}");
        assert_eq!(robot.executing_task, None);
    }
}

/// A robot sends the reports it kept while it was cut off first, so a restarted fleet
/// may take the order up from an old one. It goes on from the update the robot holds
/// now, not from the one it read first.
#[test]
fn an_order_taken_up_from_an_old_report_follows_the_robots_newer_one() {
    let mut before = Bench::ready();
    let work = task(&["A", "B", "C", "D"], 1);
    let _ = before.dispatch(&work);
    let first = before.orders().remove(0);
    before.hold(&first, 0);
    let old = before.state.clone();
    before.interrupt(&release(&work, 2, 2));
    let second = before.orders().remove(0);
    let mut whole = first.clone();
    whole.order_update_id = second.order_update_id;
    for node in &mut whole.nodes {
        node.released = node.sequence_id <= 4;
    }
    for edge in &mut whole.edges {
        edge.released = edge.sequence_id < 4;
    }
    before.hold(&whole, 0);

    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet(&["order.edges.trajectory"]);
    bench.state = old;
    bench.say();
    bench.init(|_| {});
    bench.state = before.state.clone();
    bench.say();
    assert_eq!(bench.report().release.unwrap().until, 2);
    bench.interrupt(&release(&work, 3, 3));
    let update = bench.orders().remove(0);
    assert_eq!(update.order_update_id, 2);
    let ids: Vec<&str> = update.nodes.iter().map(|n| n.node_id.as_str()).collect();
    assert_eq!(ids, ["C", "D"]);
}

/// Taken up from an old report, the order is at its end by the next: the robot does
/// its last action there, and nothing is left to release.
#[test]
fn an_order_taken_up_at_its_end_is_not_called_off() {
    let mut before = Bench::ready();
    let mut work = task(&["A", "B", "C"], 1);
    work.task_type = "pick".into();
    work.equipment = Some(contact("C"));
    let _ = before.dispatch(&work);
    let order = before.orders().remove(0);
    before.hold(&order, 0);

    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet(&[]);
    bench.state = before.state.clone();
    bench.say();
    bench.init(|_| {});
    bench.state["orderUpdateId"] = json!(1);
    bench.state["lastNodeId"] = json!("C");
    bench.state["lastNodeSequenceId"] = json!(4);
    bench.state["nodeStates"] = json!([]);
    bench.state["edgeStates"] = json!([]);
    bench.state["actionStates"][0]["actionStatus"] = json!("RUNNING");
    bench.say();
    bench.interrupt(&release(&work, 2, 2));
    let sent = bench.instants();
    assert!(
        sent.iter().all(|(kind, _)| kind != "cancelOrder"),
        "{sent:?}"
    );
    assert_eq!(bench.report().release.unwrap().until, 2);
    bench.state["actionStates"][0]["actionStatus"] = json!("FINISHED");
    bench.say();
    assert_eq!(bench.report().completed_tasks, [work.task_id]);
}

/// Told to give its order up, a robot may drive to the next node first and report
/// only the way there. A fleet that takes the order up then does not take that node
/// for its end.
#[test]
fn an_order_cut_short_is_not_done_where_it_stops() {
    let mut before = Bench::ready();
    let work = task(&["A", "B", "C"], 2);
    let _ = before.dispatch(&work);
    let mut order = before.orders().remove(0);
    order.nodes.truncate(2);
    order.edges.truncate(1);
    before.hold(&order, 0);

    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet(&[]);
    bench.state = before.state.clone();
    bench.say();
    bench.init(|_| {});
    bench.hold(&order, 2);
    assert!(bench.report().completed_tasks.is_empty());
    assert_eq!(bench.failure(), PATH_DROPPED);
}

/// A robot slowing down for a cancel of the run before is taken up with its order. It
/// lets go of it for that cancel, though this run asked for none yet: also when it
/// reports only the way to where it stops, and this run cannot tell it the rest.
#[test]
fn an_order_cancelled_by_the_run_before_is_told_as_cancelled() {
    for cut in [false, true] {
        let mut before = Bench::ready();
        let work = task(&["A", "B", "C"], 2);
        let _ = before.dispatch(&work);
        let mut order = before.orders().remove(0);
        let cancel = format!("{}.cancel", order.order_id);
        before.lists("cancelOrder", &cancel, "RUNNING");
        if cut {
            order.nodes.truncate(2);
            order.edges.truncate(1);
        }
        before.hold(&order, 0);

        let mut bench = Bench::new();
        bench.connect();
        bench.factsheet(&[]);
        bench.state = before.state.clone();
        bench.say();
        bench.init(|_| {});
        bench.clear_order();
        assert!(bench.events().is_empty(), "it is still at the cancel");
        bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
        bench.say();
        assert_eq!(bench.failure(), CANCELLED, "cut short: {cut}");
    }
}

/// A robot found at a cancel of the run before that does not come to its end takes no work,
/// and is said to, though nobody tells this run why the order was called off. One that
/// refused it goes on with the order, and nothing is wrong.
#[test]
fn a_cancel_of_the_run_before_that_does_not_end_is_told_of() {
    for cleared in [false, true] {
        let mut before = Bench::ready();
        let _ = before.dispatch(&task(&["A", "B", "C"], 2));
        let order = before.orders().remove(0);
        let cancel = format!("{}.cancel", order.order_id);
        before.lists("cancelOrder", &cancel, "RUNNING");
        before.hold(&order, 0);

        let mut bench = Bench::new();
        bench.connect();
        bench.factsheet(&[]);
        bench.state = before.state.clone();
        bench.say();
        bench.init(|_| {});
        if cleared {
            bench.clear_order();
        }
        bench.stay(CANCEL_WITHIN / 2);
        assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED));
        let mut other = task(&["A", "D"], 1);
        other.task_id = Uuid::from_u128(8);
        assert_eq!(reason(bench.dispatch(&other)), BUSY);
        bench.stay(CANCEL_WITHIN);
        let told = bench.report();
        assert!(codes(&told).contains(CANCEL_UNANSWERED), "{cleared}");
        if cleared {
            bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
            bench.say();
            assert_eq!(bench.failure(), CANCELLED);
        } else {
            bench.state["instantActionStates"][0]["actionStatus"] = json!("FAILED");
            bench.stay(CANCEL_WITHIN * 2);
        }
        assert!(!codes(&bench.report()).contains(CANCEL_UNANSWERED));
    }
}

/// An order that ended otherwise is not told as done too, though the robot stands
/// on a node numbered as its last; nor by the next fleet run, once the list that
/// tells of the cancel is cleared.
#[test]
fn an_order_given_up_is_not_reported_done() {
    let mut bench = Bench::ready();
    let work = task(&["A", "B"], 1);
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    bench.state["lastNodeId"] = json!("Z");
    bench.state["lastNodeSequenceId"] = json!(2);
    bench.interrupt(&Interrupt::CancelTask {
        task_id: work.task_id,
    });
    let id = bench.instant_of("cancelOrder");
    bench.lists("cancelOrder", &id, "FINISHED");
    bench.clear_order();
    assert_eq!(bench.failure(), CANCELLED);
    assert!(bench.report().completed_tasks.is_empty());

    let mut next = Bench::new();
    next.state = bench.state.clone();
    next.state["instantActionStates"] = json!([]);
    next.connect();
    next.factsheet(&[]);
    next.say();
    assert!(
        next.report().completed_tasks.is_empty(),
        "nor by the next run"
    );
}

/// The parameters of an action still ahead are not in the robot's report, so an
/// order with one cannot be released further: it is called off, to go out again.
#[test]
fn an_order_that_cannot_be_told_more_is_called_off() {
    let mut before = Bench::ready();
    let mut work = task(&["A", "B", "C"], 1);
    work.task_type = "pick".into();
    work.equipment = Some(contact("C"));
    let _ = before.dispatch(&work);
    let order = before.orders().remove(0);
    before.hold(&order, 0);

    let mut bench = Bench::new();
    bench.state = before.state.clone();
    bench.connect();
    bench.factsheet(&[]);
    bench.say();
    bench.init(|_| {});
    bench.instants();
    bench.interrupt(&release(&work, 1, 2));
    assert!(bench.orders().is_empty());
    bench.instant_of("cancelOrder");
    bench.clear_order();
    assert_eq!(bench.failure(), ROUTE_UNKNOWN);
}

/// The fleet's word on the order a robot came back with is carried out.
#[test]
fn a_reclaim_verdict_is_carried_out() {
    for (action, asks) in [
        (ReclaimAction::Continue, None),
        (ReclaimAction::Cancel, Some("cancelOrder")),
        (ReclaimAction::Hold, Some("startPause")),
    ] {
        let mut bench = Bench::ready();
        let work = task(&["A", "B"], 1);
        let _ = bench.dispatch(&work);
        let order = bench.orders().remove(0);
        bench.hold(&order, 0);
        bench.connect();
        bench.init(|init| {
            init.reclaim = vec![ReclaimVerdict {
                task_id: work.task_id,
                action,
            }];
        });
        bench.say();
        let sent = bench.instants();
        let first = sent.first().map(|(kind, _)| kind.as_str());
        assert_eq!(first, asks, "{action:?}");
    }
}

/// A robot whose factsheet lists `initializePosition`, ready for work.
fn placeable() -> Bench {
    let mut bench = Bench::ready();
    bench.factsheet_with(&[], |sheet| {
        let actions = &mut sheet["protocolFeatures"]["mobileRobotActions"];
        let action = json!({"actionType": INITIALIZE_POSITION, "actionScopes": ["INSTANT"]});
        actions.as_array_mut().unwrap().push(action);
    });
    bench.out.clear();
    bench
}

fn given(x: f64, y: f64) -> PoseGiven {
    PoseGiven {
        x,
        y,
        theta: 4.0,
        map: "floor-1".into(),
    }
}

impl Bench {
    fn give(&mut self, given: &PoseGiven) -> PoseReceipt {
        let (receipt, out) = self.link.send_pose(given, self.now);
        self.out.extend(out);
        receipt.unwrap()
    }

    /// The one instant action sent, its parameters by name.
    fn place_sent(&mut self) -> (String, BTreeMap<String, Value>) {
        let sent: Vec<InstantActions> = self.take(|out| match out {
            Out::Instant(payload) => Some(serde_json::from_slice(payload).unwrap()),
            _ => None,
        });
        let [message] = &sent[..] else {
            panic!("{sent:?}")
        };
        let action = &message.actions[0];
        assert_eq!(action.action_type, INITIALIZE_POSITION);
        let named = action.action_parameters.iter();
        let named = named.map(|p| (p.key.clone(), p.value.clone())).collect();
        (action.action_id.clone(), named)
    }
}

/// The place goes out as the standard's action, naming the node whose arrival radius it lies
/// in and none elsewhere, or where the map is not the layout's.
#[test]
fn a_place_goes_out_with_the_node_it_lies_at() {
    let mut bench = placeable();
    assert_eq!(bench.link.takes_pose(), Some(true));
    let _receipt = bench.give(&given(10.1, 0.1));
    let (_, sent) = bench.place_sent();
    assert_eq!(sent["x"], json!(10.1));
    assert_eq!(sent["y"], json!(0.1));
    let theta = sent["theta"].as_f64().unwrap();
    assert!((theta - (4.0 - std::f64::consts::TAU)).abs() < 1e-9);
    assert_eq!(sent["mapId"], json!("floor-1"));
    assert_eq!(sent["lastNodeId"], json!("B"));

    let off_the_nodes = given(10.0, 0.25);
    let on_another_map = PoseGiven {
        map: "floor-2".into(),
        ..given(10.0, 0.0)
    };
    for elsewhere in [off_the_nodes, on_another_map] {
        let _receipt = bench.give(&elsewhere);
        let (_, sent) = bench.place_sent();
        assert_eq!(sent["lastNodeId"], json!(""), "{elsewhere:?}");
        assert_eq!(sent["mapId"], json!(elsewhere.map));
    }
}

/// Finished is taken; failed is refused, with the words of the error that names the action
/// and of no other. Until then the robot is at it, which is said once.
#[test]
fn what_becomes_of_the_action_is_the_answer() {
    for failed in [false, true] {
        let mut bench = placeable();
        let receipt = bench.give(&given(10.0, 0.0));
        let (id, _) = bench.place_sent();
        bench.say();
        assert_eq!(receipt.try_next(), None, "not listed yet");
        bench.lists(INITIALIZE_POSITION, &id, "RUNNING");
        bench.stay(Duration::from_secs(20));
        assert_eq!(receipt.try_next(), Some(PoseAnswer::Working));
        assert_eq!(receipt.try_next(), None, "said once");
        let sent = bench.instants();
        let again = sent.iter().any(|(kind, _)| kind == INITIALIZE_POSITION);
        assert!(!again, "it got there: {sent:?}");

        let error = |of: &str, words: &str| {
            json!({"errorType": "LOCALIZATION", "errorLevel": "WARNING",
                   "errorReferences": [{"referenceKey": "actionId", "referenceValue": of}],
                   "errorDescription": words})
        };
        bench.state["errors"] = json!([error("another", "no"), error(&id, "no such place")]);
        bench.state["instantActionStates"] = json!([]);
        let status = if failed { "FAILED" } else { "FINISHED" };
        bench.lists(INITIALIZE_POSITION, &id, status);
        bench.say();
        bench.say();
        let expected = if failed {
            PoseAnswer::Refused(PoseRefused {
                text: Some("no such place".into()),
                ..PoseRefused::default()
            })
        } else {
            PoseAnswer::Taken
        };
        assert_eq!(receipt.try_next(), Some(expected));
        assert_eq!(receipt.try_next(), None, "answered once");
    }
}

/// The channel may lose a message, so a place the robot does not list goes out again under
/// the same id; not for good, and not once another took its place.
#[test]
fn a_place_goes_out_again_until_the_robot_lists_it() {
    let mut bench = placeable();
    let first = bench.give(&given(10.0, 0.0));
    let (id, _) = bench.place_sent();
    bench.pass(AGAIN_AFTER);
    assert_eq!(bench.instant_of(INITIALIZE_POSITION), id);

    let second = bench.give(&given(20.0, 0.0));
    let (new, sent) = bench.place_sent();
    assert_eq!(sent["lastNodeId"], json!("C"));
    bench.pass(AGAIN_AFTER);
    assert_eq!(bench.instant_of(INITIALIZE_POSITION), new);
    bench.lists(INITIALIZE_POSITION, &id, "FINISHED");
    bench.say();
    assert_eq!(first.try_next(), None, "another took its place");
    assert_eq!(second.try_next(), None);

    bench.stay(ANSWER_WITHIN);
    bench.instants();
    bench.stay(ANSWER_WITHIN);
    let sent = bench.instants();
    let again = sent.iter().any(|(kind, _)| kind == INITIALIZE_POSITION);
    assert!(!again, "given up: {sent:?}");
}

/// The robot is told to clear its list only once the answer in it is read.
#[test]
fn the_list_is_not_cleared_while_the_answer_is_to_come() {
    let mut bench = placeable();
    let _receipt = bench.give(&given(10.0, 0.0));
    let (id, _) = bench.place_sent();
    bench.lists(INITIALIZE_POSITION, &id, "RUNNING");
    for n in 0..CLEAR_AFTER {
        bench.lists("stateRequest", &format!("x{n}"), "FINISHED");
    }
    bench.say();
    bench.pass(Duration::from_secs(1));
    let cleared = |bench: &mut Bench| {
        let sent = bench.instants();
        sent.iter().any(|(kind, _)| kind == "clearInstantActions")
    };
    assert!(!cleared(&mut bench));
    bench.state["instantActionStates"][0]["actionStatus"] = json!("FINISHED");
    bench.say();
    bench.pass(Duration::from_secs(1));
    assert!(cleared(&mut bench));
}

/// A robot whose factsheet does not list the action is sent nothing. One off the broker is
/// not either. One whose factsheet has not come is: only it can say.
#[test]
fn a_robot_that_cannot_be_given_a_place_is_sent_none() {
    let mut bench = Bench::ready();
    assert_eq!(bench.link.takes_pose(), Some(false));
    let receipt = bench.give(&given(10.0, 0.0));
    let refused = PoseRefused::because(PoseRefusal::NotSupported);
    assert_eq!(receipt.try_next(), Some(PoseAnswer::Refused(refused)));
    assert_eq!(bench.instants(), []);
    let mut unknown = Bench::new();
    unknown.connect();
    assert_eq!(unknown.link.takes_pose(), None);
    let _receipt = unknown.give(&given(10.0, 0.0));
    unknown.place_sent();
    let mut gone = placeable();
    gone.connection("CONNECTION_BROKEN");
    gone.out.clear();
    let (receipt, out) = gone.link.send_pose(&given(10.0, 0.0), gone.now);
    assert!(matches!(receipt, Err(AdapterError::NotConnected(_))));
    assert!(out.is_empty());
}

/// A robot that stands in the pause of the fleet's emergency stop, and that pause's id.
fn stopped() -> (Bench, String) {
    let mut bench = Bench::ready();
    assert!(bench.interrupt(&Interrupt::EmergencyStop));
    let id = bench.instant_of("startPause");
    bench.lists("startPause", &id, "FINISHED");
    bench.state["paused"] = json!(true);
    bench.say();
    assert!(codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    (bench, id)
}

/// The fleet lets go of its stop: the robot is told nothing and stands on. Resumed, it is
/// told to end the pause until it has, and takes work again.
#[test]
fn a_stop_the_fleet_let_go_of_ends_with_the_resume() {
    let (mut bench, _) = stopped();
    assert!(!bench.interrupt(&Interrupt::Resume), "not let go of yet");
    bench.release();
    bench.stay(Duration::from_secs(20));
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    let receipt = bench.dispatch(&task(&["A", "B"], 1));
    assert_eq!(reason(receipt), EMERGENCY_STOP);

    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    bench.pass(AGAIN_AFTER);
    assert_eq!(bench.instant_of("stopPause"), go, "told again");
    bench.lists("stopPause", &go, "FINISHED");
    bench.state["paused"] = json!(false);
    bench.say();
    assert!(!codes(&bench.report()).contains(STOPPED_BY_PAUSE));
    bench.stay(Duration::from_secs(20));
    assert_eq!(pauses(&bench.instants()), [""; 0]);
    let mut receipt = bench.dispatch(&task(&["A", "B"], 1));
    assert_eq!(accepted(&mut receipt), None, "on its way to the robot");
}

/// A resumed robot with a stop or a fault of its own, or its key off automatic, is told to go
/// on once that is over, and not before.
#[test]
fn a_resumed_robot_is_told_to_go_on_once_nothing_is_in_its_way() {
    let cases = [
        ("/safetyState/activeEmergencyStop", json!("MANUAL")),
        ("/operatingMode", json!("MANUAL")),
        ("/operatingMode", json!("SEMIAUTOMATIC")),
        (
            "/errors",
            json!([{"errorType": "motor", "errorLevel": "FATAL", "errorReferences": []}]),
        ),
    ];
    for (field, value) in cases {
        for never_stopped in [false, true] {
            let mut bench = if never_stopped {
                let mut bench = Bench::ready();
                bench.release();
                let id = bench.instant_of("startPause");
                bench.lists("startPause", &id, "FINISHED");
                bench.state["paused"] = json!(true);
                bench
            } else {
                let (mut bench, _) = stopped();
                bench.release();
                bench
            };
            let clear = bench.state.pointer(field).expect("a field").clone();
            *bench.state.pointer_mut(field).unwrap() = value.clone();
            bench.say();
            bench.instants();
            bench.interrupt(&Interrupt::Resume);
            bench.stay(Duration::from_secs(5));
            assert_eq!(pauses(&bench.instants()), [""; 0], "{field}: {value}");
            assert!(!codes(&bench.report()).contains(PAUSE_NOT_ENDED), "{field}");

            *bench.state.pointer_mut(field).unwrap() = clear;
            bench.say();
            assert_eq!(pauses(&bench.instants()), ["stopPause"], "{field}");
        }
    }
}

/// Unheard for long, a robot may have been let go and paused again by a person: the resume
/// leaves it to them, and says so.
#[test]
fn a_stop_a_person_may_have_taken_over_is_not_ended() {
    let (mut bench, _) = stopped();
    bench.pass(UNHEARD);
    bench.say();
    bench.instants();
    bench.release();
    let raised = bench.report();
    assert!(codes(&raised).contains(PAUSED_AT_ROBOT));
    assert!(!codes(&raised).contains(STOPPED_BY_PAUSE));
    assert!(!bench.interrupt(&Interrupt::Resume));
    bench.stay(Duration::from_secs(5));
    assert_eq!(pauses(&bench.instants()), [""; 0]);
}

/// The end of the pause is on its way as the fleet stops the robot again: the new stop goes
/// out after it, and nothing ends it.
#[test]
fn a_stop_after_the_resume_wins() {
    for got_there in [true, false] {
        let (mut bench, first) = stopped();
        bench.release();
        assert!(bench.interrupt(&Interrupt::Resume));
        let go = bench.instant_of("stopPause");
        assert!(bench.interrupt(&Interrupt::EmergencyStop));
        let again = bench.instant_of("startPause");
        assert_ne!(again, first);
        if got_there {
            bench.lists("stopPause", &go, "FINISHED");
        }
        bench.lists("startPause", &again, "FINISHED");
        bench.say();
        assert!(!bench.interrupt(&Interrupt::Resume));
        bench.stay(Duration::from_secs(20));
        assert_eq!(pauses(&bench.instants()), [""; 0], "{got_there}");
        assert!(codes(&bench.report()).contains(STOPPED_BY_PAUSE));

        bench.release();
        assert!(bench.interrupt(&Interrupt::Resume));
        assert_ne!(bench.instant_of("stopPause"), go);
    }
}

/// Between the release and the resume a robot that never took the stop is held, and one a
/// person has at the time is left to them until its key is back.
#[test]
fn a_robot_not_stopped_is_held_until_the_resume() {
    for by_hand in [false, true] {
        let mut bench = Bench::ready();
        if by_hand {
            bench.state["operatingMode"] = json!("MANUAL");
        }
        bench.say();
        bench.release();
        bench.stay(Duration::from_secs(3));
        if by_hand {
            assert_eq!(pauses(&bench.instants()), [""; 0]);
            bench.state["operatingMode"] = json!("AUTOMATIC");
            bench.say();
        }
        let id = bench.instant_of("startPause");
        bench.lists("startPause", &id, "FINISHED");
        bench.state["paused"] = json!(true);
        bench.say();
        bench.instants();
        assert!(bench.interrupt(&Interrupt::Resume));
        assert_eq!(pauses(&bench.instants()), ["stopPause"], "{by_hand}");
    }
}

/// Told to go on, the robot did, and a person paused it at once: that pause is theirs.
#[test]
fn a_pause_set_as_the_stop_ends_is_a_persons() {
    let (mut bench, _) = stopped();
    bench.release();
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    bench.lists("stopPause", &go, "FINISHED");
    bench.say();
    assert!(codes(&bench.report()).contains(PAUSED_AT_ROBOT));
    bench.interrupt(&Interrupt::Resume);
    bench.stay(Duration::from_secs(5));
    assert_eq!(pauses(&bench.instants()), [""; 0]);
}

/// An order a robot let go of in an emergency stop of its own did not fail on its way. It may
/// say the stop with that or in the state before, and have it released by then.
#[test]
fn an_order_let_go_in_the_robots_own_emergency_stop_ended_for_that() {
    let stop = |bench: &mut Bench, kind: &str| {
        bench.state["safetyState"]["activeEmergencyStop"] = json!(kind);
    };
    for (before, with, why) in [
        ("NONE", "MANUAL", EMERGENCY_STOP),
        ("MANUAL", "MANUAL", EMERGENCY_STOP),
        ("REMOTE", "NONE", EMERGENCY_STOP),
        ("NONE", "NONE", PATH_DROPPED),
    ] {
        let mut bench = Bench::ready();
        let _ = bench.dispatch(&task(&["A", "B", "C"], 2));
        let order = bench.orders().remove(0);
        bench.hold(&order, 0);
        bench.events();
        stop(&mut bench, before);
        bench.say();
        assert!(bench.events().is_empty(), "it still has the order");
        stop(&mut bench, with);
        bench.clear_order();
        assert_eq!(bench.failure(), why, "{before}, then {with}");
    }
}

/// A robot that took the cancel drives on to the next node before it lets the order go, for
/// as long as its link takes. One that stands with the order, or never took the cancel, is
/// for a person.
#[test]
fn a_robot_that_drives_on_to_its_next_node_with_a_cancel_is_not_named() {
    for (took, drives, named) in [
        (true, true, false),
        (true, false, true),
        (false, true, true),
    ] {
        let mut bench = Bench::ready();
        let work = task(&["A", "B", "C"], 1);
        let _ = bench.dispatch(&work);
        let order = bench.orders().remove(0);
        bench.hold(&order, 0);
        assert!(bench.interrupt(&Interrupt::CancelTask {
            task_id: work.task_id,
        }));
        let id = bench.instant_of("cancelOrder");
        if took {
            bench.lists("cancelOrder", &id, "RUNNING");
        }
        bench.state["driving"] = json!(drives);
        bench.pass(CANCEL_WITHIN);
        bench.say();
        let report = bench.report();
        assert_eq!(
            codes(&report).contains(CANCEL_UNANSWERED),
            named,
            "took it: {took}, drives: {drives}"
        );
    }
}

/// A robot whose factsheet asks for `seconds` between two order messages.
fn paced(seconds: f64) -> Bench {
    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet_with(&["order.edges.trajectory"], |sheet| {
        sheet["protocolLimits"] = json!({
            "timing": {"minimumOrderInterval": seconds, "minimumStateInterval": 0.0},
        });
    });
    bench.say();
    bench.init(|_| {});
    bench.out.clear();
    bench
}

/// The robot says how far apart the orders sent to it must be, and updates are among them.
/// One released sooner waits, and what is released meanwhile goes out with it.
#[test]
fn an_update_waits_out_the_robots_least_interval_and_takes_all_released_by_then() {
    let mut bench = paced(3.0);
    let work = task(&["A", "B", "C", "D"], 1);
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    bench.pass(Duration::from_secs(1));
    bench.hold(&order, 0);
    assert!(bench.interrupt(&release(&work, 2, 2)));
    bench.say();
    assert!(bench.orders().is_empty(), "a second after the order");
    bench.pass(Duration::from_secs(1));
    assert!(bench.interrupt(&release(&work, 3, 3)));
    bench.pass(Duration::from_millis(900));
    assert!(bench.orders().is_empty(), "still too soon");
    bench.pass(Duration::from_millis(100));
    let updates = bench.orders();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].order_update_id, 1);
    let released = updates[0].nodes.iter().filter(|n| n.released).count();
    assert_eq!(released, 3, "to the end of the second release");

    // Lost, it goes out again no sooner than that either.
    bench.pass(AGAIN_AFTER);
    assert!(bench.orders().is_empty());
    bench.pass(Duration::from_secs(1));
    assert_eq!(bench.orders().len(), 1);
}

/// The next order keeps the interval from the last message of the one before, and the
/// robot has its time to answer from when it goes out.
#[test]
fn the_next_order_waits_out_the_interval_and_is_waited_for_from_then() {
    let mut bench = paced(8.0);
    let _ = bench.dispatch(&task(&["A", "B"], 1));
    let order = bench.orders().remove(0);
    bench.pass(Duration::from_secs(1));
    bench.hold(&order, 2);
    assert_eq!(bench.report().completed_tasks, [Uuid::from_u128(7)]);

    let mut next = task(&["B", "C"], 1);
    next.task_id = Uuid::from_u128(8);
    let mut receipt = bench.dispatch(&next);
    assert!(bench.orders().is_empty(), "a second after the order before");
    bench.pass(Duration::from_secs(7));
    let order = bench.orders().remove(0);
    bench.pass(Duration::from_secs(9));
    let answer = receipt.try_take_at(bench.now.at);
    assert!(answer.is_none(), "it has had nine seconds, not sixteen");
    bench.hold(&order, 0);
    let answer = receipt.try_take_at(bench.now.at).expect("an answer");
    assert!(answer.unwrap().is_accepted());
}

/// The interval is of orders. What stops a robot is asked for as an instant action, at once
/// and as often as of any robot, however long the interval and however fresh the last order.
#[test]
fn a_stop_a_pause_and_a_cancel_do_not_wait_for_the_order_interval() {
    let asked = |interrupt: &Interrupt| {
        let mut bench = paced(30.0);
        let work = task(&["A", "B", "C"], 1);
        let _ = bench.dispatch(&work);
        let order = bench.orders().remove(0);
        bench.hold(&order, 0);
        // An update waits, which must keep nothing back either.
        assert!(bench.interrupt(&release(&work, 2, 2)));
        assert!(bench.interrupt(interrupt));
        let at_once: BTreeSet<String> = bench.instants().into_iter().map(|(a, _)| a).collect();
        bench.pass(AGAIN_AFTER);
        let again: BTreeSet<String> = bench.instants().into_iter().map(|(a, _)| a).collect();
        for action in &at_once {
            assert!(
                again.contains(action),
                "{interrupt:?}: {action} not told again: {again:?}"
            );
        }
        assert!(
            bench.orders().is_empty(),
            "the update is not what it waited for"
        );
        at_once
    };
    let task_id = Uuid::from_u128(7);
    let names = |actions: &[&str]| actions.iter().map(|a| (*a).to_owned()).collect();
    let stop: BTreeSet<String> = names(&["cancelOrder", "startPause"]);
    assert_eq!(asked(&Interrupt::EmergencyStop), stop);
    let pause: BTreeSet<String> = names(&["startPause"]);
    assert_eq!(asked(&Interrupt::Pause), pause);
    let cancel: BTreeSet<String> = names(&["cancelOrder"]);
    assert_eq!(asked(&Interrupt::CancelTask { task_id }), cancel);
}

/// The answer of a robot that lists the loads `sets`, with a pick and a drop that take the
/// parameters `takes`, to `kind` of work with a pallet, and the parameters it went out with.
fn hands_over(
    kind: &str,
    sets: &[&str],
    takes: &[&str],
    extra: Value,
) -> (Option<String>, BTreeMap<String, Value>) {
    hands_over_as(kind, sets, takes, extra, None)
}

/// [`hands_over`] at a port of `level` in its node's stack, `None` for the node's only one,
/// to a robot that lists no loads.
fn hands_over_at(
    kind: &str,
    level: Option<i32>,
    takes: &[&str],
) -> (Option<String>, BTreeMap<String, Value>) {
    hands_over_as(kind, &[], takes, Value::Null, level)
}

fn hands_over_as(
    kind: &str,
    sets: &[&str],
    takes: &[&str],
    extra: Value,
    level: Option<i32>,
) -> (Option<String>, BTreeMap<String, Value>) {
    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet_with(&[], |sheet| {
        let keys = |keys: &[&str]| -> Vec<Value> {
            let keys = keys.iter();
            keys.map(|k| json!({"key": k, "valueDataType": "STRING"}))
                .collect()
        };
        let sets: Vec<Value> = sets
            .iter()
            .map(|kind| json!({"setName": kind, "loadType": kind}))
            .collect();
        sheet["loadSpecification"] = json!({ "loadSets": sets });
        for action in 0..2 {
            sheet["protocolFeatures"]["mobileRobotActions"][action]["actionParameters"] =
                json!(keys(takes));
        }
    });
    bench.say();
    bench.init(|_| {});
    let mut work = task(&["A", "B"], 1);
    work.task_type = kind.to_owned();
    work.equipment = Some(EquipmentStep {
        level,
        ..contact("B")
    });
    work.payload = Some("pallet".to_owned());
    if !extra.is_null() {
        work = work.with_param(probe_fleet_interface::HOST_EXTRA_KEY, extra);
    }
    let answer = bench.dispatch(&work);
    let orders = bench.orders();
    let Some(order) = orders.first() else {
        return (Some(reason(answer)), BTreeMap::new());
    };
    let action = &order.nodes.last().unwrap().actions[0];
    let given = action.action_parameters.iter();
    let given = given.map(|p| (p.key.clone(), p.value.clone())).collect();
    (None, given)
}

/// A robot that lists the loads it handles is told the type of the one it picks up or puts
/// down, where its action takes that. One that lists none is told as before.
#[test]
fn a_pick_and_a_drop_name_a_load_the_robot_lists() {
    let takes = ["stationName", "loadType"];
    for kind in ["pick", "drop"] {
        let (_, given) = hands_over(kind, &["EPAL", "pallet"], &takes, Value::Null);
        assert_eq!(given["loadType"], "pallet", "{kind}");
        let (_, given) = hands_over(kind, &[], &takes, Value::Null);
        assert_eq!(given.keys().collect::<Vec<_>>(), ["stationName"], "{kind}");
        let (_, given) = hands_over(kind, &["pallet"], &["stationName"], Value::Null);
        assert_eq!(given.keys().collect::<Vec<_>>(), ["stationName"], "{kind}");
    }
    let own = json!({"loadType": "EPAL-2"});
    let (_, given) = hands_over("pick", &["pallet"], &takes, own);
    assert_eq!(given["loadType"], "EPAL-2", "the upstream's word stands");
}

/// A robot is told the station only where its action takes it: the standard has it refuse the
/// whole order for a parameter it does not list. Where the port is one of several at its node
/// the station alone says which, so the work is refused, with why, not sent without it.
#[test]
fn a_robot_that_takes_no_station_is_told_none() {
    for kind in ["pick", "drop"] {
        for (takes, level, told) in [
            (&["stationName"][..], None, Some(true)),
            (&["stationName"][..], Some(1), Some(true)),
            (&[][..], None, Some(false)),
            (&[][..], Some(1), None),
        ] {
            let case = format!("{kind}, takes {takes:?}, level {level:?}");
            let (why, given) = hands_over_at(kind, level, takes);
            if let Some(told) = told {
                assert_eq!(why, None, "{case}");
                assert_eq!(given.contains_key("stationName"), told, "{case}");
            } else {
                let why = why.expect(&case);
                assert!(
                    why.contains("`P-1`") && why.contains("stationName"),
                    "{why}"
                );
            }
        }
    }
}

/// The upstream's own station stands in place of the port, and is told once.
#[test]
fn the_upstreams_own_station_is_told_once() {
    let own = json!({"stationName": "S-9"});
    let mut bench = Bench::new();
    bench.connect();
    bench.factsheet_with(&[], |sheet| {
        sheet["protocolFeatures"]["mobileRobotActions"][0]["actionParameters"] =
            json!([{"key": "stationName", "valueDataType": "STRING"}]);
    });
    bench.say();
    bench.init(|_| {});
    let mut work = task(&["A", "B"], 1).with_param(probe_fleet_interface::HOST_EXTRA_KEY, own);
    work.task_type = "pick".into();
    work.equipment = Some(contact("B"));
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    let given = &order.nodes.last().unwrap().actions[0].action_parameters;
    let given: Vec<_> = given.iter().map(|p| (p.key.as_str(), &p.value)).collect();
    assert_eq!(given, [("stationName", &json!("S-9"))]);
}

/// A pick of a load the robot does not list is refused by name. A drop is not: the payload
/// is aboard and has to come off, whatever the robot lists by now.
#[test]
fn a_pick_of_a_load_the_robot_does_not_list_is_refused_and_a_drop_is_not() {
    let takes = ["stationName", "loadType"];
    let (why, _) = hands_over("pick", &["EPAL"], &takes, Value::Null);
    assert!(why.expect("a refusal").contains("`pallet`"));
    let (why, given) = hands_over("drop", &["EPAL"], &takes, Value::Null);
    assert_eq!(why, None);
    assert!(!given.contains_key("loadType"));
}

/// A factsheet whose list of loads is not of the standard's shape is read for the rest: the
/// robot works on as one that lists none.
#[test]
fn a_list_of_loads_that_cannot_be_read_costs_the_robot_no_work() {
    for loads in [
        Value::Null,
        json!({"loadSets": null}),
        json!({"loadSets": [{"setName": "S"}]}),
        json!([]),
    ] {
        let mut bench = Bench::new();
        bench.connect();
        bench.factsheet_with(&[], |sheet| {
            sheet["loadSpecification"] = loads.clone();
            sheet["protocolFeatures"]["mobileRobotActions"][0]["actionParameters"] = Value::Null;
        });
        bench.say();
        bench.init(|_| {});
        let mut pick = task(&["A", "B"], 1);
        pick.task_type = "pick".into();
        pick.payload = Some("pallet".into());
        let _ = bench.dispatch(&pick);
        assert_eq!(bench.orders().len(), 1, "{loads}");
    }
}

/// A robot the fleet let go of its stop and resumed is told to go on whatever is in its
/// protective field: whether it may drive then is the robot's to judge. While something is
/// there, that it stands is no failure to leave the pause.
#[test]
fn something_in_its_field_does_not_keep_the_resume_from_a_robot() {
    for by_stop in [true, false] {
        let (mut bench, _) = if by_stop { stopped() } else { held() };
        if by_stop {
            bench.release();
        }
        bench.state["safetyState"]["fieldViolation"] = json!(true);
        bench.say();
        bench.instants();
        assert!(bench.interrupt(&Interrupt::Resume));
        let go = bench.instant_of("stopPause");
        bench.stay(CANCEL_WITHIN + AGAIN_AFTER);
        assert_eq!(bench.instant_of("stopPause"), go, "told again until listed");
        let robot = bench.report();
        assert!(!codes(&robot).contains(PAUSE_NOT_ENDED), "stop: {by_stop}");

        bench.state["safetyState"]["fieldViolation"] = json!(false);
        bench.stay(CANCEL_WITHIN / 2);
        let robot = bench.report();
        assert!(!codes(&robot).contains(PAUSE_NOT_ENDED), "stop: {by_stop}");
        bench.stay(CANCEL_WITHIN);
        assert!(codes(&bench.report()).contains(PAUSE_NOT_ENDED));
    }
}

/// The end of a pause that did not get to the robot is not told again while a stop or a fault
/// of its own stands since, nor counted as one it does not obey: what a person is to see to
/// first is the same as before it was told at all. Once that is over it goes out again.
/// Something in its protective field is for the robot to judge.
#[test]
fn a_resume_that_got_lost_waits_for_the_robots_own_stop_or_fault() {
    let fatal = json!([{"errorType": "motor", "errorLevel": "FATAL", "errorReferences": []}]);
    let cases = [
        ("/safetyState/activeEmergencyStop", json!("MANUAL"), false),
        ("/errors", fatal, false),
        ("/safetyState/fieldViolation", json!(true), true),
    ];
    for (field, value, told) in cases {
        // By the tick alone, and by a resume after traffic took its place meanwhile.
        for passed in [false, true] {
            let (mut bench, _) = stopped();
            bench.release();
            assert!(bench.interrupt(&Interrupt::Resume));
            let go = bench.instant_of("stopPause");
            let clear = bench.state.pointer(field).expect("a field").clone();
            *bench.state.pointer_mut(field).unwrap() = value.clone();
            bench.say();
            if passed {
                assert!(bench.interrupt(&Interrupt::Pause));
                bench.interrupt(&Interrupt::Resume);
            }
            bench.stay(CANCEL_WITHIN + AGAIN_AFTER);
            let case = format!("{field}, passed: {passed}");
            let asked = bench.instants();
            assert_eq!(pauses(&asked).contains(&"stopPause"), told, "{case}");
            assert!(!codes(&bench.report()).contains(PAUSE_NOT_ENDED), "{case}");
            if !told {
                *bench.state.pointer_mut(field).unwrap() = clear;
                bench.say();
                bench.pass(AGAIN_AFTER);
                assert_eq!(bench.instant_of("stopPause"), go, "{case}");
            }
        }
    }
}

/// The end of a pause on its way when a person turned the key goes out once it is back. One
/// refused then is asked for again in a while, as any.
#[test]
fn an_end_of_a_pause_kept_for_the_key_and_refused_is_not_asked_for_at_once() {
    let (mut bench, _) = held();
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    assert!(bench.interrupt(&Interrupt::Pause));
    bench.state["operatingMode"] = json!("MANUAL");
    bench.say();
    assert!(bench.interrupt(&Interrupt::Resume));
    bench.instants();
    bench.state["operatingMode"] = json!("AUTOMATIC");
    bench.say();
    bench.pass(AGAIN_AFTER);
    assert_eq!(bench.instant_of("stopPause"), go);
    bench.lists("stopPause", &go, "FAILED");
    bench.say();
    assert_eq!(pauses(&bench.instants()), [""; 0], "not at once");
    bench.stay(AGAIN_AFTER);
    assert_ne!(bench.instant_of("stopPause"), go);
}

/// A robot drives on to its next node with a cancel for as long as that takes, and says so
/// all the way, whichever fleet run told it to. It is for a person once it stands there and
/// does not come to the end of it.
#[test]
fn a_robot_on_its_way_with_a_cancel_is_not_named_however_long_it_drives() {
    for restarted in [false, true] {
        let mut bench = Bench::ready();
        let work = task(&["A", "B", "C"], 1);
        let _ = bench.dispatch(&work);
        let order = bench.orders().remove(0);
        bench.hold(&order, 0);
        assert!(bench.interrupt(&Interrupt::CancelTask {
            task_id: work.task_id,
        }));
        let id = bench.instant_of("cancelOrder");
        bench.lists("cancelOrder", &id, "RUNNING");
        bench.state["driving"] = json!(true);
        if restarted {
            bench = bench.restarted();
        }
        bench.stay(CANCEL_WITHIN * 3);
        assert!(
            !codes(&bench.report()).contains(CANCEL_UNANSWERED),
            "restarted: {restarted}"
        );
        bench.state["driving"] = json!(false);
        bench.stay(CANCEL_WITHIN / 2);
        assert!(
            !codes(&bench.report()).contains(CANCEL_UNANSWERED),
            "it only just got there, restarted: {restarted}"
        );
        bench.stay(CANCEL_WITHIN);
        assert!(codes(&bench.report()).contains(CANCEL_UNANSWERED));
    }
}

/// So it is for one let go of while no fleet heard it, or after long out of reach: the stop
/// is there to be read, and that a person took it over would only be guessed. Where it says
/// that a person has it, that is why.
#[test]
fn an_order_let_go_unheard_in_the_robots_own_emergency_stop_ended_for_that() {
    let cases = [
        ("AUTOMATIC", "MANUAL", EMERGENCY_STOP),
        ("AUTOMATIC", "REMOTE", EMERGENCY_STOP),
        ("AUTOMATIC", "NONE", TAKEN_OVER),
        ("MANUAL", "MANUAL", TAKEN_OVER),
    ];
    for kind in ["navigate", "pick"] {
        for restarted in [false, true] {
            for (mode, stop, why) in cases {
                let mut bench = Bench::ready();
                let mut work = task(&["A", "B", "C"], 2);
                work.task_type = kind.into();
                let _ = bench.dispatch(&work);
                let order = bench.orders().remove(0);
                bench.hold(&order, 2);
                bench.events();
                bench.state["operatingMode"] = json!(mode);
                bench.state["safetyState"]["activeEmergencyStop"] = json!(stop);
                bench.state["nodeStates"] = json!([]);
                bench.state["edgeStates"] = json!([]);
                for action in bench.state["actionStates"].as_array_mut().unwrap() {
                    action["actionStatus"] = json!("FAILED");
                }
                if restarted {
                    bench = bench.restarted();
                } else {
                    bench.pass(UNHEARD + Duration::from_secs(5));
                    bench.say();
                }
                assert_eq!(
                    bench.failure(),
                    why,
                    "{kind}, restarted: {restarted}, {mode}, stop {stop}"
                );
            }
        }
    }
}

impl Bench {
    /// Time passes with a robot that speaks when it is asked to and does all it is asked: it
    /// lists each request as done, and clears its list when told to. Returns how often it was.
    fn obey(&mut self, time: Duration) -> usize {
        let mut cleared = 0;
        self.instants();
        for _ in 0..time.as_secs() {
            self.pass(Duration::from_secs(1));
            let asked = self.instants();
            for (action, id) in &asked {
                if action == "clearInstantActions" {
                    self.state["instantActionStates"] = json!([]);
                    cleared += 1;
                }
                self.lists(action, id, "FINISHED");
            }
            if !asked.is_empty() {
                self.say();
            }
        }
        cleared
    }

    /// The next fleet run, with the robot as it stands. What the run says of an order that
    /// ended meanwhile is there to be read.
    fn restarted(self) -> Self {
        let mut bench = Self::new();
        bench.state = self.state;
        bench.connect();
        bench.factsheet(&["order.edges.trajectory"]);
        bench.say();
        bench.init(|_| {});
        bench
    }

    /// The robot says how it stands, counting its reports.
    fn say_next(&mut self) {
        let number = self.state["headerId"].as_u64().expect("a number");
        self.state["headerId"] = json!(number + 1);
        self.say();
    }

    /// Time passes with a robot that says nothing by itself for `quiet` at a time, and
    /// answers when asked.
    fn answer(&mut self, time: Duration, quiet: Duration) -> Vec<(String, String)> {
        let mut asked = self.instants();
        let mut said = self.now.at;
        for _ in 0..time.as_millis() / 200 {
            self.pass(Duration::from_millis(200));
            let sent = self.instants();
            for (action, id) in &sent {
                self.lists(action, id, "FAILED");
            }
            if !sent.is_empty() || self.now.at.saturating_duration_since(said) >= quiet {
                said = self.now.at;
                self.say_next();
            }
            asked.extend(sent);
        }
        asked
    }
}

/// That a robot which does not say so is paused shows in its list alone, and the list of one
/// that stands for long is cleared. The next fleet run must still find it paused, and tell a
/// person: taken to be free, it would be given work it stands still with.
#[test]
fn a_robot_that_does_not_say_it_is_paused_is_known_for_it_past_a_cleared_list() {
    for why in ["stop", "traffic", "person"] {
        let mut bench = Bench::with_pause_unsaid();
        if why == "person" {
            bench.lists("startPause", "old.hold.3", "FINISHED");
        }
        let mut bench = bench.made_ready();
        match why {
            "stop" => assert!(bench.interrupt(&Interrupt::EmergencyStop)),
            "traffic" => assert!(bench.interrupt(&Interrupt::Pause)),
            _ => {}
        }
        for (action, id) in bench.instants() {
            bench.lists(&action, &id, "FINISHED");
        }
        bench.say();
        assert!(bench.report().paused, "{why}");
        assert!(
            bench.obey(Duration::from_mins(1)) > 0,
            "{why}: never cleared"
        );
        assert!(bench.report().paused, "{why}");

        let mut next = bench.restarted();
        next.say();
        let robot = next.report();
        assert!(robot.paused, "{why}: {}", next.state["instantActionStates"]);
        assert!(codes(&robot).contains(PAUSED_AT_ROBOT), "{why}");
        // Its key off automatic and back lets it go, for good.
        next.state["operatingMode"] = json!("MANUAL");
        next.say();
        next.state["operatingMode"] = json!("AUTOMATIC");
        next.say();
        next.obey(Duration::from_mins(1));
        assert!(!next.report().paused, "{why}");
        let mut last = next.restarted();
        last.say();
        assert!(!last.report().paused, "{why}: over is over");
    }
}

/// Let go of by the fleet, it is known for that by the next run too.
#[test]
fn a_robot_that_does_not_say_it_is_paused_and_was_let_go_is_not_found_paused() {
    let mut bench = Bench::with_pause_unsaid().made_ready();
    assert!(bench.interrupt(&Interrupt::Pause));
    let hold = bench.instant_of("startPause");
    bench.lists("startPause", &hold, "FINISHED");
    bench.say();
    bench.obey(Duration::from_secs(25));
    assert!(bench.interrupt(&Interrupt::Resume));
    let go = bench.instant_of("stopPause");
    bench.lists("stopPause", &go, "FINISHED");
    bench.say();
    assert!(!bench.report().paused);
    let mut next = bench.restarted();
    next.say();
    assert!(!next.report().paused);
}

/// A robot first heard as it drives stands in no pause, whatever its list still names.
#[test]
fn a_robot_first_heard_driving_is_not_paused() {
    let mut bench = Bench::with_pause_unsaid();
    bench.lists("startPause", "old.hold.3", "FINISHED");
    bench.state["driving"] = json!(true);
    let mut bench = bench.made_ready();
    for drives in [true, false] {
        bench.state["driving"] = json!(drives);
        bench.stay(AGAIN_AFTER);
        let robot = bench.report();
        assert!(!robot.paused, "drives: {drives}");
        assert!(!codes(&robot).contains(PAUSED_AT_ROBOT));
    }
}

/// Stopped by a run before and let go of by this one, a robot that does not say whether it is
/// paused is a person's to let go, and its alarm says how: that they did shows by its key.
#[test]
fn the_alarm_of_a_stop_in_doubt_says_how_a_robot_that_does_not_say_is_let_go() {
    let mut bench = Bench::with_pause_unsaid();
    bench.lists("startPause", "old.stop.1", "FINISHED");
    let mut bench = bench.made_ready();
    bench.release();
    let robot = bench.report();
    let alarm = robot.alarms.iter().find(|a| a.code == PAUSED_AT_ROBOT);
    let params = &alarm.expect("it is told").params;
    assert_eq!(params.get("variant").map(String::as_str), Some("unsaid"));
    for mode in ["MANUAL", "AUTOMATIC"] {
        bench.state["operatingMode"] = json!(mode);
        bench.say();
    }
    assert!(!codes(&bench.report()).contains(PAUSED_AT_ROBOT));
}

/// A charge the run before called off before it began ended for that, though the robot stands
/// at the charger and what it had yet to do is told as failed.
#[test]
fn a_charge_called_off_before_it_began_is_told_to_the_next_fleet() {
    let (mut before, _, order) = charging();
    before.state["powerSupply"]["charging"] = json!(false);
    before.state["actionStates"][0]["actionStatus"] = json!("FAILED");
    before.lists(
        "cancelOrder",
        &format!("{}.cancel", order.order_id),
        "FINISHED",
    );
    let mut bench = before.restarted();
    assert_eq!(bench.failure(), CANCELLED);
    bench.say();
    assert!(bench.events().is_empty(), "told once");
}

/// A robot off the broker is that before anything else: whether it takes a place is not known
/// until its factsheet has come.
#[test]
fn a_robot_not_there_is_not_said_to_take_no_place() {
    let mut bench = Bench::new();
    let (receipt, out) = bench.link.send_pose(&given(10.0, 0.0), bench.now);
    assert!(
        matches!(receipt, Err(AdapterError::NotConnected(_))),
        "it is refused as if its factsheet said so"
    );
    assert!(out.is_empty());
}

/// A robot that said it is at a place given to it and never comes to the end of that, as one
/// that restarted, does not keep its list from being cleared for good.
#[test]
fn a_place_that_never_ends_does_not_keep_the_list_from_being_cleared() {
    let mut bench = placeable();
    let receipt = bench.give(&given(10.0, 0.0));
    let (id, _) = bench.place_sent();
    bench.lists(INITIALIZE_POSITION, &id, "RUNNING");
    bench.stay(Duration::from_secs(55));
    assert_eq!(receipt.try_next(), Some(PoseAnswer::Working));
    for n in 0..CLEAR_AFTER {
        bench.lists("stateRequest", &format!("x{n}"), "FINISHED");
    }
    bench.stay(Duration::from_secs(2));
    let cleared = |bench: &mut Bench| {
        let sent = bench.instants();
        sent.iter().any(|(kind, _)| kind == "clearInstantActions")
    };
    assert!(!cleared(&mut bench), "it has a minute");
    bench.stay(Duration::from_secs(10));
    assert!(cleared(&mut bench));
}

/// An error that names the action and leaves its description empty is named by its type.
#[test]
fn a_refused_place_with_no_description_is_told_by_the_type_of_its_error() {
    let mut bench = placeable();
    let receipt = bench.give(&given(10.0, 0.0));
    let (id, _) = bench.place_sent();
    bench.state["errors"] = json!([{
        "errorType": "LOCALIZATION_ERROR", "errorLevel": "WARNING", "errorDescription": "",
        "errorReferences": [{"referenceKey": "actionId", "referenceValue": id}],
    }]);
    bench.lists(INITIALIZE_POSITION, &id, "FAILED");
    bench.say();
    let Some(PoseAnswer::Refused(refused)) = receipt.try_next() else {
        panic!("it refused")
    };
    assert_eq!(refused.text.as_deref(), Some("LOCALIZATION_ERROR"));
}

/// The standard lets the fleet ask nothing of a robot that a person has: it would refuse each
/// request and list it, and could not be told to clear the list either.
#[test]
fn a_robot_a_person_has_is_asked_nothing() {
    for mode in ["MANUAL", "SERVICE", "TEACH_IN", "INTERVENED", "STARTUP"] {
        let mut bench = Bench::ready();
        bench.state["operatingMode"] = json!(mode);
        bench.say();
        bench.instants();
        let asked = bench.answer(Duration::from_mins(3), Duration::from_secs(30));
        assert_eq!(asked.len(), 0, "{mode}: {:?}", asked.first());
        bench.state["operatingMode"] = json!("AUTOMATIC");
        bench.say();
        bench.pass(ASK_STATE_AFTER);
        bench.instant_of("stateRequest");
    }
}

/// Traffic held the robot, and a person has it for long, in which it says little. That it
/// stands is no word of a person's pause once its key is back: a pause ended and set anew it
/// would have told of. With a report of it lost, or its connection, that may be what it was.
#[test]
fn a_robot_a_person_had_for_long_is_let_go_by_traffic_if_all_it_said_was_heard() {
    for lost in ["nothing", "a report", "the connection"] {
        let (mut bench, _) = held();
        bench.state["operatingMode"] = json!("MANUAL");
        bench.say();
        bench.answer(Duration::from_secs(80), Duration::from_secs(30));
        match lost {
            "a report" => {
                let number = bench.state["headerId"].as_u64().unwrap();
                bench.state["headerId"] = json!(number + 1);
            }
            "the connection" => bench.connect(),
            _ => {}
        }
        bench.state["operatingMode"] = json!("AUTOMATIC");
        bench.say_next();
        let heard = lost == "nothing";
        let robot = bench.report();
        assert_eq!(!codes(&robot).contains(PAUSED_AT_ROBOT), heard, "{lost}");
        bench.interrupt(&Interrupt::Resume);
        let ended = pauses(&bench.instants()).contains(&"stopPause");
        assert_eq!(ended, heard, "{lost}");
    }
}

/// Traffic's pause, too, waits for the key.
#[test]
fn traffic_asks_no_pause_of_a_robot_a_person_has() {
    for asked_before in [false, true] {
        let mut bench = Bench::ready();
        if asked_before {
            assert!(bench.interrupt(&Interrupt::Pause));
        }
        bench.state["operatingMode"] = json!("MANUAL");
        bench.say();
        bench.instants();
        assert!(bench.interrupt(&Interrupt::Pause));
        bench.stay(CANCEL_WITHIN + AGAIN_AFTER);
        let asked = bench.instants();
        assert_eq!(pauses(&asked), [""; 0], "asked before: {asked_before}");
        assert!(!codes(&bench.report()).contains(PAUSE_NOT_TAKEN));
        bench.state["operatingMode"] = json!("AUTOMATIC");
        bench.say();
        bench.pass(AGAIN_AFTER);
        let asked = bench.instants().into_iter();
        let asked: BTreeSet<_> = asked.filter(|(kind, _)| kind == "startPause").collect();
        assert_eq!(asked.len(), 1, "asked before: {asked_before}");
    }
}

/// A robot moved by hand names no last node, and the standard lets it give any number for that.
/// One that no node of the order has does not say that it let the order go short of its work.
#[test]
fn a_number_no_node_of_the_order_has_tells_nothing() {
    for restarted in [false, true] {
        for number in [4, 3, 78] {
            let mut bench = Bench::ready();
            let mut work = task(&["A", "B", "C"], 2);
            work.task_type = "pick".into();
            let _ = bench.dispatch(&work);
            let order = bench.orders().remove(0);
            bench.hold(&order, 2);
            bench.events();
            // It came to C and was picking when a person took it over, and drove it away.
            bench.state["operatingMode"] = json!("MANUAL");
            bench.state["lastNodeId"] = json!("");
            bench.state["lastNodeSequenceId"] = json!(number);
            bench.state["nodeStates"] = json!([]);
            bench.state["edgeStates"] = json!([]);
            bench.state["actionStates"][0]["actionStatus"] = json!("FAILED");
            if restarted {
                bench = bench.restarted();
            } else {
                bench.pass(UNHEARD + Duration::from_secs(5));
                bench.say();
            }
            let told = bench.events().into_iter().map(|event| match event {
                RobotTaskEvent::TaskFailed { error, .. } => error,
                other => panic!("{other:?}"),
            });
            let told: Vec<_> = told.collect();
            let case = format!("restarted: {restarted}, number {number}: {told:?}");
            assert!(!told.iter().any(|why| why == TAKEN_OVER), "{case}");
            assert_eq!(told.is_empty(), restarted, "{case}");
        }
    }
}

/// An order that waits out the interval the robot asks for is not on the robot: called off,
/// it is taken back at once, and the robot is asked for nothing.
#[test]
fn an_order_that_has_not_gone_out_is_taken_back_and_not_called_off_at_the_robot() {
    for by_stop in [false, true] {
        let mut bench = paced(10.0);
        let _ = bench.dispatch(&task(&["A", "B"], 1));
        let order = bench.orders().remove(0);
        bench.pass(Duration::from_secs(1));
        bench.hold(&order, 2);
        bench.instants();
        let mut next = task(&["B", "C"], 1);
        next.task_id = Uuid::from_u128(8);
        let mut receipt = bench.dispatch(&next);
        bench.pass(Duration::from_secs(1));
        assert!(bench.orders().is_empty(), "it waits");
        let task_id = next.task_id;
        let taken = if by_stop {
            bench.interrupt(&Interrupt::EmergencyStop)
        } else {
            bench.interrupt(&Interrupt::CancelTask { task_id })
        };
        assert_eq!(accepted(&mut receipt), Some(false), "stop: {by_stop}");
        assert_eq!(taken, by_stop, "there is nothing at the robot to cancel");
        bench.stay(Duration::from_secs(20));
        let sent = bench.instants();
        let cancels = sent.iter().filter(|(kind, _)| kind == "cancelOrder");
        assert_eq!(cancels.count(), 0, "stop: {by_stop}");
        assert!(bench.orders().is_empty());
        assert!(bench.events().is_empty());
    }
}

/// A robot may have several maps switched on. It is given work only on the one it stands on,
/// and its alarm says where it is.
#[test]
fn a_robot_on_another_map_is_given_no_work() {
    let map = |id: &str| json!({"mapId": id, "mapVersion": "1", "mapStatus": "ENABLED"});
    let mut bench = Bench::new();
    bench.state["maps"] = json!([map("floor-1"), map("floor-2")]);
    bench.state["mobileRobotPosition"]["mapId"] = json!("floor-2");
    bench.connect();
    bench.factsheet(&["order.edges.trajectory"]);
    bench.say();
    bench.init(|_| {});
    bench.say();
    let robot = bench.report();
    assert_eq!(robot.map_id.as_deref(), Some("floor-2"));
    assert_eq!(robot.handover.layout_active.unwrap().layout, None);
    let alarm = robot.alarms.iter().find(|a| a.code == MAP_NOT_ENABLED);
    let params = &alarm.expect("it says why").params;
    assert_eq!(params["variant"], "elsewhere");
    assert_eq!(
        (&*params["map"], &*params["stands_on"]),
        ("floor-1", "floor-2")
    );
    let receipt = bench.dispatch(&task(&["A", "B"], 1));
    assert_eq!(reason(receipt), MAP_NOT_ENABLED);

    bench.state["mobileRobotPosition"]["mapId"] = json!("floor-1");
    bench.say();
    let robot = bench.report();
    assert!(codes(&robot).is_empty());
    let _ = bench.dispatch(&task(&["A", "B"], 1));
    assert_eq!(bench.orders().len(), 1);
}

/// A robot is asked for its state no sooner than its least interval, and its report is a
/// moment on its way. One back only as the fleet takes it for lost is lost again and again.
#[test]
fn a_robot_whose_reports_come_as_the_fleet_gives_it_up_is_given_no_work() {
    for (seconds, works) in [(6.0, true), (8.5, true), (9.5, false)] {
        let mut bench = Bench::new();
        bench.connect();
        bench.factsheet_with(&[], |sheet| {
            sheet["protocolLimits"] = json!({
                "timing": {"minimumOrderInterval": 0.0, "minimumStateInterval": seconds},
            });
        });
        bench.say();
        bench.init(|_| {});
        let robot = bench.report();
        assert_eq!(!codes(&robot).contains(REPORTS_RARELY), works, "{seconds}");
        let answer = bench.dispatch(&task(&["A", "B"], 1));
        assert_eq!(bench.orders().len(), usize::from(works), "{seconds}");
        if !works {
            assert_eq!(reason(answer), REPORTS_RARELY);
        }
    }
}

/// Sends `kind` of work at B and has the robot finish it, saying it carries `loads`.
fn worked(kind: &str, loads: Value) -> (Bench, TaskSpec) {
    let mut bench = Bench::ready();
    let mut work = task(&["A", "B"], 1);
    work.task_type = kind.to_owned();
    work.equipment = Some(contact("B"));
    let _ = bench.dispatch(&work);
    let order = bench.orders().remove(0);
    bench.hold(&order, 0);
    bench.state["loads"] = loads;
    for state in bench.state["actionStates"].as_array_mut().unwrap() {
        state["actionStatus"] = json!("FINISHED");
    }
    bench.state["nodeStates"] = json!([]);
    bench.state["edgeStates"] = json!([]);
    bench.state["lastNodeId"] = json!("B");
    bench.state["lastNodeSequenceId"] = json!(2);
    bench.state["mobileRobotPosition"]["x"] = json!(10.0);
    bench.say();
    (bench, work)
}

/// The `loadId` of the one load aboard once a pick is done is what the robot read
/// of it, carried until the next dispatch.
#[test]
fn the_load_id_of_a_finished_pick_is_reported_as_its_reading() {
    let (mut bench, pick) = worked("pick", json!([{"loadId": "C-7"}]));
    let scan = bench.report().last_scan.expect("a reading");
    assert_eq!(
        (scan.task_id, scan.attempt, scan.id.as_deref()),
        (pick.task_id, 1, Some("C-7"))
    );
    assert_eq!(scan.moment, ScanMoment::Seated);
    assert_eq!(scan.source, None);
    bench.say();
    assert!(bench.report().last_scan.is_some(), "still carried");

    let mut next = task(&["B", "C"], 1);
    next.task_id = Uuid::from_u128(8);
    let mut receipt = bench.dispatch(&next);
    assert_eq!(accepted(&mut receipt), None, "taken on, not yet answered");
    bench.say();
    assert_eq!(bench.report().last_scan, None);
}

/// A load without an id, two loads to choose between and a load on another kind of
/// work name no pick's reading.
#[test]
fn a_load_that_names_no_picks_payload_is_no_reading() {
    for (kind, loads) in [
        ("pick", json!([{"loadType": "pallet"}])),
        ("pick", json!([{"loadId": ""}])),
        ("pick", json!([{"loadId": "C-1"}, {"loadId": "C-2"}])),
        ("drop", json!([{"loadId": "C-1"}])),
    ] {
        let (mut bench, _) = worked(kind, loads.clone());
        assert_eq!(bench.report().last_scan, None, "{kind} {loads}");
    }
}

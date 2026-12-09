//! The fleet's seat on a broker embedded in its own process.
//!
//! A broker that keeps each robot inside the topics of its certificate
//! (`/tenants/{robot}/`) applies that rule to every client that dials it, and the
//! fleet has to reach the topics of all its robots. So the fleet does not dial its
//! own broker: it holds an in-process link, which the broker leaves unconfined
//! because it never crossed the listener. One link serves every robot, and one
//! thread hands what arrives on it to the adapter of the robot the topic names.
//! See ADR-053.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use probe_fleet_interface::error::AdapterError;
use probe_fleet_interface::state::{RobotStateUpdated, RobotTaskEvent};
use probe_fleet_interface::types::{AdapterAck, Capabilities, Interrupt, TaskSpec, capability};
use probe_fleet_interface::{
    CountersCommand, CountersReceipt, DispatchReceipt, FleetInterfacePort, RobotCounters,
};
use prost::Message as _;
use rumqttd::local::{LinkRx, LinkTx};
use rumqttd::{Broker, Notification};
use uuid::Uuid;

use crate::{
    CountersReplies, DispatchAcks, FailureGate, ack_topic, announce_from_pb, announce_topic,
    await_interrupt_ack, awaits_ack, cmd_topic, counters_cmd_topic, counters_from_pb,
    counters_reply_topic, counters_topic, drop_unawaited_acks, event_topic, from_pb_state,
    init_to_pb, init_topic, interrupt_ack_topic, interrupt_topic, not_in_contract, pb, state_topic,
    sync_to_pb, sync_topic, tenant, to_pb_dispatch, to_pb_interrupt,
};

/// The client id of the fleet's link, as the broker's logs name it.
const LINK_ID: &str = "conduit-hub";

/// The fleet's in-process link to its embedded broker, shared by the adapters of
/// every robot on it.
#[derive(Clone)]
pub struct ConduitHub {
    inner: Arc<Inner>,
}

/// Lock order: `routes`, then `tx`.
struct Inner {
    /// The sending half of the link. The router takes what is pushed here in order,
    /// so a subscription pushed before a dispatch is in place before the robot can
    /// answer that dispatch.
    tx: Mutex<LinkTx>,
    /// Where a robot's reports go, by tenant.
    routes: Mutex<HashMap<String, Route>>,
}

struct Route {
    /// The adapter this route feeds. A robot connected again gets a new adapter
    /// while the old one may still be alive; only the owner takes the route down.
    owner: Uuid,
    robot_id: Uuid,
    state: mpsc::Sender<RobotStateUpdated>,
    ack: DispatchAcks,
    interrupt_ack: mpsc::Sender<pb::InterruptAck>,
    event: mpsc::Sender<RobotTaskEvent>,
    failures: FailureGate,
    announce: mpsc::Sender<probe_fleet_interface::RobotAnnounce>,
    counters: mpsc::Sender<RobotCounters>,
    counters_replies: CountersReplies,
}

/// The topics the fleet's link listens on for one robot.
fn report_topics(robot_id: Uuid) -> [String; 7] {
    [
        state_topic(robot_id),
        ack_topic(robot_id),
        interrupt_ack_topic(robot_id),
        event_topic(robot_id),
        announce_topic(robot_id),
        counters_topic(robot_id),
        counters_reply_topic(robot_id),
    ]
}

impl std::fmt::Debug for ConduitHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConduitHub").finish_non_exhaustive()
    }
}

impl ConduitHub {
    /// Links to `broker` and starts handing its robots' reports to their adapters.
    ///
    /// Call it before [`Broker::start`]: `start` never returns, so the broker is out
    /// of reach afterwards.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker refuses the link or the
    /// routing thread cannot start.
    pub fn attach(broker: &Broker) -> Result<Self, AdapterError> {
        let (tx, rx) = broker.link(LINK_ID).map_err(link_lost)?;
        let inner = Arc::new(Inner {
            tx: Mutex::new(tx),
            routes: Mutex::new(HashMap::new()),
        });
        let routing = Arc::clone(&inner);
        std::thread::Builder::new()
            .name(LINK_ID.to_owned())
            .spawn(move || route(rx, &routing))
            .map_err(|e| AdapterError::NotConnected(format!("hub thread: {e}")))?;
        Ok(Self { inner })
    }

    /// Opens the conduit channel to one robot: its report topics are subscribed
    /// before this returns, so the robot's retained state reaches the adapter and
    /// no reply to a dispatch or interrupt that follows can be missed.
    ///
    /// Like the dialing adapters, always declares
    /// [`capability::FULL_FIDELITY_STATE`] on top of `extra_caps`.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::NotConnected`] if the broker is gone.
    pub fn adapter(
        &self,
        robot_id: Uuid,
        extra_caps: Capabilities,
    ) -> Result<HubConduitAdapter, AdapterError> {
        let adapter_id = Uuid::new_v4();
        let (state_tx, state_rx) = mpsc::channel();
        let acks = DispatchAcks::default();
        let (interrupt_ack_tx, interrupt_ack_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let (announce_tx, announce_rx) = mpsc::channel();
        let (counters_tx, counters_rx) = mpsc::channel();
        let counters_replies = CountersReplies::default();

        {
            // The routes stay locked until the subscriptions are pushed, so an older
            // adapter of the same robot going away cannot take them down in between.
            // The route goes in first: the retained state arrives as soon as the
            // subscription lands, and a report with no route is dropped.
            let mut routes = self.inner.routes();
            routes.insert(
                tenant(robot_id),
                Route {
                    owner: adapter_id,
                    robot_id,
                    state: state_tx,
                    ack: acks.clone(),
                    interrupt_ack: interrupt_ack_tx,
                    event: event_tx,
                    failures: FailureGate::default(),
                    announce: announce_tx,
                    counters: counters_tx,
                    counters_replies: counters_replies.clone(),
                },
            );
            let mut tx = self.inner.tx();
            // The broker serves a retained message when a filter is first subscribed,
            // not when a filter the link already holds is subscribed again. A robot
            // whose channel is opened a second time would miss its last state, so the
            // filters are dropped first.
            for topic in report_topics(robot_id) {
                tx.unsubscribe(topic.clone()).map_err(link_lost)?;
                tx.subscribe(topic).map_err(link_lost)?;
            }
        }

        let mut capabilities = extra_caps;
        capabilities.add(capability::FULL_FIDELITY_STATE);
        Ok(HubConduitAdapter {
            adapter_id,
            robot_id,
            capabilities,
            hub: Arc::clone(&self.inner),
            state_rx: Mutex::new(Some(state_rx)),
            // Completion rides the state stream (`completed_tasks`); only endings
            // that are not completions arrive here.
            event_rx: Mutex::new(Some(event_rx)),
            acks,
            interrupt_ack_rx: Mutex::new(interrupt_ack_rx),
            announce_rx: Mutex::new(Some(announce_rx)),
            counters_rx: Mutex::new(Some(counters_rx)),
            counters_replies,
        })
    }
}

impl Inner {
    fn tx(&self) -> std::sync::MutexGuard<'_, LinkTx> {
        self.tx.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn routes(&self) -> std::sync::MutexGuard<'_, HashMap<String, Route>> {
        self.routes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hands one publish to the adapter of the robot its topic names.
    ///
    /// The robot is taken from the topic and never from the payload: the broker tied
    /// the topic to the sender's certificate, and nothing vouches for an id a robot
    /// writes into its own report.
    fn deliver(&self, topic: &[u8], payload: &[u8]) {
        let Some((tenant, leaf)) = std::str::from_utf8(topic)
            .ok()
            .and_then(|t| t.strip_prefix("/tenants/"))
            .and_then(|t| t.split_once("/conduit/"))
        else {
            return;
        };
        let routes = self.routes();
        let Some(route) = routes.get(tenant) else {
            return;
        };
        match leaf {
            "state" => {
                if let Ok(msg) = pb::RobotState::decode(payload) {
                    let mut state = from_pb_state(&msg);
                    state.robot_id = route.robot_id;
                    let _ = route.state.send(state);
                    if let Some(event) = msg
                        .last_failure
                        .as_ref()
                        .and_then(|failed| route.failures.pass(route.robot_id, failed))
                    {
                        let _ = route.event.send(event);
                    }
                }
            }
            "ack" => {
                if let Ok(ack) = pb::DispatchAck::decode(payload) {
                    route.ack.deliver(ack);
                }
            }
            "interrupt_ack" => {
                if let Ok(ack) = pb::InterruptAck::decode(payload) {
                    let _ = route.interrupt_ack.send(ack);
                }
            }
            "event" => {
                if let Some(event) = pb::TaskFailed::decode(payload)
                    .ok()
                    .and_then(|msg| route.failures.pass(route.robot_id, &msg))
                {
                    let _ = route.event.send(event);
                }
            }
            "announce" => {
                if let Some(mut announce) = pb::RobotAnnounce::decode(payload)
                    .ok()
                    .and_then(|msg| announce_from_pb(&msg))
                {
                    announce.robot_id = route.robot_id;
                    let _ = route.announce.send(announce);
                }
            }
            "counters" => {
                if let Some(counters) = pb::RobotCounters::decode(payload)
                    .ok()
                    .and_then(|msg| counters_from_pb(route.robot_id, &msg))
                {
                    let _ = route.counters.send(counters);
                }
            }
            "counters_reply" => route.counters_replies.deliver(route.robot_id, payload),
            _ => {}
        }
    }
}

/// The error of a link whose broker is gone.
fn link_lost(e: impl std::fmt::Display) -> AdapterError {
    AdapterError::NotConnected(format!("broker link: {e}"))
}

/// Routes what the broker forwards to the link until the broker goes away.
fn route(mut rx: LinkRx, inner: &Inner) {
    loop {
        match rx.recv() {
            Ok(Some(Notification::Forward(forward))) => {
                inner.deliver(&forward.publish.topic, &forward.publish.payload);
            }
            // The router stops feeding a link whose buffer filled up until the link
            // says it is ready again.
            Ok(Some(Notification::Unschedule)) => {
                if rx.ready().is_err() {
                    break;
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
}

/// A conduit robot adapter on the fleet's own embedded broker —
/// [`FleetInterfacePort`] over the [`ConduitHub`] link instead of a dialed
/// connection.
pub struct HubConduitAdapter {
    adapter_id: Uuid,
    robot_id: Uuid,
    capabilities: Capabilities,
    hub: Arc<Inner>,
    state_rx: Mutex<Option<mpsc::Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<mpsc::Receiver<RobotTaskEvent>>>,
    /// Dispatch acks the hub routes here, handed to the dispatch each answers.
    acks: DispatchAcks,
    /// Interrupt replies the hub routes here.
    interrupt_ack_rx: Mutex<mpsc::Receiver<pb::InterruptAck>>,
    announce_rx: Mutex<Option<mpsc::Receiver<probe_fleet_interface::RobotAnnounce>>>,
    counters_rx: Mutex<Option<mpsc::Receiver<RobotCounters>>>,
    /// Counters replies the hub routes here, handed to the command each answers.
    counters_replies: CountersReplies,
}

impl std::fmt::Debug for HubConduitAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HubConduitAdapter")
            .field("adapter_id", &self.adapter_id)
            .field("robot_id", &self.robot_id)
            .finish_non_exhaustive()
    }
}

impl Drop for HubConduitAdapter {
    fn drop(&mut self) {
        let key = tenant(self.robot_id);
        let mut routes = self.hub.routes();
        if routes.get(&key).is_some_and(|r| r.owner == self.adapter_id) {
            routes.remove(&key);
            let mut tx = self.hub.tx();
            for topic in report_topics(self.robot_id) {
                let _ = tx.unsubscribe(topic);
            }
        }
    }
}

#[expect(
    clippy::expect_used,
    reason = "one-shot receiver handles behind a Mutex<Option<_>>: a poisoned lock means a thread panicked while taking or draining them, and the adapter has no consistent stream left to hand back. The trait's error type describes transport faults, not that."
)]
impl FleetInterfacePort for HubConduitAdapter {
    fn adapter_id(&self) -> Uuid {
        self.adapter_id
    }

    fn robot_id(&self) -> Uuid {
        self.robot_id
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        self.send_dispatch(task).wait()
    }

    /// Hands the publish to the broker's router in memory and returns; the
    /// broker delivers it at the quality of service the robot subscribed with,
    /// and the robot's ack comes on the receipt.
    fn send_dispatch(&mut self, task: &TaskSpec) -> DispatchReceipt {
        let answer = self.acks.expect(task.task_id);
        let payload = to_pb_dispatch(task).encode_to_vec();
        if let Err(e) = self.hub.tx().publish(cmd_topic(self.robot_id), payload) {
            self.acks.forget(task.task_id);
            return DispatchReceipt::answered(Err(link_lost(e)));
        }
        DispatchReceipt::due(
            answer,
            std::time::Instant::now() + crate::DISPATCH_ACK_TIMEOUT,
        )
    }

    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        let Some(req) = to_pb_interrupt(interrupt) else {
            return Ok(not_in_contract(interrupt));
        };
        let request_id = req.request_id.clone();
        let acks = self.interrupt_ack_rx.lock().expect("poisoned");
        drop_unawaited_acks(&acks);
        self.hub
            .tx()
            .publish(interrupt_topic(self.robot_id), req.encode_to_vec())
            .map_err(link_lost)?;
        if !awaits_ack(interrupt) {
            return Ok(AdapterAck::Accepted);
        }
        await_interrupt_ack(&acks, &request_id)
    }

    fn send_counters(&mut self, command: &CountersCommand) -> CountersReceipt {
        let (hub, robot_id) = (&self.hub, self.robot_id);
        self.counters_replies.send(command, |payload| {
            hub.tx()
                .publish(counters_cmd_topic(robot_id), payload)
                .map(|_| ())
                .map_err(link_lost)
        })
    }

    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated> {
        self.state_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("subscribe_state called twice (exactly-once contract)")
    }

    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent> {
        self.event_rx
            .lock()
            .expect("poisoned")
            .take()
            .expect("subscribe_events called twice (exactly-once contract)")
    }

    fn subscribe_announce(&self) -> Option<mpsc::Receiver<probe_fleet_interface::RobotAnnounce>> {
        Some(
            self.announce_rx
                .lock()
                .expect("poisoned")
                .take()
                .expect("subscribe_announce called twice (exactly-once contract)"),
        )
    }

    fn subscribe_counters(&self) -> Option<mpsc::Receiver<RobotCounters>> {
        Some(
            self.counters_rx
                .lock()
                .expect("poisoned")
                .take()
                .expect("subscribe_counters called twice (exactly-once contract)"),
        )
    }

    /// Accepted once the router has it: the robot takes it by reporting the boot
    /// back in its state.
    fn init(
        &mut self,
        init: &probe_fleet_interface::InitRobot,
    ) -> Result<AdapterAck, AdapterError> {
        self.hub
            .tx()
            .publish(init_topic(self.robot_id), init_to_pb(init).encode_to_vec())
            .map_err(link_lost)?;
        Ok(AdapterAck::Accepted)
    }

    fn sync(
        &mut self,
        sync: &probe_fleet_interface::SyncRobot,
    ) -> Result<AdapterAck, AdapterError> {
        self.hub
            .tx()
            .publish(sync_topic(self.robot_id), sync_to_pb(sync).encode_to_vec())
            .map_err(link_lost)?;
        Ok(AdapterAck::Accepted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_broker::{self, await_state, raw_client};
    use std::time::Duration;

    /// The broker stops feeding a link whose buffer filled up until the link says
    /// it is ready again; a hub that never said so would go deaf after one burst.
    #[test]
    fn a_link_buffer_that_filled_up_does_not_leave_the_hub_deaf() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let states = adapter.subscribe_state();

        // Holding the routes stalls the routing thread on the first report, so the
        // rest of the burst piles up in the link until the broker stops feeding it.
        let stalled = hub.inner.routes();
        let (client, _seen) = raw_client("burst", port, None);
        for x in 0..1000_u32 {
            let report = pb::RobotState {
                robot_id: robot_id.to_string(),
                x: f64::from(x),
                ..Default::default()
            };
            client
                .publish(
                    state_topic(robot_id),
                    rumqttc::QoS::AtLeastOnce,
                    false,
                    report.encode_to_vec(),
                )
                .unwrap();
        }
        std::thread::sleep(Duration::from_millis(500));
        drop(stalled);

        await_state(&states, "from the end of the burst", |s| s.x >= 999.0);
    }

    /// A counter row the robot reports reaches its adapter as it came, under
    /// the robot the topic names whatever the row's message says.
    #[test]
    fn a_counter_row_reaches_the_adapter_of_the_robot_the_topic_names() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let rows = adapter
            .subscribe_counters()
            .expect("a hub carries counters");

        let (client, _seen) = raw_client("counters", port, None);
        let msg = pb::RobotCounters {
            robot_id: Uuid::new_v4().to_string(),
            head: Some(pb::CounterChainRow {
                seq: 7,
                kind: pb::CounterRowKind::Baseline as i32,
                body: vec![1, 2, 3],
                hash: vec![9; 32],
            }),
        };
        client
            .publish(
                counters_topic(robot_id),
                rumqttc::QoS::AtLeastOnce,
                true,
                msg.encode_to_vec(),
            )
            .unwrap();

        let row = rows
            .recv_timeout(Duration::from_secs(5))
            .expect("the row reaches the adapter");
        assert_eq!(
            row,
            RobotCounters {
                robot_id,
                seq: 7,
                kind: probe_fleet_interface::CounterRowKind::Baseline,
                body: vec![1, 2, 3],
                hash: vec![9; 32],
            }
        );
    }

    /// Two dispatches awaited at once each take their own ack, whichever the
    /// robot sends first.
    #[test]
    fn dispatches_awaited_at_once_each_take_their_own_ack() {
        let (port, hub) = test_broker::start(None);
        let robot_id = Uuid::new_v4();
        let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
        let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
        let mut first_receipt = adapter.send_dispatch(&TaskSpec::new(first, "first"));
        let mut second_receipt = adapter.send_dispatch(&TaskSpec::new(second, "second"));

        let (client, _seen) = raw_client("acks", port, None);
        for (task, accepted) in [(second, false), (first, true)] {
            let ack = pb::DispatchAck {
                task_id: task.to_string(),
                accepted,
                reason: if accepted {
                    String::new()
                } else {
                    "busy".into()
                },
            };
            client
                .publish(
                    ack_topic(robot_id),
                    rumqttc::QoS::AtLeastOnce,
                    false,
                    ack.encode_to_vec(),
                )
                .unwrap();
        }

        let take = |receipt: &mut DispatchReceipt| {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(answer) = receipt.try_take() {
                    return answer.expect("an answer, not an error");
                }
                assert!(std::time::Instant::now() < deadline, "no ack came");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        assert_eq!(take(&mut first_receipt), AdapterAck::Accepted);
        assert!(
            matches!(take(&mut second_receipt), AdapterAck::Rejected { reason } if reason == "busy")
        );
    }
}

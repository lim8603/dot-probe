//! The fleet's seat on its embedded broker for the robots that speak VDA 5050, and
//! the adapter of each.
//!
//! The standard leaves the topic's prefix to the site. Here it is
//! `/tenants/{robot}/vda5050/{topic}`, so the broker keeps each robot inside the
//! topics of its own certificate, as it does a conduit robot. One in-process link
//! serves every robot, and one thread hands on what arrives and lets each channel
//! send again what is due. See ADR-053.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, DispatchReceipt, FleetInterfacePort, InitRobot,
    Interrupt, PoseGiven, PoseReceipt, ReleaseAnswer, ReleaseReceipt, RobotAnnounce,
    RobotStateUpdated, RobotTaskEvent, SyncRobot, TaskSpec,
};
use rumqttd::local::{LinkError, LinkRx, LinkTx};
use rumqttd::{Broker, Notification};
use uuid::Uuid;

use crate::link::{Layouts, Now, Out, RobotLink};

/// The client id of the fleet's link, as the broker's logs name it.
const LINK_ID: &str = "vda5050-hub";

/// How often each channel looks for what is due.
const TICK: Duration = Duration::from_millis(200);

/// How much before its deadline a wait may end.
const EARLY: Duration = Duration::from_millis(20);

/// The topics a robot publishes.
const REPORTS: [&str; 3] = ["connection", "factsheet", "state"];

/// The topic `leaf` of one robot. The robot is written without hyphens, as in its
/// certificate: the broker compares the two as text.
#[must_use]
pub fn topic(robot_id: Uuid, leaf: &str) -> String {
    format!("/tenants/{}/vda5050/{leaf}", robot_id.simple())
}

/// The robot and the topic a name [`topic`] made stands for.
fn read_topic(name: &[u8]) -> Option<(Uuid, &str)> {
    let rest = std::str::from_utf8(name).ok()?.strip_prefix("/tenants/")?;
    let (robot, leaf) = rest.split_once("/vda5050/")?;
    Some((Uuid::parse_str(robot).ok()?, leaf))
}

/// The fleet's in-process link to its broker, shared by the adapters of every
/// VDA 5050 robot.
#[derive(Clone)]
pub struct Vda5050Hub {
    inner: Arc<Inner>,
}

/// Lock order: `channels`, then a channel's `link`, then `tx`.
struct Inner {
    tx: Mutex<LinkTx>,
    channels: Mutex<HashMap<Uuid, Arc<Channel>>>,
}

/// One robot's channel, shared by its adapter and the hub's thread.
struct Channel {
    /// The adapter it feeds. A robot connected again gets a new one while the old may
    /// still be alive; only the owner takes the channel down.
    owner: Uuid,
    robot_id: Uuid,
    link: Mutex<RobotLink>,
    state: mpsc::Sender<RobotStateUpdated>,
    event: mpsc::Sender<RobotTaskEvent>,
    announce: mpsc::Sender<RobotAnnounce>,
}

impl std::fmt::Debug for Vda5050Hub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vda5050Hub").finish_non_exhaustive()
    }
}

impl Vda5050Hub {
    /// Links to `broker` and starts handing its robots' reports to their adapters.
    /// Call it before [`Broker::start`], which never returns.
    ///
    /// # Errors
    ///
    /// [`AdapterError::NotConnected`] if the broker refuses the link or the hub's
    /// thread cannot start.
    pub fn attach(broker: &Broker) -> Result<Self, AdapterError> {
        let (tx, rx) = broker.link(LINK_ID).map_err(lost)?;
        let inner = Arc::new(Inner {
            tx: Mutex::new(tx),
            channels: Mutex::new(HashMap::new()),
        });
        let serving = Arc::clone(&inner);
        std::thread::Builder::new()
            .name(LINK_ID.to_owned())
            .spawn(move || serve(rx, &serving))
            .map_err(|e| AdapterError::NotConnected(format!("hub thread: {e}")))?;
        Ok(Self { inner })
    }

    /// Opens the channel to the robot entered as `serial`, with `capabilities` as
    /// what the roster has it do. `layouts` gives the bytes of a layout by its hash.
    ///
    /// # Errors
    ///
    /// [`AdapterError::NotConnected`] if the broker is gone.
    pub fn adapter(
        &self,
        robot_id: Uuid,
        serial: &str,
        capabilities: Capabilities,
        layouts: Layouts,
    ) -> Result<Vda5050Adapter, AdapterError> {
        let (state, state_rx) = mpsc::channel();
        let (event, event_rx) = mpsc::channel();
        let (announce, announce_rx) = mpsc::channel();
        let channel = Arc::new(Channel {
            owner: Uuid::new_v4(),
            robot_id,
            link: Mutex::new(RobotLink::new(robot_id, serial, layouts)),
            state,
            event,
            announce,
        });
        {
            let mut channels = lock(&self.inner.channels);
            channels.insert(robot_id, Arc::clone(&channel));
            let mut tx = lock(&self.inner.tx);
            // A retained message comes with a filter's first subscription only: the
            // filter is dropped first, so a channel opened again still learns that
            // the robot is online and what it can do.
            for leaf in REPORTS {
                tx.unsubscribe(topic(robot_id, leaf)).map_err(lost)?;
                tx.subscribe(topic(robot_id, leaf)).map_err(lost)?;
            }
        }
        Ok(Vda5050Adapter {
            channel,
            capabilities,
            hub: Arc::clone(&self.inner),
            state_rx: Mutex::new(Some(state_rx)),
            event_rx: Mutex::new(Some(event_rx)),
            announce_rx: Mutex::new(Some(announce_rx)),
        })
    }
}

impl Inner {
    /// Lets `act` work on the channel's link and passes on what comes out. The link
    /// stays locked until it is sent, so messages go out in the order they were made.
    fn with<T>(
        &self,
        channel: &Channel,
        act: impl FnOnce(&mut RobotLink, Now) -> (T, Vec<Out>),
    ) -> Result<T, AdapterError> {
        let mut link = lock(&channel.link);
        let (result, out) = act(&mut link, now());
        let mut sent = Ok(());
        for item in out {
            match item {
                Out::Order(payload) => sent = sent.and(self.send(channel, "order", payload)),
                Out::Instant(payload) => {
                    sent = sent.and(self.send(channel, "instantActions", payload));
                }
                // The fleet let the session go: nobody is left to tell.
                Out::State(state) => drop(channel.state.send(*state)),
                Out::Event(event) => drop(channel.event.send(event)),
                Out::Announce(announce) => drop(channel.announce.send(*announce)),
            }
        }
        sent.map(|()| result)
    }

    fn send(&self, channel: &Channel, leaf: &str, payload: Vec<u8>) -> Result<(), AdapterError> {
        lock(&self.tx)
            .publish(topic(channel.robot_id, leaf), payload)
            .map(|_| ())
            .map_err(lost)
    }

    fn deliver(&self, name: &[u8], payload: &[u8]) {
        let Some((robot, leaf)) = read_topic(name) else {
            return;
        };
        let channel = lock(&self.channels).get(&robot).cloned();
        if let Some(channel) = channel {
            let _ = self.with(&channel, |link, now| ((), link.hear(leaf, payload, now)));
        }
    }

    fn tick(&self) {
        let channels: Vec<Arc<Channel>> = lock(&self.channels).values().cloned().collect();
        for channel in channels {
            let _ = self.with(&channel, |link, now| ((), link.tick(now)));
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> Now {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Now {
        at: Instant::now(),
        wall_ms: i64::try_from(since.as_millis()).unwrap_or(i64::MAX),
    }
}

/// The error of a link whose broker is gone.
fn lost(e: impl std::fmt::Display) -> AdapterError {
    AdapterError::NotConnected(format!("broker link: {e}"))
}

/// Hands on what the broker forwards until the broker goes away, and ticks the
/// channels at [`TICK`], however busy the link is.
fn serve(mut rx: LinkRx, inner: &Inner) {
    let mut due = Instant::now() + TICK;
    loop {
        match rx.recv_deadline(due) {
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
            // The same error says that the broker is gone, at once instead of when due.
            Err(LinkError::RecvTimeout(_)) if Instant::now() + EARLY >= due => {}
            Err(_) => break,
        }
        if Instant::now() >= due {
            inner.tick();
            due = Instant::now() + TICK;
        }
    }
}

/// The adapter of one VDA 5050 robot.
pub struct Vda5050Adapter {
    channel: Arc<Channel>,
    capabilities: Capabilities,
    hub: Arc<Inner>,
    state_rx: Mutex<Option<mpsc::Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<mpsc::Receiver<RobotTaskEvent>>>,
    announce_rx: Mutex<Option<mpsc::Receiver<RobotAnnounce>>>,
}

impl std::fmt::Debug for Vda5050Adapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vda5050Adapter")
            .field("robot_id", &self.channel.robot_id)
            .finish_non_exhaustive()
    }
}

impl Drop for Vda5050Adapter {
    fn drop(&mut self) {
        let robot_id = self.channel.robot_id;
        let mut channels = lock(&self.hub.channels);
        if channels
            .get(&robot_id)
            .is_some_and(|c| c.owner == self.channel.owner)
        {
            channels.remove(&robot_id);
            let mut tx = lock(&self.hub.tx);
            for leaf in REPORTS {
                let _ = tx.unsubscribe(topic(robot_id, leaf));
            }
        }
    }
}

/// Takes the receiver out of `slot`.
///
/// # Panics
///
/// On a second call, as the port's contract asks.
fn take_once<T>(slot: &Mutex<Option<T>>, name: &str) -> T {
    lock(slot)
        .take()
        .unwrap_or_else(|| panic!("{name} called twice (exactly-once contract)"))
}

impl FleetInterfacePort for Vda5050Adapter {
    fn adapter_id(&self) -> Uuid {
        self.channel.owner
    }

    fn robot_id(&self) -> Uuid {
        self.channel.robot_id
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        self.send_dispatch(task).wait()
    }

    fn send_dispatch(&mut self, task: &TaskSpec) -> DispatchReceipt {
        self.hub
            .with(&self.channel, |link, now| link.dispatch(task, now))
            .unwrap_or_else(|e| DispatchReceipt::answered(Err(e)))
    }

    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        self.hub
            .with(&self.channel, |link, now| link.interrupt(interrupt, now))
    }

    fn set_offline_after(&mut self, offline_after: Duration) {
        lock(&self.channel.link).set_offline_after(offline_after);
    }

    fn takes_pose(&self) -> Option<bool> {
        lock(&self.channel.link).takes_pose()
    }

    fn reports_within(&self) -> Option<Duration> {
        Some(lock(&self.channel.link).reports_within())
    }

    fn send_pose(&mut self, given: &PoseGiven) -> Result<PoseReceipt, AdapterError> {
        self.hub
            .with(&self.channel, |link, now| link.send_pose(given, now))?
    }

    fn release_stop(&mut self) -> Result<ReleaseReceipt, AdapterError> {
        self.hub.with(&self.channel, |link, now| {
            let taken = ReleaseReceipt::answered(ReleaseAnswer::Taken);
            (taken, link.release_stop(now))
        })
    }

    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated> {
        take_once(&self.state_rx, "subscribe_state")
    }

    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent> {
        take_once(&self.event_rx, "subscribe_events")
    }

    fn subscribe_announce(&self) -> Option<mpsc::Receiver<RobotAnnounce>> {
        Some(take_once(&self.announce_rx, "subscribe_announce"))
    }

    fn init(&mut self, init: &InitRobot) -> Result<AdapterAck, AdapterError> {
        self.hub.with(&self.channel, |link, now| {
            (AdapterAck::Accepted, link.init(init, now))
        })
    }

    fn sync(&mut self, sync: &SyncRobot) -> Result<AdapterAck, AdapterError> {
        self.hub.with(&self.channel, |link, now| {
            (AdapterAck::Accepted, link.sync(sync, now))
        })
    }
}

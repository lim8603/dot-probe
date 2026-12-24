//! A robot on its broker: its topics, its last will, and when it sends what. See
//! sections 4 and 6.5 of the standard.

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use rumqttc::{
    AsyncClient, ConnectionError, Event, EventLoop, LastWill, MqttOptions, Outgoing, Packet, QoS,
    SubscribeFilter, TlsConfiguration, Transport,
};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::catalogue::factsheet;
use crate::message::{Connection, ConnectionState, Events, Header, VERSION, timestamp};
use crate::robot::Robot;

/// How often the robot moves on.
const TICK: Duration = Duration::from_millis(50);
/// The longest time one tick lets pass, s: a process held up does not leap ahead.
const LONGEST_TICK_S: f64 = 0.2;
/// How long the robot waits before it dials again.
const REDIAL: Duration = Duration::from_secs(1);
/// How long a goodbye may take.
const GOODBYE: Duration = Duration::from_secs(2);
/// The largest message taken or sent, bytes.
const MAXIMUM_MESSAGE: usize = 4 * 1024 * 1024;
const KEEP_ALIVE: Duration = Duration::from_secs(5);

/// The last `headerId` given out on each topic.
#[derive(Default)]
struct HeaderIds {
    state: u32,
    connection: u32,
    factsheet: u32,
}

/// One robot, linked to one broker.
pub struct Link {
    robot: Robot,
    broker: (String, u16),
    tls: Option<Arc<rustls::ClientConfig>>,
    ids: HeaderIds,
    /// The last state sent and when; `None` until one went out on this connection.
    sent: Option<(Events, Instant)>,
    orders_heard: u32,
    ticked: Instant,
    record: Option<std::sync::mpsc::Sender<String>>,
}

/// A connection's event loop on a task of its own. Dialling takes as long as the
/// network does, and a poll given up half way starts it over: polled beside the
/// robot's ticks, a dial longer than one tick would never end.
struct Polled {
    heard: mpsc::Receiver<Result<Event, ConnectionError>>,
    polls: JoinHandle<()>,
}

impl Polled {
    fn of(mut events: EventLoop) -> Self {
        let (tell, heard) = mpsc::channel(64);
        let polls = tokio::spawn(async move {
            loop {
                let event = events.poll().await;
                let over = event.is_err();
                if tell.send(event).await.is_err() || over {
                    return;
                }
            }
        });
        Self { heard, polls }
    }

    /// The next event; waiting for it may be given up at any time.
    async fn next(&mut self) -> Result<Event, String> {
        match self.heard.recv().await {
            Some(event) => event.map_err(|e| e.to_string()),
            None => Err("the connection is over".to_owned()),
        }
    }
}

/// Closes the socket, without a word to the broker unless one went before.
impl Drop for Polled {
    fn drop(&mut self) {
        self.polls.abort();
    }
}

/// How a connection came to its end.
enum End {
    /// The process stops.
    Stopped,
    /// The robot broke it off as its roster says.
    Dropped(Duration),
    Lost(String),
}

impl Link {
    #[must_use]
    pub fn new(
        robot: Robot,
        broker: (String, u16),
        tls: Option<Arc<rustls::ClientConfig>>,
    ) -> Self {
        Self {
            robot,
            broker,
            tls,
            ids: HeaderIds::default(),
            sent: None,
            orders_heard: 0,
            ticked: Instant::now(),
            record: None,
        }
    }

    /// Has the robot tell `to` every message it sends or hears and every end of its
    /// connection, each a line of JSON. A state that carries no event is left out:
    /// it says only where the robot is by then.
    #[must_use]
    pub fn recorded(mut self, to: std::sync::mpsc::Sender<String>) -> Self {
        self.record = Some(to);
        self
    }

    fn note(&self, way: &str, topic: &str, message: impl FnOnce() -> Value) {
        if let Some(record) = &self.record {
            let line = json!({
                "at": Utc::now().timestamp_millis(),
                "robot": self.name(),
                "way": way,
                "topic": topic,
                "message": message(),
            });
            // Nobody reads the record any more: the process is on its way out.
            let _ = record.send(line.to_string());
        }
    }

    /// Runs the robot until `stop` turns true, dialling again whenever the
    /// connection ends. The robot drives on meanwhile, to the end of its base.
    pub async fn run(mut self, mut stop: watch::Receiver<bool>) {
        self.ticked = Instant::now();
        loop {
            let wait = match self.connected(&mut stop).await {
                End::Stopped => return,
                End::Dropped(wait) => {
                    tracing::info!(robot = self.name(), "the link is dropped");
                    self.note("link", "dropped", || Value::Null);
                    wait
                }
                End::Lost(why) => {
                    tracing::warn!(robot = self.name(), "no link: {why}");
                    self.note("link", "lost", || json!(why));
                    REDIAL
                }
            };
            let until = Instant::now() + wait;
            while Instant::now() < until {
                tokio::select! {
                    () = stopped(&mut stop) => return,
                    () = tokio::time::sleep(TICK) => self.tick(),
                }
            }
        }
    }

    fn name(&self) -> &str {
        &self.robot.config().serial_number
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.ticked).as_secs_f64();
        self.ticked = now;
        if dt > 0.0 {
            self.robot.tick(dt.min(LONGEST_TICK_S));
        }
    }

    /// One connection, from the dial to its end.
    async fn connected(&mut self, stop: &mut watch::Receiver<bool>) -> End {
        let (client, events) = AsyncClient::new(self.options(), 64);
        let mut events = Polled::of(events);
        let mut ticks = tokio::time::interval(TICK);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut online_since: Option<Instant> = None;
        self.sent = None;
        loop {
            tokio::select! {
                () = stopped(stop) => {
                    if online_since.is_some() {
                        self.goodbye(&client, &mut events).await;
                    }
                    return End::Stopped;
                }
                event = events.next() => match event {
                    Ok(Event::Incoming(Packet::ConnAck(_))) => {
                        let topics = ["order", "instantActions"].map(|name| {
                            SubscribeFilter::new(self.robot.config().topic(name), QoS::AtMostOnce)
                        });
                        if let Err(e) = client.try_subscribe_many(topics) {
                            return End::Lost(e.to_string());
                        }
                    }
                    // It says it is online only once an order would reach it.
                    Ok(Event::Incoming(Packet::SubAck(_))) => {
                        online_since = Some(Instant::now());
                        tracing::info!(robot = self.name(), "online");
                        if let Err(e) = self.hello(&client) {
                            return End::Lost(e);
                        }
                    }
                    Ok(Event::Incoming(Packet::Publish(message))) => {
                        self.hear(&message.topic, &message.payload);
                    }
                    Ok(_) => {}
                    Err(e) => return End::Lost(e),
                },
                _ = ticks.tick() => {
                    self.tick();
                    let Some(since) = online_since else { continue };
                    if let Err(e) = self.speak(&client) {
                        return End::Lost(e);
                    }
                    // Dropped without a disconnect, the socket closes and the
                    // broker sends the last will.
                    if let Some(drop) = self.robot.config().drop_link
                        && since.elapsed().as_secs_f64() >= drop.after_s
                    {
                        return End::Dropped(Duration::from_secs_f64(drop.for_s));
                    }
                }
            }
        }
    }

    fn options(&mut self) -> MqttOptions {
        let id = format!("vda5050-{}", self.robot.config().id.simple());
        let mut options = MqttOptions::new(id, self.broker.0.clone(), self.broker.1);
        options.set_keep_alive(KEEP_ALIVE);
        options.set_clean_session(true);
        options.set_max_packet_size(MAXIMUM_MESSAGE, MAXIMUM_MESSAGE);
        if let Some(tls) = &self.tls {
            options.set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(
                Arc::clone(tls),
            )));
        }
        let will = self.connection(ConnectionState::ConnectionBroken);
        options.set_last_will(LastWill::new(
            self.robot.config().topic("connection"),
            encoded(&will),
            QoS::AtLeastOnce,
            true,
        ));
        options
    }

    fn header(&self, header_id: u32) -> Header {
        let robot = self.robot.config();
        Header {
            header_id,
            timestamp: timestamp(Utc::now()),
            version: VERSION.to_owned(),
            manufacturer: robot.manufacturer.clone(),
            serial_number: robot.serial_number.clone(),
        }
    }

    fn connection(&mut self, connection_state: ConnectionState) -> Connection {
        let id = next(&mut self.ids.connection);
        let header = self.header(id);
        Connection {
            header,
            connection_state,
        }
    }

    fn hello(&mut self, client: &AsyncClient) -> Result<(), String> {
        let online = self.connection(ConnectionState::Online);
        self.publish(client, "connection", &online)?;
        self.send_factsheet(client)?;
        self.send_state(client)
    }

    /// Says it goes offline and waits until the broker has that and the
    /// disconnect, or for [`GOODBYE`].
    async fn goodbye(&mut self, client: &AsyncClient, events: &mut Polled) {
        let offline = self.connection(ConnectionState::Offline);
        if let Err(e) = self.publish(client, "connection", &offline) {
            tracing::warn!(robot = self.name(), "no goodbye: {e}");
            return;
        }
        let said = async {
            loop {
                match events.next().await {
                    Ok(Event::Incoming(Packet::PubAck(_))) => {
                        if client.try_disconnect().is_err() {
                            return;
                        }
                    }
                    Ok(Event::Outgoing(Outgoing::Disconnect)) | Err(_) => return,
                    Ok(_) => {}
                }
            }
        };
        if tokio::time::timeout(GOODBYE, said).await.is_err() {
            tracing::warn!(robot = self.name(), "the broker did not take the goodbye");
        }
    }

    fn hear(&mut self, topic: &str, payload: &[u8]) {
        let name = topic.rsplit('/').next().unwrap_or(topic);
        if name == "instantActions" {
            self.note("in", name, || heard(payload));
            self.robot.on_instant_actions(payload);
            return;
        }
        self.orders_heard = self.orders_heard.wrapping_add(1);
        let every = self.robot.config().lose_order_every;
        if every > 0 && self.orders_heard.is_multiple_of(every) {
            tracing::info!(robot = self.name(), "an order message is lost");
            self.note("lost", name, || heard(payload));
            return;
        }
        self.note("in", name, || heard(payload));
        self.robot.on_order(payload);
    }

    /// Sends what is due.
    fn speak(&mut self, client: &AsyncClient) -> Result<(), String> {
        if self.robot.take_factsheet_wanted() {
            self.send_factsheet(client)?;
        }
        let shortest = self.robot.config().minimum_state_interval_s;
        let interval = self.robot.config().state_interval_s.max(shortest);
        let silent_for = |s: f64| {
            let sent = self.sent.as_ref();
            sent.is_none_or(|(_, at)| at.elapsed().as_secs_f64() >= s)
        };
        let (due, may) = (silent_for(interval), silent_for(shortest));
        let changed = || {
            let events = self.robot.events();
            self.sent.as_ref().is_none_or(|(last, _)| *last != events)
        };
        if due || (may && changed()) || (may && self.robot.take_state_wanted()) {
            self.send_state(client)?;
        }
        Ok(())
    }

    fn send_state(&mut self, client: &AsyncClient) -> Result<(), String> {
        // Whatever asked for a state, this one answers it.
        let _ = self.robot.take_state_wanted();
        let events = self.robot.events();
        let id = next(&mut self.ids.state);
        let header = self.header(id);
        let state = self.robot.state(header, events.clone());
        self.publish(client, "state", &state)?;
        if self.sent.as_ref().is_none_or(|(last, _)| *last != events) {
            self.note("out", "state", || json!(state));
        }
        self.sent = Some((events, Instant::now()));
        Ok(())
    }

    fn send_factsheet(&mut self, client: &AsyncClient) -> Result<(), String> {
        let id = next(&mut self.ids.factsheet);
        let header = self.header(id);
        let sheet = factsheet(&header, self.robot.config());
        self.publish(client, "factsheet", &sheet)
    }

    fn publish(
        &self,
        client: &AsyncClient,
        name: &str,
        message: &impl Serialize,
    ) -> Result<(), String> {
        let (qos, retain) = match name {
            "connection" => (QoS::AtLeastOnce, true),
            "factsheet" => (QoS::AtMostOnce, true),
            _ => (QoS::AtMostOnce, false),
        };
        client
            .try_publish(
                self.robot.config().topic(name),
                qos,
                retain,
                encoded(message),
            )
            .map_err(|e| format!("{name}: {e}"))?;
        if name != "state" {
            self.note("out", name, || json!(message));
        }
        Ok(())
    }
}

/// `payload` as JSON, or as text where it is none.
fn heard(payload: &[u8]) -> Value {
    serde_json::from_slice(payload).unwrap_or_else(|_| json!(String::from_utf8_lossy(payload)))
}

/// The next `headerId` of a topic, the first one 0.
fn next(id: &mut u32) -> u32 {
    let now = *id;
    *id = id.wrapping_add(1);
    now
}

fn encoded(message: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(message).unwrap_or_else(|e| {
        tracing::error!("a message that is no JSON: {e}");
        Vec::new()
    })
}

/// Waits until `stop` is true or nobody can turn it so any more.
async fn stopped(stop: &mut watch::Receiver<bool>) {
    // An error is a sender gone, which stops the robot too.
    let _ = stop.wait_for(|stop| *stop).await;
}

//! The fleet link over the fleet's MQTT broker: the conduit topics of the
//! robot's tenant, protobuf payloads, mutual TLS when the robot holds a
//! certificate. See ADR-053.
//!
//! On every connection — the first, and each one after the broker dropped or the
//! fleet's standby took over — the robot subscribes again, announces this boot
//! and reports its state, both retained so a fleet that subscribes later still
//! reads them. A state frame goes out whenever what the robot does changes and at
//! least every [`STATE_HEARTBEAT`]: the fleet takes a robot it no longer hears for
//! lost. A frame that cannot go out at once is dropped, not queued; the next one
//! says what holds then.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use probe_fleet_interface_conduit::{
    STATE_HEARTBEAT, announce_topic, command_filters, init_topic, pb, robot_mqtt_options,
    state_topic, sync_topic,
};
use probe_robot::ActiveAlarms;
use probe_runtime::attachment_runtime::SharedSnapshot;
use probe_runtime::control_thread::{DutySample, MotionSample};
use prost::Message as _;
use rumqttc::{AsyncClient, Event, Packet, QoS};
use tokio::sync::watch;

use super::{Handover, Link, Observed};

/// How often the link looks for a change worth a state frame of its own.
const CHANGE_POLL: Duration = Duration::from_millis(100);

/// How long the link rests before dialling again when no broker answers.
const REDIAL_PAUSE: Duration = Duration::from_millis(500);

/// Where the fleet's brokers are and how to reach them.
#[derive(Debug, Clone)]
pub struct Brokers {
    /// `host:port` of each broker, tried in turn: a redundant fleet pair's two,
    /// of which only the active one opens its broker.
    pub addrs: Vec<(String, u16)>,
    /// The robot's mutual TLS; `None` speaks plaintext, which a fleet's broker
    /// takes only in a test build.
    pub tls: Option<Arc<rustls::ClientConfig>>,
}

impl Brokers {
    /// `CONDUIT_BROKER_ADDRS` (`host:port`, a redundant pair's two separated by
    /// commas), else `CONDUIT_BROKER_HOST` and `CONDUIT_BROKER_PORT` (default
    /// `127.0.0.1:1883`); mutual TLS from `PROBE_TLS_CA`, `PROBE_TLS_CLIENT_CERT`
    /// and `PROBE_TLS_CLIENT_KEY` when they are set. The conduit stand-in robot
    /// reads the same variables.
    ///
    /// # Errors
    /// An address that is not `host:port`, a list naming no broker, or TLS
    /// material that cannot be read.
    pub fn from_env() -> Result<Self, String> {
        let addrs = if let Ok(list) = std::env::var("CONDUIT_BROKER_ADDRS") {
            let addrs = list
                .split(',')
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(|a| parse_addr("CONDUIT_BROKER_ADDRS", a))
                .collect::<Result<Vec<_>, _>>()?;
            if addrs.is_empty() {
                return Err("CONDUIT_BROKER_ADDRS names no broker".to_owned());
            }
            addrs
        } else {
            let host =
                std::env::var("CONDUIT_BROKER_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
            let port = std::env::var("CONDUIT_BROKER_PORT")
                .unwrap_or_else(|_| "1883".to_owned())
                .parse()
                .map_err(|e| format!("CONDUIT_BROKER_PORT: {e}"))?;
            vec![(host, port)]
        };
        let tls = probe_tls::client_material()
            .map_err(|e| format!("fleet link TLS material: {e}"))?
            .map(|material| {
                probe_tls::rustls_client_config(&material)
                    .map_err(|e| format!("fleet link TLS client config: {e}"))
            })
            .transpose()?;
        Ok(Self { addrs, tls })
    }
}

fn parse_addr(var: &str, addr: &str) -> Result<(String, u16), String> {
    let (host, port) = addr
        .rsplit_once(':')
        .ok_or_else(|| format!("{var} `{addr}`: expected host:port"))?;
    let port = port.parse().map_err(|e| format!("{var} `{addr}`: {e}"))?;
    Ok((host.to_owned(), port))
}

/// What the link reads off the running robot.
#[derive(Debug, Clone)]
pub struct RobotFeed {
    pub motion: watch::Receiver<MotionSample>,
    pub duty: watch::Receiver<DutySample>,
    pub alarms: watch::Receiver<ActiveAlarms>,
    /// The transfer device's snapshot, whose load sensor the frame reports;
    /// `None` on a robot without one.
    pub transfer: Option<SharedSnapshot>,
}

impl RobotFeed {
    /// The state frame for what holds now.
    fn frame(&self, link: &Link) -> pb::RobotState {
        let alarms = *self.alarms.borrow();
        let seen = Observed {
            pose: self.motion.borrow().pose,
            duty: *self.duty.borrow(),
            alarms: &alarms,
            load: self.transfer.as_ref().map(|t| t.get().loaded),
        };
        link.state(&seen, wall_ms())
    }
}

/// The robot's wall clock, Unix ms, UTC.
fn wall_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// The link and the client it speaks through, shared by the tasks that serve it.
struct Seat {
    link: Mutex<Link>,
    client: AsyncClient,
    feed: RobotFeed,
}

impl Seat {
    fn link(&self) -> MutexGuard<'_, Link> {
        self.link.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Announces this boot and reports the state: what the robot does on every
    /// connection.
    async fn introduce(&self) {
        let robot = self.link().robot_id();
        let _ = self
            .client
            .subscribe_many(command_filters(robot).to_vec())
            .await;
        let announcement = self.link().announcement(wall_ms());
        let _ = self
            .client
            .publish(
                announce_topic(robot),
                QoS::AtLeastOnce,
                true,
                announcement.encode_to_vec(),
            )
            .await;
        self.report();
    }

    /// Reports the state now, without waiting on a full request queue.
    fn report(&self) -> pb::RobotState {
        let (robot, frame) = {
            let link = self.link();
            (link.robot_id(), self.feed.frame(&link))
        };
        let _ = self.client.try_publish(
            state_topic(robot),
            QoS::AtLeastOnce,
            true,
            frame.encode_to_vec(),
        );
        frame
    }

    fn on_init(&self, payload: &[u8]) {
        let taken = match pb::InitRobot::decode(payload) {
            Ok(init) => self.link().take_init(&init),
            Err(e) => Handover::Unreadable(e.to_string()),
        };
        match taken {
            Handover::Taken => {
                tracing::info!("fleet link: took the handover of this boot");
                self.report();
            }
            Handover::OtherBoot => tracing::debug!("fleet link: left a handover of another boot"),
            Handover::Unreadable(e) => tracing::warn!("fleet link: unreadable handover: {e}"),
        }
    }

    fn on_sync(&self, payload: &[u8]) {
        let taken = pb::SyncRobot::decode(payload).is_ok_and(|sync| self.link().take_sync(&sync));
        if !taken {
            tracing::debug!(
                "fleet link: left an update that is late, of another fleet run or unreadable"
            );
        }
    }
}

/// Starts the link: it dials the first broker and keeps the robot connected
/// for as long as the process runs.
///
/// # Errors
/// `brokers` names no broker.
pub fn spawn(link: Link, feed: RobotFeed, brokers: Brokers) -> Result<(), String> {
    let robot = link.robot_id();
    let tls = brokers.tls.clone();
    let options = move |addr: &(String, u16)| robot_mqtt_options(robot, addr, tls.as_ref());
    let first = brokers
        .addrs
        .first()
        .ok_or_else(|| "the fleet link names no broker".to_owned())?;
    let (client, mut eventloop) = AsyncClient::new(options(first), 32);
    let seat = Arc::new(Seat {
        link: Mutex::new(link),
        client,
        feed,
    });

    let beating = Arc::clone(&seat);
    tokio::spawn(async move {
        let mut beat = tokio::time::interval(STATE_HEARTBEAT);
        let mut poll = tokio::time::interval(CHANGE_POLL);
        let mut last = None;
        loop {
            tokio::select! {
                _ = beat.tick() => last = Some(beating.report()),
                _ = poll.tick() => {
                    let now = beating.feed.frame(&beating.link());
                    if last.as_ref().is_none_or(|last| changed(last, &now)) {
                        last = Some(beating.report());
                    }
                }
            }
        }
    });

    let init = init_topic(robot);
    let sync = sync_topic(robot);
    let addrs = brokers.addrs;
    tokio::spawn(async move {
        let mut next = 1 % addrs.len();
        loop {
            match eventloop.poll().await {
                Ok(Event::Incoming(Packet::ConnAck(_))) => {
                    tracing::info!("fleet link: connected");
                    seat.introduce().await;
                }
                Ok(Event::Incoming(Packet::Publish(p))) if p.topic == init => {
                    seat.on_init(&p.payload);
                }
                Ok(Event::Incoming(Packet::Publish(p))) if p.topic == sync => {
                    seat.on_sync(&p.payload);
                }
                Ok(_) => {}
                Err(e) => {
                    tracing::debug!("fleet link: broker unreachable: {e}");
                    if addrs.len() > 1 {
                        eventloop.mqtt_options = options(&addrs[next]);
                        next = (next + 1) % addrs.len();
                    }
                    tokio::time::sleep(REDIAL_PAUSE).await;
                }
            }
        }
    });
    Ok(())
}

/// Whether `now` says something `last` did not, beyond where the robot stands,
/// its clock and its battery, which the heartbeat carries.
fn changed(last: &pb::RobotState, now: &pb::RobotState) -> bool {
    let settled = |s: &pb::RobotState| pb::RobotState {
        x: 0.0,
        y: 0.0,
        theta: 0.0,
        wall_clock_ms: None,
        battery: None,
        ..s.clone()
    };
    settled(last) != settled(now)
}

#[cfg(test)]
mod tests;

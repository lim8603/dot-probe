//! What the seat keeps on the wire, whatever the robot does: which message goes out
//! before which, what a drop of the link loses and what waits it out, and how often
//! the robot is heard. A stand-in for the robot's side of the link copies these.

use prost::Message as _;
use rumqttc::{Packet, QoS};
use tokio::sync::watch;

use super::relay::Relay;
use super::*;
use crate::fleet_link::mqtt::{LinkEnding, watch_link};
use crate::kept_frontier::{FrontierFile, take_back};
use probe_fleet_interface::EMERGENCY_STOP;
use probe_fleet_interface_conduit::{
    MAX_PACKET_BYTES, ack_topic, announce_topic, cmd_topic, event_topic, interrupt_ack_topic,
    state_topic,
};
use probe_robot::ActiveAlarms;
use probe_robot::alarm::codes::{self, FLEET_LINK_LOST};

/// How long a test waits for what must come.
const PATIENCE: Duration = Duration::from_secs(30);

type Heard = mpsc::Receiver<(String, Vec<u8>)>;

/// The next message on `topic` that `wanted` takes, passing over the rest.
fn hear<M: prost::Message + Default>(
    hearing: &Heard,
    topic: &str,
    what: &str,
    wanted: impl Fn(&M) -> bool,
) -> M {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let (on, payload) = hearing
            .recv_timeout(left)
            .unwrap_or_else(|e| panic!("never heard {what}: {e}"));
        if on == topic {
            let heard = M::decode(payload.as_slice()).unwrap();
            if wanted(&heard) {
                return heard;
            }
        }
    }
}

/// Waits until `done`.
fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A drive from `A` to `B` of the layout `on`, as the fleet sends it.
fn drive(task: Uuid, mission: Uuid, on: &BundleNotice) -> pb::DispatchRequest {
    pb::DispatchRequest {
        task_id: task.to_string(),
        task_type: "navigate".into(),
        mission_id: mission.to_string(),
        attempt: 1,
        route: vec!["A".into(), "B".into()],
        layout: Some(pb::LayoutRef {
            map: on.map.clone(),
            hash: on.hash.clone(),
        }),
        ..pb::DispatchRequest::default()
    }
}

/// The task `event` says the robot ended, with why.
fn ended(event: &pb::RobotEvent) -> Option<(&str, &str)> {
    match &event.event {
        Some(pb::robot_event::Event::TaskFailed(f)) => Some((&f.task_id, &f.error)),
        _ => None,
    }
}

/// Where the first of `sent` that `wanted` takes stands.
fn place<T>(sent: &[T], what: &str, wanted: impl Fn(&T) -> bool) -> usize {
    sent.iter()
        .position(wanted)
        .unwrap_or_else(|| panic!("{what} was not sent"))
}

/// A robot started up on its broker through a relay, handed over by the fleet run
/// `e1` for its boot, on a layout whose `B` stands 100 m from it: a drive there
/// lasts as long as a test needs.
struct Linked {
    robot: Uuid,
    on: BundleNotice,
    port: u16,
    relay: Relay,
    link: LinkEnding,
    process: RobotProcess,
    /// The fleet's side, straight on the broker.
    fleet: rumqttc::AsyncClient,
    runtime: tokio::runtime::Runtime,
}

impl Linked {
    fn new() -> Self {
        let port = broker();
        let relay = Relay::to(port);
        let robot = Uuid::new_v4();
        let on = layout(100.0);
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (process, link) = {
            let _inside = runtime.enter();
            let (process, link) = process_and_link(robot, Some(&on), |_| {});
            let brokers = Brokers {
                addrs: vec![("127.0.0.1".to_owned(), relay.port)],
                tls: None,
            };
            let link = spawn(link, feed_of(&process, Keeps::default()), brokers).unwrap();
            (process, link)
        };
        runtime
            .block_on(process.send_command(ControlCommand::Initialize))
            .unwrap();
        started(&runtime, &process);
        let fleet = fleet_client(&runtime, port);
        let linked = Self {
            robot,
            on: on.0,
            port,
            relay,
            link,
            process,
            fleet,
            runtime,
        };
        until("the robot announced itself", || linked.announced_on(0));
        linked
    }

    fn overhear(&self, topics: &[&str]) -> Heard {
        overhear(&self.runtime, self.port, topics)
    }

    fn send(&self, topic: String, msg: &impl prost::Message) {
        self.runtime
            .block_on(
                self.fleet
                    .publish(topic, QoS::AtLeastOnce, false, msg.encode_to_vec()),
            )
            .unwrap();
    }

    /// Sends the robot a drive, which it answers whether it takes it or not.
    fn dispatch(&self) -> Uuid {
        let task = Uuid::new_v4();
        self.send(
            cmd_topic(self.robot),
            &drive(task, Uuid::new_v4(), &self.on),
        );
        task
    }

    /// Dispatches a drive and waits until the robot is 20 cm on its way: the task's
    /// worker, which looks every few milliseconds, has seen its path taken up by then.
    fn driving(&self) -> Uuid {
        let task = self.dispatch();
        let motion = &self.process.async_handle.motion_rx;
        until("the robot drives", || motion.borrow().pose.x > 0.2);
        task
    }

    /// Stops the robot by its own emergency stop, which ends the task it is on, and
    /// waits until its link has that ending.
    fn stop_itself(&self) {
        self.runtime
            .block_on(self.process.send_command(ControlCommand::EmergencyStop))
            .unwrap();
        until("the stop ended the task", || {
            self.link.seat.link().work().is_none()
        });
    }

    /// Cuts the link and waits until the robot found it down.
    fn cut(&self) {
        self.relay.cut();
        until("the robot found its link down", || {
            !*self.link.seat.up.borrow()
        });
    }

    /// The packets the robot sent on its connection number `connection`, from 0.
    fn sent_on(&self, connection: usize) -> Vec<Packet> {
        let said = self.relay.said();
        let Some(said) = said.get(connection) else {
            return Vec::new();
        };
        let mut stream = said.as_slice().into();
        std::iter::from_fn(|| Packet::read(&mut stream, MAX_PACKET_BYTES).ok()).collect()
    }

    fn announced_on(&self, connection: usize) -> bool {
        let topic = announce_topic(self.robot);
        self.sent_on(connection)
            .iter()
            .any(|p| published(p, &topic).is_some())
    }

    fn end(self) {
        self.runtime.block_on(self.process.shutdown()).unwrap();
    }
}

/// What `packet` publishes on `topic`, if it does.
fn published<'p>(packet: &'p Packet, topic: &str) -> Option<&'p [u8]> {
    match packet {
        Packet::Publish(p) if p.topic == topic => Some(p.payload.as_ref()),
        _ => None,
    }
}

/// Whether `packet` tells the fleet on `topic` that `task` ended.
fn tells_ending(packet: &Packet, topic: &str, task: &str) -> bool {
    published(packet, topic).is_some_and(|payload| {
        ended(&pb::RobotEvent::decode(payload).unwrap()).is_some_and(|(of, _)| of == task)
    })
}

/// Takes a robot's connection on `stream` until it ends: accepts it, acknowledges what
/// it subscribes to and tells `heard` every packet.
fn accept_robot(mut stream: std::net::TcpStream, heard: &mpsc::Sender<Packet>) {
    use std::io::{Read as _, Write as _};
    stream.write_all(&[0x20, 2, 0, 0]).unwrap();
    let mut said: Vec<u8> = Vec::new();
    let mut chunk = [0; 4096];
    while let Ok(count @ 1..) = stream.read(&mut chunk) {
        said.extend_from_slice(&chunk[..count]);
        let mut left = said.as_slice().into();
        while let Ok(packet) = Packet::read(&mut left, MAX_PACKET_BYTES) {
            if let Packet::Subscribe(asked) = &packet {
                let [high, low] = asked.pkid.to_be_bytes();
                let count = u8::try_from(asked.filters.len()).unwrap();
                let mut suback = vec![0x90, 2 + count, high, low];
                suback.resize(suback.len() + usize::from(count), 1);
                let _ = stream.write_all(&suback);
            }
            let _ = heard.send(packet);
        }
        said = left.to_vec();
    }
}

/// A broker that sends `last` once `go` says so and ends the connection with it, so a
/// robot reads both at once, then takes the robot's next dial. Returns its port and what
/// the robot sends on that second connection.
fn broker_ending_with(
    last: rumqttc::Publish,
    go: mpsc::Receiver<()>,
) -> (u16, mpsc::Receiver<Packet>) {
    use std::io::Write as _;
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (heard, hearing) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut first, _) = listener.accept().unwrap();
        let taken = first.try_clone().unwrap();
        std::thread::spawn(move || accept_robot(taken, &mpsc::channel().0));
        go.recv().unwrap();
        let mut bytes = [].as_slice().into();
        last.write(&mut bytes).unwrap();
        first.write_all(&bytes).unwrap();
        first.shutdown(std::net::Shutdown::Write).unwrap();

        let (second, _) = listener.accept().unwrap();
        accept_robot(second, &heard);
    });
    (port, hearing)
}

/// A dispatch that comes with the end of its connection is taken before the robot dials
/// again: the first frame on the next connection says it is on the task, so a fleet that
/// starts over never hears the robot free and gives the task to another.
#[test]
fn a_dispatch_read_with_the_connections_end_is_in_the_first_frame_of_the_next() {
    let robot = Uuid::new_v4();
    let on = layout(100.0);
    let task = Uuid::new_v4();
    let mut last = rumqttc::Publish::new(
        cmd_topic(robot),
        QoS::AtLeastOnce,
        drive(task, Uuid::new_v4(), &on.0).encode_to_vec(),
    );
    last.pkid = 1;
    let (go, gone) = mpsc::channel();
    let (port, hearing) = broker_ending_with(last, gone);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let process = robot_on(&runtime, robot, Some(&on), port);
    started(&runtime, &process);
    // Whatever the robot still does to start up is over.
    std::thread::sleep(Duration::from_millis(300));
    go.send(()).unwrap();

    let topic = state_topic(robot);
    let first = loop {
        let packet = hearing.recv_timeout(PATIENCE).expect("the robot is back");
        if let Some(frame) = published(&packet, &topic) {
            break pb::RobotState::decode(frame).unwrap();
        }
    };
    assert_eq!(first.executing_task, task.to_string());
    runtime.block_on(process.shutdown()).unwrap();
}

/// A state frame queued as the connection failed, after it gave up its queue and before the
/// link read as down, never reaches the next connection; an ending queued then does.
#[tokio::test(flavor = "multi_thread")]
async fn a_frame_queued_as_the_connection_failed_does_not_reach_the_next() {
    let robot = Uuid::new_v4();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (heard, hearing) = mpsc::channel();
    std::thread::spawn(move || accept_robot(listener.accept().unwrap().0, &heard));
    let options = rumqttc::MqttOptions::new(robot.to_string(), "127.0.0.1", port);
    let (client, mut eventloop) = rumqttc::AsyncClient::new(options, 32);
    let (state, ending) = (state_topic(robot), event_topic(robot));
    for topic in [&state, &ending, &state] {
        client
            .try_publish(topic, QoS::AtLeastOnce, false, "")
            .unwrap();
    }

    crate::fleet_link::mqtt::drop_late_frames(&mut eventloop, &client, &state);
    // The last the robot says, so nothing is left to come once it is heard.
    let last = "last";
    client
        .publish(last, QoS::AtLeastOnce, false, "")
        .await
        .unwrap();

    let said = tokio::spawn(async move { while eventloop.poll().await.is_ok() {} });
    let mut topics = Vec::new();
    while topics.last().is_none_or(|topic| topic != last) {
        let packet = hearing.recv_timeout(PATIENCE).expect("the robot speaks");
        if let Packet::Publish(p) = packet {
            topics.push(p.topic);
        }
    }
    said.abort();
    assert_eq!(topics, [ending.as_str(), last]);
}

/// A task's ending the robot made after it found its link down waits for the broker
/// and goes out first on the next connection, before the robot announces itself. What
/// the fleet sent meanwhile is lost: the robot never answers that dispatch.
#[test]
fn an_ending_made_off_the_broker_goes_out_first_and_a_dispatch_sent_meanwhile_never_arrives() {
    let linked = Linked::new();
    let (events, acks) = (event_topic(linked.robot), ack_topic(linked.robot));
    let commands = cmd_topic(linked.robot);
    let hearing = linked.overhear(&[&events]);
    let answers = linked.overhear(&[&acks]);
    let brokered = linked.overhear(&[&commands]);
    let task = linked.driving().to_string();
    hear(&answers, &acks, "the drive taken", |a: &pb::DispatchAck| {
        a.accepted && a.task_id == task
    });

    linked.cut();
    linked.stop_itself();
    let missed = linked.dispatch().to_string();
    hear(
        &brokered,
        &commands,
        "the dispatch on the broker",
        |d: &pb::DispatchRequest| d.task_id == missed,
    );
    linked.relay.mend();

    let event = hear(&hearing, &events, "the ending", |_: &pb::RobotEvent| true);
    assert_eq!(ended(&event), Some((task.as_str(), EMERGENCY_STOP)));
    until("the robot announced itself again", || {
        linked.announced_on(1)
    });
    let sent = linked.sent_on(1);
    let announce = announce_topic(linked.robot);
    let told = place(&sent, "the ending", |p| tells_ending(p, &events, &task));
    let introduced = place(&sent, "the announcement", |p| {
        published(p, &announce).is_some()
    });
    assert!(told < introduced, "ending {told}, announced {introduced}");

    // The robot answers every dispatch it hears, in order: with the next answer for
    // one sent now, the one sent while it was away never came.
    let now = linked.dispatch().to_string();
    let answer = hear(&answers, &acks, "an answer", |_: &pb::DispatchAck| true);
    assert_eq!(answer.task_id, now, "not {missed}, sent while it was away");
    linked.end();
}

/// A task's ending the robot sent on a link already silent, before it found it down,
/// is lost and not sent again; the state frames of the next connection still name it.
#[test]
fn an_ending_sent_on_a_silent_link_is_lost_and_the_next_frames_name_it() {
    let linked = Linked::new();
    let (events, states) = (event_topic(linked.robot), state_topic(linked.robot));
    let acks = ack_topic(linked.robot);
    let hearing = linked.overhear(&[&events]);
    let answers = linked.overhear(&[&acks]);
    let task = linked.driving().to_string();
    let told_on = |connection| {
        linked
            .sent_on(connection)
            .iter()
            .any(|p| tells_ending(p, &events, &task))
    };

    linked.relay.fade();
    linked.stop_itself();
    until("the ending went out on the silent link", || told_on(0));
    assert!(*linked.link.seat.up.borrow(), "not found down yet");
    linked.cut();
    linked.relay.mend();
    until("the robot announced itself again", || {
        linked.announced_on(1)
    });

    // The answer goes out behind all the robot had queued as it came back.
    let now = linked.dispatch().to_string();
    hear(&answers, &acks, "the answer", |a: &pb::DispatchAck| {
        a.task_id == now
    });
    assert!(!told_on(1), "the ending is not sent again");
    assert!(hearing.try_recv().is_err(), "the fleet never heard it");
    let named = linked.sent_on(1).iter().any(|p| {
        published(p, &states).is_some_and(|payload| {
            pb::RobotState::decode(payload)
                .unwrap()
                .last_failure
                .is_some_and(|f| f.task_id == task && f.error == EMERGENCY_STOP)
        })
    });
    assert!(named, "a frame of the new connection names the ending");
    linked.end();
}

/// A pause the fleet decided while the robot was off its broker stands the robot by
/// the handover after it, though that comes from the fleet run the robot already took
/// a handover from.
#[test]
fn a_handover_after_a_drop_pauses_the_robot_though_from_the_same_fleet_run() {
    let linked = Linked::new();
    let states = state_topic(linked.robot);
    linked.cut();
    linked.relay.mend();
    until("the robot announced itself again", || {
        linked.announced_on(1)
    });
    let frames = linked.overhear(&[&states]);
    linked.send(
        init_topic(linked.robot),
        &pb::InitRobot {
            robot_id: linked.robot.to_string(),
            boot_id: linked.link.seat.boot_id.clone(),
            fleet_epoch: "e1".into(),
            paused: true,
            ..pb::InitRobot::default()
        },
    );
    hear(
        &frames,
        &states,
        "the robot paused",
        |s: &pb::RobotState| s.paused,
    );
    linked.end();
}

/// On every connection the robot subscribes before it announces itself, and announces
/// itself again though it is the same boot. Its last state stays on the broker: one
/// who subscribes while the robot is away still reads it.
#[test]
fn a_robot_back_on_its_broker_announces_itself_again_and_its_last_state_stays_there() {
    let linked = Linked::new();
    let (announce, states) = (announce_topic(linked.robot), state_topic(linked.robot));
    let live = linked.overhear(&[&states]);
    hear(&live, &states, "a state", |_: &pb::RobotState| true);
    linked.cut();
    // The robot is away: what a subscriber hears now is what the broker kept.
    let late = linked.overhear(&[&states]);
    let kept = hear(&late, &states, "the kept state", |_: &pb::RobotState| true);
    assert_eq!(kept.boot_id, linked.link.seat.boot_id);
    linked.relay.mend();
    until("the robot announced itself again", || {
        linked.announced_on(1)
    });

    for connection in [0, 1] {
        let sent = linked.sent_on(connection);
        let subscribed = place(&sent, "the subscription", |p| {
            matches!(p, Packet::Subscribe(_))
        });
        let introduced = place(&sent, "the announcement of this boot", |p| {
            published(p, &announce).is_some_and(|payload| {
                pb::RobotAnnounce::decode(payload).unwrap().boot_id == linked.link.seat.boot_id
            })
        });
        assert!(
            subscribed < introduced,
            "connection {connection}: subscribed {subscribed}, announced {introduced}"
        );
    }
    linked.end();
}

/// A robot of which nothing changes still reports its state about every second: the
/// fleet takes one it no longer hears for lost.
#[test]
fn a_robot_that_does_nothing_new_still_reports_its_state_every_second() {
    let linked = Linked::new();
    let states = state_topic(linked.robot);
    let frames = linked.overhear(&[&states]);
    let next = || hear(&frames, &states, "a frame", |_: &pb::RobotState| true);
    let mut last = next();
    let end = Instant::now() + Duration::from_secs(5);
    let mut beats = 0;
    while Instant::now() < end {
        let now = next();
        if !changed(&last, &now) {
            beats += 1;
        }
        last = now;
    }
    // Loose, for a host that runs late.
    assert!(beats >= 3, "{beats} frames in 5 s that said nothing new");
    linked.end();
}

/// What waits on `eventloop`'s queue, topic and payload in the order it went in,
/// taken off it.
fn queued(eventloop: &mut rumqttc::EventLoop) -> Vec<(String, Vec<u8>)> {
    eventloop.clean();
    eventloop
        .pending
        .drain(..)
        .filter_map(|request| match request {
            rumqttc::Request::Publish(p) => Some((p.topic, p.payload.to_vec())),
            _ => None,
        })
        .collect()
}

/// The answer to a dispatch goes out before the state that shows the robot on the
/// task. When the task ends, at once by the fleet's emergency stop or by its cancel
/// once the robot stands, the state that says so goes out before the ending; the
/// ending an emergency stop makes goes out before the answer to that stop.
///
/// No heartbeat runs here: it looks on its own and may put a state ahead of an answer.
#[test]
fn an_answer_goes_out_before_the_state_it_led_to_and_an_ending_after_it() {
    for kind in [
        pb::InterruptKind::EmergencyStop,
        pb::InterruptKind::CancelTask,
    ] {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let robot = Uuid::new_v4();
        let on = layout(100.0);
        let (process, link) = {
            let _inside = runtime.enter();
            process_and_link(robot, Some(&on), |_| {})
        };
        runtime
            .block_on(process.send_command(ControlCommand::Initialize))
            .unwrap();
        started(&runtime, &process);
        let (seat, mut eventloop) = queued_seat(link, &process, 64);
        let (states, events) = (state_topic(robot), event_topic(robot));
        let state = |out: &(String, Vec<u8>)| {
            (out.0 == states).then(|| pb::RobotState::decode(out.1.as_slice()).unwrap())
        };

        let task = Uuid::new_v4();
        let dispatch = drive(task, Uuid::new_v4(), &on.0).encode_to_vec();
        let task = task.to_string();
        runtime.block_on(seat.on_dispatch(&dispatch));
        let out = queued(&mut eventloop);
        let answered = place(&out, "the answer", |s| s.0 == ack_topic(robot));
        let shown = place(&out, "the state on the task", |s| {
            state(s).is_some_and(|s| s.executing_task == task)
        });
        assert!(
            answered < shown,
            "{kind:?}: answer {answered}, state {shown}"
        );

        let interrupt = pb::InterruptRequest {
            request_id: Uuid::new_v4().to_string(),
            kind: kind.into(),
            task_id: task.clone(),
            attempt: 1,
            ..pb::InterruptRequest::default()
        };
        runtime.block_on(seat.on_interrupt(&interrupt.encode_to_vec()));
        let mut out = queued(&mut eventloop);
        let deadline = Instant::now() + PATIENCE;
        while !out.iter().any(|s| s.0 == events) {
            assert!(Instant::now() < deadline, "{kind:?}: the task never ended");
            std::thread::sleep(Duration::from_millis(10));
            out.extend(queued(&mut eventloop));
        }
        let shown = place(&out, "the state with the ending", |s| {
            state(s).is_some_and(|s| s.last_failure.is_some_and(|f| f.task_id == task))
        });
        let told = place(&out, "the ending", |s| s.0 == events);
        assert!(shown < told, "{kind:?}: state {shown}, ending {told}");
        let answered = place(&out, "the interrupt's answer", |s| {
            s.0 == interrupt_ack_topic(robot)
        });
        if kind == pb::InterruptKind::EmergencyStop {
            assert!(told < answered, "ending {told}, answer {answered}");
        }
        runtime.block_on(process.shutdown()).unwrap();
    }
}

/// A robot started up on a layout whose `B` stands 100 m from it, and its seat,
/// whose client never connects.
struct Standing {
    robot: Uuid,
    on: BundleNotice,
    process: RobotProcess,
    seat: Arc<Seat>,
    eventloop: rumqttc::EventLoop,
    runtime: tokio::runtime::Runtime,
}

impl Standing {
    fn new() -> Self {
        Self::with(|_| {})
    }

    /// A robot as `fit` leaves it before it starts up.
    fn with(fit: impl FnOnce(&mut Self)) -> Self {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let robot = Uuid::new_v4();
        let on = layout(100.0);
        let (process, link) = {
            let _inside = runtime.enter();
            process_and_link(robot, Some(&on), |_| {})
        };
        let (seat, eventloop) = queued_seat(link, &process, 64);
        let mut standing = Self {
            robot,
            on: on.0,
            process,
            seat,
            eventloop,
            runtime,
        };
        fit(&mut standing);
        standing.send(ControlCommand::Initialize);
        started(&standing.runtime, &standing.process);
        standing
    }

    fn send(&self, command: ControlCommand) {
        self.runtime
            .block_on(self.process.send_command(command))
            .unwrap();
    }

    /// The fleet's cancel of `task`, which the robot answers as taken.
    fn cancel(&mut self, task: Uuid) {
        let cancel = pb::InterruptRequest {
            request_id: Uuid::new_v4().to_string(),
            kind: pb::InterruptKind::CancelTask.into(),
            task_id: task.to_string(),
            attempt: 1,
            ..pb::InterruptRequest::default()
        };
        self.runtime
            .block_on(self.seat.on_interrupt(&cancel.encode_to_vec()));
    }

    /// Asks the robot `asked` under an id of its own, and returns the answer.
    fn asked(&mut self, mut asked: pb::InterruptRequest) -> pb::InterruptAck {
        asked.request_id = Uuid::new_v4().to_string();
        self.runtime
            .block_on(self.seat.on_interrupt(&asked.encode_to_vec()));
        queued(&mut self.eventloop)
            .into_iter()
            .filter(|(topic, _)| *topic == interrupt_ack_topic(self.robot))
            .map(|(_, payload)| pb::InterruptAck::decode(payload.as_slice()).unwrap())
            .find(|ack| ack.request_id == asked.request_id)
            .expect("an answer")
    }

    /// Waits until the seat told the fleet that `task` ended, and returns why.
    fn why_ended(&mut self, task: Uuid) -> String {
        let (events, task) = (event_topic(self.robot), task.to_string());
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            for (topic, payload) in queued(&mut self.eventloop) {
                if topic == events {
                    let event = pb::RobotEvent::decode(payload.as_slice()).unwrap();
                    let (of, why) = ended(&event).expect("an ending");
                    assert_eq!(of, task);
                    return why.to_owned();
                }
            }
            assert!(Instant::now() < deadline, "the task never ended");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn end(self) {
        self.runtime.block_on(self.process.shutdown()).unwrap();
    }
}

/// The robot judges a place a person gives by the pose its runtime has now.
#[test]
fn a_place_a_person_gives_is_set_against_the_robots_own_pose() {
    let mut robot = Standing::new();
    let map = robot.on.map.clone();
    let place = |x: f64, theta: f64| pb::InterruptRequest {
        kind: pb::InterruptKind::SetPose.into(),
        pose_x_m: Some(x),
        pose_y_m: Some(0.0),
        pose_theta_rad: Some(theta),
        pose_map: Some(map.clone()),
        ..pb::InterruptRequest::default()
    };
    assert!(robot.asked(place(0.5, 0.2)).accepted);
    let refused = robot.asked(place(3.0, 0.1));
    assert_eq!(
        (refused.reason.as_str(), refused.pose_off_mm),
        ("pose_too_far", Some(3_000))
    );
    assert_eq!(refused.pose_off_mrad, Some(100));
    let motion = robot.process.async_handle.motion_rx.clone();
    assert!(motion.borrow().pose.x.abs() < 1e-9, "it keeps to its own");
    robot.end();
}

/// Stopped by the fleet and released by it, the robot stands held, with no stop left,
/// and takes work without setting off; it drives on the fleet's resume. A stop with
/// another cause beside it is refused and stays.
#[test]
fn a_released_stop_leaves_the_robot_standing_until_a_resume() {
    use probe_robot::RobotFaultState;
    use probe_runtime::control_thread::DutySample;
    let mut robot = Standing::new();
    let ask = |robot: &mut Standing, kind: pb::InterruptKind| {
        let answer = robot.asked(pb::InterruptRequest {
            kind: kind.into(),
            ..pb::InterruptRequest::default()
        });
        (answer.accepted, answer.reason)
    };
    let becomes = |robot: &Standing, what: &str, is: fn(&DutySample) -> bool| {
        let duty = robot.process.async_handle.duty_rx.clone();
        until(what, || is(&duty.borrow()));
    };
    let taken = (true, String::new());

    assert_eq!(ask(&mut robot, pb::InterruptKind::EmergencyStop), taken);
    becomes(&robot, "stopped", |d| {
        d.fault == RobotFaultState::EmergencyStop
    });
    assert_eq!(ask(&mut robot, pb::InterruptKind::ReleaseStop), taken);
    becomes(&robot, "released", |d| {
        d.fault == RobotFaultState::None && d.held
    });
    let alarms = robot.process.async_handle.alarms_rx.clone();
    until("no stop is left", || {
        let raised = alarms.borrow();
        !raised.contains(codes::ESTOP_REQUESTED) && !raised.contains(codes::STOP_LATCHED)
    });

    // Work is judged by what the fleet was last told, and no heartbeat runs here.
    robot.seat.report();
    let dispatch = drive(Uuid::new_v4(), Uuid::new_v4(), &robot.on).encode_to_vec();
    robot.runtime.block_on(robot.seat.on_dispatch(&dispatch));
    becomes(&robot, "on the task", |d| d.task.is_some());
    std::thread::sleep(Duration::from_millis(500));
    let motion = robot.process.async_handle.motion_rx.clone();
    assert!(motion.borrow().pose.x.abs() < 1e-9, "nothing moves yet");
    assert_eq!(ask(&mut robot, pb::InterruptKind::Resume), taken);
    until("the robot drives", || motion.borrow().pose.x > 0.1);

    assert_eq!(ask(&mut robot, pb::InterruptKind::EmergencyStop), taken);
    let control = &robot.seat.feed.control;
    control.report_work_fault(probe_runtime::safety_thread::WorkFault::LegDeviated);
    becomes(&robot, "stopped by both", |d| d.stopped_by.is_some());
    assert_eq!(
        ask(&mut robot, pb::InterruptKind::ReleaseStop),
        (false, "fault".to_owned())
    );
    std::thread::sleep(Duration::from_millis(300));
    becomes(&robot, "stopped still", |d| {
        d.fault == RobotFaultState::EmergencyStop && !d.held
    });
    robot.end();
}

/// A robot stopped by its own emergency stop as its path starts ends the task by it,
/// though the path came and went before its watch first saw it in the runtime.
#[test]
fn a_stop_as_the_path_starts_ends_the_task_by_it() {
    let mut robot = Standing::new();
    let task = Uuid::new_v4();
    let dispatch = drive(task, Uuid::new_v4(), &robot.on).encode_to_vec();
    robot.runtime.block_on(async {
        robot.seat.on_dispatch(&dispatch).await;
        robot
            .process
            .send_command(ControlCommand::EmergencyStop)
            .await
            .unwrap();
    });
    assert_eq!(robot.why_ended(task), EMERGENCY_STOP);
    robot.end();
}

/// A cancel of a task whose path the runtime no longer holds, and whose end the
/// robot's own watch missed, still ends it: the runtime answers every cancel.
#[test]
fn a_cancel_ends_a_task_whose_path_ended_unheard() {
    let mut robot = Standing::new();
    let task = Uuid::new_v4();
    let dispatch = drive(task, Uuid::new_v4(), &robot.on);
    let taken = robot.seat.link().take_dispatch(
        &dispatch,
        &robot.seat.feed.duty.borrow(),
        &ActiveAlarms::NONE,
    );
    let crate::fleet_link::Dispatch::Take(job) = taken else {
        panic!("expected the task taken, got {taken:?}");
    };
    for command in super::super::path_commands(&job).into_iter().flatten() {
        robot.send(command);
    }
    robot.send(ControlCommand::EmergencyStop);
    let mut duty = robot.process.async_handle.duty_rx.clone();
    robot
        .runtime
        .block_on(async {
            let stopped = |d: &probe_runtime::control_thread::DutySample| {
                d.fault == probe_robot::RobotFaultState::EmergencyStop
            };
            tokio::time::timeout(PATIENCE, duty.wait_for(stopped)).await
        })
        .expect("the stop")
        .unwrap();
    // The watch hears only what comes from now on: the path's end is gone by.
    std::thread::sleep(Duration::from_millis(200));
    let events = robot.seat.feed.events.resubscribe();
    let working = robot
        .runtime
        .spawn(Arc::clone(&robot.seat).run(*job, true, events, None));
    robot.cancel(task);
    assert_eq!(robot.why_ended(task), CANCELLED);
    robot.runtime.block_on(working).unwrap();
    robot.end();
}

/// A cancel that finds the path just driven to its end, before its watch read so,
/// ends the task there: the robot, which answered the cancel as taken, goes on to
/// neither the door nor the equipment the route leads to.
#[test]
fn a_cancel_as_the_path_ends_keeps_the_robot_from_the_work_after_it() {
    use crate::fleet_link::tests::{
        Offer as _, docked, door, pick, ready, rf_protocol, row, task, through_doors,
    };
    use probe_robot::runtime::RuntimeEvent;
    let (doors_on, dock_on) = (row("f1"), docked("f1"));
    let doors = [door("door-1", "B", "C", "RF")];
    let past_a_door = through_doors(&["A", "B", "C", "D"], &doors, &doors_on.0);
    let at_a_port = pick(&task(1), Some(rf_protocol()), &dock_on.0);
    for (work, on, msg) in [
        ("a door", doors_on, past_a_door),
        ("equipment", dock_on, at_a_port),
    ] {
        let mut robot = Standing::new();
        let mut link = ready(&on);
        let job = match link.offer(&msg) {
            crate::fleet_link::Dispatch::Take(job) => *job,
            other => panic!("{work}: expected the task taken, got {other:?}"),
        };
        let task = job.run.task;
        *robot.seat.link() = link;
        robot.robot = robot.seat.robot();
        robot.cancel(task);
        assert!(
            robot.seat.link().on(job.run),
            "{work}: still driving, so the cancel waits on the runtime"
        );
        let (ends, events) = tokio::sync::broadcast::channel(8);
        ends.send(RuntimeEvent::NavigationCompleted {
            task_id: job.path_id,
        })
        .unwrap();
        robot
            .runtime
            .block_on(Arc::clone(&robot.seat).run(job, true, events, None));
        assert_eq!(robot.why_ended(task), CANCELLED, "{work}");
        robot.end();
    }
}

/// Has `robot` stand where it is in a dock its last work, of the slot `slot`, failed in with
/// the payload on its way, beside a PIO module that hears no equipment. Returns the work's step
/// and the dock.
fn left_in_a_dock(
    robot: &mut Standing,
    slot: Option<&str>,
) -> (
    probe_fleet_interface::equipment::EquipmentStep,
    crate::layout_store::Dock,
) {
    use crate::fleet_link::tests::{Offer as _, docked, pick, ready, rf_protocol, task};
    use crate::port_work::{DockingModel, PortWork, TransferSensing};
    use probe_device::PioCapability;
    use probe_device_pio_virtual::{Silent, VirtualPio};

    let on = docked("f1");
    let offer = pick(&task(1), Some(rf_protocol()), &on.0);
    let crate::fleet_link::Dispatch::Take(job) = ready(&on).offer(&offer) else {
        panic!("the pick is taken");
    };
    let (mut step, mut dock) = (job.equipment.unwrap(), job.dock.unwrap());
    step.slot = slot.map(str::to_owned);
    // Its contact node drawn under the robot.
    let at = robot.seat.feed.motion.borrow().pose;
    let (dx, dy) = (at.x - dock.into.x, at.y - dock.into.y);
    dock.entry = (dock.entry.0 + dx, dock.entry.1 + dy);
    for waypoint in [&mut dock.into, &mut dock.out] {
        (waypoint.x, waypoint.y) = (waypoint.x + dx, waypoint.y + dy);
    }
    let work = PortWork::start(&step, at, &dock, &DockingModel::default(), 0).unwrap();
    let left = work.unwrap().left_in_dock().expect("in the dock");

    let pio = VirtualPio::new("pio", PioCapability::RF | PioCapability::IR, 0, Silent);
    let config = probe_runtime::device_task::DeviceTaskConfig {
        device_id: "pio".into(),
        cycle_interval_ms: 10,
        reconnect: probe_runtime::device_task::ReconnectConfig::default(),
        auto_connect: true,
    };
    let handle = robot.process.attach_pio(pio, config).unwrap();
    let port = Arc::new(crate::fleet_link::mqtt::PortTools {
        pio: tokio::sync::Mutex::new(Some(handle)),
        set_up: None,
        set_up_door: None,
        charge: None,
        sensing: TransferSensing::default(),
        reader: None,
        after_charge: tokio::sync::watch::Sender::new(None),
        in_dock: Mutex::new(Some(left)),
        ended: std::sync::atomic::AtomicU64::new(0),
    });
    Arc::get_mut(&mut robot.seat)
        .expect("nobody else")
        .feed
        .port = Some(port);
    (step, dock)
}

/// Whether `robot` still knows of the dock its last work left it in.
fn knows_its_dock(robot: &Standing) -> bool {
    let port = robot.seat.feed.port.as_ref().unwrap();
    port.in_dock.lock().unwrap().is_some()
}

/// A robot in the dock its last work failed in knows of it for as long as it stands there: a
/// drive called back before it set off forgets nothing, nor does one that ends short of the way
/// out or on the contact node, and one that has driven out does.
#[test]
fn a_drive_called_back_before_it_set_off_leaves_the_robot_in_its_dock() {
    let mut stands = None;
    let mut robot = Standing::with(|robot| {
        let _ = left_in_a_dock(robot, None);
        let (at, motion) = watch::channel(*robot.seat.feed.motion.borrow());
        Arc::get_mut(&mut robot.seat)
            .expect("nobody else")
            .feed
            .motion = motion;
        stands = Some(at);
    });
    let stands = stands.expect("where the robot stands");
    let from = stands.borrow().pose;
    // The fleet knows the payload is where the sensors read it, and lets it go no further yet.
    let task = Uuid::new_v4();
    let held = pb::DispatchRequest {
        released_until: Some(0),
        ..drive(task, Uuid::new_v4(), &robot.on)
    };
    let port = Arc::clone(robot.seat.feed.port.as_ref().unwrap());
    port.in_dock.lock().unwrap().as_mut().unwrap().interrupted();
    robot
        .runtime
        .block_on(robot.seat.on_dispatch(&held.encode_to_vec()));
    if robot.seat.link().work().is_some_and(|on| !on.is_empty()) {
        robot.cancel(task);
        assert_eq!(robot.why_ended(task), CANCELLED);
    }
    assert!(knows_its_dock(&robot), "it never set off");
    for (out_m, completed, knows) in [
        (0.02, false, true),
        (0.3, false, true),
        (0.0, true, true),
        (2.0, true, false),
    ] {
        stands.send_modify(|motion| motion.pose.x = from.x - out_m);
        robot.seat.drove(from, completed);
        let case = format!("{out_m} m out, completed {completed}");
        assert_eq!(knows_its_dock(&robot), knows, "{case}");
    }
    robot.end();
}

/// The alarms of a transfer go on naming its slot, whatever the fleet offers the robot
/// meanwhile, and one that keeps the robot in the dock names the slot its payload hangs at.
#[test]
fn an_offer_does_not_have_the_alarms_name_another_slot() {
    use probe_robot::alarm::codes;
    let robot = Standing::with(|robot| drop(left_in_a_dock(robot, Some("left"))));
    let named = |code| robot.seat.feed.alarm_params.of(code).get("slot").cloned();
    robot.seat.alarms_name(Some("right"));
    let offer = pb::DispatchRequest {
        task_type: "no such work".into(),
        ..drive(Uuid::new_v4(), Uuid::new_v4(), &robot.on)
    };
    robot
        .runtime
        .block_on(robot.seat.on_dispatch(&offer.encode_to_vec()));
    let code = codes::TRANSFER_LOAD_MISMATCH;
    assert_eq!(named(code).as_deref(), Some("right"));
    let out = drive(Uuid::new_v4(), Uuid::new_v4(), &robot.on);
    robot
        .runtime
        .block_on(robot.seat.on_dispatch(&out.encode_to_vec()));
    assert_eq!(named(code).as_deref(), Some("left"));
    robot.end();
}

/// A payload in another slot than the work was for may have been moved as well: one whose sensor
/// reads otherwise than the fleet says keeps the robot in the dock, and the alarm names its slot.
/// A slot the fleet does not know of, or whose sensor cannot tell, does not.
#[test]
fn a_payload_astray_in_another_slot_keeps_the_robot_in_the_dock() {
    use crate::deck::{Deck, DeckSlot};
    use probe_runtime::attachment_runtime::{AttachmentEnds, SharedSnapshot};
    let snapshots = [(); 2].map(|()| SharedSnapshot::default());
    let robot = Standing::with(|robot| {
        let _ = left_in_a_dock(robot, Some("right"));
        let slots = ["left", "right"].into_iter().zip(&snapshots);
        let slots = slots.map(|(name, snapshot)| DeckSlot {
            name: Some(name.to_owned()),
            ends: AttachmentEnds::detached(
                probe_runtime::attachment_runtime::SharedRuntimeMode::default(),
                snapshot.clone(),
            ),
            senses_load: true,
        });
        let feed = &mut Arc::get_mut(&mut robot.seat).expect("nobody else").feed;
        feed.deck = Deck::new(slots.collect());
    });
    let reads = |slot: usize, loaded: Option<bool>| {
        let mut snapshot = snapshots[slot].get();
        snapshot.loaded = loaded;
        snapshots[slot].set(snapshot);
    };
    let left = {
        let port = robot.seat.feed.port.as_ref().unwrap();
        let mut left = port.in_dock.lock().unwrap();
        let left = left.as_mut().unwrap();
        // Known to be clear of the port in its own slot.
        left.set_off();
        left.clone()
    };
    let told = |state: pb::LoadState, laden: &[&str], unknown: &[&str]| pb::DispatchRequest {
        load: Some(pb::LoadAboard {
            state: state.into(),
            payloads: laden
                .iter()
                .map(|&slot| pb::AboardPayload {
                    payload: "tote".into(),
                    slot: slot.to_owned(),
                })
                .collect(),
            unknown_slots: unknown.iter().map(|&slot| slot.to_owned()).collect(),
        }),
        ..drive(Uuid::new_v4(), Uuid::new_v4(), &robot.on)
    };
    let (laden, unknown) = (pb::LoadState::Laden, pb::LoadState::Unknown);
    reads(1, Some(false));
    for (own, msg, stays) in [
        (Some(true), told(laden, &["left"], &[]), false),
        (Some(false), told(laden, &["left"], &[]), true),
        (None, told(laden, &["left"], &[]), false),
        (Some(true), told(pb::LoadState::Empty, &[], &[]), true),
        (Some(true), told(unknown, &[], &["left"]), false),
        (Some(false), told(unknown, &[], &["left", "right"]), false),
    ] {
        reads(0, own);
        let kept = robot.seat.stays_in_dock(&left, &msg).is_some();
        assert_eq!(kept, stays, "left reads {own:?}, told {:?}", msg.load);
    }
    reads(0, Some(false));
    let out = told(laden, &["left"], &[]);
    robot
        .runtime
        .block_on(robot.seat.on_dispatch(&out.encode_to_vec()));
    assert!(
        robot.seat.link().work().is_none_or(|on| on.is_empty()),
        "refused"
    );
    let named = &robot
        .seat
        .feed
        .alarm_params
        .of(codes::TRANSFER_LOAD_MISMATCH);
    assert_eq!(named.get("slot").map(String::as_str), Some("left"));
    robot.end();
}

/// A charge in the dock that ends before it is done, here as people take the robot over, has the
/// module listen again to the port a payload may hang at, as one that is done does.
#[test]
fn after_a_charge_stopped_early_the_port_the_payload_hangs_at_is_heard_again() {
    use crate::fleet_link::tests::{Offer as _, docked, pick, ready, rf_protocol, task};
    let mut at = None;
    let robot = Standing::with(|robot| {
        at = Some(left_in_a_dock(robot, None));
        let taken_over = probe_runtime::control_thread::DutySample {
            mode: probe_robot::RobotModeState::Manual,
            ..*robot.seat.feed.duty.borrow()
        };
        let seat = Arc::get_mut(&mut robot.seat).expect("nobody else");
        seat.feed.duty = watch::channel(taken_over).1;
    });
    let (mut charge, dock) = at.expect("the dock");
    let body = probe_world::protocol::seeded_body(
        probe_world::seeded::SOLUTION_MIGRATIONS,
        "Probe standard charger",
    );
    let mut protocol = rf_protocol();
    protocol.body = body.unwrap();
    (charge.direction, charge.protocol) = (None, Some(protocol));
    charge.comm_id = Some("CHG001".into());
    let on = docked("f1");
    let mut link = ready(&on);
    let offer = pick(&task(1), Some(rf_protocol()), &on.0);
    let crate::fleet_link::Dispatch::Take(job) = link.offer(&offer) else {
        panic!("a job to work on");
    };
    *robot.seat.link() = link;
    let ended = robot
        .runtime
        .block_on(robot.seat.work_at_port(&job, &charge, &dock));
    assert_eq!(ended.unwrap_err().error, CANCELLED);
    let port = robot.seat.feed.port.as_ref().unwrap();
    let left = port.in_dock.lock().unwrap().clone().expect("in the dock");
    assert!(!left.is_unheard(), "the module is not back at the port");
    robot.end();
}

/// A door the route begins at talks over the same module: called off before it, the robot stands
/// in the dock still and hears its port again.
#[test]
fn after_a_door_called_off_the_port_the_payload_hangs_at_is_heard_again() {
    use crate::fleet_link::tests::{Offer as _, door, ready, row, through_doors};
    let mut robot = Standing::with(|robot| drop(left_in_a_dock(robot, None)));
    let on = row("f1");
    let mut link = ready(&on);
    let route = through_doors(&["B", "C", "D"], &[door("door-1", "B", "C", "RF")], &on.0);
    let crate::fleet_link::Dispatch::Take(job) = link.offer(&route) else {
        panic!("the drive is taken");
    };
    *robot.seat.link() = link;
    robot.robot = robot.seat.robot();
    let (run, task) = (job.run, job.run.task);
    let port = Arc::clone(robot.seat.feed.port.as_ref().unwrap());
    let unheard = || port.in_dock.lock().unwrap().as_ref().unwrap().is_unheard();
    let seat = Arc::clone(&robot.seat);
    let passing = robot.runtime.spawn(async move {
        let mut place = super::super::Place::at(seat.feed.motion.borrow().pose);
        seat.pass_doors(run, &job, &mut place, &mut None).await
    });
    until("the module talks to the door", unheard);
    robot.cancel(task);
    let ended = robot.runtime.block_on(passing).unwrap();
    assert_eq!(ended.unwrap_err().error, CANCELLED);
    assert!(knows_its_dock(&robot));
    assert!(!unheard(), "the module is not back at the port");
    robot.end();
}

/// Out of the dock, the robot no longer listens to its port. Lines the module holds up to other
/// equipment, as to a door the robot failed in, are not that port's and stay as they are.
#[test]
fn a_dock_left_behind_lowers_no_lines_of_a_door() {
    use probe_runtime::pio_binding::PioCommand;
    let robot = Standing::with(|robot| drop(left_in_a_dock(robot, None)));
    let port = Arc::clone(robot.seat.feed.port.as_ref().unwrap());
    let left = port.in_dock.lock().unwrap().clone().expect("in the dock");
    for elsewhere in [true, false] {
        let mut now = left.clone();
        if elsewhere {
            now.heard_elsewhere();
        }
        *port.in_dock.lock().unwrap() = Some(now);
        let asked = |command: Option<PioCommand>| {
            let mut pio = robot.runtime.block_on(port.pio.lock());
            let pio = pio.as_mut().unwrap();
            if let Some(command) = command {
                pio.command(command);
            }
            pio.asked()
        };
        let lines = 1;
        let up = asked(Some(PioCommand {
            peer: left.peer(),
            lines,
        }));
        robot.seat.leave_dock();
        assert!(!knows_its_dock(&robot));
        assert_eq!(asked(None) == up, elsewhere, "talks elsewhere {elsewhere}");
    }
    robot.end();
}

/// Once a person has reset the robot, its module listens to the port a payload may hang at
/// again, though work at another had it talk elsewhere since.
#[test]
fn after_a_reset_the_port_the_payload_hangs_at_is_heard_again() {
    use probe_robot::RobotFaultState;
    let robot = Standing::with(|robot| drop(left_in_a_dock(robot, None)));
    let port = Arc::clone(robot.seat.feed.port.as_ref().unwrap());
    let mut left = port.in_dock.lock().unwrap();
    left.as_mut().unwrap().heard_elsewhere();
    drop(left);
    {
        let _inside = robot.runtime.enter();
        robot.seat.lower_after_reset();
    }
    let mut duty = robot.process.async_handle.duty_rx.clone();
    let mut until = |fault: RobotFaultState| {
        let seen = duty.wait_for(|duty| duty.fault == fault);
        let seen = robot
            .runtime
            .block_on(async { tokio::time::timeout(PATIENCE, seen).await.map(drop) });
        seen.expect("the fault");
    };
    robot.send(ControlCommand::EmergencyStop);
    until(RobotFaultState::EmergencyStop);
    assert!(port.in_dock.lock().unwrap().as_ref().unwrap().is_unheard());
    robot.send(ControlCommand::ClearEmergencyStop { through: None });
    until(RobotFaultState::None);
    let deadline = Instant::now() + PATIENCE;
    while port.in_dock.lock().unwrap().as_ref().unwrap().is_unheard() {
        assert!(Instant::now() < deadline, "never heard again");
        std::thread::sleep(Duration::from_millis(10));
    }
    robot.end();
}

/// The mission of a dispatch is handed to the disk before the fleet hears it taken.
/// The answer waits here on a request queue that is full and never drained.
#[test]
fn a_mission_taken_is_kept_before_the_fleet_hears_the_answer() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot = Uuid::new_v4();
    let on = layout(100.0);
    let dir = std::env::temp_dir().join(format!("probe-kept-before-answer-{robot}"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = FrontierFile::in_dir(&dir);
    let (process, seat, _eventloop) = {
        let _inside = runtime.enter();
        let (process, mut link) = process_and_link(robot, Some(&on), |_| {});
        let mut feed = feed_of(&process, Keeps::default());
        feed.kept = Some(Arc::new(take_back(file.clone(), &mut link, |_| {})));
        let (seat, eventloop) = queued_seat_on(link, feed, 1);
        (process, seat, eventloop)
    };
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    seat.client
        .try_publish("filler", QoS::AtMostOnce, false, Vec::<u8>::new())
        .unwrap();

    let mission = Uuid::new_v4();
    let dispatch = drive(Uuid::new_v4(), mission, &on.0).encode_to_vec();
    let answering = runtime.spawn({
        let seat = Arc::clone(&seat);
        async move { seat.on_dispatch(&dispatch).await }
    });
    until("the mission is on the disk", || {
        file.load()
            .ok()
            .flatten()
            .is_some_and(|kept| kept.executing_mission == mission.to_string())
    });
    assert!(
        !answering.is_finished(),
        "the answer still waits on the request queue"
    );
    answering.abort();
    runtime.block_on(process.shutdown()).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A link down for less than three seconds raises no alarm, however soon it drops
/// again; down for longer it raises `FLEET_LINK_LOST`, lowered once the link is back.
///
/// The watch runs on a paused clock, and the safety loop that raises the alarm on the
/// real one.
#[test]
fn a_link_down_for_less_than_three_seconds_raises_no_alarm() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let process = {
        let _inside = runtime.enter();
        process_and_link(Uuid::new_v4(), None, |_| {}).0
    };
    let control = process.async_handle.sender();
    // Raises another alarm after what the watch said and waits for it: the safety loop
    // has read the watch's word by then.
    let raised = || {
        control.set_host_memory(Some(probe_robot::AlarmGrade::Danger));
        memory_alarm_standing(&process, true);
        let raised = control.standing_now().contains(FLEET_LINK_LOST);
        control.set_host_memory(None);
        memory_alarm_standing(&process, false);
        raised
    };
    let paused = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    paused.block_on(async {
        let (up, seen) = watch::channel(true);
        tokio::spawn(watch_link(seen, control.clone()));
        let after = |ms| tokio::time::sleep(Duration::from_millis(ms));
        after(1).await;
        for drop in 1..=2 {
            up.send_replace(false);
            after(2_900).await;
            assert!(!raised(), "drop {drop}: down 2.9 s");
            up.send_replace(true);
            after(100).await;
        }
        up.send_replace(false);
        after(3_100).await;
        assert!(raised(), "down 3.1 s");
        up.send_replace(true);
        after(1).await;
        assert!(!raised(), "back");
    });
    runtime.block_on(process.shutdown()).unwrap();
}

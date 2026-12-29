//! What a robot is told as the fleet's stops change faster than it hears or reports.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, DispatchReceipt, FleetInterfacePort, InitRobot,
    RobotAnnounce, RobotRunState, RobotStateUpdated, RobotTaskEvent, TaskSpec, capability,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;

use super::*;
use crate::estop_latch::{LatchCause, Person, StopScope, StoppedBy, Stored};
use crate::mission::{Mission, MissionSpec};
use crate::runtime::Command;
use crate::session::RobotSession;
use crate::task::{Task, TaskDag};

type Answer = Result<AdapterAck, AdapterError>;

/// All that a robot was sent, in order, but for its work.
type Sent = Arc<Mutex<Vec<String>>>;

/// A robot that takes all it is sent and says only what the test has it say. It answers the
/// work it is sent when the test does.
struct Quiet {
    id: Uuid,
    caps: Capabilities,
    sent: Sent,
    asked: Arc<Mutex<Vec<Sender<Answer>>>>,
    states: Mutex<Option<Receiver<RobotStateUpdated>>>,
    events: Mutex<Option<Receiver<RobotTaskEvent>>>,
    announces: Mutex<Option<Receiver<RobotAnnounce>>>,
}

impl FleetInterfacePort for Quiet {
    fn adapter_id(&self) -> Uuid {
        self.id
    }
    fn robot_id(&self) -> Uuid {
        self.id
    }
    fn capabilities(&self) -> &Capabilities {
        &self.caps
    }
    fn subscribe_state(&self) -> Receiver<RobotStateUpdated> {
        self.states.lock().unwrap().take().expect("taken once")
    }
    fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
        self.events.lock().unwrap().take().expect("taken once")
    }
    fn subscribe_announce(&self) -> Option<Receiver<RobotAnnounce>> {
        self.announces.lock().unwrap().take()
    }
    fn dispatch(&mut self, _task: &TaskSpec) -> Answer {
        unreachable!("the port sends ahead")
    }
    fn send_dispatch(&mut self, _task: &TaskSpec) -> DispatchReceipt {
        let (tx, rx) = channel();
        self.asked.lock().unwrap().push(tx);
        DispatchReceipt::due(rx, clock::now() + Duration::from_mins(1))
    }
    fn interrupt(&mut self, interrupt: &Interrupt) -> Answer {
        self.sent.lock().unwrap().push(format!("{interrupt:?}"));
        Ok(AdapterAck::Accepted)
    }
    fn release_stop(&mut self) -> Result<ReleaseReceipt, AdapterError> {
        self.sent.lock().unwrap().push("ReleaseStop".to_owned());
        Ok(ReleaseReceipt::answered(ReleaseAnswer::Taken))
    }
    fn init(&mut self, init: &InitRobot) -> Answer {
        let said = format!("init stop={} paused={}", init.emergency_stop, init.paused);
        self.sent.lock().unwrap().push(said);
        Ok(AdapterAck::Accepted)
    }
}

/// A fleet of one [`Quiet`] robot.
struct Floor {
    fleet: FleetRuntime,
    robot: Uuid,
    sent: Sent,
    asked: Arc<Mutex<Vec<Sender<Answer>>>>,
    states: Sender<RobotStateUpdated>,
    announces: Sender<RobotAnnounce>,
    _events: Sender<RobotTaskEvent>,
}

impl Floor {
    fn new() -> Self {
        let mut fleet = FleetRuntime::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(RouteGraph::default())),
            Box::new(BasicTrafficManager::new()),
        );
        let robot = Uuid::new_v4();
        let (states, states_rx) = channel();
        let (events, events_rx) = channel();
        let (announces, announces_rx) = channel();
        let (sent, asked) = (Sent::default(), Arc::default());
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let port = Quiet {
            id: robot,
            caps,
            sent: Arc::clone(&sent),
            asked: Arc::clone(&asked),
            states: Mutex::new(Some(states_rx)),
            events: Mutex::new(Some(events_rx)),
            announces: Mutex::new(Some(announces_rx)),
        };
        fleet.register_robot(RobotSession::new(Box::new(port)));
        Self {
            fleet,
            robot,
            sent,
            asked,
            states,
            announces,
            _events: events,
        }
    }

    fn says(&self, fault: RobotFaultState, paused: bool) {
        let mut state = RobotStateUpdated::new(self.robot, 0.0, 0.0, 0.0, RobotRunState::Idle);
        state.fault = fault;
        state.paused = paused;
        self.states.send(state).unwrap();
    }

    fn announces(&self) {
        let announce = RobotAnnounce {
            unsaid: Vec::new(),
            robot_id: self.robot,
            boot_id: "boot-1".to_owned(),
            software_version: "1.0.0".to_owned(),
            contract_version: 1,
            model: "m".to_owned(),
            capabilities: vec![capability::NAVIGATION.to_owned()],
            load_types: None,
            announced_at_ms: 0,
            drive: None,
            hardware: None,
            software_features: Vec::new(),
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: Vec::new(),
        };
        self.announces.send(announce).unwrap();
    }

    async fn pass(&mut self, time: Duration) {
        let until = clock::now() + time;
        while clock::now() < until {
            tokio::time::sleep(Duration::from_millis(100)).await;
            self.fleet.tick().await;
        }
    }

    /// Has the robot sent work whose answer it owes, behind which all else waits.
    async fn owes_an_answer(&mut self) {
        let task = Task::new("navigate").with_capability(capability::NAVIGATION);
        let dag = TaskDag::new(vec![task]).unwrap();
        let mission = Mission::new(MissionSpec::new("m"), dag);
        self.fleet.submit_mission(mission).unwrap();
        self.pass(Duration::from_secs(1)).await;
        assert_eq!(self.asked.lock().unwrap().len(), 1);
    }

    fn answers(&self) {
        let asked = self.asked.lock().unwrap().remove(0);
        asked.send(Ok(AdapterAck::Accepted)).unwrap();
    }

    fn stop(&self) {
        let latch = self.fleet.estop_latch();
        let (cause, by) = (LatchCause::RobotStoppedByPerson, StoppedBy::unknown());
        latch.stop(StopScope::Robot(self.robot), cause, by);
    }

    fn release(&self) {
        let released = self.fleet.estop_latch().release(None, admin());
        released.expect("a stop in force");
    }

    fn resume(&self) {
        let resumed = self.fleet.estop_latch().resume(admin());
        resumed.expect("a stop released");
    }

    fn handovers(&self) -> Vec<String> {
        let sent = self.sent.lock().unwrap();
        let handovers = sent.iter().filter(|sent| sent.starts_with("init"));
        handovers.cloned().collect()
    }
}

fn admin() -> Person {
    Person {
        sub: "u1".to_owned(),
        role: "Administrator".to_owned(),
    }
}

const A_WHILE: Duration = Duration::from_secs(1);

/// A handover waits behind an answer the robot owes, and the fleet's stop is released
/// meanwhile: as it goes out it does not let the robot go, which stands until the resume.
#[tokio::test(start_paused = true)]
async fn a_handover_that_waited_does_not_let_a_released_robot_go() {
    let mut floor = Floor::new();
    floor.says(RobotFaultState::None, false);
    floor.owes_an_answer().await;
    floor.announces();
    floor.pass(A_WHILE).await;
    floor.stop();
    floor.pass(A_WHILE).await;
    floor.release();
    floor.answers();
    floor.pass(A_WHILE).await;
    assert_eq!(floor.handovers()[0], "init stop=false paused=true");
}

/// A handover written under a stop goes out once that is over: it does not stop the robot
/// again, which nobody would release.
#[tokio::test(start_paused = true)]
async fn a_handover_that_waited_does_not_stop_a_resumed_robot_again() {
    let mut floor = Floor::new();
    floor.says(RobotFaultState::None, false);
    floor.owes_an_answer().await;
    floor.stop();
    floor.announces();
    floor.pass(A_WHILE).await;
    floor.release();
    floor.pass(A_WHILE).await;
    floor.resume();
    floor.answers();
    floor.pass(A_WHILE).await;
    let handed = floor.handovers();
    assert!(!handed.is_empty());
    assert!(!handed.iter().any(|init| init.contains("stop=true")));
}

/// A robot that a run before this one resumed announces itself before it says how it stands:
/// what holds it is not known, so the handover does not let go of it.
#[tokio::test(start_paused = true)]
async fn a_handover_before_the_first_report_does_not_let_a_resumed_robot_go() {
    let mut floor = Floor::new();
    let stored = Stored {
        owed: vec![floor.robot],
        ..Stored::default()
    };
    floor.fleet.estop_latch().restore(stored);
    floor.announces();
    floor.pass(A_WHILE).await;
    let handed = floor.handovers();
    assert!(!handed.iter().any(|init| init.ends_with("paused=false")));
}

/// The fleet releases and resumes before the robot's report of the stop is in: the last it
/// said, free of any stop, is from before the stop and does not count.
#[tokio::test(start_paused = true)]
async fn a_report_from_before_the_stop_does_not_end_the_resume() {
    let mut floor = Floor::new();
    floor.says(RobotFaultState::None, false);
    floor.pass(A_WHILE).await;
    floor.stop();
    floor.pass(Duration::from_millis(300)).await;
    floor.release();
    floor.resume();
    floor.pass(Duration::from_millis(500)).await;
    floor.says(RobotFaultState::EmergencyStop, false);
    floor.pass(Duration::from_secs(3)).await;
    let sent = floor.sent.lock().unwrap().clone();
    assert!(sent.contains(&"ReleaseStop".to_owned()), "{sent:?}");
}

/// A robot was let on just before the fleet stopped it, and the word waits behind an answer
/// it owes: it does not go out under the stop. The stored stops not being read yet is no
/// stop: every robot under way would stand each time a fleet starts.
#[tokio::test(start_paused = true)]
async fn a_release_that_waited_does_not_let_a_stopped_robot_on() {
    for (stop, goes_out) in [(true, false), (false, true)] {
        let mut floor = Floor::new();
        floor.says(RobotFaultState::None, false);
        floor.owes_an_answer().await;
        let release = Interrupt::Release {
            task_id: Uuid::new_v4(),
            attempt: 1,
            revision: 1,
            released_until: 3,
            released_beyond_mm: 0,
            route_hash: String::new(),
        };
        let queue = &floor.fleet.handles[0].command_tx;
        queue.send(Command::Traffic(1, release)).await.unwrap();
        if stop {
            floor.stop();
        } else {
            floor.fleet.estop_latch().await_stored();
        }
        floor.answers();
        floor.pass(A_WHILE).await;
        let sent = floor.sent.lock().unwrap().clone();
        let released = sent.iter().any(|sent| sent.starts_with("Release {"));
        assert_eq!(released, goes_out, "{sent:?}");
    }
}

/// Work decided just before the fleet stopped its robot does not go out to it under the stop.
/// It is not lost, nor taken for work the robot refused or may have: it goes out once the
/// stop is over.
#[tokio::test(start_paused = true)]
async fn work_that_waited_goes_out_only_once_the_stop_is_over() {
    let mut floor = Floor::new();
    floor.says(RobotFaultState::None, false);
    floor.pass(A_WHILE).await;
    let task = Task::new("navigate").with_capability(capability::NAVIGATION);
    let dag = TaskDag::new(vec![task]).unwrap();
    let mission = Mission::new(MissionSpec::new("m"), dag);
    floor.fleet.submit_mission(mission).unwrap();
    let latch = floor.fleet.estop_latch();
    {
        let mut tick = std::pin::pin!(floor.fleet.tick());
        tokio::select! {
            biased;
            _ = &mut tick => panic!("the tick waits for the robot's answer"),
            () = std::future::ready(()) => {}
        }
        let (cause, by) = (LatchCause::RobotStoppedByPerson, StoppedBy::unknown());
        latch.stop(StopScope::Robot(floor.robot), cause, by);
        tick.await;
    }
    floor.pass(A_WHILE).await;
    assert!(
        floor.asked.lock().unwrap().is_empty(),
        "sent under the stop"
    );
    floor.release();
    floor.pass(A_WHILE).await;
    floor.resume();
    floor.pass(A_WHILE).await;
    assert_eq!(floor.asked.lock().unwrap().len(), 1, "it goes out");
}

//! A robot interface the test drives by hand: it injects state reports and task
//! events, and reads back what the fleet dispatched and which interrupts it sent.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, FleetInterfacePort, Interrupt, LinkSample,
    RobotRunState, RobotStateUpdated, RobotTaskEvent, TaskSpec,
};
use uuid::Uuid;

pub struct ScriptedPort {
    adapter_id: Uuid,
    robot_id: Uuid,
    caps: Capabilities,
    state_rx: Mutex<Option<Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<Receiver<RobotTaskEvent>>>,
    dispatched: Arc<Mutex<Vec<TaskSpec>>>,
    interrupts: Arc<Mutex<Vec<Interrupt>>>,
}

pub struct PortHandles {
    state_tx: Sender<RobotStateUpdated>,
    event_tx: Sender<RobotTaskEvent>,
    pub dispatched: Arc<Mutex<Vec<TaskSpec>>>,
    pub interrupts: Arc<Mutex<Vec<Interrupt>>>,
}

pub fn scripted_port(robot_id: Uuid, caps: Capabilities) -> (ScriptedPort, PortHandles) {
    let (state_tx, state_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let dispatched = Arc::new(Mutex::new(Vec::new()));
    let interrupts = Arc::new(Mutex::new(Vec::new()));
    let port = ScriptedPort {
        // Derived, not random: a run that is compared with another starts from
        // byte-identical inputs.
        adapter_id: Uuid::from_u128(robot_id.as_u128() ^ 0xFEED),
        robot_id,
        caps,
        state_rx: Mutex::new(Some(state_rx)),
        event_rx: Mutex::new(Some(event_rx)),
        dispatched: Arc::clone(&dispatched),
        interrupts: Arc::clone(&interrupts),
    };
    let handles = PortHandles {
        state_tx,
        event_tx,
        dispatched,
        interrupts,
    };
    (port, handles)
}

impl FleetInterfacePort for ScriptedPort {
    fn adapter_id(&self) -> Uuid {
        self.adapter_id
    }
    fn robot_id(&self) -> Uuid {
        self.robot_id
    }
    fn capabilities(&self) -> &Capabilities {
        &self.caps
    }
    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        self.dispatched.lock().unwrap().push(task.clone());
        Ok(AdapterAck::Accepted)
    }
    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        self.interrupts.lock().unwrap().push(interrupt.clone());
        Ok(AdapterAck::Accepted)
    }
    fn subscribe_state(&self) -> Receiver<RobotStateUpdated> {
        self.state_rx
            .lock()
            .unwrap()
            .take()
            .expect("subscribe_state called twice (exactly-once contract)")
    }
    fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
        self.event_rx
            .lock()
            .unwrap()
            .take()
            .expect("subscribe_events called twice (exactly-once contract)")
    }
}

impl PortHandles {
    /// Report the robot idle at `(x, y)` with `battery`.
    pub fn state(&self, robot_id: Uuid, x: f64, y: f64, battery: f64) {
        let mut state = RobotStateUpdated::new(robot_id, x, y, 0.0, RobotRunState::Idle);
        state.set_battery(battery);
        self.state_tx.send(state).unwrap();
    }
    /// Report the robot idle at `(x, y)`, fully charged, over `link`.
    pub fn state_over(&self, robot_id: Uuid, x: f64, y: f64, link: LinkSample) {
        let mut state = RobotStateUpdated::new(robot_id, x, y, 0.0, RobotRunState::Idle);
        state.set_battery(1.0);
        state.link = Some(link);
        self.state_tx.send(state).unwrap();
    }
    /// Report the robot idle at `(x, y)` listing `tasks` as completed, the only way
    /// a robot that reports progress on the state stream alone ends a task.
    pub fn state_completed(&self, robot_id: Uuid, x: f64, y: f64, tasks: &[Uuid]) {
        let mut state = RobotStateUpdated::new(robot_id, x, y, 0.0, RobotRunState::Idle);
        state.set_battery(1.0);
        state.completed_tasks = tasks.to_vec();
        self.state_tx.send(state).unwrap();
    }
    pub fn started(&self, robot_id: Uuid, task_id: Uuid) {
        self.event_tx
            .send(RobotTaskEvent::TaskStarted { robot_id, task_id })
            .unwrap();
    }
    pub fn completed(&self, robot_id: Uuid, task_id: Uuid) {
        self.event_tx
            .send(RobotTaskEvent::TaskCompleted { robot_id, task_id })
            .unwrap();
    }
    /// The first task the fleet dispatched to this robot.
    pub fn first_dispatched(&self) -> TaskSpec {
        self.dispatched.lock().unwrap()[0].clone()
    }
    /// The most recent task the fleet dispatched to this robot.
    pub fn last_task(&self) -> Uuid {
        self.dispatched
            .lock()
            .unwrap()
            .last()
            .expect("dispatched")
            .task_id
    }
    pub fn pause_count(&self) -> usize {
        self.interrupts
            .lock()
            .unwrap()
            .iter()
            .filter(|i| matches!(i, Interrupt::Pause))
            .count()
    }
}

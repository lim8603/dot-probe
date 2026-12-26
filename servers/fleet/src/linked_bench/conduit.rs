//! The fleet's port to one of our robots on the bench, in place of the broker
//! between them: the product's own messages and its own reading of the robot's.

use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use probe_fleet_interface::handover::{InitRobot, RobotAnnounce, SyncRobot};
use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, DispatchReceipt, FleetInterfacePort, Interrupt,
    PoseGiven, PoseReceipt, ReleaseReceipt, RobotStateUpdated, RobotTaskEvent, TaskSpec,
    capability,
};
use probe_fleet_interface_conduit::{
    DISPATCH_ACK_TIMEOUT, DispatchAcks, PoseReplies, ReleaseReplies, ReportStreams, awaits_ack,
    init_to_pb, sync_to_pb, to_pb_dispatch, to_pb_interrupt,
};
use uuid::Uuid;

use super::robot::Body;
use crate::clock;

/// One publish on the robot's topic `/tenants/{robot}/conduit/{leaf}`.
pub(super) struct Message {
    pub(super) leaf: &'static str,
    pub(super) payload: Vec<u8>,
}

/// Good for the fleet run it was opened for.
pub(super) struct ConduitPort {
    owner: Uuid,
    robot: Uuid,
    body: Arc<Mutex<Body>>,
    seat: u64,
    capabilities: Capabilities,
    acks: DispatchAcks,
    pose_replies: PoseReplies,
    release_replies: ReleaseReplies,
    state_rx: Mutex<Option<Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<Receiver<RobotTaskEvent>>>,
    announce_rx: Mutex<Option<Receiver<RobotAnnounce>>>,
}

impl ConduitPort {
    pub(super) fn new(
        robot: Uuid,
        body: Arc<Mutex<Body>>,
        seat: u64,
        streams: ReportStreams,
    ) -> Self {
        let mut capabilities = Capabilities::new();
        capabilities.add(capability::NAVIGATION);
        capabilities.add(capability::FULL_FIDELITY_STATE);
        Self {
            owner: Uuid::new_v4(),
            robot,
            body,
            seat,
            capabilities,
            acks: streams.acks,
            pose_replies: streams.pose_replies,
            release_replies: streams.release_replies,
            state_rx: Mutex::new(Some(streams.state)),
            event_rx: Mutex::new(Some(streams.event)),
            announce_rx: Mutex::new(Some(streams.announce)),
        }
    }

    /// Lets `act` at the robot; [`AdapterError::NotConnected`] once the run is over.
    fn at_robot<T>(&self, act: impl FnOnce(&mut Body) -> T) -> Result<T, AdapterError> {
        let mut body = self.body.lock().expect("no step of the robot panicked");
        if body.wire.serves(self.seat) {
            Ok(act(&mut body))
        } else {
            Err(AdapterError::NotConnected(
                "the fleet run is over".to_owned(),
            ))
        }
    }

    fn send(&self, leaf: &'static str, message: &impl prost::Message) -> Result<(), AdapterError> {
        let payload = message.encode_to_vec();
        self.at_robot(|body| body.wire.send_down(Message { leaf, payload }))
    }
}

fn take_once<T>(slot: &Mutex<Option<T>>) -> T {
    let mut slot = slot.lock().expect("the slot");
    slot.take().expect("subscribed once")
}

impl FleetInterfacePort for ConduitPort {
    fn adapter_id(&self) -> Uuid {
        self.owner
    }

    fn robot_id(&self) -> Uuid {
        self.robot
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        self.send_dispatch(task).wait()
    }

    fn send_dispatch(&mut self, task: &TaskSpec) -> DispatchReceipt {
        let answer = self.acks.expect(task.task_id);
        if let Err(e) = self.send("cmd", &to_pb_dispatch(task)) {
            self.acks.forget(task.task_id);
            return DispatchReceipt::answered(Err(e));
        }
        DispatchReceipt::due(answer, clock::now() + DISPATCH_ACK_TIMEOUT)
    }

    /// The adapter blocks for the robot's answer, which one thread cannot. So the
    /// exchange happens here and now, and in the order one connection keeps: the
    /// robot takes what was sent before it first, and the fleet hears what the robot
    /// said before its answer first.
    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        let Some(asked) = to_pb_interrupt(interrupt) else {
            return Ok(AdapterAck::Rejected {
                reason: format!("conduit has no interrupt for {interrupt:?}"),
            });
        };
        if !awaits_ack(interrupt) {
            self.send("interrupt", &asked)?;
            return Ok(AdapterAck::Accepted);
        }
        let answer = self.at_robot(|body| {
            if !body.listens() {
                return None;
            }
            for message in body.wire.take_all_down() {
                body.hears(&message);
            }
            let answer = body.take_interrupt(&asked);
            for message in body.wire.take_all_up() {
                body.fleet_hears(&message);
            }
            Some(answer)
        })?;
        match answer {
            Some(answer) if answer.accepted => Ok(AdapterAck::Accepted),
            Some(answer) => Ok(AdapterAck::Rejected {
                reason: answer.reason,
            }),
            None => Err(AdapterError::NotConnected(
                "interrupt: no reply from the robot".to_owned(),
            )),
        }
    }

    fn release_stop(&mut self) -> Result<ReleaseReceipt, AdapterError> {
        self.release_replies
            .send(|request| self.send("interrupt", request))
    }

    fn takes_pose(&self) -> Option<bool> {
        None
    }

    fn send_pose(&mut self, given: &PoseGiven) -> Result<PoseReceipt, AdapterError> {
        self.pose_replies
            .send(given, |request| self.send("interrupt", request))
    }

    fn subscribe_state(&self) -> Receiver<RobotStateUpdated> {
        take_once(&self.state_rx)
    }

    fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
        take_once(&self.event_rx)
    }

    fn subscribe_announce(&self) -> Option<Receiver<RobotAnnounce>> {
        Some(take_once(&self.announce_rx))
    }

    fn init(&mut self, init: &InitRobot) -> Result<AdapterAck, AdapterError> {
        self.send("init", &init_to_pb(init))?;
        Ok(AdapterAck::Accepted)
    }

    fn sync(&mut self, sync: &SyncRobot) -> Result<AdapterAck, AdapterError> {
        self.send("sync", &sync_to_pb(sync))?;
        Ok(AdapterAck::Accepted)
    }
}

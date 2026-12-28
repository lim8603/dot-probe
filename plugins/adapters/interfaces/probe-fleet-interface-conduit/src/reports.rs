//! What a robot publishes, as the fleet's side of its channel takes it.
//!
//! Whatever carries the robot's reports, the fleet's own broker or one it dials,
//! hands each to [`RobotReports`], so every carrier reads them alike: what it passes
//! on, what it drops, and which robot a report is of.

use std::sync::mpsc;

use probe_fleet_interface::state::{RobotStateUpdated, RobotTaskEvent};
use probe_fleet_interface::{RobotAnnounce, RobotCounters, RobotSettingsReport};
use prost::Message as _;
use uuid::Uuid;

use crate::{
    CountersReplies, DispatchAcks, FailureGate, PoseReplies, ReleaseReplies, announce_from_pb,
    counters_from_pb, from_pb_state, pb, settings_report_from_pb,
};

/// Decodes one robot's reports and passes them to its [`ReportStreams`].
///
/// Every report is of the robot the channel belongs to, whatever id it carries: the
/// broker tied the topic to the sender's certificate, and nothing vouches for an id a
/// robot writes into its own report.
pub struct RobotReports {
    robot_id: Uuid,
    state: mpsc::Sender<RobotStateUpdated>,
    acks: DispatchAcks,
    interrupt_ack: mpsc::Sender<pb::InterruptAck>,
    event: mpsc::Sender<RobotTaskEvent>,
    failures: FailureGate,
    announce: mpsc::Sender<RobotAnnounce>,
    counters: mpsc::Sender<RobotCounters>,
    counters_replies: CountersReplies,
    pose_replies: PoseReplies,
    release_replies: ReleaseReplies,
    settings: mpsc::Sender<RobotSettingsReport>,
}

/// What came of one robot's reports.
pub struct ReportStreams {
    pub state: mpsc::Receiver<RobotStateUpdated>,
    /// Task endings that are not completions, and answers about the route.
    /// Completion rides the state stream (`completed_tasks`).
    pub event: mpsc::Receiver<RobotTaskEvent>,
    /// Hands each dispatch ack to the dispatch it answers.
    pub acks: DispatchAcks,
    pub interrupt_ack: mpsc::Receiver<pb::InterruptAck>,
    pub announce: mpsc::Receiver<RobotAnnounce>,
    pub counters: mpsc::Receiver<RobotCounters>,
    /// Hands each counters reply to the command it answers.
    pub(crate) counters_replies: CountersReplies,
    /// Sends the robot where it stands, and hands its answer to the place given last.
    pub pose_replies: PoseReplies,
    /// Asks the robot to let go of the fleet's emergency stop, and hands its answer on.
    pub release_replies: ReleaseReplies,
    /// What the robot makes of the settings it was handed.
    pub settings: mpsc::Receiver<RobotSettingsReport>,
}

impl std::fmt::Debug for RobotReports {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RobotReports")
            .field("robot_id", &self.robot_id)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for ReportStreams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReportStreams").finish_non_exhaustive()
    }
}

impl RobotReports {
    /// Opens the streams of `robot_id`'s reports. A failure the robot already
    /// reported on an earlier channel is passed on once more.
    #[must_use]
    pub fn open(robot_id: Uuid) -> (Self, ReportStreams) {
        let (state, states) = mpsc::channel();
        let (interrupt_ack, interrupt_acks) = mpsc::channel();
        let (event, events) = mpsc::channel();
        let (announce, announces) = mpsc::channel();
        let (counters, counter_rows) = mpsc::channel();
        let (settings, settings_reports) = mpsc::channel();
        let acks = DispatchAcks::default();
        let counters_replies = CountersReplies::default();
        let pose_replies = PoseReplies::default();
        let release_replies = ReleaseReplies::default();
        let reports = Self {
            robot_id,
            state,
            acks: acks.clone(),
            interrupt_ack,
            event,
            failures: FailureGate::default(),
            announce,
            counters,
            counters_replies: counters_replies.clone(),
            pose_replies: pose_replies.clone(),
            release_replies: release_replies.clone(),
            settings,
        };
        let streams = ReportStreams {
            state: states,
            event: events,
            acks,
            interrupt_ack: interrupt_acks,
            announce: announces,
            counters: counter_rows,
            counters_replies,
            pose_replies,
            release_replies,
            settings: settings_reports,
        };
        (reports, streams)
    }

    /// Decodes one publish on the robot's topic `/tenants/{robot}/conduit/{leaf}` and
    /// passes it on. What comes on a stream nobody reads is dropped and the other
    /// streams go on: a consumer that let go of one stream must not cut the robot's
    /// state and replies off. A payload that does not decode is dropped.
    pub fn deliver(&self, leaf: &str, payload: &[u8]) {
        match leaf {
            "state" => {
                if let Ok(msg) = pb::RobotState::decode(payload) {
                    let mut state = from_pb_state(&msg);
                    state.robot_id = self.robot_id;
                    let _ = self.state.send(state);
                    self.failures.note_running(&msg.executing_task);
                    if let Some(event) = msg
                        .last_failure
                        .as_ref()
                        .and_then(|failed| self.failures.pass(self.robot_id, failed))
                    {
                        let _ = self.event.send(event);
                    }
                }
            }
            "ack" => {
                if let Ok(ack) = pb::DispatchAck::decode(payload) {
                    self.acks.deliver(ack);
                }
            }
            "interrupt_ack" => {
                if let Ok(ack) = pb::InterruptAck::decode(payload)
                    && !self.pose_replies.deliver(&ack)
                    && !self.release_replies.deliver(&ack)
                {
                    let _ = self.interrupt_ack.send(ack);
                }
            }
            "event" => {
                if let Some(event) = pb::RobotEvent::decode(payload)
                    .ok()
                    .and_then(|msg| self.failures.pass_event(self.robot_id, &msg))
                {
                    let _ = self.event.send(event);
                }
            }
            "announce" => {
                if let Some(mut announce) = pb::RobotAnnounce::decode(payload)
                    .ok()
                    .and_then(|msg| announce_from_pb(&msg))
                {
                    announce.robot_id = self.robot_id;
                    let _ = self.announce.send(announce);
                }
            }
            "counters" => {
                if let Some(counters) = pb::RobotCounters::decode(payload)
                    .ok()
                    .and_then(|msg| counters_from_pb(self.robot_id, &msg))
                {
                    let _ = self.counters.send(counters);
                }
            }
            "counters_reply" => self.counters_replies.deliver(self.robot_id, payload),
            "settings" => {
                if let Some(report) = pb::RobotSettingsReport::decode(payload)
                    .ok()
                    .and_then(|msg| settings_report_from_pb(&msg))
                {
                    let _ = self.settings.send(report);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{failed_event, route_report_event};

    /// A failure whose event was lost with the link reaches the fleet from the
    /// frames that carry it, once however many frames and events repeat it; a
    /// new attempt at the same task is a new failure.
    #[test]
    fn a_failure_carried_by_the_frames_reaches_the_fleet_once() {
        let robot_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let (reports, streams) = RobotReports::open(robot_id);
        let failed = |attempt| pb::TaskFailed {
            task_id: task_id.to_string(),
            error: "path_failed".into(),
            attempt,
            ..Default::default()
        };
        let frame = |attempt| {
            pb::RobotState {
                robot_id: robot_id.to_string(),
                last_failure: Some(failed(attempt)),
                ..Default::default()
            }
            .encode_to_vec()
        };

        reports.deliver("state", &frame(1));
        reports.deliver("state", &frame(1));
        reports.deliver("event", &failed_event(failed(1)).encode_to_vec());
        reports.deliver("state", &frame(2));
        reports.deliver("event", &failed_event(failed(2)).encode_to_vec());

        let passed: Vec<_> = streams.event.try_iter().collect();
        assert_eq!(passed.len(), 2, "one per attempt: {passed:?}");
        assert!(matches!(
            &passed[0],
            RobotTaskEvent::TaskFailed { task_id: t, error, attempt: 1, .. }
                if *t == task_id && error == "path_failed"
        ));
        assert_eq!(
            streams.state.try_iter().count(),
            3,
            "every frame is still state"
        );
    }

    /// A robot that does not number its tries and is seen on a task again after it failed it
    /// may fail it once more: that is a new failure, and a frame repeating the first none.
    #[test]
    fn an_unnumbered_failure_counts_again_once_the_robot_is_back_on_the_task() {
        let robot_id = Uuid::new_v4();
        let task_id = Uuid::new_v4().to_string();
        let (reports, streams) = RobotReports::open(robot_id);
        let failed = pb::TaskFailed {
            task_id: task_id.clone(),
            error: "handshake".into(),
            ..Default::default()
        };
        let off = pb::RobotState {
            last_failure: Some(failed.clone()),
            ..Default::default()
        };
        let on = |executing_task: String| pb::RobotState {
            executing_task,
            ..Default::default()
        };
        for (frame, passed) in [
            (on(task_id.clone()), 0),
            (off.clone(), 1),
            (off.clone(), 0),
            (on(Uuid::new_v4().to_string()), 0),
            (off.clone(), 0),
            (on(task_id), 0),
            (off, 1),
        ] {
            reports.deliver("state", &frame.encode_to_vec());
            assert_eq!(streams.event.try_iter().count(), passed, "{frame:?}");
        }
        reports.deliver("event", &failed_event(failed.clone()).encode_to_vec());
        assert_eq!(streams.event.try_iter().count(), 0, "the same failure");

        // A number tells the tries apart by itself, whatever frame comes late.
        let numbered = pb::TaskFailed {
            attempt: 1,
            ..failed
        };
        reports.deliver("event", &failed_event(numbered.clone()).encode_to_vec());
        reports.deliver("state", &on(numbered.task_id.clone()).encode_to_vec());
        reports.deliver("event", &failed_event(numbered).encode_to_vec());
        assert_eq!(streams.event.try_iter().count(), 1);
    }

    /// Every report is of the robot whose channel it came on, whatever id it carries.
    #[test]
    fn a_report_is_of_the_robot_its_channel_belongs_to_whatever_it_says() {
        let robot_id = Uuid::new_v4();
        let (reports, streams) = RobotReports::open(robot_id);
        let another = Uuid::new_v4().to_string();
        let frame = pb::RobotState {
            robot_id: another.clone(),
            ..Default::default()
        };
        reports.deliver("state", &frame.encode_to_vec());
        let boot = pb::RobotAnnounce {
            robot_id: another,
            boot_id: Uuid::new_v4().to_string(),
            ..Default::default()
        };
        reports.deliver("announce", &boot.encode_to_vec());

        assert_eq!(streams.state.try_recv().unwrap().robot_id, robot_id);
        assert_eq!(streams.announce.try_recv().unwrap().robot_id, robot_id);
    }

    /// A robot's answer about its route comes on the event topic beside its task
    /// failures and reaches the fleet as it said it, once per answer.
    #[test]
    fn an_answer_about_the_route_comes_on_the_event_topic() {
        let robot_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let (reports, streams) = RobotReports::open(robot_id);
        let answer = route_report_event(pb::RouteReport {
            task_id: task_id.to_string(),
            route: Some(pb::HeldRoute {
                attempt: 1,
                hash: "4277c6d141ae8379".into(),
                ..Default::default()
            }),
            nodes: vec!["N1".into(), "N2".into()],
        })
        .encode_to_vec();
        reports.deliver("event", &answer);
        reports.deliver("event", &answer);
        // A payload that is no event is dropped, not read as an answer of nothing.
        reports.deliver("event", &[0xff, 0xff]);
        reports.deliver("event", &[]);
        let passed: Vec<_> = streams.event.try_iter().collect();
        assert_eq!(passed.len(), 2, "each answer reaches the fleet: {passed:?}");
        assert!(matches!(
            &passed[0],
            RobotTaskEvent::RouteReport { robot_id: r, task_id: Some(t), route: Some(route), nodes }
                if *r == robot_id && *t == task_id && route.hash == "4277c6d141ae8379"
                    && nodes == &["N1", "N2"]
        ));
    }
}

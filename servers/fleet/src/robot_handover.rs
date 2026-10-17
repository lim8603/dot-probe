//! The fleet's side of the handover with each robot: every announcement is
//! answered with the handover for that boot, a handover the robot has not taken
//! is sent again, and the robot has taken it once its state frame names the boot
//! back. See ADR-088.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

use probe_fleet_interface::{
    BundleNotice, HandoverReport, InitRobot, ReclaimVerdict, RobotAnnounce, RobotSettings,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How long the fleet waits for a robot to report a handover taken before it
/// sends it again, in ms of fleet time.
///
/// A handover goes out without retain and only the robot's state frame says it
/// arrived (ADR-088), so one lost on the way is sent again, at this pace and no
/// faster.
pub const RESEND_AFTER_MS: u64 = 5_000;

/// Numbers every announcement any session receives. One counter for all of
/// them, so a robot registered again with a fresh session never repeats a
/// number the fleet already answered.
static ANNOUNCEMENTS: AtomicU64 = AtomicU64::new(1);

/// The next announcement number.
#[must_use]
pub fn next_announcement() -> u64 {
    ANNOUNCEMENTS.fetch_add(1, Ordering::Relaxed)
}

/// What a robot's session knows of the robot's side of the handover.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoverInput {
    /// The latest announcement; `None` for a robot that never announced itself.
    pub announce: Option<RobotAnnounce>,
    /// The number of that announcement, from [`next_announcement`]; 0 before any.
    pub announcement: u64,
    /// The handover fields of the latest state frame.
    pub report: HandoverReport,
    /// The fleet's wall clock when that frame arrived, Unix ms. The frame's own
    /// clock is compared with this, not with the tick that reads it later.
    pub heard_wall_ms: Option<i64>,
    /// The fleet host's local offset from UTC when that frame arrived, seconds
    /// east: what the frame's offset is compared with.
    #[serde(default)]
    pub heard_utc_offset_s: Option<i32>,
}

impl HandoverInput {
    /// Whether the robot took the handover of the boot it announced.
    #[must_use]
    pub fn handed_over(&self) -> bool {
        self.announce.as_ref().is_some_and(|announce| {
            self.report.handover_boot_id.as_deref() == Some(announce.boot_id.as_str())
        })
    }

    /// The boot the robot reports it runs: its frame's, else its announcement's.
    #[must_use]
    pub fn boot_id(&self) -> Option<&str> {
        self.report
            .boot_id
            .as_deref()
            .or_else(|| self.announce.as_ref().map(|a| a.boot_id.as_str()))
    }
}

/// A handover the core decided to send this tick. The runtime completes it into
/// an `InitRobot` with what only it holds: the fleet run, the emergency stop
/// latch, the fleet clock and the layout notices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitIntent {
    pub robot_id: Uuid,
    /// The boot the handover is for: the announced one.
    pub boot_id: String,
    /// The fleet's word on the task the robot reports it holds.
    pub reclaim: Vec<ReclaimVerdict>,
    /// The fleet holds the robot for traffic.
    pub paused: bool,
    /// Why the fleet gives the robot no work, as reason codes; empty = ready.
    pub not_ready: Vec<String>,
}

/// The layout part of a handover: what to switch on once no work is held, what
/// to fetch ahead, and the generation of the layout scope it carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutNotices {
    pub current: Option<BundleNotice>,
    pub next: Option<BundleNotice>,
    pub generation: u64,
}

/// The robot settings part of a handover: what the robot's model sets on it,
/// `None` for a robot no roster declares, and the generation of the scope.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsNotice {
    pub settings: Option<RobotSettings>,
    pub generation: u64,
}

impl InitIntent {
    /// The handover as the robot receives it, completed with the fleet run, the
    /// emergency stop latch, the fleet clock (Unix ms, UTC), the layout and the
    /// robot's settings.
    #[must_use]
    pub fn into_init(
        self,
        fleet_epoch: &str,
        emergency_stop: bool,
        fleet_clock_ms: i64,
        layout: LayoutNotices,
        settings: SettingsNotice,
    ) -> InitRobot {
        InitRobot {
            robot_id: self.robot_id,
            boot_id: self.boot_id,
            fleet_epoch: fleet_epoch.to_owned(),
            reclaim: self.reclaim,
            layout_current: layout.current,
            layout_next: layout.next,
            emergency_stop,
            paused: self.paused,
            fleet_clock_ms,
            not_ready: self.not_ready,
            layout_generation: layout.generation,
            robot_settings: settings.settings,
            robot_settings_generation: settings.generation,
        }
    }
}

/// Per robot, when its settings last went out while the robot reported other
/// ones. A robot reports the hash of the settings it holds in its state frame,
/// so an update that did not arrive is sent again at [`RESEND_AFTER_MS`] until
/// the robot reports the fleet's own.
#[derive(Debug, Default)]
pub struct SettingsTracker {
    sent_at: HashMap<Uuid, u64>,
}

impl SettingsTracker {
    /// Whether to send `robot` the settings whose hash is `want` now, recording
    /// the send when it is. `held` is the hash the robot reports: `None` from a
    /// robot that does not say, which is never sent to, since nothing would
    /// tell the fleet the settings arrived.
    pub fn due(&mut self, robot: Uuid, held: Option<&str>, want: &str, now_ms: u64) -> bool {
        if held.is_none_or(|held| held == want) {
            self.sent_at.remove(&robot);
            return false;
        }
        if self
            .sent_at
            .get(&robot)
            .is_some_and(|at| now_ms.saturating_sub(*at) < RESEND_AFTER_MS)
        {
            return false;
        }
        self.sent_at.insert(robot, now_ms);
        true
    }

    /// Forgets robots no longer registered.
    pub fn retain(&mut self, robots: &HashSet<Uuid>) {
        self.sent_at.retain(|robot, _| robots.contains(robot));
    }
}

#[derive(Debug, Default)]
struct Sent {
    /// The announcement last answered.
    announcement: u64,
    /// When the last handover went out, fleet time ms.
    at_ms: u64,
}

/// Per robot, which announcement was answered and when a handover last went
/// out; and which robots were told once that they never announced.
#[derive(Debug, Default)]
pub struct HandoverTracker {
    sent: HashMap<Uuid, Sent>,
    warned_unannounced: HashSet<Uuid>,
}

impl HandoverTracker {
    /// Whether a handover is due for `robot` now, recording the send when it is.
    ///
    /// A new announcement is answered at once, whatever came before. One the
    /// robot has not reported taken is sent again every [`RESEND_AFTER_MS`], but
    /// only while the robot is heard and its frame names the announced boot: a
    /// robot heard on another boot has not announced the new one yet, and one
    /// whose frame names no boot cannot report a handover taken at all.
    pub fn due(&mut self, robot: Uuid, input: &HandoverInput, heard: bool, now_ms: u64) -> bool {
        let Some(announce) = &input.announce else {
            return false;
        };
        let sent = self.sent.entry(robot).or_default();
        let fresh = input.announcement != sent.announcement;
        let again = heard
            && !input.handed_over()
            && input.report.boot_id.as_deref() == Some(announce.boot_id.as_str())
            && now_ms.saturating_sub(sent.at_ms) >= RESEND_AFTER_MS;
        if fresh || again {
            sent.announcement = input.announcement;
            sent.at_ms = now_ms;
        }
        fresh || again
    }

    /// Whether to warn that `robot`, heard on this connection, never announced
    /// itself: once per connection. A robot that falls silent is warned again
    /// when it comes back.
    pub fn warn_unannounced(&mut self, robot: Uuid, input: &HandoverInput, heard: bool) -> bool {
        if !heard {
            self.warned_unannounced.remove(&robot);
            return false;
        }
        input.announce.is_none() && self.warned_unannounced.insert(robot)
    }

    /// Forgets robots no longer registered.
    pub fn retain(&mut self, robots: &HashSet<Uuid>) {
        self.sent.retain(|robot, _| robots.contains(robot));
        self.warned_unannounced
            .retain(|robot| robots.contains(robot));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn announced(boot: &str, announcement: u64) -> HandoverInput {
        HandoverInput {
            announce: Some(RobotAnnounce {
                robot_id: Uuid::nil(),
                boot_id: boot.into(),
                software_version: "1".into(),
                contract_version: 2,
                model: "m".into(),
                capabilities: Vec::new(),
                announced_at_ms: 0,
                drive: None,
            }),
            announcement,
            report: HandoverReport::default(),
            heard_wall_ms: None,
            heard_utc_offset_s: None,
        }
    }

    fn reporting(mut input: HandoverInput, boot: &str, taken: Option<&str>) -> HandoverInput {
        input.report.boot_id = Some(boot.into());
        input.report.handover_boot_id = taken.map(Into::into);
        input
    }

    /// Each announcement is answered once, even one of the same boot again.
    #[test]
    fn every_announcement_is_answered_once() {
        let robot = Uuid::new_v4();
        let mut tracker = HandoverTracker::default();
        let first = announced("b1", 7);
        assert!(tracker.due(robot, &first, false, 0));
        assert!(!tracker.due(robot, &first, false, 100), "answered already");

        let again = announced("b1", 9);
        assert!(
            tracker.due(robot, &again, false, 200),
            "a reconnect announces again"
        );
        let rebooted = announced("b2", 11);
        assert!(tracker.due(robot, &rebooted, true, 300));
    }

    /// A handover the robot did not take is sent again at the resend pace while
    /// it reports the announced boot, and not once it took it.
    #[test]
    fn a_handover_not_taken_is_sent_again_at_the_pace() {
        let robot = Uuid::new_v4();
        let mut tracker = HandoverTracker::default();
        let input = reporting(announced("b1", 3), "b1", None);
        assert!(tracker.due(robot, &input, true, 1_000));
        assert!(!tracker.due(robot, &input, true, 1_000 + RESEND_AFTER_MS - 1));
        assert!(tracker.due(robot, &input, true, 1_000 + RESEND_AFTER_MS));

        let taken = reporting(announced("b1", 3), "b1", Some("b1"));
        assert!(taken.handed_over());
        assert!(!tracker.due(robot, &taken, true, 1_000 + 3 * RESEND_AFTER_MS));
    }

    /// No resend to a robot not heard, heard on another boot, or one whose
    /// frame names no boot.
    #[test]
    fn no_resend_without_a_frame_of_the_announced_boot() {
        let robot = Uuid::new_v4();
        let late = 10 * RESEND_AFTER_MS;
        let mut tracker = HandoverTracker::default();
        let silent = reporting(announced("b1", 4), "b1", None);
        assert!(tracker.due(robot, &silent, false, 0));
        assert!(!tracker.due(robot, &silent, false, late), "not heard");

        let other_boot = reporting(announced("b1", 4), "b0", Some("b0"));
        assert!(!tracker.due(robot, &other_boot, true, late));
        assert!(
            !tracker.due(robot, &announced("b1", 4), true, late),
            "no boot in the frame"
        );
    }

    /// A robot never announced is never handed over, and is warned of once per
    /// connection.
    #[test]
    fn an_unannounced_robot_is_warned_of_once_per_connection() {
        let robot = Uuid::new_v4();
        let mut tracker = HandoverTracker::default();
        let input = HandoverInput::default();
        assert!(!tracker.due(robot, &input, true, 0));
        assert!(tracker.warn_unannounced(robot, &input, true));
        assert!(!tracker.warn_unannounced(robot, &input, true));
        assert!(!tracker.warn_unannounced(robot, &input, false), "silent");
        assert!(
            tracker.warn_unannounced(robot, &input, true),
            "back on a new connection"
        );
        assert!(!tracker.warn_unannounced(robot, &announced("b", 1), true));
    }

    /// Settings the robot does not hold yet go out at once and again at the
    /// resend pace; once it reports them, or from a robot that does not say,
    /// nothing goes.
    #[test]
    fn settings_go_again_until_the_robot_reports_them() {
        let robot = Uuid::new_v4();
        let mut tracker = SettingsTracker::default();
        assert!(tracker.due(robot, Some(""), "h2", 1_000));
        assert!(!tracker.due(robot, Some(""), "h2", 1_000 + RESEND_AFTER_MS - 1));
        assert!(tracker.due(robot, Some("h1"), "h2", 1_000 + RESEND_AFTER_MS));
        assert!(!tracker.due(robot, Some("h2"), "h2", 1_000 + 3 * RESEND_AFTER_MS));
        assert!(
            tracker.due(robot, Some("h2"), "h3", 1_000 + 3 * RESEND_AFTER_MS),
            "a change after the robot caught up goes at once"
        );
        assert!(!tracker.due(robot, None, "h3", 1_000 + 9 * RESEND_AFTER_MS));
    }

    #[test]
    fn announcement_numbers_never_repeat() {
        let a = next_announcement();
        let b = next_announcement();
        assert!(b > a && a > 0);
    }
}

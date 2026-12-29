//! Whether the fleet gives a robot new work by what the robot announced and
//! reports against what the fleet holds: the conduit contract it speaks, the
//! layout it has switched on, its clock, the attachments it carries and the
//! payload its load sensor reads against the one the fleet remembers.
//!
//! These are the fleet's own reasons, beside the robot's state reasons in
//! [`RobotSnapshot::not_ready`](crate::snapshot::RobotSnapshot::not_ready). A
//! robot that does not report an input is not judged on it: a robot that never
//! announced itself runs as before. See ADR-088.

use probe_fleet_interface::{Capabilities, LAYOUT_MISMATCH, capability::FITTED};
use probe_world::BundleRef;

use crate::robot_handover::HandoverInput;

/// The reason code for a robot that speaks a conduit contract the fleet does
/// not give work to.
pub const CONTRACT_UNSUPPORTED: &str = "contract_unsupported";

/// The reason code for a robot whose clock is past the error tolerance.
pub const CLOCK_OFF: &str = "clock_off";

/// The reason code for a robot whose load sensor disagrees with the payload the
/// fleet expects aboard it.
pub const PAYLOAD_MISMATCH: &str = "payload_mismatch";

/// How far a robot's clock may stand from the fleet's, either way, in ms.
///
/// The defaults are the solution's tolerance for host clocks, so a robot and a
/// host off by the same amount read the same. The fleet's measure is coarse: it
/// takes in the time the frame spent on its way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockTolerance {
    /// Past this the robot is reported, and keeps its work.
    pub warn_ms: u64,
    /// Past this, for [`CLOCK_ERROR_HOLDS_AFTER_MS`] on end, the robot is given
    /// no new work: what it reports, and the times its records carry, cannot be
    /// trusted. Driving stays safe, as the robot and the fleet decide on
    /// monotonic clocks.
    pub error_ms: u64,
}

/// How long a robot that announces itself may go after a boot without
/// announcing it before the work held for its fitted capabilities is named, in
/// ms of the fleet's monotonic time. A robot announces as it connects, so
/// longer than this is an announcement lost, not one on its way.
pub const ANNOUNCE_GRACE_MS: u64 = 10_000;

/// How long a robot's clock stays past the error tolerance before it is given no
/// new work, in ms of the fleet's monotonic time.
///
/// The fleet's measure takes in the time a frame spent on its way, so a frame
/// held up on the wireless reads as a clock off by that wait. And Solution reads
/// every host's clock each minute, without the wire's wait, and resyncs one past
/// the error tolerance at once. A clock still off after that has a time service
/// that cannot hold it, which is what holding the robot back is for.
pub const CLOCK_ERROR_HOLDS_AFTER_MS: u64 = 180_000;

impl Default for ClockTolerance {
    fn default() -> Self {
        Self {
            warn_ms: 1_000,
            error_ms: 5_000,
        }
    }
}

/// How far off a clock is against a [`ClockTolerance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClockLevel {
    Ok,
    Warn,
    Error,
}

/// The clock of a robot's latest frame against the fleet's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockFrame {
    /// The fleet's wall clock when the frame arrived, Unix ms: which frame this is.
    pub heard_ms: i64,
    /// The robot's clock minus the fleet's, ms.
    pub skew_ms: i64,
    pub level: ClockLevel,
}

/// A reason of the fleet's to give a robot no new work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unready {
    /// It speaks this conduit contract version, not the one this fleet speaks.
    Contract(u32),
    /// It has switched on another layout than the fleet's current one, or none.
    Layout,
    /// Its clock is this far from the fleet's (ms), past the error tolerance.
    Clock(i64),
    /// Its load sensor reads the opposite of what the fleet expects aboard it:
    /// `expected` is the fleet's side. Either way a person settles it: a payload
    /// the fleet does not know was loaded by hand, and a remembered one that is
    /// gone was taken off by hand or fell (ADR-035 Amendment 2, A2-5).
    Payload { expected: bool },
}

impl Unready {
    /// The reason code, as the robot's handover and the console carry it.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Contract(_) => CONTRACT_UNSUPPORTED,
            Self::Layout => LAYOUT_MISMATCH,
            Self::Clock(_) => CLOCK_OFF,
            Self::Payload { .. } => PAYLOAD_MISMATCH,
        }
    }
}

/// An item of the fleet's judgement. One it has no input for is not judged,
/// which is not the same as the robot passing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Needs the robot's announcement.
    Contract,
    /// Needs a layout the fleet holds and one the robot reports.
    Layout,
    /// Needs a clock in the robot's frame.
    Clock,
    /// Needs a load sensor the robot can read, and no work under way.
    Payload,
    /// Fitted capabilities: needs the robot's announcement.
    Capabilities,
}

impl Input {
    pub const ALL: [Self; 5] = [
        Self::Contract,
        Self::Layout,
        Self::Clock,
        Self::Payload,
        Self::Capabilities,
    ];

    /// The word the console carries.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Contract => "contract",
            Self::Layout => "layout",
            Self::Clock => "clock",
            Self::Payload => "payload",
            Self::Capabilities => "capabilities",
        }
    }
}

/// The fleet's judgement of one robot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Readiness {
    /// Why the robot takes no new work; empty when nothing of the fleet's holds
    /// it back.
    pub unready: Vec<Unready>,
    /// Fitted capabilities the roster gives the robot and its announcement does
    /// not list. Work that needs one is not given to it; other work is.
    pub missing: Vec<String>,
    /// Fitted capabilities the robot's announcement does not list, on the roster or not.
    pub unfitted: Vec<String>,
    /// The items there was no input to judge it on.
    pub unjudged: Vec<Input>,
    /// A robot that announces itself has booted and not yet announced this
    /// boot: what it has fitted is not known yet, so none of it is counted on.
    /// One that never announces, an older robot, is taken at its roster.
    pub unannounced: bool,
    /// Its latest frame's clock, when the frame carries one.
    pub clock: Option<ClockFrame>,
    /// The robot's and the fleet host's UTC offsets (s east) when they differ.
    /// Only reported: the judgement runs on UTC, so a local offset changes no
    /// decision, only the times a person reads.
    pub offset_mismatch: Option<(i32, i32)>,
}

impl Readiness {
    /// Whether the fleet may give the robot new work.
    #[must_use]
    pub fn takes_work(&self) -> bool {
        self.unready.is_empty()
    }

    /// The robot's roster capabilities without the fitted ones it lacks, or
    /// without any fitted one while it has not announced what it fitted.
    #[must_use]
    pub fn capabilities(&self, roster: &Capabilities) -> Capabilities {
        let mut fitted = roster.clone();
        for id in &self.missing {
            fitted.remove(id);
        }
        if self.unannounced {
            for id in FITTED {
                fitted.remove(id);
            }
        }
        fitted
    }
}

/// Judges one robot from its side of the handover, its roster capabilities, the
/// fleet's current layout and the clock tolerance.
#[must_use]
pub fn judge(
    handover: &HandoverInput,
    roster: &Capabilities,
    layout: Option<&BundleRef>,
    tolerance: ClockTolerance,
) -> Readiness {
    let mut readiness = Readiness::default();
    let awaiting = handover.awaits_announce();
    if let Some(announce) = handover.announce.as_ref().filter(|_| !awaiting) {
        if !announce.speaks_contract() {
            readiness
                .unready
                .push(Unready::Contract(announce.contract_version));
        }
        readiness.unfitted = FITTED
            .iter()
            .filter(|id| {
                let mut said = announce.capabilities.iter().chain(&announce.unsaid);
                !said.any(|c| c == *id)
            })
            .map(|id| (*id).to_owned())
            .collect();
        let missing = readiness.unfitted.iter().filter(|id| roster.has(id));
        readiness.missing = missing.cloned().collect();
    } else {
        readiness
            .unjudged
            .extend([Input::Contract, Input::Capabilities]);
        readiness.unannounced = awaiting;
    }
    let report = &handover.report;
    if let (Some(fleet), Some(slot)) = (layout, &report.layout_active) {
        let same = slot
            .layout
            .as_ref()
            .is_some_and(|active| active.map == fleet.map && active.hash == fleet.hash);
        if !same {
            readiness.unready.push(Unready::Layout);
        }
    } else {
        readiness.unjudged.push(Input::Layout);
    }
    if let (Some(robot), Some(heard)) = (report.wall_clock_ms, handover.heard_wall_ms) {
        let skew_ms = robot.saturating_sub(heard);
        let off = skew_ms.unsigned_abs();
        let level = if off >= tolerance.error_ms {
            ClockLevel::Error
        } else if off >= tolerance.warn_ms {
            ClockLevel::Warn
        } else {
            ClockLevel::Ok
        };
        if level == ClockLevel::Error {
            readiness.unready.push(Unready::Clock(skew_ms));
        }
        readiness.clock = Some(ClockFrame {
            heard_ms: heard,
            skew_ms,
            level,
        });
    } else {
        readiness.unjudged.push(Input::Clock);
    }
    if let (Some(robot), Some(fleet)) = (report.utc_offset_s, handover.heard_utc_offset_s)
        && robot != fleet
    {
        readiness.offset_mismatch = Some((robot, fleet));
    }
    readiness
}

/// The payload the fleet expects aboard a robot against what its load sensor
/// reads. `expected` is `None` while the robot is in the middle of work, where
/// the two part for a moment by design; `sensed` is `None` when the robot cannot
/// tell — no load sensor, or one it cannot read right now — and the fleet runs on
/// its memory alone. Not knowing is never read as empty.
#[must_use]
pub fn judge_payload(expected: Option<bool>, sensed: Option<bool>) -> Option<Unready> {
    match (expected, sensed) {
        (Some(expected), Some(sensed)) if expected != sensed => Some(Unready::Payload { expected }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use probe_fleet_interface::{
        CONTRACT_VERSION, HandoverReport, LayoutRef, LayoutSlot, RobotAnnounce,
        capability::{LOAD_HANDLING, NAVIGATION, PIO_IR, PIO_RF},
    };
    use uuid::Uuid;

    use super::*;

    fn layout(hash: &str) -> BundleRef {
        BundleRef {
            kind: "layout".into(),
            map: "m".into(),
            hash: hash.into(),
        }
    }

    fn announced(contract_version: u32, capabilities: &[&str]) -> HandoverInput {
        HandoverInput {
            announce: Some(RobotAnnounce {
                unsaid: Vec::new(),
                robot_id: Uuid::nil(),
                boot_id: "b".into(),
                software_version: "1".into(),
                contract_version,
                model: "m".into(),
                capabilities: capabilities.iter().map(|c| (*c).to_owned()).collect(),
                load_types: None,
                announced_at_ms: 0,
                drive: None,
                hardware: None,
                software_features: Vec::new(),
                counters_chain_id: String::new(),
                host_id: String::new(),
                slots: Vec::new(),
            }),
            announcement: 1,
            report: HandoverReport::default(),
            heard_wall_ms: None,
            heard_utc_offset_s: None,
            heard_count: 0,
            charge_said_count: 0,
            heard_mono_ms: None,
        }
    }

    fn roster(ids: &[&str]) -> Capabilities {
        let mut caps = Capabilities::new();
        for id in ids {
            caps.add(*id);
        }
        caps
    }

    fn judged(handover: &HandoverInput) -> Readiness {
        judge(
            handover,
            &Capabilities::new(),
            None,
            ClockTolerance::default(),
        )
    }

    /// A robot that never announced itself and reports none of the handover
    /// fields is judged on nothing.
    #[test]
    fn a_robot_that_reports_nothing_is_not_judged() {
        let readiness = judge(
            &HandoverInput::default(),
            &roster(&[PIO_RF]),
            Some(&layout("h")),
            ClockTolerance::default(),
        );
        let nothing = Readiness {
            unjudged: vec![
                Input::Contract,
                Input::Capabilities,
                Input::Layout,
                Input::Clock,
            ],
            ..Readiness::default()
        };
        assert_eq!(readiness, nothing);
        assert!(readiness.takes_work());
    }

    /// The one contract this build speaks is taken; any other, older or newer,
    /// is not.
    #[test]
    fn any_other_contract_holds_the_robot_back() {
        assert!(judged(&announced(CONTRACT_VERSION, &[])).takes_work());
        for version in [1, CONTRACT_VERSION - 1, CONTRACT_VERSION + 1] {
            let readiness = judged(&announced(version, &[]));
            assert_eq!(readiness.unready, [Unready::Contract(version)]);
            assert_eq!(readiness.unready[0].code(), CONTRACT_UNSUPPORTED);
        }
    }

    /// A channel that has no field for a capability says nothing against the roster.
    #[test]
    fn a_fitted_capability_the_channel_cannot_say_is_taken_from_the_roster() {
        let mut handover = announced(CONTRACT_VERSION, &[LOAD_HANDLING]);
        handover.announce.as_mut().unwrap().unsaid = vec![PIO_IR.to_owned()];
        let roster = roster(&[LOAD_HANDLING, PIO_IR, PIO_RF]);
        let readiness = judge(&handover, &roster, None, ClockTolerance::default());
        assert_eq!(readiness.missing, [PIO_RF]);
        assert!(readiness.capabilities(&roster).has(PIO_IR));
    }

    /// Only fitted capabilities are compared: a robot does not announce what
    /// its software can do, so navigation on the roster is never missing.
    #[test]
    fn a_fitted_capability_the_robot_does_not_announce_is_missing() {
        let readiness = judge(
            &announced(CONTRACT_VERSION, &[LOAD_HANDLING]),
            &roster(&[NAVIGATION, LOAD_HANDLING, PIO_RF]),
            None,
            ClockTolerance::default(),
        );
        assert_eq!(readiness.missing, [PIO_RF]);
        assert!(readiness.takes_work(), "other work still goes to it");
        let fitted = readiness.capabilities(&roster(&[NAVIGATION, LOAD_HANDLING, PIO_RF]));
        assert!(fitted.has(NAVIGATION) && fitted.has(LOAD_HANDLING) && !fitted.has(PIO_RF));

        let unannounced = judge(
            &HandoverInput::default(),
            &roster(&[PIO_RF]),
            None,
            ClockTolerance::default(),
        );
        assert!(unannounced.missing.is_empty());
    }

    /// The layout switched on must be the fleet's current one; nothing switched
    /// on is not it either. A fleet with no layout judges none.
    #[test]
    fn another_layout_switched_on_holds_the_robot_back() {
        let mut handover = announced(CONTRACT_VERSION, &[]);
        let fleet = layout("current");
        let with = |active: Option<&str>| {
            let mut h = handover.clone();
            h.report.layout_active = Some(LayoutSlot {
                layout: active.map(|hash| LayoutRef {
                    map: "m".into(),
                    hash: hash.into(),
                }),
            });
            judge(
                &h,
                &Capabilities::new(),
                Some(&fleet),
                ClockTolerance::default(),
            )
        };
        assert!(with(Some("current")).takes_work());
        assert_eq!(with(Some("old")).unready, [Unready::Layout]);
        assert_eq!(with(None).unready, [Unready::Layout]);
        assert_eq!(with(Some("old")).unready[0].code(), LAYOUT_MISMATCH);

        assert!(
            judge(
                &handover,
                &Capabilities::new(),
                Some(&fleet),
                ClockTolerance::default()
            )
            .takes_work(),
            "a robot that does not report its layout is not judged on it"
        );
        handover.report.layout_active = Some(LayoutSlot { layout: None });
        assert!(
            judge(
                &handover,
                &Capabilities::new(),
                None,
                ClockTolerance::default()
            )
            .takes_work(),
            "a fleet with no layout judges none"
        );
    }

    /// Up to the warning the clock is fine; past it the robot is reported and
    /// keeps working; past the error it takes no new work, either way.
    #[test]
    fn the_clock_is_judged_by_its_distance_from_the_fleets() {
        let at = |skew: i64| {
            let mut h = announced(CONTRACT_VERSION, &[]);
            h.heard_wall_ms = Some(1_000_000);
            h.report.wall_clock_ms = Some(1_000_000 + skew);
            judged(&h)
        };
        assert_eq!(at(999).clock.unwrap().level, ClockLevel::Ok);
        let warn = at(-1_000);
        assert_eq!(warn.clock.unwrap().level, ClockLevel::Warn);
        assert!(warn.takes_work());
        for skew in [5_000, -3_600_000] {
            let error = at(skew);
            assert_eq!(error.clock.unwrap().level, ClockLevel::Error);
            assert_eq!(error.unready, [Unready::Clock(skew)]);
            assert_eq!(error.unready[0].code(), CLOCK_OFF);
        }

        let mut quiet = announced(CONTRACT_VERSION, &[]);
        quiet.report.wall_clock_ms = Some(0);
        assert_eq!(
            judged(&quiet).clock,
            None,
            "no frame heard, nothing measured"
        );
    }

    /// A local offset other than the fleet host's is reported and holds nothing
    /// back: with UTC equal, only the times a person reads differ.
    #[test]
    fn another_local_offset_is_reported_only() {
        let mut h = announced(CONTRACT_VERSION, &[]);
        h.report.utc_offset_s = Some(3_600);
        h.heard_utc_offset_s = Some(7_200);
        let readiness = judged(&h);
        assert_eq!(readiness.offset_mismatch, Some((3_600, 7_200)));
        assert!(readiness.takes_work());

        h.heard_utc_offset_s = Some(3_600);
        assert_eq!(judged(&h).offset_mismatch, None);
    }

    /// Only a reading against an expectation is judged: a robot in the middle
    /// of work, or one with no load sensor, is not.
    #[test]
    fn a_load_reading_against_the_expected_payload_is_judged() {
        assert_eq!(
            judge_payload(Some(true), Some(false)),
            Some(Unready::Payload { expected: true })
        );
        assert_eq!(
            judge_payload(Some(false), Some(true)),
            Some(Unready::Payload { expected: false })
        );
        assert_eq!(judge_payload(Some(true), Some(true)), None);
        assert_eq!(judge_payload(Some(false), Some(false)), None);
        assert_eq!(judge_payload(None, Some(true)), None);
        assert_eq!(judge_payload(Some(true), None), None);
        assert_eq!(Unready::Payload { expected: true }.code(), PAYLOAD_MISMATCH);
    }
}

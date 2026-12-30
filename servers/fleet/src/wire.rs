//! Wire-contract types for the realtime WebSocket channel (ADR-025).
//!
//! These are the payloads `serve::ws_router` broadcasts to web clients, plus the
//! bodies of its REST reads. They live outside the `serve` feature gate so the
//! `OpenAPI` export and its drift guard ([`crate::openapi`]) compile in the
//! default CI build — the schema is the client-facing contract source of truth
//! (`servers/fleet/openapi.json` → `npm run gen:api:fleet`), regardless of which
//! features built the binary.
//!
//! # Why the fanout carries state, not just positions
//!
//! The console's operations panel is two views over the same frame: a
//! **roster** ("robots are state, not events") and a **timeline** (orders /
//! missions / alarms as a time axis). Broadcasting only coordinates would force
//! the client to invent both, so the contract carries the robot's operating
//! state and one structured frame per domain event. Deriving [`RobotStatus`]
//! here — rather than in the client — keeps a single authority for "what is
//! this robot doing", the same reason ADR-025 moved the payload shapes into a
//! generated contract.

use std::collections::BTreeMap;

use utoipa::ToSchema;
use uuid::Uuid;

use probe_event::ProbeEvent;
use probe_fleet_interface::SelfCheck;

use crate::fleet_core::{PoseRequest, PoseRequestState};
use crate::readiness::{Input, Readiness};
use crate::signal_map::{SignalGrade, SignalMedium};
use crate::snapshot::{CIRCUIT_BREAKER, NotReady, PoseBlock, RobotSnapshot, UNCOMMANDED};

/// What a robot is doing, as the console roster groups it.
///
/// The console names four operator-facing states (ready, working, charging,
/// fault); [`Offline`](RobotStatus::Offline) is the fifth the fleet actually
/// distinguishes — a robot that is not communicating has not "failed", and
/// folding it into ready or fault would misreport a dead session.
/// [`Starting`](RobotStatus::Starting) is the same kind of distinction: a robot
/// still starting up is neither ready for work nor failed.
///
/// **The operating mode is not in here.** Folding it in (mode outranking fault
/// outranking activity) collapses two facts the operator needs at once: a robot
/// someone holds *while it carries a task* would lose the word for what it is
/// doing. The console draws them as two marks instead (a band and a tag for the
/// mode, the chip for this value), so precedence is carried by placement. The
/// mode itself rides the frame as [`RobotLive::mode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub enum RobotStatus {
    /// Healthy and idle — allocatable.
    Ready,
    /// Executing a task.
    Working,
    /// In a fleet-managed charge cycle (reserved, docking, or drawing power).
    Charging,
    /// Faulted or emergency-stopped.
    Fault,
    /// We are not hearing from this robot: it never reported, or it has been
    /// quiet past the offline threshold.
    Offline,
    /// Reporting, but still starting up (its boot self-checks): it takes no
    /// work yet, so calling it ready would offer the operator a robot the
    /// fleet will not assign.
    Starting,
}

/// One robot's live state in a fanout update (`fleet.robots.positions`).
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RobotLive {
    /// Runtime robot id.
    pub robot_id: Uuid,
    /// The serial the robot goes by (`robot_instances.serial_number`), for
    /// people to read. `None` for a robot registered without one, or whose
    /// serial a roster gave to another — the console then falls back to the
    /// runtime id.
    pub serial_number: Option<String>,
    /// X (metres).
    pub x: f64,
    /// Y (metres).
    pub y: f64,
    /// Orientation (radians).
    pub theta: f64,
    /// Whether `x`/`y`/`theta` are resolved against the site map.
    ///
    /// `false` means the robot has not localized: the coordinates above are
    /// placeholders, not a pose at the origin. The console must not draw them —
    /// it falls back to the operator's seed pose instead
    /// (`robot_instances.seed_pose`), which is the whole point of seeding one.
    ///
    /// The flag travels alongside the coordinates rather than making them
    /// optional because that is how VDA5050 itself models it
    /// (`agvPosition.localized`), and because the runtime frame guard on the
    /// console requires `x`/`y`/`theta` to be present numbers.
    pub localized: bool,
    /// Linear velocity (m/s).
    pub velocity: f64,
    /// The fleet's flow cap (m/s) as the robot says it holds it for the task it
    /// executes, `0` where the cap stands it on its way. `None` where it holds
    /// none or does not say, and on rewind frames recorded before this field
    /// existed. The robot's word, which may trail what the fleet last sent. See
    /// ADR-103.
    pub speed_cap_mps: Option<f64>,
    /// Reported operating mode (`RobotModeState` discriminant name).
    pub mode: String,
    /// What the robot is doing (`RobotRunState` discriminant name).
    ///
    /// # Why the run-state, pause and fault axes are optional
    ///
    /// Live frames always carry them. `Option` is for the **other** reader: Live
    /// Rewind replays MCAP segments recorded before these fields existed, and the
    /// retention window is 24 hours, so the console reads frames both with and
    /// without them. Declaring them required would make the generated client type
    /// assert a string that is `undefined` at runtime — the screen must be able to
    /// say *"this recording did not know"*.
    pub run_state: Option<String>,
    /// Whether the robot is held. `None` on rewind frames recorded before this
    /// field existed.
    pub paused: Option<bool>,
    /// Reported abnormality (`RobotFaultState` discriminant name). `None` on
    /// rewind frames recorded before this field existed.
    pub fault: Option<String>,
    /// Who must release the active emergency stop
    /// (`EmergencyStopRelease` discriminant name), when there is one.
    ///
    /// `None` both when nothing is stopped and on older frames — the operator's
    /// next action differs (walk to the vehicle vs clear it remotely), which is
    /// why it rides alongside rather than being folded into `fault`.
    pub estop_release: Option<String>,
    /// Battery state of charge, 0.0–1.0. `null` = the robot does not say, or has not
    /// reported yet.
    pub battery: Option<f64>,
    /// The task this robot is executing, if any.
    pub current_task: Option<Uuid>,
    /// Roster status the console groups by.
    pub status: RobotStatus,
    /// Whether the site has this robot in service (ADR-068).
    ///
    /// **Its own axis, not a status.** A robot switched off mid-task keeps
    /// carrying what it has — the override stops *new* work, it does not recall
    /// work already given — so this robot can be `Working` and out of service at
    /// the same time, and folding the two into [`RobotStatus`] would make one of
    /// those facts unsayable.
    ///
    /// Unlike the world objects, a robot has no design layer: the value is the
    /// override or nothing, and nothing means in service. `None` is the **rewind**
    /// case the fields above describe — a segment recorded before this field
    /// existed does not know, and the console reads absent as in service, because
    /// nothing could have been switched off before the feature existed.
    ///
    /// This is deliberately not `is_available`: that is a judgement the fleet
    /// derives (healthy + idle) and it stays off the wire. This one is a thing a
    /// person did, and the screen has to show it back to them.
    pub enabled: Option<bool>,
    /// The robot's **highest active alarm grade** (`AlarmGrade` `Display`), or
    /// `None` when it has no active alarm (ADR-054). This is the per-robot roster
    /// tint behind the one-bit `fault`; the full active set with codes and
    /// recovery kind rides `FleetUpdate.alarms`. `None` also on rewind frames
    /// recorded before this field existed — a robot with no alarm and an old frame
    /// read the same, and both mean "draw no alarm mark".
    pub alarm_grade: Option<String>,
    /// Planned route as the node-id chain the fleet routed for the in-flight
    /// task. Empty when the robot has no routed task. The console joins the ids
    /// against the live solution's overlay nodes to draw the dashed planned path —
    /// coordinates deliberately do not ride here, so the wire and the screen share
    /// one geometry source (the overlay).
    pub route: Vec<String>,
    /// Whether the fleet remembers a payload aboard this robot between orders
    /// (ADR-035): a robot so remembered takes only work pinned to it and does
    /// not leave for a charger.
    ///
    /// The fleet's memory, which a person can settle, kept apart from
    /// [`load`](Self::load), the robot's own sensor: the console shows both
    /// because a disagreement between them is what a person settles. `None` on
    /// rewind frames recorded before this field existed.
    pub payload_aboard: Option<bool>,
    /// Whether the robot carries a payload now, as the fleet judges it for its
    /// own decisions (charging, work): `present` on its way to a drop, held or
    /// left laden; `unknown` at a pickup or in a pick or drop step, where it may
    /// be either side; `absent` otherwise. A robot that works its slots by name goes by
    /// [`deck`](Self::deck): `absent` only with every slot known to be empty, where those
    /// decisions go by what the fleet knows to be aboard. This, not
    /// [`payload_aboard`](Self::payload_aboard), is what the robot carries
    /// during an order. `None` on rewind frames recorded before this field
    /// existed.
    pub carrying: Option<CarryingLive>,
    /// What each slot of the robot's payload deck holds, in the order of its model's deck.
    /// Left out for a robot that does not work its slots by name, whose payload the fields
    /// above say all of, and on rewind frames recorded before this field existed. See
    /// ADR-115.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deck: Vec<SlotLive>,
    /// The fleet remembers a payload aboard and nobody has said in which slot of
    /// [`deck`](Self::deck), beside those it names there. Left out where there is none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub payload_in_no_slot: bool,
    /// Where the robot is taking a held payload it was sent on with, by a person
    /// (`POST /missions/{id}/redirect`) or by the site's policy, and who sent it;
    /// `None` for a robot carrying out no redirect, and on rewind frames recorded
    /// before this field existed.
    pub redirect: Option<RedirectLive>,
    /// The robot's own load sensor: `Some(true)` a payload on board,
    /// `Some(false)` none, `None` when the robot reports no load sensor, so the
    /// fleet runs on its memory alone. Whether the two disagree is not judged
    /// here but by the fleet, which raises `robot_payload_mismatch` only for a
    /// robot with no work under way.
    pub load: Option<bool>,
    /// What the robot checks of itself and how far it has got: the check
    /// running, or the last one finished. `None` from a robot that does not say
    /// and on rewind frames recorded before this field existed.
    ///
    /// For the screen only. A robot under check takes no work because it is
    /// still starting up or still holds its charge task, and a failed step's
    /// grade is its alarm's, so the console reads those, not this. See ADR-090.
    pub self_check: Option<SelfCheckLive>,
    /// The robot's wireless link as it read it for its latest report. `None`
    /// from a robot that does not report one and on rewind frames recorded
    /// before this field existed. For the screen and the dead-spot map only.
    /// See ADR-110.
    pub link: Option<LinkLive>,
    /// Why the fleet gives the robot no new work, for its detail. `None` only
    /// on rewind frames recorded before this field existed. See ADR-088.
    pub intake: Option<IntakeLive>,
    /// The place a person last sent the robot (`POST /robots/{id}/pose`) and how that
    /// went; `None` where none was sent since the fleet started. See ADR-011.
    pub pose_request: Option<PoseRequestLive>,
    /// Why the robot cannot be sent a place now; `None` where it can. That it is driving
    /// is not among them: the robot refuses then.
    pub pose_blocked: Option<PoseBlock>,
}

/// A place a person sent a robot, and what the robot said to it. Times are Unix ms by the
/// clock of the frame's `wall_time_ms`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, ToSchema)]
pub struct PoseRequestLive {
    /// As `POST /robots/{id}/pose` answered it.
    pub request_id: Uuid,
    /// m.
    pub x: f64,
    /// m.
    pub y: f64,
    /// rad.
    pub theta: f64,
    /// User id of who sent it.
    pub by: String,
    /// When it was sent.
    pub sent_ms: u64,
    /// When the robot took or refused it; `None` until then, and where it never answered.
    pub answered_ms: Option<u64>,
    /// Where it stands.
    pub state: PoseRequestState,
    /// Why the robot refused: `pose_too_far`, `pose_other_map`, `pose_while_driving`,
    /// `pose_not_supported` or `pose_invalid`. `None` where it did not, or says it only in
    /// `robot_text`.
    pub refusal: Option<String>,
    /// How far the place is from where the robot measures itself, mm; with
    /// `pose_too_far`, where the robot says it.
    pub off_mm: Option<u32>,
    /// How far its heading is from the robot's, mrad; likewise.
    pub off_mrad: Option<u32>,
    /// What the robot wrote as it refused, in its own words.
    pub robot_text: Option<String>,
}

impl From<&PoseRequest> for PoseRequestLive {
    fn from(request: &PoseRequest) -> Self {
        let refused = &request.refused;
        Self {
            request_id: request.id,
            x: request.x,
            y: request.y,
            theta: request.theta,
            by: request.by.clone(),
            sent_ms: request.sent_ms,
            answered_ms: request.answered_ms,
            state: request.state,
            refusal: refused.refusal.map(|refusal| refusal.code().to_owned()),
            off_mm: refused.off.map(|off| off.mm),
            off_mrad: refused.off.map(|off| off.mrad),
            robot_text: refused.text.clone(),
        }
    }
}

/// `POST /robots/{id}/pose` body: where a person says the robot stands, on the map of the
/// layout in force.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct SendRobotPose {
    /// m.
    pub x: f64,
    /// m.
    pub y: f64,
    /// rad.
    pub theta: f64,
}

/// Answer to `POST /robots/{id}/pose`: the request the robot's frame follows from now on.
#[derive(Clone, Copy, Debug, serde::Serialize, ToSchema)]
pub struct RobotPoseSent {
    /// The request.
    pub request_id: Uuid,
}

/// What keeps new work from a robot, as the fleet judges its intake.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct IntakeLive {
    /// Reason codes, in the words the handover and a robot's own refusals use;
    /// empty where none holds. First at most one of the robot's state:
    /// `silent`, `settling`, `no_handover`, `initializing`, `not_automatic`,
    /// `emergency_stop`, `fault`, `alarm:<code>` or `not_localized`, which a robot
    /// that is not believed where it says it is gives as well. Then each of the
    /// fleet's findings: `contract_unsupported`, `layout_mismatch`, `clock_off`,
    /// `payload_mismatch`. Then what the fleet itself holds it to:
    /// `circuit_breaker`, `uncommanded` while it is stopped for having moved with no
    /// order, until a person has it, and `fleet_move:park`, `fleet_move:wait` or
    /// `fleet_move:rejoin`. A task the robot holds is no reason.
    pub refused: Vec<String>,
    /// Fitted capabilities the roster gives the robot and its announcement does
    /// not list: only work that needs one is kept from it.
    pub missing_capabilities: Vec<String>,
    /// The items the fleet has no input to judge the robot on, so nothing in
    /// `refused` speaks for or against them: of `contract`, `layout`, `clock`,
    /// `payload` and `capabilities`. All of them before the first judgement.
    /// `contract` and `capabilities` need the robot's announcement, `layout` a
    /// layout the fleet holds and the robot reports, `clock` a clock in its
    /// frame, `payload` a load sensor it can read while it has no work under
    /// way.
    pub not_judged: Vec<String>,
    /// The conduit contract version the robot announced for this boot. `None`
    /// from a robot that announces none, whose handover is not judged either.
    pub contract_version: Option<u32>,
}

/// A robot's wireless link sample as the console shows it. A value the robot
/// could not read is `None`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct LinkLive {
    /// `wifi`, `cellular` or `unknown`.
    pub medium: String,
    /// Wi-Fi: the RSSI. Cellular: the RSRP. dBm.
    pub signal_dbm: Option<i32>,
    /// Wi-Fi: the SNR. Cellular: the SINR. dB.
    pub quality_db: Option<i32>,
    /// Cellular only: the RSRQ, dB.
    pub rsrq_db: Option<i32>,
    /// Wi-Fi: the access point's BSSID. Cellular: the cell id.
    pub attach_id: Option<String>,
    /// Wi-Fi: the channel, as `ch36`. Cellular: the band, as `n78`.
    pub band: Option<String>,
    /// Retries since the robot booted.
    pub retries: Option<u64>,
    /// Failures since the robot booted.
    pub failures: Option<u64>,
    /// Moves to another access point or cell since the robot booted.
    pub attach_changes: Option<u64>,
}

impl LinkLive {
    /// The console's view of a reported sample.
    #[must_use]
    pub fn from_sample(sample: &probe_fleet_interface::LinkSample) -> Self {
        use probe_fleet_interface::LinkMedium;
        Self {
            medium: match sample.medium {
                LinkMedium::Wifi => "wifi",
                LinkMedium::Cellular => "cellular",
                LinkMedium::Unknown => "unknown",
            }
            .to_owned(),
            signal_dbm: sample.signal_dbm,
            quality_db: sample.quality_db,
            rsrq_db: sample.rsrq_db,
            attach_id: sample.attach_id.clone(),
            band: sample.band.clone(),
            retries: sample.retries,
            failures: sample.failures,
            attach_changes: sample.attach_changes,
        }
    }
}

/// A robot's self check as the console shows it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct SelfCheckLive {
    /// When the robot runs it (`CheckOccasion` discriminant name: `Boot`,
    /// `AfterCharge`, or `Unknown` for a value this build does not know).
    pub occasion: String,
    /// `false` while it runs.
    pub finished: bool,
    /// In the order the robot runs them; a step the robot's model does not run
    /// is not listed.
    pub steps: Vec<CheckStepLive>,
}

/// One step of a robot's self check.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct CheckStepLive {
    /// What it checks (`CheckItem` discriminant name; `Unknown` for a value this
    /// build does not know).
    pub item: String,
    /// How far it has got (`CheckStepState` discriminant name: `Waiting`,
    /// `Running`, `Passed`, `Unconfirmed`, `Failed`, or `Unknown`).
    pub state: String,
    /// The alarm code the step raised, when it failed or was not confirmed.
    pub code: Option<String>,
    /// The devices not answered yet, by their names in the robot's model.
    pub waiting_for: Vec<String>,
    /// How long the running step has run, ms.
    pub elapsed_ms: Option<u32>,
    /// How long the running step waits before it ends unanswered, ms.
    pub limit_ms: Option<u32>,
}

/// `GET /robots/{id}/drive-limits`: the limits a robot drives by now, as it
/// reports them, so the numbers a screen shows are the robot's own. See ADR-099.
#[derive(Clone, Debug, PartialEq, serde::Serialize, ToSchema)]
pub struct RobotDriveLimits {
    pub robot_id: Uuid,
    /// `None` from a robot that does not report them.
    pub reported: Option<DriveLimitsLive>,
    /// What the robot's hardware can do at all, as it announced it: the end of
    /// a gauge, never a limit the fleet applies (ADR-099). `None` from a robot
    /// that did not announce one.
    pub hardware: Option<Vec<AxisCeilingLive>>,
}

/// One axis's hardware ceiling.
#[derive(Clone, Debug, PartialEq, serde::Serialize, ToSchema)]
pub struct AxisCeilingLive {
    /// The axis, as [`AxisLimitLive::axis`] names it.
    pub axis: String,
    /// In the axis's own unit (m/s, m/s², rad/s², m/s³).
    pub value: f64,
}

impl AxisCeilingLive {
    /// The bounded axes of `limits`, in the motion kernel's order.
    #[must_use]
    pub fn list(limits: &probe_fleet_interface::AnnouncedLimits) -> Vec<Self> {
        let axes = limits.axes();
        probe_motion::drive_limits::Axis::ALL
            .into_iter()
            .filter_map(|axis| {
                Some(Self {
                    axis: axis.name().to_owned(),
                    value: (*axes.get(axis))?,
                })
            })
            .collect()
    }
}

/// A robot's drive limits as the console shows them.
#[derive(Clone, Debug, PartialEq, serde::Serialize, ToSchema)]
pub struct DriveLimitsLive {
    /// The axes something limits, in the motion kernel's order; an axis not
    /// listed is limited by nothing but the robot's own control.
    pub axes: Vec<AxisLimitLive>,
    /// The load mass gross-mass scaling used; `None` when the robot does not
    /// say.
    pub load_mass: Option<LoadMassLive>,
    /// The robot holds no drive settings from its fleet and drives by its
    /// hardware and site tuning alone; not an alarm by itself.
    pub without_settings: bool,
}

/// One axis's limit and what set it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, ToSchema)]
pub struct AxisLimitLive {
    /// The axis, as the motion kernel names it: `speed_mps`, `accel_mps2`,
    /// `decel_mps2`, `angular_accel_radps2`, `lateral_accel_mps2`, `jerk_mps3`
    /// or `lateral_jerk_mps3`.
    pub axis: String,
    pub value: f64,
    /// What set it: `hardware`, `site_tuning`, `gross_mass`, `pair`, `pinned`,
    /// `tag`, `calculated`, `battery`, `slowing_held`, `alarm_grade`,
    /// `fleet_traffic` (the fleet's flow cap), or `unknown` for a source this
    /// build does not know.
    pub source: String,
    /// The payload, for `pair`, `pinned`, `tag` and `calculated`.
    pub payload: Option<String>,
    /// The tag, for `tag`.
    pub tag: Option<String>,
    /// For `calculated`: `vehicle_tipping`, `load_tipping` or `sliding`.
    pub rule: Option<String>,
}

/// The load mass behind gross-mass scaling.
#[derive(Clone, Debug, PartialEq, serde::Serialize, ToSchema)]
pub struct LoadMassLive {
    /// `known`; `assumed_rated` when a weight is not recorded or the load not
    /// known, so it counts as the rated payload; `unknown` when the model has
    /// no rated payload either.
    pub kind: String,
    /// For `known` and `assumed_rated`.
    pub kg: Option<f64>,
}

impl DriveLimitsLive {
    #[must_use]
    pub fn from_report(report: &probe_fleet_interface::DriveLimitsReport) -> Self {
        use probe_fleet_interface::LimitSource;
        use probe_motion::drive_limits::{Axis, LoadMass, Rule};
        let axes = Axis::ALL
            .into_iter()
            .filter_map(|axis| {
                let limit = report.axes.get(axis).as_ref()?;
                let (source, payload, tag, rule) = match &limit.source {
                    LimitSource::Hardware => ("hardware", None, None, None),
                    LimitSource::SiteTuning => ("site_tuning", None, None, None),
                    LimitSource::GrossMass => ("gross_mass", None, None, None),
                    LimitSource::Pair { payload } => ("pair", Some(payload), None, None),
                    LimitSource::Pinned { payload } => ("pinned", Some(payload), None, None),
                    LimitSource::Tag { payload, tag } => ("tag", Some(payload), Some(tag), None),
                    LimitSource::Calculated { payload, rule } => (
                        "calculated",
                        Some(payload),
                        None,
                        Some(match rule {
                            Rule::VehicleTipping => "vehicle_tipping",
                            Rule::LoadTipping => "load_tipping",
                            Rule::Sliding => "sliding",
                        }),
                    ),
                    LimitSource::Battery => ("battery", None, None, None),
                    LimitSource::SlowingHeld => ("slowing_held", None, None, None),
                    LimitSource::AlarmGrade => ("alarm_grade", None, None, None),
                    LimitSource::FleetTraffic => ("fleet_traffic", None, None, None),
                    LimitSource::Unknown => ("unknown", None, None, None),
                };
                Some(AxisLimitLive {
                    axis: axis.name().to_owned(),
                    value: limit.value,
                    source: source.to_owned(),
                    payload: payload.cloned(),
                    tag: tag.cloned(),
                    rule: rule.map(str::to_owned),
                })
            })
            .collect();
        let load_mass = report.load_mass.map(|mass| match mass {
            LoadMass::Known(kg) => LoadMassLive {
                kind: "known".to_owned(),
                kg: Some(kg),
            },
            LoadMass::AssumedRated(kg) => LoadMassLive {
                kind: "assumed_rated".to_owned(),
                kg: Some(kg),
            },
            LoadMass::Unknown => LoadMassLive {
                kind: "unknown".to_owned(),
                kg: None,
            },
        });
        Self {
            axes,
            load_mass,
            without_settings: report.without_settings,
        }
    }
}

impl SelfCheckLive {
    fn from_check(check: &SelfCheck) -> Self {
        Self {
            occasion: format!("{:?}", check.occasion),
            finished: check.finished,
            steps: check
                .steps
                .iter()
                .map(|step| CheckStepLive {
                    item: format!("{:?}", step.item),
                    state: format!("{:?}", step.state),
                    code: step.code.clone(),
                    waiting_for: step.waiting_for.clone(),
                    elapsed_ms: step.elapsed_ms,
                    limit_ms: step.limit_ms,
                })
                .collect(),
        }
    }
}

impl RobotLive {
    /// Build a live entry from a tick snapshot.
    ///
    /// `charging` is the fleet's own view of whether this robot is inside a
    /// managed charge cycle — the snapshot cannot know it (the cycle lives in
    /// [`crate::fleet_core`], not in the robot's reported state).
    #[must_use]
    pub fn from_snapshot(
        snapshot: &RobotSnapshot,
        serial_number: Option<String>,
        charging: bool,
    ) -> Self {
        Self {
            robot_id: snapshot.robot_id,
            serial_number,
            x: snapshot.x,
            y: snapshot.y,
            theta: snapshot.theta,
            localized: snapshot.localized,
            velocity: snapshot.velocity,
            speed_cap_mps: snapshot
                .speed_cap
                .and_then(|held| held.speed_mmps)
                .map(|mmps| f64::from(mmps) / 1_000.0),
            mode: format!("{:?}", snapshot.mode),
            run_state: Some(format!("{:?}", snapshot.run_state)),
            paused: Some(snapshot.paused),
            fault: Some(format!("{:?}", snapshot.fault)),
            estop_release: snapshot.estop_release.map(|r| format!("{r:?}")),
            battery: snapshot.health.battery,
            current_task: snapshot.current_task,
            status: roster_status(snapshot, charging),
            // The live layer is the fleet's own knowledge, not the robot's
            // reported state, so the fanout joins it the way it joins the
            // charge-cycle status and the alarm grade.
            enabled: None,
            alarm_grade: None,
            route: Vec::new(),
            payload_aboard: None,
            carrying: None,
            deck: Vec::new(),
            payload_in_no_slot: false,
            redirect: None,
            load: snapshot.load,
            self_check: snapshot.self_check.as_ref().map(SelfCheckLive::from_check),
            link: snapshot.link.as_ref().map(LinkLive::from_sample),
            intake: Some(IntakeLive {
                refused: snapshot.unfit().iter().map(NotReady::code).collect(),
                missing_capabilities: Vec::new(),
                not_judged: Input::ALL.map(|item| item.code().to_owned()).to_vec(),
                contract_version: snapshot
                    .handover
                    .announce
                    .as_ref()
                    .map(|announce| announce.contract_version),
            }),
            pose_request: None,
            pose_blocked: snapshot.pose_blocked(),
        }
    }

    /// Show the software-update hold the fleet keeps the robot under as its
    /// task. The robot is never sent it and reports none, so it would read as
    /// ready for work it is not given.
    #[must_use]
    pub fn with_held_task(mut self, hold: Option<Uuid>) -> Self {
        if let Some(hold) = hold {
            self.current_task = Some(hold);
            if self.status == RobotStatus::Ready {
                self.status = RobotStatus::Working;
            }
        }
        self
    }

    /// Attach what the fleet itself holds the robot to, after its findings: a
    /// tripped circuit breaker (`circuit_breaker`), the stop of one that moved with
    /// no order (`uncommanded`) and a move of its own the
    /// robot is on or bound for (`fleet_move:park`, `fleet_move:wait` or
    /// `fleet_move:rejoin`). Each keeps work from the robot, pinned work
    /// included, as the core's allocation reads them.
    #[must_use]
    pub fn with_fleet_holds(
        mut self,
        tripped: bool,
        uncommanded: bool,
        own_move: Option<&str>,
    ) -> Self {
        if let Some(intake) = self.intake.as_mut() {
            if tripped {
                intake.refused.push(CIRCUIT_BREAKER.to_owned());
            }
            if uncommanded {
                intake.refused.push(UNCOMMANDED.to_owned());
            }
            if let Some(kind) = own_move {
                intake.refused.push(format!("fleet_move:{kind}"));
            }
        }
        self
    }

    /// Attach the fleet's findings on what the robot reports. Builder form for
    /// the reason the alarm grade is one: the judgement lives in
    /// [`crate::fleet_core`].
    #[must_use]
    pub fn with_readiness(mut self, readiness: Option<&Readiness>) -> Self {
        if let (Some(intake), Some(readiness)) = (self.intake.as_mut(), readiness) {
            let found = readiness.unready.iter().map(|u| u.code().to_owned());
            intake.refused.extend(found);
            intake.missing_capabilities.clone_from(&readiness.missing);
            intake.not_judged = readiness
                .unjudged
                .iter()
                .map(|item| item.code().to_owned())
                .collect();
        }
        self
    }

    /// Attach whether the site has this robot in service (ADR-068). Builder form
    /// for the same reason the alarm grade is one — the live layer lives in
    /// [`crate::fleet_core`], not in the robot's reported snapshot.
    #[must_use]
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = Some(enabled);
        self
    }

    /// Attach the planned node chain (builder form so the snapshot path and its
    /// tests stay unchanged — a robot without a routed task simply keeps `[]`).
    #[must_use]
    pub fn with_route(mut self, route: Vec<String>) -> Self {
        self.route = route;
        self
    }

    /// Attach the robot's highest active alarm grade (ADR-054). Builder form so
    /// the snapshot path stays unchanged — the grade lives in the fleet's
    /// `AlarmManager`, not the robot's reported snapshot, so the fanout joins it
    /// here the way it joins the charge-cycle status.
    #[must_use]
    pub fn with_alarm_grade(mut self, grade: Option<String>) -> Self {
        self.alarm_grade = grade;
        self
    }

    /// Attach whether the fleet remembers a payload aboard this robot (ADR-035).
    /// Builder form for the reason the alarm grade is one: the memory lives in
    /// [`crate::fleet_core`], not in the robot's report.
    #[must_use]
    pub fn with_payload_aboard(mut self, aboard: bool) -> Self {
        self.payload_aboard = Some(aboard);
        self
    }

    /// Attach where the robot is taking a payload a person sent on with it.
    /// Builder form for the reason [`with_payload_aboard`](Self::with_payload_aboard)
    /// is one.
    #[must_use]
    pub fn with_redirect(mut self, redirect: Option<RedirectLive>) -> Self {
        self.redirect = redirect;
        self
    }

    /// Attach the place last sent the robot. Builder form for the reason
    /// [`with_payload_aboard`](Self::with_payload_aboard) is one.
    #[must_use]
    pub fn with_pose_request(mut self, request: Option<&PoseRequest>) -> Self {
        self.pose_request = request.map(Into::into);
        self
    }

    /// Attach whether the fleet judges this robot to carry a payload now.
    /// Builder form for the reason [`with_payload_aboard`](Self::with_payload_aboard)
    /// is one.
    #[must_use]
    pub fn with_carrying(mut self, carrying: CarryingLive) -> Self {
        self.carrying = Some(carrying);
        self
    }

    /// Attach what each slot of the robot holds, and whether there is one `in_no_slot` anyone
    /// knows. Builder form for the reason [`with_payload_aboard`](Self::with_payload_aboard)
    /// is one.
    #[must_use]
    pub fn with_deck(mut self, deck: Vec<crate::fleet_core::SlotAboard>, in_no_slot: bool) -> Self {
        self.deck = deck.into_iter().map(SlotLive::from).collect();
        self.payload_in_no_slot = in_no_slot;
        self
    }
}

/// What one slot of a robot's payload deck holds now.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct SlotLive {
    /// The slot, as the robot's model names it.
    pub slot: String,
    /// Whether a payload is in it, as the fleet judges it for its own decisions. `unknown`
    /// also where nothing is known to be in it and it has no sensor to say so.
    pub carrying: CarryingLive,
    /// Whether the fleet remembers one there between orders.
    pub payload_aboard: bool,
    /// The slot's own sensor: `true` a payload in it, `false` none, `null` where it has
    /// none or the robot is silent.
    pub load: Option<bool>,
    /// The type of the payload the fleet judges to be there, where it is known.
    pub payload_type: Option<String>,
    /// Its identifier, where it is known.
    pub payload_id: Option<String>,
}

impl From<crate::fleet_core::SlotAboard> for SlotLive {
    fn from(slot: crate::fleet_core::SlotAboard) -> Self {
        Self {
            slot: slot.slot,
            carrying: slot.judgement.into(),
            payload_aboard: slot.remembered,
            load: slot.reads,
            payload_type: slot.payload_type,
            payload_id: slot.payload_id,
        }
    }
}

/// Whether a robot carries a payload now, as the fleet judges it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CarryingLive {
    /// On its way to the destination, held, or left laden by a finished mission.
    Present,
    /// At the pickup, or in a pick or drop step: it may be either side.
    Unknown,
    /// Not on the robot.
    Absent,
}

impl From<crate::payload_hold::PayloadJudgement> for CarryingLive {
    fn from(judgement: crate::payload_hold::PayloadJudgement) -> Self {
        use crate::payload_hold::PayloadJudgement;
        match judgement {
            PayloadJudgement::Present => Self::Present,
            PayloadJudgement::Unknown => Self::Unknown,
            PayloadJudgement::Absent => Self::Absent,
        }
    }
}

/// Map a snapshot (+ charge-cycle membership) onto the roster vocabulary.
///
/// **Precedence: not communicating → abnormality → starting up → activity.**
/// Everything below the first line is the last thing we were told, and a
/// faulted robot that also happens to be docked is a fault first. A robot
/// starting up has no activity yet that the roster could name.
///
/// The operating mode is deliberately absent — it is its own axis and the
/// console draws it as its own mark ([`RobotStatus`] doc). Assignment does not
/// read this value either; that is
/// [`RobotSnapshot::is_available`](crate::snapshot::RobotSnapshot::is_available).
///
/// Low battery is not a status of its own — a robot on low battery stays Ready
/// or Working and the battery column says the rest.
fn roster_status(snapshot: &RobotSnapshot, charging: bool) -> RobotStatus {
    if !snapshot.reported || snapshot.silent {
        RobotStatus::Offline
    } else if !snapshot.fault.is_clear() {
        RobotStatus::Fault
    } else if snapshot.run_state == probe_fleet_interface::RobotRunState::Initializing {
        RobotStatus::Starting
    } else if charging {
        RobotStatus::Charging
    } else if snapshot.current_task.is_some() {
        RobotStatus::Working
    } else {
        RobotStatus::Ready
    }
}

/// Which timeline lane an event belongs to — the console's filter chips
/// (all, order, mission, robot, alarm).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub enum EventCategory {
    /// Order lifecycle.
    Order,
    /// Mission lifecycle.
    Mission,
    /// Robot-scoped progress (tasks, zones, charging, instructions).
    Robot,
    /// Alarms, emergencies and denials the operator must notice.
    Alarm,
    /// Run-level bookkeeping — visible only under the "all" filter.
    System,
}

/// One domain event, flattened for the console timeline (`fleet.events`).
///
/// The payload deliberately carries **ids and a detail string, not a rendered
/// sentence**: the label is i18n'd client-side from [`kind`](FleetEvent::kind),
/// so adding a language never requires a server release.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct FleetEvent {
    /// Sim-time of the event (ms) — the timeline ordering key.
    pub sim_time_ms: u64,
    /// `ProbeEvent` discriminant name (the i18n key).
    pub kind: String,
    /// Lane the console files it under.
    pub category: EventCategory,
    /// Subject robot, when the variant names one.
    pub robot_id: Option<String>,
    /// Subject mission, when the variant names one.
    pub mission_id: Option<String>,
    /// Subject order, when the variant names one.
    pub order_id: Option<String>,
    /// Alarm severity, for `Alarm` events that carry one: of an `AlarmCleared` frame the one
    /// the alarm last stood at.
    pub severity: Option<String>,
    /// Which layer authored an alarm (ADR-055) — `Robot` or `Control` — for
    /// `AlarmRaised` frames. `None` for non-alarm events. Preserves the origin
    /// that `robot_id` alone would blur (order alarms carry an order id here).
    pub origin: Option<String>,
    /// Free-form detail (error text, zone, charger, reason) — already the most
    /// specific thing the event knows.
    pub detail: Option<String>,
    /// Code the console words `detail` from, falling back to `detail`: the alarm
    /// code of an `AlarmRaised` or `AlarmCleared` frame, or the mission name's code
    /// of a mission frame.
    pub code: Option<String>,
    /// Values the code, or an event with no code the kind, is filled with; `None` when it
    /// has none.
    pub params: Option<BTreeMap<String, String>>,
    /// Why the order or mission of an event that says one ended did so, by the codes of
    /// [`OrderEndingCount::end_reason`]. Absent for any other event, a plain completion, and an end the fleet has no code
    /// for: `detail` alone says that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_reason: Option<String>,
}

impl FleetEvent {
    /// Flatten a recorded [`ProbeEvent`] into a timeline frame.
    #[must_use]
    #[allow(clippy::too_many_lines)] // RATIONALE: one arm per event variant; a
    // flat exhaustive match is the readable form and the compiler enforces that
    // a new variant is classified rather than silently defaulting to `System`.
    pub fn from_event(event: &ProbeEvent) -> Self {
        let sim_time_ms = event.envelope().sim_time.as_ms();
        let kind = ProbeEvent::type_name(event).to_string();
        let mut frame = Self {
            sim_time_ms,
            kind,
            category: EventCategory::System,
            robot_id: None,
            mission_id: None,
            order_id: None,
            severity: None,
            origin: None,
            detail: None,
            code: None,
            params: None,
            end_reason: None,
        };

        match event {
            ProbeEvent::SimulationStarted { solution_id, .. } => {
                frame.detail = Some(solution_id.clone());
            }
            ProbeEvent::SimulationStopped { reason, .. } => {
                frame.detail = Some(reason.clone());
            }
            ProbeEvent::WorldStateChanged { .. } => {}

            ProbeEvent::MissionStarted { mission_id, .. } => {
                frame.category = EventCategory::Mission;
                frame.mission_id = Some(mission_id.clone());
            }
            ProbeEvent::MissionCompleted {
                mission_id,
                end_reason,
                ..
            } => {
                frame.category = EventCategory::Mission;
                frame.mission_id = Some(mission_id.clone());
                frame.end_reason.clone_from(end_reason);
            }
            ProbeEvent::MissionFailed {
                mission_id,
                error,
                end_reason,
                ..
            } => {
                frame.category = EventCategory::Mission;
                frame.mission_id = Some(mission_id.clone());
                frame.end_reason.clone_from(end_reason);
                frame.detail = Some(error.clone());
            }

            ProbeEvent::TaskStarted {
                task_id, robot_id, ..
            }
            | ProbeEvent::TaskCompleted {
                task_id, robot_id, ..
            } => {
                frame.category = EventCategory::Robot;
                frame.robot_id = Some(robot_id.clone());
                frame.detail = Some(task_id.clone());
            }
            ProbeEvent::TaskFailed {
                task_id,
                robot_id,
                error,
                ..
            } => {
                // A one-off fact like its siblings: what an operator must act on
                // stands as an alarm (a hold, the robot's fault), not this entry.
                frame.category = EventCategory::Robot;
                frame.robot_id = Some(robot_id.clone());
                frame.detail = Some(format!("{task_id}: {error}"));
            }

            ProbeEvent::RobotStateUpdated { robot_id, .. } => {
                frame.category = EventCategory::Robot;
                frame.robot_id = Some(robot_id.clone());
            }

            ProbeEvent::RobotPoseSent {
                robot_id,
                request_id,
                by,
                role,
                x,
                y,
                theta,
                ..
            } => {
                frame.category = EventCategory::Robot;
                frame.robot_id = Some(robot_id.clone());
                frame.params = Some(params_of([
                    ("request_id", Some(request_id.clone())),
                    ("by", Some(by.clone())),
                    ("role", Some(role.clone())),
                    ("x", Some(format!("{x:.3}"))),
                    ("y", Some(format!("{y:.3}"))),
                    ("theta", Some(format!("{theta:.3}"))),
                ]));
            }
            ProbeEvent::RobotPoseAnswered {
                robot_id,
                request_id,
                state,
                refusal,
                off_mm,
                off_mrad,
                text,
                ..
            } => {
                frame.category = EventCategory::Robot;
                frame.robot_id = Some(robot_id.clone());
                frame.detail.clone_from(text);
                frame.params = Some(params_of([
                    ("request_id", Some(request_id.clone())),
                    ("state", Some(state.clone())),
                    ("refusal", refusal.clone()),
                    ("off_mm", off_mm.map(|mm| mm.to_string())),
                    ("off_mrad", off_mrad.map(|mrad| mrad.to_string())),
                ]));
            }

            ProbeEvent::ZoneEntryGranted {
                robot_id, zone_id, ..
            } => {
                frame.category = EventCategory::Robot;
                frame.robot_id = Some(robot_id.clone());
                frame.detail = Some(zone_id.clone());
            }
            ProbeEvent::ZoneEntryDenied {
                robot_id,
                zone_id,
                reason,
                ..
            } => {
                frame.category = EventCategory::Robot;
                frame.robot_id = Some(robot_id.clone());
                frame.detail = Some(format!("{zone_id}: {reason}"));
            }

            ProbeEvent::AlarmRaised {
                source,
                alarm_code,
                grade,
                message,
                origin,
                params,
                standing,
                ..
            } => {
                // A one-off fact stays on the timeline as run bookkeeping, with no
                // grade, so no badge, strip or day count takes it for an alarm.
                if *standing {
                    frame.category = EventCategory::Alarm;
                    frame.severity = Some(grade.clone());
                }
                frame.robot_id = Some(source.clone());
                frame.origin = Some(origin.clone());
                frame.detail = Some(format!("{alarm_code}: {message}"));
                frame.code = Some(alarm_code.clone());
                frame.params = (!params.is_empty()).then(|| params.clone());
            }
            ProbeEvent::AlarmCleared {
                source,
                alarm_code,
                message,
                params,
                grade,
                ..
            } => {
                frame.category = EventCategory::Alarm;
                frame.severity.clone_from(grade);
                frame.robot_id = Some(source.clone());
                frame.detail = Some(if message.is_empty() {
                    alarm_code.clone()
                } else {
                    format!("{alarm_code}: {message}")
                });
                frame.code = Some(alarm_code.clone());
                frame.params = (!params.is_empty()).then(|| params.clone());
            }

            ProbeEvent::EstopEngaged {
                stop_id,
                scope,
                robot_id,
                cause,
                actor,
                by,
                role,
                ..
            } => {
                frame.category = EventCategory::Alarm;
                frame.severity = Some("Emergency".to_owned());
                frame.robot_id.clone_from(robot_id);
                frame.params = Some(params_of([
                    ("stop_id", Some(stop_id.clone())),
                    ("scope", Some(scope.clone())),
                    ("cause", Some(cause.clone())),
                    ("actor", Some(actor.clone())),
                    ("by", by.clone()),
                    ("role", role.clone()),
                ]));
            }
            ProbeEvent::EstopReleased {
                stop_id,
                scope,
                robot_id,
                by,
                role,
                ..
            } => {
                frame.category = EventCategory::Alarm;
                frame.robot_id.clone_from(robot_id);
                frame.params = Some(params_of([
                    ("stop_id", Some(stop_id.clone())),
                    ("scope", Some(scope.clone())),
                    ("by", Some(by.clone())),
                    ("role", Some(role.clone())),
                ]));
            }
            ProbeEvent::EstopResumed { by, role, .. } => {
                frame.category = EventCategory::Alarm;
                frame.params = Some(params_of([
                    ("by", Some(by.clone())),
                    ("role", Some(role.clone())),
                ]));
            }

            ProbeEvent::ChargingStarted {
                robot_id,
                charger_id,
                ..
            }
            | ProbeEvent::ChargingCompleted {
                robot_id,
                charger_id,
                ..
            } => {
                frame.category = EventCategory::Robot;
                frame.robot_id = Some(robot_id.clone());
                frame.detail = Some(charger_id.clone());
            }

            ProbeEvent::OrderReceived {
                order_id, source, ..
            } => {
                frame.category = EventCategory::Order;
                frame.order_id = Some(order_id.clone());
                frame.detail = Some(source.clone());
            }
            ProbeEvent::OrderCompleted {
                order_id,
                end_reason,
                ..
            } => {
                frame.category = EventCategory::Order;
                frame.order_id = Some(order_id.clone());
                frame.end_reason.clone_from(end_reason);
            }
            ProbeEvent::OrderFailed {
                order_id,
                error,
                end_reason,
                ..
            } => {
                frame.category = EventCategory::Order;
                frame.order_id = Some(order_id.clone());
                frame.end_reason.clone_from(end_reason);
                frame.detail = Some(error.clone());
            }
            // The reason rides `detail` as its discriminant name — the console
            // translates it, so the lane carries vocabulary, not prose.
            ProbeEvent::OrderRejected {
                order_id, reason, ..
            } => {
                frame.category = EventCategory::Order;
                frame.order_id = Some(order_id.clone());
                frame.detail = Some(reason.clone());
            }
            ProbeEvent::OrderCancelled {
                order_id,
                kind,
                robot_id,
                end_reason,
                ..
            } => {
                frame.category = EventCategory::Order;
                frame.order_id = Some(order_id.clone());
                frame.end_reason.clone_from(end_reason);
                frame.detail = Some(kind.clone());
                // The carrier is the payload's location — the timeline row lets
                // the operator go straight to the robot holding the goods.
                frame.robot_id.clone_from(robot_id);
            }
        }

        frame
    }
}

/// The values an event is told with, those it has.
fn params_of<const N: usize>(values: [(&str, Option<String>); N]) -> BTreeMap<String, String> {
    let values = values.into_iter();
    values
        .filter_map(|(name, value)| Some((name.to_owned(), value?)))
        .collect()
}

/// One active mission, as the console's mission lane lists it.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct MissionLive {
    /// Mission id.
    pub mission_id: Uuid,
    /// Lifecycle state name.
    pub state: String,
    /// Total tasks in the DAG.
    pub total_tasks: u32,
    /// Tasks completed so far.
    pub completed_tasks: u32,
    /// The mission waits to be given to a robot: none is chosen for it. One whose robot
    /// stands between two of its tasks does not, and a held one waits for a person. Work whose
    /// order names its robot waits until that robot is sent the first of it. An order becomes
    /// the fleet's the moment it arrives, so this, not the order's state, is what an unassigned
    /// count reads, and while it is set the order takes another priority.
    pub waiting_for_robot: bool,
    /// Whether to offer `POST /missions/{id}/hold`: its robot has the payload, or may have, is
    /// not at the work, and that has lasted a few seconds. What changes since is refused there.
    pub can_hold: bool,
}

/// One order the fleet is carrying, as the console's order lane lists it.
///
/// Carries the upstream's own identifier alongside the Probe id: an operator
/// reading this row is usually about to answer a question that arrived in the
/// upstream system's vocabulary, and a row that cannot be matched to that
/// question is a row they cannot use.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct OrderLive {
    /// Probe-issued order id.
    pub order_id: Uuid,
    /// The upstream system's own identifier.
    pub external_id: String,
    /// Who issued it — `MES` / `WMS` / `ORDER_SIM` as the adapter declared at
    /// intake, or `CONSOLE` for an order an operator entered (uppercase, matching
    /// `proto/order.proto`).
    pub source: String,
    /// `OrderState` discriminant name.
    pub state: String,
    /// Pickup location id.
    pub origin: String,
    /// Drop-off location id: where the order takes its payload now.
    pub destination: String,
    /// Where it went before the upstream last changed the destination. Absent where that
    /// never was changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination_changed_from: Option<String>,
    /// The payload type the order carries, by name: the one it names, or the one the
    /// job template it runs says. Empty = none said.
    pub payload_type: String,
    /// The identifier of the payload the order moves, when it names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload_id: Option<String>,
    /// Which payload the order names and which one its robot took on. Absent for an order that
    /// names none and of which none was read, and for one that ended a while ago, whose
    /// missions the fleet holds no more: the ledger keeps what was read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload_identity: Option<HeldPayloadIdentity>,
    /// How urgent it is: `0` low, `1` normal, `2` high, `3` urgent.
    pub priority: u32,
    /// Who set the priority it has: the order itself, the upstream or a person
    /// since, or its waiting for a robot.
    pub priority_by: crate::order::PrioritySetBy,
    /// Missions this order was converted into (the console joins them against
    /// `missions` to show progress without the server pre-aggregating it).
    pub mission_ids: Vec<Uuid>,
    /// `RejectionReason` discriminant name — present exactly when `state` is
    /// `Rejected` (ADR-034). A refused row that cannot say why sends the
    /// operator to the logs.
    pub rejection_reason: Option<String>,
    /// `CancelKind` discriminant name — present exactly when `state` is
    /// `Cancelled`. Whether missions were already out changes what the operator
    /// should go and check.
    pub cancel_kind: Option<String>,
    /// The last withdrawal by the upstream that the fleet refused, the payload being, or
    /// maybe being, aboard a robot. Absent when none was. It stays once the order has ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancel_refusal: Option<crate::order::CancelRefused>,
    /// The order was cancelled and stays open until the robots that may still have some of it
    /// say what became of that. Absent for any other order, one that ended, and one held for a
    /// person, which `/missions/held` lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancel_waits_for: Option<CancelWaitsFor>,
    /// The order's work broke off before its payload was taken on, and the fleet gave it out
    /// again by itself. Absent for work that never was, and for an order that ended a while ago.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub given_again: Option<GivenAgain>,
}

/// Work of an order that the fleet gave out again.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct GivenAgain {
    /// How many times it was given out again by now: `1` while the second try is under way or
    /// waits for a robot.
    pub times: u32,
    /// What it broke off for last: `emergency_stop` · `task_failed` · `circuit_breaker` ·
    /// `restored_unclaimed` (its robot came back without it, not in time after a restart, or
    /// was taken off the roster) · `dispatch_refused` (its robot kept refusing the rest).
    pub reason: String,
    /// The robot it broke off at last.
    pub robot_id: Uuid,
}

/// What a cancelled order that has not ended yet waits for.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct CancelWaitsFor {
    /// What it was cancelled for: `upstream_cancel` · `operator_cancel` ·
    /// `deadline_exceeded` · `solution_stop` · `world_swap`.
    pub cause: String,
    /// The robots whose word it waits for. Empty for the moment after a restart in which
    /// none is known.
    pub robot_ids: Vec<Uuid>,
}

/// One zone's live occupancy for the console's occupancy colouring. Only zones
/// with an occupant or a reservation ride the frame — an absent zone id means
/// "empty", so the per-tick payload stays proportional to activity, not to
/// layout size.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct ZoneLive {
    /// Overlay/world zone id (the console joins it against the live solution's
    /// overlay zones).
    pub zone_id: String,
    /// Robots physically inside the zone polygon.
    pub occupants: Vec<Uuid>,
    /// Robots granted entry by traffic that have not physically crossed yet.
    pub reserved: Vec<Uuid>,
    /// Outline `[x, y]` (m) of a zone the fleet draws itself, a door's
    /// (`door:<placement id>`), which no overlay holds; absent for the
    /// overlay's own zones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub polygon: Option<Vec<[f64; 2]>>,
}

/// Answer to `POST /doors/{id}/closed`: the door whose left-open alarm a person
/// cleared.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct DoorClosed {
    /// The door's placement id.
    pub door: String,
}

/// Answer to `POST /robots/{id}/breaker/release`: the robot a person let go.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct BreakerReleased {
    /// The robot.
    pub robot_id: Uuid,
    /// The failures in a row it had when released: fewer than trip the breaker
    /// where something else held it.
    pub failures: u32,
}

/// One charge station's live state for the console's equipment status colouring.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct ChargerLive {
    /// Charger id — matches the overlay equipment id when the runner built its
    /// stations from the same world IR (`WORLD_IR_PATH`).
    pub charger_id: String,
    /// `ChargerStatus` discriminant name (`Available` / `Reserved` / `Charging`
    /// / `Fault` / `Offline`).
    pub status: String,
    /// The robot this station is reserved for or charging, if any.
    pub robot_id: Option<Uuid>,
}

/// One standing active alarm in the fanout (`fleet.alarms`, ADR-054).
///
/// The always-on alarm panel reads this list — the current active set the fleet
/// holds in its `AlarmManager`, not the transient event lane: conditions that
/// stand until they clear, about a robot, an order or the fleet itself.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct AlarmLive {
    /// Who it is about: a robot's runtime id, an order id, or `fleet`.
    pub source: String,
    /// Structured code (`estop_activated`, `motor_overheat`, …).
    pub code: String,
    /// Severity (`AlarmGrade` `Display`: `Caution`…`Critical`).
    pub grade: String,
    /// Human-readable message.
    pub message: String,
    /// How it clears — what the operator must do (`Auto` / `Manual` / `None`).
    pub recovery: String,
    /// Which layer authored it (ADR-055) — `Robot` or `Control`. Distinct from
    /// `source` (who it is *about*): a `robot_state_mismatch` alarm is
    /// `Control` but its `source` is a robot id. Presentation stays a single
    /// unified channel; this rides along so the origin is not lost.
    pub origin: String,
    /// Sim time it was raised (ms) — the panel shows how long it has stood.
    pub raised_at_ms: u64,
    /// Values the console words the sentence with from `code`; empty for a
    /// robot's own alarm, whose `message` is shown as written.
    pub params: BTreeMap<String, String>,
    /// What a robot's alarm is about (`power`, `drive`, `safety_sensor`,
    /// `communication`, `localization`, `payload`, `system`, `other`); absent for
    /// the fleet's own alarms. See ADR-079 D5.
    pub category: Option<String>,
}

impl AlarmLive {
    /// Flatten a domain [`Alarm`](probe_alarm::Alarm) for the fanout.
    #[must_use]
    pub fn from_alarm(alarm: &probe_alarm::Alarm) -> Self {
        Self {
            source: alarm.source.clone(),
            code: alarm.code.to_string(),
            grade: alarm.grade.to_string(),
            message: alarm.message.clone(),
            recovery: format!("{:?}", alarm.recovery),
            origin: alarm.origin.as_str().to_owned(),
            raised_at_ms: alarm.raised_at_ms,
            params: alarm.params.clone(),
            category: alarm.category.clone(),
        }
    }
}

/// A per-tick fanout update broadcast to WebSocket clients.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct FleetUpdate {
    /// Simulated time after the tick (ms).
    pub sim_time_ms: u64,
    /// Wall-clock capture time (Unix epoch ms). The rewind bar shows operator
    /// local time from this — sim time alone cannot answer "when did this actually
    /// happen" once the sim clock is scaled or restarted.
    pub wall_time_ms: u64,
    /// Live state of every registered robot (`fleet.robots.positions`).
    pub robots: Vec<RobotLive>,
    /// Events recorded during this tick (`fleet.events`).
    pub events: Vec<FleetEvent>,
    /// Missions that are still running (`fleet.missions`).
    pub missions: Vec<MissionLive>,
    /// Orders the fleet is carrying, plus the most recently resolved ones.
    /// Empty when no upstream system is wired.
    pub orders: Vec<OrderLive>,
    /// Occupied/reserved zones this tick. Empty when no world is configured.
    pub zones: Vec<ZoneLive>,
    /// Registered charge stations. Empty when the runner has none.
    pub chargers: Vec<ChargerLive>,
    /// Standing active alarms across the fleet (`fleet.alarms`, ADR-054) —
    /// what the always-on alarm panel shows. Empty when nothing is active.
    pub alarms: Vec<AlarmLive>,
    /// The fleet's emergency stops, and who still stands of them (ADR-088). `None` while the
    /// stored ones are not read (`fleet_estop_latch_unread`), and on rewind frames recorded
    /// before this field existed.
    pub estop: Option<crate::estop_live::EstopLive>,
}

/// Stream discriminant of a full-frame rewind entry: the payload is one
/// [`FleetUpdate`] JSON, identical to what the WebSocket fanout broadcast at
/// that instant — replay reuses the client's live frame path unchanged.
pub const REWIND_FRAME_KIND: &str = "Frame";

/// One Live-Rewind stream entry, as `GET /rewind/window` returns it
/// (ADR-003 layer 2).
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RewindEntry {
    /// Simulated time the entry was recorded (ms) — the stream ordering key.
    pub sim_time_ms: u64,
    /// Entry discriminant: [`REWIND_FRAME_KIND`] or a `ProbeEvent` name.
    pub kind: String,
    /// Opaque JSON body (a [`FleetUpdate`] for frames).
    pub payload: String,
}

/// One closed recording segment in `GET /rewind/manifest` (ADR-042) — the
/// console's timeline bar is drawn from these ranges, no frames needed.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RewindSegment {
    /// Segment file name (opaque id; also what an operator opens in Foxglove).
    pub file: String,
    /// Wall-clock ms when the segment was opened (from the file name). Not for
    /// placing it: `wall_from_ms` is.
    pub wall_start_ms: u64,
    /// Frame wall-clock ms of the segment's first entry: where it starts on a
    /// wall-clock track.
    pub wall_from_ms: u64,
    /// Frame wall-clock ms of the segment's last entry.
    pub wall_to_ms: u64,
    /// The run's name: the number of the first segment it opened. It stays
    /// when retention deletes the run's earlier segments, where `run` shifts.
    pub run_id: u64,
    /// First entry's sim time (ms) held by this segment.
    pub sim_from_ms: u64,
    /// Last entry's sim time (ms) held by this segment.
    pub sim_to_ms: u64,
    /// Entries recorded in this segment.
    pub entries: u64,
    /// Whether the segment carries a summary index (chunk-seekable). A crash
    /// leftover adopted without one is still replayable, just linearly.
    pub seekable: bool,
    /// Recording run this segment belongs to (0-based, wall order). The sim
    /// clock restarts with the server, so sim ranges repeat across runs — a
    /// window request is resolved within the **latest** run that covers it.
    /// Not a name: use `run_id`.
    pub run: u32,
}

/// The run recording now, as `GET /rewind/manifest` reports it: known before
/// it has sealed a segment.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RewindRun {
    /// The run's name, as its segments' `run_id` will carry it.
    pub run_id: u64,
    /// Frame wall-clock ms of its first frame.
    pub wall_from_ms: u64,
    /// Sim ms of its first frame.
    pub sim_from_ms: u64,
    /// Frame wall-clock ms of its latest frame.
    pub wall_reached_ms: u64,
    /// Sim ms of its latest frame.
    pub sim_reached_ms: u64,
}

/// Response of `GET /rewind/manifest` — the recording's shape, not its bytes.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RewindManifest {
    /// Closed segments, oldest first (wall order).
    pub segments: Vec<RewindSegment>,
    /// Whether a live tail exists past the last closed segment (the open
    /// segment's span, served from the event stream).
    pub has_live_tail: bool,
    /// Span (seconds) a `window` request gets when it names none.
    pub default_span_secs: u32,
    /// Largest span (seconds) a `window` request may name.
    pub max_span_secs: u32,
    /// The run recording now; `null` before its first frame.
    pub current_run: Option<RewindRun>,
    /// How long the recording is kept (seconds): the length of the track.
    /// `null` when the retention setting is not served.
    pub retention_secs: Option<u64>,
}

/// Response of `GET /rewind/window?at_ms&span_secs` — the frames and events
/// covering the playback head, and nothing else (ADR-042: transfer scales
/// with what is watched, never with how long the site has been up).
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RewindWindow {
    /// Entries whose `sim_time_ms` falls in `[at_ms, at_ms + span]`, oldest
    /// first.
    pub entries: Vec<RewindEntry>,
    /// True when the byte budget cut the window short — the client should ask
    /// again from the last entry it got instead of assuming full coverage
    /// (silent truncation reads as "nothing happened after this").
    pub truncated: bool,
    /// The run that answered a wall-clock request; `null` where no run was
    /// recording then, and for a sim-time request.
    pub run_id: Option<u64>,
    /// The sim time a wall-clock request's start fell on in that run.
    pub sim_from_ms: Option<u64>,
}

/// Response of `GET /rewind/marks` — the events along a wall-clock track,
/// gathered into buckets so the read stays the same size however long the
/// track (ADR-042).
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RewindMarks {
    /// Wall-clock length (ms) of one bucket; bucket `i` starts at
    /// `from_wall_ms + i * bucket_ms`.
    pub bucket_ms: u64,
    /// Buckets holding events, oldest first; empty ones are left out.
    pub buckets: Vec<RewindMarkBucket>,
}

/// One bucket of [`RewindMarks`].
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RewindMarkBucket {
    /// 0-based bucket from the track's start.
    pub index: u32,
    /// Events in the bucket (`AlarmCleared` not counted).
    pub count: u64,
    /// Highest alarm grade in the bucket (`Caution` < `Warning` < `Danger` <
    /// `Emergency` < `Critical`); `null` when it holds no graded alarm.
    pub top_grade: Option<String>,
    /// The event that stands for the bucket: the highest-graded, the latest
    /// of them on a tie.
    pub event: TimelineRow,
}

// ── Ops-history timeline (ADR-056) ───────────────────────────────────────────

/// One `(category, grade)` count within a day — the summary the console's
/// severity chips fold client-side (`Alarm` category by severity).
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct TimelineCount {
    /// Lane (`Order`/`Mission`/`Robot`/`Alarm`/`System`).
    pub category: String,
    /// Severity grade, `null` for events with none.
    pub grade: Option<String>,
    /// How many events of this bucket fall in the day window.
    pub count: u64,
}

/// `GET /timeline/summary` response — the day's counts plus the wall-clock
/// window they cover (ADR-056). Counts and the list read one index, so the
/// number a chip shows matches the list it opens.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct TimelineSummary {
    /// Window start (Unix epoch ms) — server-local calendar-day midnight.
    pub window_from_ms: u64,
    /// Window end (Unix epoch ms) — the next day's midnight (exclusive).
    pub window_to_ms: u64,
    /// Per-bucket counts within the window.
    pub counts: Vec<TimelineCount>,
}

/// `GET /timeline/throughput` response — how much work came in and finished
/// in a window: the server-local calendar day, or the last `window_minutes`
/// up to now. A time-axis KPI: unlike the frame's instant metrics it counts
/// events (`OrderReceived` and `OrderCompleted`/`MissionCompleted`/
/// `TaskCompleted`) over the window, so it is live-only and does not follow a
/// rewind scrub. Orders received against orders completed over the same
/// window tell whether the fleet keeps up with what comes in.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct TimelineThroughput {
    /// Window start (Unix epoch ms): the calendar day's midnight, or now less
    /// the window's length.
    pub window_from_ms: u64,
    /// Window end (Unix epoch ms, exclusive): the next day's midnight, or just
    /// past now.
    pub window_to_ms: u64,
    /// Orders the fleet took ownership of in the window.
    pub received_orders: u64,
    /// Orders that completed in the window.
    pub completed_orders: u64,
    /// Missions that completed in the window.
    pub completed_missions: u64,
    /// Tasks that completed in the window.
    pub completed_tasks: u64,
}

/// One event row in the ops-history list (ADR-056).
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct TimelineRow {
    /// Stable row id — the paging cursor (rows come newest-first, `id` desc).
    pub id: i64,
    /// Wall-clock time (Unix epoch ms) — the calendar-day key.
    pub wall_ms: u64,
    /// Sim time (ms) — ordering within a run.
    pub sim_ms: u64,
    /// `ProbeEvent` discriminant (the i18n key on the client).
    pub kind: String,
    /// Lane (`Order`/`Mission`/`Robot`/`Alarm`/`System`).
    pub category: String,
    /// Severity grade for alarm-lane events, else `null`.
    pub grade: Option<String>,
    /// Subject robot, when the event names one.
    pub robot_id: Option<String>,
    /// Free-form detail (error text, zone, reason).
    pub detail: Option<String>,
    /// Alarm code, for rows recorded with one: the console words the sentence
    /// from it and falls back to `detail`.
    pub code: Option<String>,
    /// Values the alarm sentence is filled with.
    pub params: Option<BTreeMap<String, String>>,
    /// Why the order or mission of a row that says one ended did so: the event's
    /// [`end_reason`](FleetEvent::end_reason). Absent also for a row recorded before rows had
    /// one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_reason: Option<String>,
}

/// `GET /timeline/list` response — a page of the day's events (newest first)
/// plus the cursor to page older (ADR-056).
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct TimelineList {
    /// Window start (Unix epoch ms).
    pub window_from_ms: u64,
    /// Window end (Unix epoch ms, exclusive).
    pub window_to_ms: u64,
    /// This page's rows, newest first.
    pub rows: Vec<TimelineRow>,
    /// Cursor for the next (older) page — `null` when this is the last page.
    pub next_cursor: Option<i64>,
}

/// `GET /world` response (also the body a successful withdrawal echoes): the
/// world the fleet runs on and the one reserved to replace it (ADR-039
/// Amendment 4). While a swap is reserved no new work starts, so this is what
/// tells the operator what the swap waits for.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct WorldSwapStatus {
    /// Content hash of the world the fleet runs on; absent for a boot world read
    /// from a file.
    pub current_hash: Option<String>,
    /// Whether a swap is reserved.
    pub reserved: bool,
    /// Content hash of the reserved world.
    pub reserved_hash: Option<String>,
    /// Missions under way on the current world: the swap waits for them.
    pub blocking_missions: Vec<String>,
    /// Robots in a charge cycle on the current world: the swap waits for them too.
    pub charging_robots: Vec<String>,
    /// Idle robots being moved onto the new route network, and robots that may still be
    /// driving a way the new one draws otherwise and have not said they are off it: the
    /// swap waits for them. One that is gone for good is no longer waited for once it is
    /// taken off the roster.
    pub parking_robots: Vec<String>,
}

/// Where a held order's payload is.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct PayloadPlaceWire {
    /// `origin` · `on_robot` · `destination` · `named` · `unknown`.
    pub kind: String,
    /// The pickup's or destination's node or port, for `origin` and `destination`.
    pub target: Option<String>,
    /// The robot, for `on_robot`.
    pub robot_id: Option<String>,
    /// The place a person named, for `named`.
    pub place: Option<String>,
    /// The route node nearest where the robot stands now, for `on_robot`; absent while
    /// that is not known.
    pub node_id: Option<String>,
}

impl From<&crate::payload_hold::PayloadPlace> for PayloadPlaceWire {
    fn from(place: &crate::payload_hold::PayloadPlace) -> Self {
        use crate::payload_hold::PayloadPlace;
        let empty = |kind: &str| Self {
            kind: kind.to_owned(),
            target: None,
            robot_id: None,
            place: None,
            node_id: None,
        };
        match place {
            PayloadPlace::Origin { target } => Self {
                target: target.clone(),
                ..empty("origin")
            },
            PayloadPlace::OnRobot { robot } => Self {
                robot_id: Some(robot.to_string()),
                ..empty("on_robot")
            },
            PayloadPlace::Destination { target } => Self {
                target: target.clone(),
                ..empty("destination")
            },
            PayloadPlace::Named { place } => Self {
                place: Some(place.clone()),
                ..empty("named")
            },
            PayloadPlace::Unknown => empty("unknown"),
        }
    }
}

/// `GET /missions/held` item: a mission held because its robot may carry the
/// payload. The robot takes no other work until it is resumed or settled.
/// Its order counts as held while any of its missions is.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one thing the held mission may do or not, said apart from the others"
)]
pub struct HeldMission {
    /// The held mission — the id `/missions/{id}/resume` and `/settle` take.
    pub mission_id: String,
    /// Its Probe order.
    pub order_id: String,
    /// The upstream's id.
    pub external_id: String,
    /// The robot that may carry the payload.
    pub robot_id: String,
    /// The slot of the robot the payload is in or goes through, as `deck` names it. Absent for a
    /// robot of one slot, and where nobody knows.
    pub slot: Option<String>,
    /// The held mission of the same robot this one was held with: nothing is against its own
    /// payload. Absent for one held for itself. It stays once that one is seen to: why this one
    /// was held does not change.
    pub held_with: Option<String>,
    /// The held mission that keeps the robot where it is now, to be seen to first: resumed or
    /// sent elsewhere before, this one is refused with `fleet.robot_stands_for_another`. Absent
    /// once none does. It may be another than `held_with`, and one held for itself may have it.
    pub kept_by: Option<String>,
    /// What stopped it: `task_failed` · `emergency_stop` · `circuit_breaker` ·
    /// `upstream_cancel` · `deadline_exceeded` · `restored_unclaimed` ·
    /// `solution_stop` · `operator_cancel` · `held_by_person` (a person had it held, not
    /// cancelled) · `restart_suspect` · `payload_mismatch` · `payload_unread`.
    pub cause: String,
    /// `present` (aboard) or `unknown` (at the pickup, or mid pick or drop).
    pub judgement: String,
    /// What its order ends as unless it resumes or is delivered:
    /// `mission_failed` · `cancelled` · `deadline_exceeded` · `payload_mismatch`.
    pub outcome: String,
    /// Where the payload is.
    pub place: PayloadPlaceWire,
    /// What says so: `robot_sensor` · `equipment_sensor` · `handshake` · `person` ·
    /// `progress` · `port_sensor` (the port has a payload sensor of its own, which the fleet
    /// does not read). Absent where the place is not known.
    pub evidence: Option<String>,
    /// Wall clock, Unix ms, the fleet learned it.
    pub known_at_ms: Option<u64>,
    /// Fleet sim time (ms) it was held.
    pub since_ms: u64,
    /// The cause has cleared and a person may confirm the resume.
    pub resumable: bool,
    /// Whether it can be resumed at all: a mission of a withdrawn or overdue
    /// order is settled, not resumed, unless the upstream has said since where
    /// its payload goes. Resumed, it goes there, and the order ends as `outcome`. One that
    /// waits for `payload_id` can be where `stopped_in` is a pick, which then reads anew: with
    /// `payload` = `at_equipment`, or `between` too where that pick is done.
    pub can_resume: bool,
    /// Whether it can be sent on to another place: a single drive is left
    /// (not a pick or a drop).
    pub can_redirect: bool,
    /// Why a payload that is not the order's was not taken to the site's put-away port, where
    /// the site or the payload type has it put away: `no_port` (the site names none) ·
    /// `unknown_port` · `port_unusable` (switched off, or no robot may stand there) ·
    /// `cannot_put_down` (the port takes no payloads, or not from this robot) · `no_way` ·
    /// `not_one_drop` (more is left of the work) · `not_aboard` (it is not known to be aboard,
    /// or to be aboard still after the robot stood with it) · `held_otherwise` (the robot stands
    /// for something else, which `cause` says) · `stopped_on_the_way`. The robot waits with it
    /// until it is said where it goes. Absent otherwise.
    pub not_put_away: Option<String>,
    /// What becomes of the payload once a person enters another identifier than the order's:
    /// `wait` (the robot waits to be told where it goes) · `put_away` (it takes the payload to
    /// the site's put-away port, or waits where it cannot) · `carry_on` (it goes on as ordered).
    /// The payload type's word stands above the site's. Only where `waits_for` is `payload_id`,
    /// and absent there too where it would be carried on and the work waits for more than the
    /// identifier: for a person after a fault, or for where the payload of a withdrawn order goes.
    pub on_mismatch: Option<String>,
    /// The step it stopped in, `pick` or `drop`: `/resume` may be told where its payload is.
    /// Absent where it stopped on a drive, or before that step went out, unless the robot kept
    /// refusing it. Also a step that is done, while its robot does not come out of the dock on
    /// the drive after it: a person said so, the fleet took it to be, or the robot said so and
    /// then that its payload may be between it and the port. A `drop` stays named once the
    /// robot is out of the dock: its payload may be aboard all the same. `/resume` may be told
    /// otherwise.
    pub stopped_in: Option<String>,
    /// Whether the step `stopped_in` names was taken for done: the mission counts it among its
    /// done tasks. `false` for one that failed, and where there is none.
    pub stopped_step_done: bool,
    /// Whether `/resume` takes `between`: the robot, and the protocol of the port it stopped
    /// at, finish a transfer from midway.
    pub can_finish_midway: bool,
    /// Why the robot refused the work, in its own words, where the work is held because it kept
    /// refusing it.
    pub refused_reason: Option<String>,
    /// The code of the alarm that said why the work did not go out to its robot as it was
    /// held: `fleet_robot_pio_missing` · `fleet_route_unavailable` ·
    /// `fleet_port_protocol_missing`. Resumed with that as it was, the work waits again.
    /// Absent where none stood for it.
    pub blocked_by: Option<String>,
    /// What the robot stands for a word of: `destination` (where the payload is to go) or
    /// `payload_id` (which payload it is, given to `/payload-id`). Absent where it is held
    /// for neither.
    pub waits_for: Option<String>,
    /// Which payload the order names and which one is aboard. Absent for an order that names
    /// none and of which none was read.
    pub payload_identity: Option<HeldPayloadIdentity>,
}

/// Which payload an order names and which one its robot has.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct HeldPayloadIdentity {
    /// The identifier the order names.
    pub expected: Option<String>,
    /// The one read, or the one a person entered.
    pub scanned: Option<String>,
    /// `not_scanned`, `match`, `mismatch`, `unreadable` or `person_confirmed`. Absent where
    /// there is nothing to compare what was read with.
    pub state: Option<String>,
}

impl From<probe_host_interface::HostPayloadIdentity> for HeldPayloadIdentity {
    fn from(identity: probe_host_interface::HostPayloadIdentity) -> Self {
        let state = serde_json::to_value(identity.state).ok();
        Self {
            expected: identity.expected,
            scanned: identity.scanned,
            state: state.and_then(|v| v.as_str().map(str::to_owned)),
        }
    }
}

/// `POST /missions/{id}/payload-id` body: which payload a person found aboard.
#[derive(Clone, Debug, serde::Deserialize, ToSchema)]
pub struct EnterPayloadId {
    /// The identifier on the payload, under the rule of an order's `payload_id`.
    pub payload_id: String,
}

/// `POST /missions/{id}/hold` response.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct MissionPutOnHold {
    /// The robot that carries, or may carry, the payload.
    pub robot_id: String,
}

/// `POST /missions/{id}/resume` body, which may be left out: where the person found the
/// payload of a pick or drop that failed. With it aboard, a failed pick is done and the robot
/// goes on to the destination, and a failed drop is run again; with it at the equipment, the
/// pick is run again and the drop is done; with it stuck between the two, the robot finishes
/// the transfer from there, where `can_finish_midway` says so. Left out, the fleet goes by
/// what it knows, and runs the step again where it does not know. A step that is done is done
/// over where the payload is found elsewhere than it was taken to be, for as long as
/// `stopped_in` names it. A robot that has left such a drop goes back to the port first, and
/// is not resumed where it cannot.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize, ToSchema)]
pub struct ResumeHeldMission {
    /// `on_robot`, `at_equipment` or `between`.
    #[serde(default)]
    pub payload: Option<crate::payload_hold::PayloadFound>,
}

/// `POST /missions/{id}/settle` body: how a person found the payload.
#[derive(Clone, Debug, serde::Deserialize, ToSchema)]
pub struct SettleHeldMission {
    /// `delivered` (someone took it to its destination — the order completes) ·
    /// `returned_to_origin` · `elsewhere` (name it in `place`) · `unknown`.
    pub outcome: String,
    /// Where, for `elsewhere`: a port, an equipment or free text.
    pub place: Option<String>,
}

/// `POST /robots/{id}/payload` body: whether a person found a payload aboard
/// the robot, or in one of its slots.
#[derive(Clone, Debug, serde::Deserialize, ToSchema)]
pub struct SettleRobotPayload {
    /// `true`: a payload is aboard, and the robot takes only work pinned to
    /// it. `false`: the robot is empty and takes any work. With `slot`, the same of that
    /// slot alone.
    pub aboard: bool,
    /// The slot it is said of, as `deck` names it, on a robot that works by slots. Absent, it is
    /// said of the whole robot: `false` of every slot, and `true` of none in particular.
    #[serde(default)]
    pub slot: Option<String>,
}

/// `POST /robots/{id}/payload` response: what the fleet now remembers aboard
/// the robot.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RobotPayloadSettled {
    /// Whether the fleet remembers a payload aboard, in whichever slot: with another slot
    /// laden it is `true` where `slot` was said to be empty.
    pub aboard: bool,
    /// The slot it was said of; absent where it was said of the whole robot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
}

/// Which console order a `POST /orders` body carries, one per tab of the
/// console's add-order dialog. Each becomes an order intent and goes through the
/// same admission as an upstream order.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConsoleOrderKind {
    /// Carry a payload from `origin` to `destination` (a two-leg mission).
    Transport,
    /// Send a robot to `destination`; an optional named robot pins it up front.
    Move,
    /// Run a job template, filling its `{…}` bindings.
    JobTemplate,
    /// Update the named robots to a release: parks each at its nearest service
    /// point, holds it, installs, and returns it.
    SoftwareUpdate,
}

/// `POST /orders` request body — an order the console operator submits. `kind`
/// drives which of the other fields are read; the rest default so one shape
/// carries every tab (the same fields the gRPC `SubmitOrderRequest` spreads).
#[derive(Clone, Debug, serde::Deserialize, ToSchema)]
pub struct SubmitOrderBody {
    /// Which kind of order this is (drives which other fields are read).
    pub kind: ConsoleOrderKind,
    /// Software-update: the release to install. Required for that kind.
    #[serde(default)]
    pub release_id: String,
    /// Software-update: target robot serials. At least one required.
    #[serde(default)]
    pub robots: Vec<String>,
    /// Transport: where the payload is picked up. Required for transport.
    #[serde(default)]
    pub origin: String,
    /// Transport/move: where the payload (or robot) goes. Required for both.
    #[serde(default)]
    pub destination: String,
    /// Transport: what is carried. Required for transport, and not read for any other
    /// kind: a job template says itself what its orders carry.
    #[serde(default)]
    pub payload_type: String,
    /// The identifier of the one payload the order moves, as its label or tag
    /// reads. Empty = none. Blanks and control characters around it are left out; what is
    /// left has at most 100 characters and no control character.
    #[serde(default)]
    pub payload_id: String,
    /// Every kind but a software update: an optional robot to pin the order to
    /// (usually the fleet chooses). A job template whose first pick or drop is a
    /// drop needs one.
    #[serde(default)]
    pub robot: Option<String>,
    /// Job-template: which template to run. Required for job-template.
    #[serde(default)]
    pub template_id: String,
    /// Job-template: values filling the template's `{…}` slots (may be empty).
    #[serde(default)]
    pub bindings: std::collections::BTreeMap<String, String>,
}

/// `POST /orders` response — what the fleet did with the order, so the dialog
/// can close on success or show the rejection in place.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct SubmitOrderReceipt {
    /// `true` when the order stands (missions built); `false` when refused.
    pub accepted: bool,
    /// Probe-issued order id, present when accepted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_id: Option<String>,
    /// How many missions it became (one per target robot), present when accepted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mission_count: Option<usize>,
    /// The rejection reason's name (`UnknownRobot`, `NoServicePoint`, …) — the
    /// same string the `OrderRejected` event carries — present when refused, for
    /// the console to read to the operator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rejection: Option<String>,
}

/// `GET /orders/unreadable` row: an unfinished order the ledger holds whose
/// record this fleet version cannot read, so nobody drives it.
/// `POST /orders/{id}/settle-unreadable` ends it the way a person found it.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct UnreadableOrder {
    /// Probe order id — the id `/orders/{id}/settle-unreadable` takes.
    pub order_id: String,
    /// The upstream's id.
    pub external_id: String,
    /// Who the order came from.
    pub host_system: String,
    /// When it was received.
    pub received_at: String,
}

/// `POST /missions/{id}/settle` response.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct HeldMissionSettled {
    /// Where the payload is now.
    pub place: PayloadPlaceWire,
}

/// `GET /orders/endings` response: how orders ended over the last `days`
/// (TASK-169), from the order ledger.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct OrderEndingTally {
    /// The window, in days back from now.
    pub days: u32,
    /// Every order that ended from this instant on is counted, in ms since
    /// the Unix epoch: the later of where the ledger's retention reaches and
    /// its earliest order. A window starting before it holds only part of its
    /// orders and counts the rest as none, so it is no whole period to
    /// compare against.
    pub held_since_ms: u64,
    /// Orders that ended alike, most first.
    pub endings: Vec<OrderEndingCount>,
    /// People's acts on held orders, by what held them.
    pub acts: Vec<HeldActCount>,
}

/// What of the signal map an answer was read from (ADR-110).
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct SignalWindow {
    /// UTC days up to today, today counted.
    pub days: u32,
    /// Where they start, in ms since the Unix epoch.
    pub from_ms: u64,
    /// The first sample or link drop within them, over the medium asked for or any; `null`
    /// where there is none. Later than `from_ms` on a map newer than the days asked for.
    pub observed_since_ms: Option<u64>,
    /// The last one written to the map; `null` where there is none.
    pub last_ms: Option<u64>,
    /// The map of the layout the fleet runs on; `null` while it has none. Only what was
    /// gathered on this map is told, whichever of its layouts the fleet ran on then.
    pub map_id: Option<String>,
    /// The side of a cell, in metres.
    pub cell_m: f64,
    /// How often what was gathered is added to the map, in seconds.
    pub every_secs: u64,
}

/// `GET /signal/cells` response: how good the wireless is, cell by cell.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct SignalCells {
    pub window: SignalWindow,
    /// How many cells there are; more than `cells` holds where the best were left out.
    pub total_cells: usize,
    /// The worst grade first. A cell no robot was in is not listed: nothing is known of it.
    pub cells: Vec<SignalCell>,
}

/// One cell of the signal map, over one medium.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct SignalCell {
    /// The middle of the cell, map metres.
    pub x: f64,
    pub y: f64,
    pub medium: SignalMedium,
    pub grade: SignalGrade,
    /// About one for each second a robot was heard from the cell.
    pub samples: u64,
    /// Half the signal samples lie under it, dBm, to about 5 dB (Wi-Fi: the RSSI, cellular:
    /// the RSRP). `null` where no robot said how strong it was.
    pub median_dbm: Option<i32>,
    /// A tenth of them lies under it, dBm: what the grade goes by. `null` as above.
    pub low_dbm: Option<i32>,
    /// Half the quality samples lie under it, dB (Wi-Fi: the SNR, cellular: the SINR). `null`
    /// where no robot said.
    pub median_quality_db: Option<i32>,
    /// Link drops that began in the cell.
    pub drops: u64,
    /// How long they lasted together, in ms.
    pub drop_ms: u64,
    /// The last sample or drop, in ms since the Unix epoch.
    pub last_ms: u64,
}

/// `GET /signal/zones` response: the dead cells that touch, joined.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct SignalZones {
    pub window: SignalWindow,
    /// How many zones there are; more than `zones` holds where the least were left out.
    pub total_zones: usize,
    /// The most link drops first, then the largest.
    pub zones: Vec<SignalZone>,
}

/// One dead zone, of one medium.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct SignalZone {
    pub medium: SignalMedium,
    /// The middle of its cells, map metres.
    pub x: f64,
    pub y: f64,
    /// The box around it, map metres.
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub area_m2: f64,
    /// Link drops that began in it. 0 for one that is dead by its signal alone.
    pub drops: u64,
    /// How long they lasted together, in ms.
    pub drop_ms: u64,
    /// `drops` over the hours since the first sample or link drop over its medium in the
    /// window, one hour at least.
    pub drops_per_hour: f64,
    /// Robots those drops were of.
    pub robots: u64,
    /// The weakest `low_dbm` of its cells; `null` where no robot said how strong it was.
    pub low_dbm: Option<i32>,
}

/// `GET /signal/drops` response: where robots' reports broke off, on the map the fleet runs
/// on. The gap of a robot that was started anew is not among them: it was off.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct SignalDrops {
    /// UTC days up to today, today counted.
    pub days: u32,
    /// Where they start, in ms since the Unix epoch.
    pub from_ms: u64,
    /// Whether there are older ones than those listed.
    pub more: bool,
    /// The newest first.
    pub drops: Vec<SignalDrop>,
}

/// A gap in one robot's reports.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct SignalDrop {
    pub robot_id: String,
    /// When the robot was last heard before it, in ms since the Unix epoch.
    pub started_ms: u64,
    pub duration_ms: u64,
    /// Where the robot was last heard, map metres.
    pub from_x: f64,
    pub from_y: f64,
    /// Where it was heard again, map metres.
    pub to_x: f64,
    pub to_y: f64,
    /// What it was connected over before the gap.
    pub medium: SignalMedium,
    /// The signal it reported last before the gap, dBm; `null` where it said none.
    pub signal_dbm: Option<i32>,
}

/// Orders that ended alike.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct OrderEndingCount {
    /// Final state: `completed` · `partially_completed` · `failed` ·
    /// `cancelled` · `deadline_exceeded`.
    pub state: String,
    /// Why it ended (`task_failed`, `emergency_stop`, `settled_by_person`, …);
    /// absent for a plain completion. The fleet's own reason: `held_by_person`, which the
    /// upstream hears as cancelled by an operator, and `payload_unread`, which it is not told,
    /// are among them. An order that ended before the fleet kept those has the one the
    /// upstream heard, or none.
    pub end_reason: Option<String>,
    /// `before_start` · `in_flight`, for a cancelled order.
    pub cancel_kind: Option<String>,
    /// Where the payload was: `origin` · `on_robot` · `destination` · `named` ·
    /// `unknown`; absent when the order recorded none.
    pub payload: Option<String>,
    /// How many orders.
    pub orders: u64,
}

/// People's acts on held orders alike.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct HeldActCount {
    /// `held` · `resumed` · `settled` · `redirected`.
    pub act: String,
    /// What held the order (`emergency_stop`, `circuit_breaker`, …); absent for
    /// acts recorded before the cause was.
    pub cause: Option<String>,
    /// How many acts.
    pub count: u64,
}

/// A redirect a robot is carrying out, as its frame shows it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct RedirectLive {
    /// Where it goes, as the person named it: a port or a node.
    pub place: String,
    /// Who sent it on: the access token's subject (a user id); `None` where
    /// it is not known, and where `put_away` is set.
    pub by: Option<String>,
    /// No person sent it: the payload is not the order's, and the site has such a one put
    /// away at this port (`payload_hold.put_away_at`).
    pub put_away: bool,
}

/// `POST /missions/{id}/redirect` body: where the payload goes instead.
#[derive(Clone, Debug, serde::Deserialize, ToSchema)]
pub struct RedirectHeldMission {
    /// A port or a route node of the running world. The order's own
    /// destination completes it on arrival; any other place ends it as it would
    /// have ended when it was held, with the payload there.
    pub place: String,
}

/// `POST /orders/{id}/priority` request body.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct ChangeOrderPriorityBody {
    /// How urgent the order is to be: `0` low, `1` normal, `2` high, `3` urgent.
    #[schema(minimum = 0, maximum = 3)]
    pub priority: u32,
}

/// `POST /orders/{id}/priority` response.
#[derive(Clone, Copy, Debug, serde::Serialize, ToSchema)]
pub struct OrderPriorityChanged {
    /// The order.
    pub order_id: Uuid,
    /// The priority it had.
    pub from: u32,
    /// The priority it has now.
    pub priority: u32,
}

/// `POST /missions/{id}/resume` and `/redirect` response.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct HeldMissionResumed {
    /// The robot carrying on.
    pub robot_id: String,
}

/// `GET /config/retention` response (also the body a successful `PUT` echoes) —
/// the two retention axes plus the read-only calendar-day boundary the settings
/// page shows (ADR-056). The two axes are **separate on purpose**: rewind
/// (replay scrub) is short, ops-history (daily aggregation) is long.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct RetentionSettings {
    /// Days the ops-history counts/list are kept (the "today…N days ago" reach).
    pub ops_history_retention_days: u64,
    /// Hours the mcap rewind recording is kept (how far back a scrub can go).
    pub rewind_retention_hours: u64,
    /// Days the order ledger keeps a finished order. A shorter period deletes the
    /// orders past it at the next hourly sweep, and they are answered as unknown
    /// at once; an unfinished order is never deleted, nor one whose final status
    /// the upstream was never sent. Outside the accepted range only when the host
    /// set it so (`FLEET_LEDGER_RETENTION_DAYS`).
    pub order_retention_days: u32,
    /// Shortest accepted order retention, in days.
    pub min_order_retention_days: u32,
    /// Longest accepted order retention, in days.
    pub max_order_retention_days: u32,
    /// The order retention of a fleet whose host and administrator set none, in
    /// days.
    pub default_order_retention_days: u32,
    /// Always `calendar-day`: the daily boundary is fixed to a calendar day and
    /// is not adjustable; shown so the operator knows when "today" resets.
    pub boundary_kind: String,
    /// The server's local UTC offset in minutes (e.g. `540` = UTC+09:00) — the
    /// zone whose midnight is the boundary. The client renders it; the boundary
    /// itself is not user-adjustable.
    pub boundary_utc_offset_minutes: i32,
}

/// `PUT /config/retention` request body — the two adjustable retention windows
/// (ADR-056), at least 1 of their unit each, and the order retention. The
/// boundary is fixed and therefore not part of the request.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct RetentionUpdate {
    /// New ops-history retention in days (≥ 1).
    pub ops_history_retention_days: u64,
    /// New rewind-recording retention in hours (≥ 1).
    pub rewind_retention_hours: u64,
    /// New order retention in days, within the range the `GET` reports. A value
    /// given here also replaces the one the host set, at later starts too. Left
    /// out, the period stays as it is.
    #[serde(default)]
    pub order_retention_days: Option<u32>,
}

/// `GET /config/comms` response (also what a successful `PUT` echoes): how long
/// a robot may stay silent before it reads as offline, how long one may stay
/// silent holding work before its alarm turns Danger, how long a restarted fleet
/// waits for a robot it has not heard, how long a robot is heard before a place
/// nothing speaks for is believed, and what the fleet notes of a robot's wireless
/// link, with the accepted ranges.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct CommsSettings {
    /// Seconds without a report before a robot reads as offline.
    pub offline_after_secs: u64,
    /// Shortest accepted value, in seconds.
    pub min_offline_after_secs: u64,
    /// Longest accepted value, in seconds.
    pub max_offline_after_secs: u64,
    /// The value a fleet runs with when none was saved, in seconds.
    pub default_offline_after_secs: u64,
    /// Minutes a robot may stay silent holding work (a task, a move, the ground
    /// it was let drive over, or work it may have taken unanswered) before its
    /// `robot_comms_lost` alarm turns Danger. The fleet never hands that work or
    /// ground to another robot on its own; a person decides.
    pub danger_after_mins: u64,
    /// Shortest accepted danger threshold, in minutes.
    pub min_danger_after_mins: u64,
    /// Longest accepted danger threshold, in minutes.
    pub max_danger_after_mins: u64,
    /// The danger threshold a fleet runs with when none was saved, in minutes.
    pub default_danger_after_mins: u64,
    /// The restart claim window in seconds. After a restart, the fleet waits
    /// this long from the solution's hand-over for a robot it has not heard:
    /// restored work the robot does not report then fails or is held for a
    /// person, the fleet's own moves for it are let go, and a way or work still
    /// held for it raises its `robot_comms_lost` alarm. Outside the accepted
    /// range only when the host set it so (`FLEET_RECOVERY_CLAIM_S`).
    pub restart_claim_secs: u64,
    /// Shortest accepted claim window, in seconds.
    pub min_restart_claim_secs: u64,
    /// Longest accepted claim window, in seconds.
    pub max_restart_claim_secs: u64,
    /// The claim window of a fleet whose host and administrator set none, in
    /// seconds.
    pub default_restart_claim_secs: u64,
    /// The new-place wait in seconds: how long a robot is heard before the fleet
    /// believes where it says it is, when that is not where the fleet last knew
    /// it to be (a robot new to the fleet, or one moved while it was off). It
    /// takes no work meanwhile. Outside the accepted range only when the host
    /// set it so (`FLEET_NEW_PLACE_WAIT_S`).
    pub new_place_wait_secs: u64,
    /// Shortest accepted new-place wait, in seconds.
    pub min_new_place_wait_secs: u64,
    /// Longest accepted new-place wait, in seconds.
    pub max_new_place_wait_secs: u64,
    /// The new-place wait of a fleet whose host and administrator set none, in
    /// seconds.
    pub default_new_place_wait_secs: u64,
    /// A Wi-Fi signal (RSSI) below this is weak, in dBm. A robot that stays weak
    /// for `weak_after_secs` raises its `robot_link_weak` alarm, which clears more
    /// than 5 dB above this. The alarm only tells: no robot is stopped, slowed or
    /// sent elsewhere for it.
    pub weak_wifi_dbm: i32,
    /// Weakest accepted Wi-Fi threshold, in dBm.
    pub min_weak_wifi_dbm: i32,
    /// Strongest accepted Wi-Fi threshold, in dBm.
    pub max_weak_wifi_dbm: i32,
    /// The Wi-Fi threshold a fleet runs with when none was saved, in dBm.
    pub default_weak_wifi_dbm: i32,
    /// A cellular signal (RSRP) below this is weak, in dBm, as `weak_wifi_dbm`.
    pub weak_cellular_dbm: i32,
    /// Weakest accepted cellular threshold, in dBm.
    pub min_weak_cellular_dbm: i32,
    /// Strongest accepted cellular threshold, in dBm.
    pub max_weak_cellular_dbm: i32,
    /// The cellular threshold a fleet runs with when none was saved, in dBm.
    pub default_weak_cellular_dbm: i32,
    /// Seconds a signal stays weak before the alarm.
    pub weak_after_secs: u64,
    /// Shortest accepted wait before the weak-signal alarm, in seconds.
    pub min_weak_after_secs: u64,
    /// Longest accepted wait before the weak-signal alarm, in seconds.
    pub max_weak_after_secs: u64,
    /// The wait before the weak-signal alarm of a fleet when none was saved, in
    /// seconds.
    pub default_weak_after_secs: u64,
    /// Seconds between two reports of a robot from which on the gap is recorded as
    /// a link drop, with where the robot was. Never longer than
    /// `offline_after_secs`.
    pub link_drop_gap_secs: u64,
    /// Shortest accepted link-drop gap, in seconds.
    pub min_link_drop_gap_secs: u64,
    /// Longest accepted link-drop gap, in seconds; `offline_after_secs` bounds it
    /// too.
    pub max_link_drop_gap_secs: u64,
    /// The link-drop gap a fleet runs with when none was saved, in seconds.
    pub default_link_drop_gap_secs: u64,
}

/// `PUT /config/comms` request body.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct CommsUpdate {
    /// New offline threshold in seconds, within the range the `GET` reports.
    pub offline_after_secs: u64,
    /// New danger threshold in minutes, within the range the `GET` reports.
    /// Left out, the threshold stays as it is.
    #[serde(default)]
    pub danger_after_mins: Option<u64>,
    /// New restart claim window in seconds, within the range the `GET` reports;
    /// waits already running go by it. A value given here also replaces the one
    /// the host set, at later starts too. Left out, the window stays as it is.
    #[serde(default)]
    pub restart_claim_secs: Option<u64>,
    /// New new-place wait in seconds, within the range the `GET` reports; robots
    /// waiting now go by it. A value given here also replaces the one the host
    /// set, at later starts too. Left out, the wait stays as it is.
    #[serde(default)]
    pub new_place_wait_secs: Option<u64>,
    /// New Wi-Fi weak-signal threshold in dBm, within the range the `GET` reports.
    /// Left out, it stays as it is.
    #[serde(default)]
    pub weak_wifi_dbm: Option<i32>,
    /// New cellular weak-signal threshold in dBm, within the range the `GET`
    /// reports. Left out, it stays as it is.
    #[serde(default)]
    pub weak_cellular_dbm: Option<i32>,
    /// New wait before the weak-signal alarm in seconds, within the range the `GET`
    /// reports. Left out, it stays as it is.
    #[serde(default)]
    pub weak_after_secs: Option<u64>,
    /// New link-drop gap in seconds, within the range the `GET` reports. Left out,
    /// it stays as it is. Longer than the offline threshold it would run beside, a
    /// new or a kept one refuses the whole change
    /// (`fleet.link_drop_gap_over_offline`).
    #[serde(default)]
    pub link_drop_gap_secs: Option<u64>,
}

/// `GET /config/intake` response (also what a successful `PUT` echoes): how many
/// live orders the fleet holds before it refuses new ones, with the accepted
/// range.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct IntakeSettings {
    /// Live orders before a new one is refused (`QUEUE_OVERFLOW`); `null` = the
    /// guard follows the robots. Outside the accepted range only when the host
    /// set it so (`FLEET_MAX_LIVE_ORDERS`).
    #[schema(required = true)]
    pub max_live_orders: Option<u64>,
    /// The guard in force: the number set, or what following the robots gives
    /// now.
    pub applied_max_live_orders: u64,
    /// What following the robots gives now: twice the robots registered, at
    /// least 200. The guard of a fleet whose host and administrator set none.
    pub default_max_live_orders: u64,
    /// Fewest accepted.
    pub min_max_live_orders: u64,
    /// Most accepted.
    pub max_max_live_orders: u64,
}

/// `PUT /config/intake` request body.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct IntakeSettingsUpdate {
    /// New guard within the range the `GET` reports, or `null` to follow the
    /// robots; either also replaces the number the host set, at later starts too.
    /// Orders the fleet holds stay, however low the guard: only new ones are
    /// refused until fewer are left. Must be given.
    #[serde(deserialize_with = "given")]
    #[schema(required = true)]
    pub max_live_orders: Option<u64>,
}

/// Reads a nullable field that may not be left out: `null` is a choice there,
/// and serde would otherwise take a body without the field as one.
fn given<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    serde::Deserialize::deserialize(deserializer)
}

/// `GET /config/network` response (also what a successful `PUT` echoes): how far
/// a robot may stand from the route network, and how far an idle one may be
/// moved before a world swap, with the accepted ranges. A value is outside its
/// range only when the host set it so.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct NetworkSettings {
    /// How far a robot may stand from the route network, as times its model's
    /// longer side. Farther, it raises `off_graph` and is given no work.
    pub off_graph_size_factor: f64,
    /// Smallest accepted factor.
    pub min_off_graph_size_factor: f64,
    /// Largest accepted factor.
    pub max_off_graph_size_factor: f64,
    /// The factor of a fleet whose host and administrator set none.
    pub default_off_graph_size_factor: f64,
    /// The same distance for a robot whose model has no size, m.
    pub off_graph_tolerance_m: f64,
    /// Smallest accepted distance, m.
    pub min_off_graph_tolerance_m: f64,
    /// Largest accepted distance, m.
    pub max_off_graph_tolerance_m: f64,
    /// The distance of a fleet whose host and administrator set none, m.
    pub default_off_graph_tolerance_m: f64,
    /// How far along the current routes an idle robot may be moved onto a
    /// reserved world's network before the swap, m. A robot farther away stays
    /// where it is and does not hold the swap.
    pub world_swap_park_limit_m: f64,
    /// Shortest accepted park limit, m.
    pub min_world_swap_park_limit_m: f64,
    /// Longest accepted park limit, m.
    pub max_world_swap_park_limit_m: f64,
    /// The park limit of a fleet whose host and administrator set none, m.
    pub default_world_swap_park_limit_m: f64,
}

/// `PUT /config/network` request body: each value within the range the `GET`
/// reports. A value given here also replaces the one the host set, at later
/// starts too; one left out stays as it is.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct NetworkSettingsUpdate {
    /// New factor on the model's longer side.
    #[serde(default)]
    pub off_graph_size_factor: Option<f64>,
    /// New distance for a robot whose model has no size, m.
    #[serde(default)]
    pub off_graph_tolerance_m: Option<f64>,
    /// New park limit, m of route.
    #[serde(default)]
    pub world_swap_park_limit_m: Option<f64>,
}

/// `GET /config/sw-update` response (also what a successful `PUT` echoes): how
/// long a robot held for a software update may wait for an outcome before the
/// fleet raises an alarm, with the accepted range.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct SwUpdateSettings {
    /// Minutes a held update may go without an outcome.
    pub timeout_mins: u64,
    /// Shortest accepted value, in minutes.
    pub min_timeout_mins: u64,
    /// Longest accepted value, in minutes.
    pub max_timeout_mins: u64,
    /// The value a fleet runs with when none was saved, in minutes.
    pub default_timeout_mins: u64,
}

/// `GET /policy/applied` response: the site's policy as the fleet acts on it
/// now, where it came from, and the deployment's route-cost values beside it.
/// A run's record keeps this so the run can be made again from the solution
/// version and these values.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct AppliedPolicyBody {
    /// The policy, every key filled in: the defaults until a solution hands
    /// over.
    pub policy: probe_fleet_interface::policy::PolicyDocument,
    /// The solution whose hand-over brought it; `None` before any did.
    pub solution: Option<String>,
    /// When it was applied, Unix ms (UTC); `None` before any hand-over.
    pub applied_at_ms: Option<u64>,
    /// Keys the policy holds that the fleet does not know, left unread.
    pub ignored: Vec<String>,
    /// What a graceful stop does with unstarted work now: the policy's
    /// `stop.unstarted` where it says, the default where it does not.
    pub stop_unstarted: probe_fleet_interface::policy::UnstartedOnStop,
    /// The deployment's route-cost values (ADR-109), which no policy sets.
    pub route_cost: RouteCostBody,
    /// Whether this run's boot held apart what the runs before it kept dying
    /// with, and what said so. It is decided before any hand-over, by the
    /// policy the last one brought, so it can differ from `policy`. `None`
    /// when no ledger answered at boot.
    pub boot_quarantine: Option<BootQuarantineBody>,
}

/// A boot's crash-loop quarantine decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct BootQuarantineBody {
    /// Quarantine was on.
    pub on: bool,
    /// What decided it.
    pub from: QuarantineFrom,
}

/// What decided a boot's quarantine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuarantineFrom {
    /// `restart.quarantine` of the policy the last hand-over brought.
    Policy,
    /// Neither said: on.
    Default,
}

/// How routes are costed, as the deployment set it (`FLEET_ROUTE_BY`,
/// `FLEET_PIVOT_*`, `FLEET_STEER_*`, `FLEET_BUSY_*`).
#[derive(Clone, Copy, Debug, serde::Serialize, ToSchema)]
pub struct RouteCostBody {
    /// Routes are costed by time; otherwise by metres.
    pub by_time: bool,
    /// A robot that turns on the spot.
    pub pivots: DriveTimesBody,
    /// A robot that steers.
    pub steers: DriveTimesBody,
    /// What each thing in a route's way adds to a route costed by time.
    pub busy: BusyWeightsBody,
}

/// How a drive grade spends time on a route.
#[derive(Clone, Copy, Debug, serde::Serialize, ToSchema)]
pub struct DriveTimesBody {
    /// Speed on a link whose limit allows it, mm/s.
    pub cruise_mm_s: u32,
    /// Turning one radian on a node, ms.
    pub turn_ms_per_rad: u32,
    /// A turn's cost beyond the turning, ms.
    pub stop_ms: u32,
}

/// What each thing in a route's way adds, ms.
#[derive(Clone, Copy, Debug, serde::Serialize, ToSchema)]
pub struct BusyWeightsBody {
    /// How long one reading is used.
    pub every_ms: u32,
    /// A robot standing on a node or link.
    pub standing_ms: u32,
    /// A robot driving the same way ahead.
    pub following_ms: u32,
    /// A robot driving the other way.
    pub opposing_ms: u32,
    /// A robot bound for a node.
    pub bound_ms: u32,
    /// Each turn at a zone waited for.
    pub zone_turn_ms: u32,
    /// The most a link or node adds.
    pub cap_ms: u32,
}

/// `PUT /config/sw-update` request body.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct SwUpdateSettingsUpdate {
    /// New time limit in minutes, within the range the `GET` reports.
    pub timeout_mins: u64,
}

/// `GET /config/drive-stall` response (also what a successful `PUT` echoes): how
/// long a robot holding a move may make no progress before the fleet raises an
/// alarm, and how long it may stay blocked before that alarm rises to `Danger`,
/// with the accepted ranges.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct DriveStallSettings {
    /// Seconds a robot holding a move may make no progress.
    pub timeout_s: u64,
    /// Shortest accepted value, in seconds.
    pub min_timeout_s: u64,
    /// Longest accepted value, in seconds.
    pub max_timeout_s: u64,
    /// The value a fleet runs with when none was saved, in seconds.
    pub default_timeout_s: u64,
    /// Seconds a robot may stay blocked, not half a metre from where it
    /// stopped, before its alarm rises to `Danger`. Longer than `timeout_s`.
    pub danger_after_s: u64,
    /// Shortest accepted `danger_after_s`, in seconds.
    pub min_danger_after_s: u64,
    /// Longest accepted `danger_after_s`, in seconds.
    pub max_danger_after_s: u64,
    /// The `danger_after_s` a fleet runs with when none was saved, in seconds.
    pub default_danger_after_s: u64,
}

/// `PUT /config/drive-stall` request body.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct DriveStallSettingsUpdate {
    /// New limit in seconds, within the range the `GET` reports.
    pub timeout_s: u64,
    /// New danger limit in seconds, within the range the `GET` reports and
    /// longer than `timeout_s`. Left out, the one in force stays.
    #[serde(default)]
    pub danger_after_s: Option<u64>,
}

/// `GET /config/layout-rollout` response (also what a successful `PUT`
/// echoes): how the robots fetch a reserved world's layout, with the accepted
/// ranges.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct LayoutRolloutSettings {
    /// Seconds a world swap waits for the connected robots to hold the new
    /// layout; also how long a robot may go without the layout it is told
    /// before its alarm.
    pub take_limit_s: u64,
    /// Shortest accepted wait, in seconds.
    pub min_take_limit_s: u64,
    /// Longest accepted wait, in seconds.
    pub max_take_limit_s: u64,
    /// The wait a fleet runs with when none was saved, in seconds.
    pub default_take_limit_s: u64,
    /// Robots fetching the new layout at once.
    pub fetches_at_once: u64,
    /// Fewest accepted at once.
    pub min_fetches_at_once: u64,
    /// Most accepted at once.
    pub max_fetches_at_once: u64,
    /// The number a fleet runs with when none was saved.
    pub default_fetches_at_once: u64,
}

/// `PUT /config/layout-rollout` request body: both values, each within the
/// range the `GET` reports.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct LayoutRolloutSettingsUpdate {
    /// New wait in seconds.
    pub take_limit_s: u64,
    /// New number fetching at once.
    pub fetches_at_once: u64,
}

/// `GET /config/clock-tolerance` response (also what a successful `PUT`
/// echoes): how far a robot's clock may stand from the fleet's, either way,
/// with the accepted range.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
pub struct ClockToleranceSettings {
    /// Past this the robot is reported and keeps its work, ms.
    pub warn_ms: u64,
    /// Past this for three minutes on end the robot is given no new work, ms.
    pub error_ms: u64,
    /// Smallest accepted threshold, ms.
    pub min_ms: u64,
    /// Largest accepted threshold, ms.
    pub max_ms: u64,
    /// The warning threshold a fleet runs with when none was saved, ms.
    pub default_warn_ms: u64,
    /// The error threshold a fleet runs with when none was saved, ms.
    pub default_error_ms: u64,
}

/// `PUT /config/clock-tolerance` request body: both thresholds, each within the
/// range the `GET` reports, the warning one not past the error one.
#[derive(Clone, Copy, Debug, serde::Deserialize, ToSchema)]
pub struct ClockToleranceSettingsUpdate {
    /// New warning threshold, ms.
    pub warn_ms: u64,
    /// New error threshold, ms.
    pub error_ms: u64,
}

/// Where a fleet run stands in its boot sequence. Before the
/// handover no order is taken; the process is not listening while it loads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BootPhase {
    /// One of a redundant pair waiting for the active lease: no robot, order or
    /// solution is served — only this status answers.
    Standby,
    /// A standby whose build and the ledger's schema do not match, either way:
    /// the build is too old to read the ledger, or the ledger is too old for
    /// the build to take the lease. It will not take the lease, so the pair
    /// has no working standby (ADR-077).
    StandbyIncompatible,
    /// A standby that will not take the lease on its own: the other fleet is
    /// silent and last called this host's database behind, or the witness
    /// refused it as behind or as started again without hearing the active
    /// fleet since. A failover could lose commits, so a person promotes it; the
    /// pair has no automatic failover until the other fleet is heard again.
    /// Also one that would not take over as the pair is set: its lease length
    /// is not the active fleet's, or its ledger takes no write. See ADR-081.
    StandbyManual,
    /// Waiting for its solution's handover: robots report, nothing is assigned,
    /// and orders are refused `UNAVAILABLE` for the upstream to resend.
    AwaitingHandover,
    /// Handed over and taking orders; restored work waits for its robots to
    /// reclaim it within the claim window.
    Reclaiming,
    /// In service.
    #[default]
    Serving,
    /// Running its shutdown sequence: orders are refused `UNAVAILABLE`, nothing
    /// new is assigned, and the process exits once the ledger has what it held.
    Stopping,
}

/// `GET /status`: where this fleet run stands.
#[derive(Clone, Debug, serde::Serialize, ToSchema)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a condition of its own that can stand with any other: \
              a late handover, a stalled ledger, an engaged latch and an unread one \
              are not states of one machine"
)]
pub struct FleetRunStatus {
    /// Boot phase.
    pub phase: BootPhase,
    /// This run's epoch: the run record's key and the `fleet-epoch` header.
    pub epoch: String,
    /// The host it runs on.
    pub host: String,
    /// Fleet build version.
    pub version: String,
    /// The solution it serves, once one has handed over: the solution's id as
    /// Solution handed it over, kept as given and not parsed. `null` before a
    /// handover, after the fleet has let the solution go, and on a standby.
    /// While the fleet still drains a stopped solution, that solution's id.
    pub serving_solution: Option<String>,
    /// The handover is past its deadline and the fleet still waits for it.
    pub handover_overdue: bool,
    /// Alarms active now; a console on another floor counts them without a
    /// socket of its own. A standby has none.
    pub active_alarms: usize,
    /// The same alarms counted by grade, keyed by the grade's wire name
    /// (`Caution`, `Warning`, `Danger`, `Emergency`, `Critical`). Every grade
    /// is present, zero where none is active, so the counts always sum to
    /// `active_alarms`.
    pub active_alarms_by_grade: BTreeMap<String, usize>,
    /// The order ledger is not taking writes, or robot commands wait on it:
    /// new orders are refused `FleetNotReady` until it clears.
    pub ledger_stalled: bool,
    /// An emergency stop of the whole fleet is in force: nothing is dispatched or
    /// resumed and a robot reporting no emergency stop is sent one again, until an
    /// administrator releases it (`POST /estop/release`). Nobody moves before the
    /// resume that follows (`POST /estop/resume`): the frame's `estop` says how far
    /// that is.
    pub estop_latched: bool,
    /// The emergency stop latch stored in the fleet database is not read yet:
    /// until it is, nothing is dispatched or resumed, as if a stop stood, but
    /// no stop is sent. Past a grace it also stands as the alarm
    /// `fleet_estop_latch_unread`.
    pub estop_latch_unread: bool,
    /// Order events committed to the ledger and not yet on the event stream
    /// (ADR-077 ⑤), as last measured. `null` where nothing is measured: no stream
    /// is copied to (a standby, or a fleet without a ledger or a stream), the
    /// first measurement is not taken yet, or the ledger did not answer the last.
    pub unsent_order_events: Option<u64>,
    /// How long the oldest of them has waited, in ms. `null` when none is
    /// waiting or no stream is copied to.
    pub oldest_unsent_order_event_age_ms: Option<u64>,
    /// The settings of its redundant pair this run started on.
    pub pair_settings: RunningPairSettings,
}

/// The settings of its redundant pair a fleet runs on, read from its environment as it
/// started: those saved in Solution reach it with its next install, so the two differ
/// until then, and for good when the host's agent is too old to pass them on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct RunningPairSettings {
    /// Automatic failover; `off` for a single fleet.
    pub ha: probe_fleet_interface::pair_settings::HaMode,
    /// Where the pair keeps its ledger; `null` for a single fleet, which has no use for it.
    pub ha_db: Option<probe_fleet_interface::pair_settings::HaDb>,
    /// How long its lease lasts after a renewal, seconds; `null` for a single fleet.
    pub lease_ttl_secs: Option<u32>,
}

impl From<Option<probe_fleet_interface::pair_settings::PairSettings>> for RunningPairSettings {
    fn from(settings: Option<probe_fleet_interface::pair_settings::PairSettings>) -> Self {
        Self {
            ha: settings.map_or(probe_fleet_interface::pair_settings::HaMode::Off, |s| s.ha),
            ha_db: settings.map(|s| s.ha_db),
            lease_ttl_secs: settings.map(|s| s.lease_ttl_secs),
        }
    }
}

/// `alarms` counted by grade, keyed by each grade's wire name, every grade
/// present ([`FleetRunStatus::active_alarms_by_grade`]).
pub fn alarms_by_grade<'a>(
    alarms: impl Iterator<Item = &'a probe_alarm::Alarm>,
) -> BTreeMap<String, usize> {
    use probe_alarm::AlarmGrade;
    let name = |grade: AlarmGrade| {
        serde_json::to_value(grade)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| format!("{grade:?}"))
    };
    let mut counts: BTreeMap<String, usize> = [
        AlarmGrade::Caution,
        AlarmGrade::Warning,
        AlarmGrade::Danger,
        AlarmGrade::Emergency,
        AlarmGrade::Critical,
    ]
    .into_iter()
    .map(|grade| (name(grade), 0))
    .collect();
    for alarm in alarms {
        *counts.entry(name(alarm.grade)).or_default() += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/status` says the settings a pair runs on, and of a single fleet only that it is
    /// one: it reads neither of the other two.
    #[test]
    fn the_running_pair_settings_are_those_the_run_started_on() {
        use probe_fleet_interface::pair_settings::PairSettings;
        let said = |settings| serde_json::to_value(RunningPairSettings::from(settings)).unwrap();
        assert_eq!(
            said(PairSettings::read(Some("builtin"), Some("replicated"), Some("15")).unwrap()),
            serde_json::json!({ "ha": "builtin", "ha_db": "replicated", "lease_ttl_secs": 15 })
        );
        assert_eq!(
            said(None),
            serde_json::json!({ "ha": "off", "ha_db": null, "lease_ttl_secs": null })
        );
    }
    use probe_event::types::{EventEnvelope, SimTime};
    use probe_fleet_interface::{
        EmergencyStopRelease, RobotFaultState, RobotModeState, RobotRunState, RobotStateUpdated,
    };

    /// Active alarms are counted under each grade's wire name, every grade
    /// present, and the counts sum to the alarms counted.
    #[test]
    fn active_alarms_are_counted_by_grade_with_every_grade_present() {
        use probe_alarm::{Alarm, AlarmGrade};
        let alarm = |code: &str, grade| Alarm::new(code, grade, "m", "fleet", 0);
        let alarms = [
            alarm("a", AlarmGrade::Warning),
            alarm("b", AlarmGrade::Warning),
            alarm("c", AlarmGrade::Critical),
        ];
        let counts = alarms_by_grade(alarms.iter());
        assert_eq!(
            serde_json::to_value(&counts).unwrap(),
            serde_json::json!({
                "Caution": 0, "Warning": 2, "Danger": 0, "Emergency": 0, "Critical": 1
            })
        );
        assert_eq!(counts.values().sum::<usize>(), alarms.len());
        assert_eq!(alarms_by_grade(std::iter::empty()).len(), 5);
    }

    fn snapshot(run_state: RobotRunState, battery: f64) -> RobotSnapshot {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut state = RobotStateUpdated::new(snap.robot_id, 1.0, 2.0, 0.5, run_state);
        state.set_battery(battery);
        snap.apply_state(&state);
        snap
    }

    /// The same, with a fault reported.
    fn faulted_snapshot(battery: f64) -> RobotSnapshot {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut state = RobotStateUpdated::new(snap.robot_id, 1.0, 2.0, 0.5, RobotRunState::Idle);
        state.set_battery(battery);
        state.fault = RobotFaultState::Fault;
        snap.apply_state(&state);
        snap
    }

    fn envelope(ms: u64) -> EventEnvelope {
        EventEnvelope::new(SimTime::from_ms(ms), "test")
    }

    /// A robot held for an update reads as working on its hold, not as ready;
    /// what says more than that about it still shows.
    #[test]
    fn a_held_update_reads_as_work_unless_something_says_more() {
        let ticket = Uuid::new_v4();
        let idle = snapshot(RobotRunState::Idle, 0.9);
        let held = RobotLive::from_snapshot(&idle, None, false).with_held_task(Some(ticket));
        assert_eq!(held.status, RobotStatus::Working);
        assert_eq!(held.current_task, Some(ticket));
        let free = RobotLive::from_snapshot(&idle, None, false).with_held_task(None);
        assert_eq!(free.status, RobotStatus::Ready);

        let faulted = faulted_snapshot(0.9);
        let held = RobotLive::from_snapshot(&faulted, None, false).with_held_task(Some(ticket));
        assert_eq!(held.status, RobotStatus::Fault);
    }

    /// The console decides whether to draw a robot from this flag, so it has to
    /// reach the wire. A robot that has never reported is not standing at the
    /// origin, and the frame must say so.
    #[test]
    fn localization_reaches_the_wire() {
        let never_reported = RobotSnapshot::initial(Uuid::new_v4());
        assert!(!RobotLive::from_snapshot(&never_reported, None, false).localized);

        let reported = snapshot(RobotRunState::Idle, 0.9);
        assert!(RobotLive::from_snapshot(&reported, None, false).localized);
    }

    /// The robot's self check reaches the frame by name, and a later report
    /// without one takes it away rather than leaving the old one standing.
    #[test]
    fn the_self_check_reaches_the_wire_and_follows_the_robot() {
        use probe_fleet_interface::{CheckItem, CheckOccasion, CheckStep, CheckStepState};

        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut state =
            RobotStateUpdated::new(snap.robot_id, 1.0, 2.0, 0.5, RobotRunState::Working);
        state.self_check = Some(SelfCheck {
            occasion: CheckOccasion::AfterCharge,
            finished: false,
            steps: vec![CheckStep {
                item: CheckItem::ChargeContactorOpen,
                state: CheckStepState::Unconfirmed,
                code: Some("CONTACTOR_OPEN_UNCONFIRMED".into()),
                waiting_for: Vec::new(),
                elapsed_ms: None,
                limit_ms: None,
            }],
        });
        snap.apply_state(&state);
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, false).self_check,
            Some(SelfCheckLive {
                occasion: "AfterCharge".into(),
                finished: false,
                steps: vec![CheckStepLive {
                    item: "ChargeContactorOpen".into(),
                    state: "Unconfirmed".into(),
                    code: Some("CONTACTOR_OPEN_UNCONFIRMED".into()),
                    waiting_for: Vec::new(),
                    elapsed_ms: None,
                    limit_ms: None,
                }],
            })
        );

        state.self_check = None;
        snap.apply_state(&state);
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, false).self_check,
            None
        );
    }

    /// The flow cap a robot says it holds reaches the frame in m/s, a cap that
    /// stands it told apart from none, and follows what it says.
    #[test]
    fn the_speed_cap_a_robot_holds_reaches_the_wire() {
        use probe_fleet_interface::SpeedCapHeld;

        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut state =
            RobotStateUpdated::new(snap.robot_id, 1.0, 2.0, 0.5, RobotRunState::Navigating);
        let mut live = |held: Option<Option<u32>>| {
            state.speed_cap = held.map(|speed_mmps| SpeedCapHeld {
                revision: 3,
                speed_mmps,
            });
            snap.apply_state(&state);
            RobotLive::from_snapshot(&snap, None, false).speed_cap_mps
        };
        assert_eq!(live(Some(Some(600))), Some(0.6));
        assert_eq!(live(Some(Some(0))), Some(0.0), "held standing");
        assert_eq!(live(Some(None)), None, "lifted");
        assert_eq!(live(Some(Some(1_250))), Some(1.25));
        assert_eq!(live(None), None, "says none");
    }

    /// Why the fleet gives a robot no new work reaches the frame in the words
    /// the handover uses: what the robot's state says first, then each of the
    /// fleet's findings. The task the robot holds is no reason, and hides none.
    #[test]
    fn why_a_robot_is_given_no_work_reaches_the_wire() {
        use crate::readiness::{Input, Readiness, Unready};
        use probe_fleet_interface::{AlarmRecovery, ReportedAlarm, RobotModeState};

        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.mode = RobotModeState::Automatic;
        snap.current_task = Some(Uuid::new_v4());
        let intake = |snap: &RobotSnapshot, readiness: Option<&Readiness>| {
            RobotLive::from_snapshot(snap, None, false)
                .with_readiness(readiness)
                .intake
                .expect("a live row carries it")
        };
        let held_by_nothing = intake(&snap, None);
        assert_eq!(held_by_nothing.refused, Vec::<String>::new());
        assert_eq!(held_by_nothing.contract_version, None, "never announced");
        assert_eq!(
            held_by_nothing.not_judged,
            ["contract", "layout", "clock", "payload", "capabilities"],
            "nothing is judged before the fleet's first judgement"
        );

        snap.reported_alarms = vec![ReportedAlarm {
            code: "LOCALIZATION_LOST".into(),
            grade: probe_fleet_interface::AlarmGrade::Warning,
            message: String::new(),
            recovery: AlarmRecovery::Auto,
            blocks_work: Some(true),
            category: None,
            params: BTreeMap::new(),
        }];
        assert_eq!(intake(&snap, None).refused, ["alarm:LOCALIZATION_LOST"]);

        snap.mode = RobotModeState::Manual;
        let findings = Readiness {
            unready: vec![Unready::Layout, Unready::Clock(7_000)],
            missing: vec!["charge_contactor".into()],
            unjudged: vec![Input::Payload],
            ..Readiness::default()
        };
        let held = intake(&snap, Some(&findings));
        assert_eq!(
            held.refused,
            ["not_automatic", "layout_mismatch", "clock_off"]
        );
        assert_eq!(held.missing_capabilities, ["charge_contactor"]);
        assert_eq!(held.not_judged, ["payload"]);

        // What the fleet itself holds the robot to follows its findings: a
        // tripped breaker, its stop for moving with no order, then the move of the
        // fleet's own it waits on.
        let held = RobotLive::from_snapshot(&snap, None, false)
            .with_readiness(Some(&findings))
            .with_fleet_holds(true, true, Some("park"))
            .intake
            .expect("a live row carries it");
        assert_eq!(
            held.refused,
            [
                "not_automatic",
                "layout_mismatch",
                "clock_off",
                "circuit_breaker",
                "uncommanded",
                "fleet_move:park"
            ]
        );
        let free = RobotLive::from_snapshot(&snap, None, false)
            .with_fleet_holds(false, false, None)
            .intake
            .expect("a live row carries it");
        assert_eq!(free.refused, ["not_automatic"]);

        // One not believed where it says it is, as one that is not localized.
        snap.mode = RobotModeState::Automatic;
        let state = RobotStateUpdated {
            mode: RobotModeState::Automatic,
            ..RobotStateUpdated::new(snap.robot_id, 0.0, 0.0, 0.0, RobotRunState::Idle)
        };
        for (unsure, refused) in [(None, vec![]), (Some((0.0, 0.0)), vec!["not_localized"])] {
            let placing = crate::place_check::Placing {
                unsure,
                ..Default::default()
            };
            snap.apply_checked(&state, placing);
            assert_eq!(intake(&snap, None).refused, refused);
        }
    }

    /// A robot's drive limits read on the wire axis by axis in the kernel's
    /// order, each with what set it; a later report without them takes them
    /// away.
    #[test]
    fn the_drive_limits_reach_the_wire_and_follow_the_robot() {
        use probe_fleet_interface::{DriveLimitsReport, LimitSource, ReportedLimit};
        use probe_motion::drive_limits::{Axes, LoadMass, Rule};

        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut state = RobotStateUpdated::new(snap.robot_id, 0.0, 0.0, 0.0, RobotRunState::Idle);
        state.drive_limits = Some(DriveLimitsReport {
            axes: Axes {
                lateral_accel_mps2: Some(ReportedLimit {
                    value: 0.6,
                    source: LimitSource::Calculated {
                        payload: "glass".into(),
                        rule: Rule::LoadTipping,
                    },
                }),
                speed_mps: Some(ReportedLimit {
                    value: 0.4,
                    source: LimitSource::SlowingHeld,
                }),
                ..Axes::default()
            },
            load_mass: Some(LoadMass::AssumedRated(120.0)),
            without_settings: true,
        });
        snap.apply_state(&state);
        let live = DriveLimitsLive::from_report(snap.drive_limits.as_ref().expect("folded"));
        assert_eq!(
            live,
            DriveLimitsLive {
                axes: vec![
                    AxisLimitLive {
                        axis: "speed_mps".into(),
                        value: 0.4,
                        source: "slowing_held".into(),
                        payload: None,
                        tag: None,
                        rule: None,
                    },
                    AxisLimitLive {
                        axis: "lateral_accel_mps2".into(),
                        value: 0.6,
                        source: "calculated".into(),
                        payload: Some("glass".into()),
                        tag: None,
                        rule: Some("load_tipping".into()),
                    },
                ],
                load_mass: Some(LoadMassLive {
                    kind: "assumed_rated".into(),
                    kg: Some(120.0),
                }),
                without_settings: true,
            }
        );

        state.drive_limits = None;
        snap.apply_state(&state);
        assert_eq!(snap.drive_limits, None);
    }

    #[test]
    fn idle_healthy_robot_is_ready() {
        let snap = snapshot(RobotRunState::Idle, 0.9);
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, false).status,
            RobotStatus::Ready
        );
    }

    #[test]
    fn robot_with_a_task_is_working() {
        let mut snap = snapshot(RobotRunState::Navigating, 0.9);
        snap.current_task = Some(Uuid::new_v4());
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, false).status,
            RobotStatus::Working
        );
    }

    /// The charge cycle wins over the synthetic nav task it dispatches —
    /// otherwise a docking robot reads as ordinary work in the roster.
    #[test]
    fn charging_wins_over_its_own_nav_task() {
        let mut snap = snapshot(RobotRunState::Navigating, 0.2);
        snap.current_task = Some(Uuid::new_v4());
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, true).status,
            RobotStatus::Charging
        );
    }

    /// A faulted robot that is also docked is a fault first.
    #[test]
    fn fault_wins_over_charging() {
        let snap = faulted_snapshot(0.5);
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, true).status,
            RobotStatus::Fault
        );
    }

    /// A robot still starting up takes no work, so the roster does not call it
    /// ready; a fault it reports while starting is a fault first.
    #[test]
    fn a_robot_starting_up_reads_starting_until_a_fault() {
        let snap = snapshot(RobotRunState::Initializing, 0.9);
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, false).status,
            RobotStatus::Starting
        );

        let mut snap = snapshot(RobotRunState::Initializing, 0.9);
        snap.fault = RobotFaultState::Fault;
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, true).status,
            RobotStatus::Fault
        );
    }

    /// Low battery is not a roster state of its own — the robot stays
    /// allocatable, so the operator sees Ready and reads the battery column for
    /// the rest.
    #[test]
    fn low_battery_still_reads_ready() {
        let snap = snapshot(RobotRunState::Idle, 0.05);
        let live = RobotLive::from_snapshot(&snap, None, false);
        assert_eq!(live.battery, Some(0.05));
        assert_eq!(live.status, RobotStatus::Ready);
    }

    /// The history tells a place sent and its answer by the names the contract gives them,
    /// and leaves out what there is none of; the robot's own words are its detail.
    #[test]
    fn a_place_sent_and_its_answer_are_told_by_their_values() {
        let envelope = || {
            let at = probe_event::SimTime::from_ms(1);
            probe_event::EventEnvelope::new(at, "fleet")
        };
        let sent = FleetEvent::from_event(&ProbeEvent::RobotPoseSent {
            envelope: envelope(),
            robot_id: "R1".into(),
            request_id: "q".into(),
            by: "u".into(),
            role: "Operator".into(),
            x: 1.5,
            y: -2.0,
            theta: 0.1,
        });
        assert_eq!(sent.kind, "RobotPoseSent");
        assert_eq!(sent.category, EventCategory::Robot);
        assert_eq!(sent.robot_id.as_deref(), Some("R1"));
        assert_eq!(
            serde_json::to_value(sent.params).unwrap(),
            serde_json::json!({
                "request_id": "q", "by": "u", "role": "Operator",
                "x": "1.500", "y": "-2.000", "theta": "0.100",
            })
        );

        let answered = |refusal: Option<&str>, text: Option<&str>| {
            FleetEvent::from_event(&ProbeEvent::RobotPoseAnswered {
                envelope: envelope(),
                robot_id: "R1".into(),
                request_id: "q".into(),
                state: "refused".into(),
                refusal: refusal.map(Into::into),
                off_mm: refusal.map(|_| 2_400),
                off_mrad: refusal.map(|_| 100),
                text: text.map(Into::into),
            })
        };
        let by_code = answered(Some("pose_too_far"), None);
        assert_eq!(by_code.kind, "RobotPoseAnswered");
        assert_eq!(by_code.detail, None);
        assert_eq!(
            serde_json::to_value(by_code.params).unwrap(),
            serde_json::json!({
                "request_id": "q", "state": "refused", "refusal": "pose_too_far",
                "off_mm": "2400", "off_mrad": "100",
            })
        );
        let in_words = answered(None, Some("no such place"));
        assert_eq!(in_words.detail.as_deref(), Some("no such place"));
        assert_eq!(
            serde_json::to_value(in_words.params).unwrap(),
            serde_json::json!({"request_id": "q", "state": "refused"})
        );
    }

    /// The history tells each act on an emergency stop by the names the contract gives its
    /// values: the stop itself as an emergency, the release and the resume with no grade.
    #[test]
    fn what_was_done_to_an_emergency_stop_is_told_by_its_values() {
        let envelope = || {
            let at = probe_event::SimTime::from_ms(1);
            probe_event::EventEnvelope::new(at, "fleet")
        };
        let engaged = FleetEvent::from_event(&ProbeEvent::EstopEngaged {
            envelope: envelope(),
            stop_id: "s".into(),
            scope: "robot".into(),
            robot_id: Some("R1".into()),
            cause: "robot_stopped_by_person".into(),
            actor: "person".into(),
            by: Some("u".into()),
            role: Some("Operator".into()),
        });
        let released = FleetEvent::from_event(&ProbeEvent::EstopReleased {
            envelope: envelope(),
            stop_id: "s".into(),
            scope: "fleet".into(),
            robot_id: None,
            by: "u".into(),
            role: "Administrator".into(),
        });
        let resumed = FleetEvent::from_event(&ProbeEvent::EstopResumed {
            envelope: envelope(),
            by: "u".into(),
            role: "Administrator".into(),
        });
        let told = |event: &FleetEvent| {
            assert_eq!(event.category, EventCategory::Alarm);
            let params = serde_json::to_value(&event.params).unwrap();
            (event.kind.clone(), event.severity.clone(), params)
        };
        assert_eq!(engaged.robot_id.as_deref(), Some("R1"));
        assert_eq!(released.robot_id, None);
        assert_eq!(
            told(&engaged),
            (
                "EstopEngaged".to_owned(),
                Some("Emergency".to_owned()),
                serde_json::json!({
                    "stop_id": "s", "scope": "robot", "cause": "robot_stopped_by_person",
                    "actor": "person", "by": "u", "role": "Operator",
                })
            )
        );
        assert_eq!(
            told(&released),
            (
                "EstopReleased".to_owned(),
                None,
                serde_json::json!({
                    "stop_id": "s", "scope": "fleet", "by": "u", "role": "Administrator",
                })
            )
        );
        assert_eq!(
            told(&resumed),
            (
                "EstopResumed".to_owned(),
                None,
                serde_json::json!({"by": "u", "role": "Administrator"})
            )
        );
    }

    /// A robot that takes no place says so whether it is heard or not: that does not pass.
    #[test]
    fn the_frame_says_why_a_robot_cannot_be_sent_a_place() {
        let mut snap = snapshot(RobotRunState::Navigating, 0.9);
        let blocked = |snap: &RobotSnapshot| {
            let live = RobotLive::from_snapshot(snap, None, false);
            serde_json::to_value(live).unwrap()["pose_blocked"].clone()
        };
        assert!(blocked(&snap).is_null(), "driving, which the robot judges");
        snap.silent = true;
        assert_eq!(blocked(&snap), "offline");
        snap.takes_pose = Some(false);
        assert_eq!(blocked(&snap), "pose_not_supported");
        snap.silent = false;
        assert_eq!(blocked(&snap), "pose_not_supported");
        let never_heard = RobotSnapshot::initial(Uuid::nil());
        assert_eq!(blocked(&never_heard), "offline");
    }

    /// The fleet's memory and the robot's sensor ride as two fields, so a
    /// person sees both when they disagree; a robot with no sensor says so.
    #[test]
    fn payload_memory_and_load_sensor_ride_apart() {
        let mut snap = snapshot(RobotRunState::Idle, 0.9);
        let bare = RobotLive::from_snapshot(&snap, None, false);
        assert_eq!(bare.payload_aboard, None);
        assert_eq!(bare.load, None);

        snap.load = Some(false);
        let live = RobotLive::from_snapshot(&snap, None, false).with_payload_aboard(true);
        assert_eq!(live.payload_aboard, Some(true));
        assert_eq!(live.load, Some(false));

        assert_eq!(bare.carrying, None);
        let carrying =
            RobotLive::from_snapshot(&snap, None, false).with_carrying(CarryingLive::Unknown);
        let json = serde_json::to_value(&carrying).expect("serializes");
        assert_eq!(json["carrying"], "unknown");

        assert!(json.get("deck").is_none(), "a robot of one slot: {json}");
        let slot = crate::fleet_core::SlotAboard {
            slot: "A1".to_owned(),
            judgement: crate::payload_hold::PayloadJudgement::Present,
            remembered: true,
            reads: None,
            payload_type: Some("pallet".to_owned()),
            payload_id: None,
        };
        let one = bare.clone().with_deck(vec![slot.clone()], false);
        let json = serde_json::to_value(one).expect("serializes");
        assert!(json.get("payload_in_no_slot").is_none(), "{json}");
        let json = serde_json::to_value(bare.with_deck(vec![slot], true)).expect("serializes");
        assert_eq!(json["payload_in_no_slot"], true);
        assert_eq!(
            json["deck"],
            serde_json::json!([{
                "slot": "A1", "carrying": "present", "payload_aboard": true, "load": null,
                "payload_type": "pallet", "payload_id": null
            }])
        );
    }

    #[test]
    fn serial_number_rides_along_as_the_robots_name() {
        let snap = snapshot(RobotRunState::Idle, 0.9);
        let live = RobotLive::from_snapshot(&snap, Some("AMR-001".to_string()), false);
        assert_eq!(live.serial_number.as_deref(), Some("AMR-001"));
    }

    // ── The mode is its own mark, not a status word ──────────────────────────

    /// The same snapshot with the key turned somewhere.
    fn snapshot_in_mode(mode: RobotModeState) -> RobotSnapshot {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut state = RobotStateUpdated::new(snap.robot_id, 1.0, 2.0, 0.5, RobotRunState::Idle);
        state.set_battery(0.9);
        state.mode = mode;
        snap.apply_state(&state);
        snap
    }

    /// The mode reaches the console on its own field, and the status keeps
    /// answering the other question — *"manual while holding a task"* is a real
    /// state (ADR-048).
    #[test]
    fn the_mode_rides_its_own_field_and_leaves_the_status_alone() {
        for mode in [
            RobotModeState::Manual,
            RobotModeState::Maintenance,
            RobotModeState::SemiAutomatic,
            RobotModeState::Unknown,
        ] {
            let snap = snapshot_in_mode(mode);
            let live = RobotLive::from_snapshot(&snap, None, false);
            assert_eq!(live.mode, format!("{mode:?}"));
            assert_eq!(
                live.status,
                RobotStatus::Ready,
                "{mode:?}: an idle robot is idle whoever is holding it"
            );
        }
    }

    /// And a held robot that carries a task still says so — the fact the folded
    /// value destroyed.
    #[test]
    fn a_manual_robot_with_a_task_is_still_working() {
        let mut snap = snapshot_in_mode(RobotModeState::Manual);
        snap.current_task = Some(Uuid::new_v4());
        let live = RobotLive::from_snapshot(&snap, None, false);
        assert_eq!(live.mode, "Manual");
        assert_eq!(live.status, RobotStatus::Working);
    }

    /// Silence outranks everything: what is below is the last thing we were
    /// told, and a stale fact must not be presented as a current one.
    #[test]
    fn not_communicating_wins() {
        let snap = RobotSnapshot::initial(Uuid::new_v4());
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, false).status,
            RobotStatus::Offline
        );
    }

    /// A robot that reported and then fell silent is offline too, whatever its
    /// last report said: here, working on a task.
    #[test]
    fn a_robot_gone_silent_is_offline() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&RobotStateUpdated::new(
            snap.robot_id,
            1.0,
            2.0,
            0.5,
            RobotRunState::Idle,
        ));
        snap.current_task = Some(Uuid::new_v4());
        snap.silent = true;
        assert_eq!(
            RobotLive::from_snapshot(&snap, None, false).status,
            RobotStatus::Offline
        );
    }

    /// `status` is derived, and derived values drift from their source unless
    /// something holds them together. Emergency stop and fault both land on
    /// `Fault`; nothing else does.
    #[test]
    fn fault_status_means_exactly_a_fault() {
        for fault in [RobotFaultState::Fault, RobotFaultState::EmergencyStop] {
            let mut snap = RobotSnapshot::initial(Uuid::new_v4());
            let mut state =
                RobotStateUpdated::new(snap.robot_id, 1.0, 2.0, 0.5, RobotRunState::Idle);
            state.fault = fault;
            snap.apply_state(&state);
            let live = RobotLive::from_snapshot(&snap, None, false);
            assert_eq!(live.status, RobotStatus::Fault, "{fault:?}");
            assert_eq!(live.fault.as_deref(), Some(format!("{fault:?}").as_str()));
        }
        let clear = snapshot(RobotRunState::Idle, 0.9);
        assert_ne!(
            RobotLive::from_snapshot(&clear, None, false).status,
            RobotStatus::Fault
        );
    }

    // ── The axes reach the wire ──────────────────────────────────────────────

    /// Being held is not being idle, and the frame has to carry both facts or the
    /// console re-derives one of them wrongly.
    #[test]
    fn the_split_axes_ride_the_frame() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut state =
            RobotStateUpdated::new(snap.robot_id, 1.0, 2.0, 0.5, RobotRunState::Navigating);
        state.paused = true;
        snap.apply_state(&state);

        let live = RobotLive::from_snapshot(&snap, None, false);
        assert_eq!(live.mode, "Automatic");
        assert_eq!(live.run_state.as_deref(), Some("Navigating"));
        assert_eq!(live.paused, Some(true));
        assert_eq!(live.fault.as_deref(), Some("None"));
        assert_eq!(live.estop_release, None);
    }

    /// The release authority reaches the screen, because *"walk over and turn the
    /// button"* and *"clear it from here"* are different instructions.
    #[test]
    fn the_release_authority_reaches_the_wire() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        let mut state = RobotStateUpdated::new(snap.robot_id, 1.0, 2.0, 0.5, RobotRunState::Idle);
        state.fault = RobotFaultState::EmergencyStop;
        state.estop_release = Some(EmergencyStopRelease::Manual);
        snap.apply_state(&state);

        let live = RobotLive::from_snapshot(&snap, None, false);
        assert_eq!(live.estop_release.as_deref(), Some("Manual"));
        assert_eq!(live.status, RobotStatus::Fault);
    }

    #[test]
    fn task_failure_lands_in_the_robot_lane_with_no_grade() {
        let frame = FleetEvent::from_event(&ProbeEvent::TaskFailed {
            envelope: envelope(1_500),
            task_id: "t1".to_string(),
            robot_id: "r1".to_string(),
            error: "blocked".to_string(),
        });
        assert_eq!(frame.category, EventCategory::Robot);
        assert_eq!(frame.severity, None);
        assert_eq!(frame.sim_time_ms, 1_500);
        assert_eq!(frame.robot_id.as_deref(), Some("r1"));
        assert_eq!(frame.detail.as_deref(), Some("t1: blocked"));
    }

    fn fleet_alarm(standing: bool) -> ProbeEvent {
        ProbeEvent::AlarmRaised {
            envelope: envelope(2_000),
            source: "fleet".to_string(),
            alarm_code: "fleet_unclean_stop".to_string(),
            grade: "Warning".to_string(),
            message: "m".to_string(),
            origin: "Control".to_string(),
            params: BTreeMap::new(),
            standing,
        }
    }

    #[test]
    fn a_standing_alarm_lands_in_the_alarm_lane_with_its_grade() {
        let frame = FleetEvent::from_event(&fleet_alarm(true));
        assert_eq!(frame.category, EventCategory::Alarm);
        assert_eq!(frame.severity.as_deref(), Some("Warning"));
    }

    #[test]
    fn a_one_off_alarm_lands_in_the_system_lane_with_no_grade_but_its_sentence() {
        let frame = FleetEvent::from_event(&fleet_alarm(false));
        assert_eq!(frame.category, EventCategory::System);
        assert_eq!(frame.severity, None);
        assert_eq!(frame.code.as_deref(), Some("fleet_unclean_stop"));
        assert_eq!(frame.origin.as_deref(), Some("Control"));
    }

    #[test]
    fn mission_and_order_events_land_in_their_own_lanes() {
        let mission = FleetEvent::from_event(&ProbeEvent::MissionStarted {
            envelope: envelope(10),
            mission_id: "m1".to_string(),
        });
        assert_eq!(mission.category, EventCategory::Mission);
        assert_eq!(mission.mission_id.as_deref(), Some("m1"));

        let order = FleetEvent::from_event(&ProbeEvent::OrderReceived {
            envelope: envelope(20),
            order_id: "o1".to_string(),
            source: "wms".to_string(),
        });
        assert_eq!(order.category, EventCategory::Order);
        assert_eq!(order.order_id.as_deref(), Some("o1"));
    }

    /// The frame carries ids and a detail, never a rendered sentence — the
    /// console owns the wording (i18n stays client-side).
    #[test]
    fn zone_denial_carries_the_reason_not_a_sentence() {
        let frame = FleetEvent::from_event(&ProbeEvent::ZoneEntryDenied {
            envelope: envelope(30),
            robot_id: "r1".to_string(),
            zone_id: "z9".to_string(),
            reason: "occupied".to_string(),
        });
        assert_eq!(frame.category, EventCategory::Robot);
        assert_eq!(frame.kind, "ZoneEntryDenied");
        assert_eq!(frame.detail.as_deref(), Some("z9: occupied"));
    }
}

//! The handover between a fleet and a robot: what the robot announces about
//! itself, what the fleet hands it for that boot, and what changes while it runs.
//! See ADR-088.

use probe_motion::drive_limits as motion;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::robot_settings::{DeckSlot, ModelSettings};

/// The conduit contract version this build speaks, and the only one a fleet of
/// it gives work to: a robot announcing another is not given work. One version
/// carries the handover, the doors, the route window, the rejoin, the link report
/// and the speed cap, so no robot is told apart by which of them it reads. See
/// ADR-088.
pub const CONTRACT_VERSION: u32 = 7;

/// How far from the node a rejoin may start, m: the fleet asks for one no farther,
/// and the robot refuses one farther from where it stands as it takes it
/// ([`REJOIN_OUT_OF_REACH`]). The fleet also keeps it within half the way to the
/// node's nearest other node, so the node is the nearest one. See ADR-107.
pub const REJOIN_REACH_M: f64 = 1.0;

/// How far off the robot's fore-and-aft axis, either way, the node a rejoin drives
/// to may lie, rad: within it, an arc tangent to the robot's heading reaches the
/// node with a radius no shorter than the way there (`d / 2·sin α`); beyond it the
/// robot would have to turn on the spot first, and refuses
/// ([`REJOIN_NEEDS_TURN`]). See ADR-107.
pub const REJOIN_MAX_OFF_AXIS_RAD: f64 = std::f64::consts::FRAC_PI_6;

/// The reason a robot refuses a rejoin whose node is farther than
/// [`REJOIN_REACH_M`] from where it stands as it takes it. See ADR-107.
pub const REJOIN_OUT_OF_REACH: &str = "rejoin_out_of_reach";

/// The reason a robot refuses a rejoin whose node lies more than
/// [`REJOIN_MAX_OFF_AXIS_RAD`] off its fore-and-aft axis, or behind a robot that
/// does not drive backwards: it would have to turn off the node to reach it. See
/// ADR-107.
pub const REJOIN_NEEDS_TURN: &str = "rejoin_needs_turn";

/// The reason a robot refuses a dispatch planned on a layout other than the one
/// it has switched on, naming a route node its layout lacks, or naming no
/// layout (ADR-087).
pub const LAYOUT_MISMATCH: &str = "layout_mismatch";

/// The reason a robot refuses a dispatch of the task it is executing whose route
/// is not the one it holds: the same task and mission ids, another route. See
/// ADR-113.
pub const ROUTE_DIFFERS: &str = "route_differs";

/// The reason a robot refuses a dispatch before it took the handover of its
/// boot (ADR-088).
pub const NO_HANDOVER: &str = "no_handover";

/// The reason a robot refuses a dispatch while it could not take the drive settings
/// the fleet last handed it: it does not know how fast it may carry a payload. See
/// ADR-088.
pub const DRIVE_SETTINGS_REFUSED: &str = "drive_settings_refused";

/// The reason a robot refuses a dispatch while it is still starting up, before it
/// has found its first pose. The reasons a robot's state and alarms give follow
/// this one, in the order the robot checks them; the fleet keeps the order open and
/// offers the task again. See ADR-079 Amendment 8.
pub const INITIALIZING: &str = "initializing";

/// The reason a robot refuses a dispatch while it is not under automatic control.
pub const NOT_AUTOMATIC: &str = "not_automatic";

/// The reason a robot refuses a dispatch while its fault axis reports a fault.
/// Under an emergency stop it gives [`EMERGENCY_STOP`] instead.
pub const FAULT: &str = "fault";

/// The reason a robot refuses a dispatch while it is carrying out other work.
pub const BUSY: &str = "busy";

/// The start of the reason a robot gives when a raised alarm refuses new work: the
/// alarm's code follows, as in `alarm:LOCALIZATION_LOST`.
pub const ALARM_REFUSAL_PREFIX: &str = "alarm:";

/// The reason a robot gives when its alarm `code` refuses new work.
#[must_use]
pub fn alarm_refusal(code: &str) -> String {
    format!("{ALARM_REFUSAL_PREFIX}{code}")
}

/// A task's ending: the robot's runtime did not take its route up.
pub const PATH_REFUSED: &str = "path_refused";

/// A task's ending: the robot could not drive its route to the end.
pub const PATH_FAILED: &str = "path_failed";

/// A task's ending: the route left the robot's runtime unfinished for a reason
/// the robot cannot name. A route its own emergency stop ended is
/// [`EMERGENCY_STOP`], not this.
pub const PATH_DROPPED: &str = "path_dropped";

/// A task's ending: the fleet's side called it off, as the fleet restarted and can no
/// longer tell the robot the rest of its route. Nothing of the task's work is done, and
/// neither the robot nor the route is at fault.
pub const ROUTE_UNKNOWN: &str = "route_unknown";

/// A task's ending: a person took the robot over, and the robot let its route go for that
/// before it began any work at the end of it. The work stays the robot's: it goes out again
/// from where the robot stands once it is back on automatic. See ADR-018.
pub const TAKEN_OVER: &str = "taken_over";

/// A task's ending: the robot stopped it on the fleet's cancel.
pub const CANCELLED: &str = "cancelled";

/// A task's ending: an emergency stop ended it, the fleet's or the robot's own.
/// Never the robot failing its work, so the fleet's circuit breaker does not
/// count it, however late it is heard. Also the reason a robot refuses a
/// dispatch while it stands under an emergency stop.
pub const EMERGENCY_STOP: &str = "emergency_stop";

/// A task's ending: its handshake with the equipment failed. The failure
/// report rides with it. See ADR-085.
pub const HANDSHAKE: &str = "handshake";

/// A task's ending: the robot's safety policy stopped a charge, after the
/// separation the charger protocol runs. See ADR-085 and ADR-079.
pub const CHARGE_STOPPED: &str = "charge_stopped";

/// A task's ending: the robot ended its charge by itself. It may charge no fuller than
/// this, so whether it was enough is for the fleet to judge.
pub const CHARGE_ENDED: &str = "charge_ended";

/// A layout bundle by name: the map it draws and the SHA-256 (hex) of its bytes.
/// See ADR-087.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutRef {
    pub map: String,
    pub hash: String,
}

/// The name of a route as the fleet and a robot agree on it: the first 16 hex
/// digits (lowercase) of the SHA-256 of these bytes, in order.
///
/// 1. The layout's hash (`LayoutRef::hash`, lowercase hex) as UTF-8, with its
///    length in bytes in front as a `u32` big-endian; length 0 when the route
///    names no layout.
/// 2. `starts_on_link`, one byte: 0x00 or 0x01.
/// 3. `rejoin`, one byte: 0x00 or 0x01.
/// 4. The number of nodes as a `u32` big-endian.
/// 5. Each node id as UTF-8, with its length in bytes in front as a `u32`
///    big-endian.
///
/// The two flags are in it because they change what the first node means, so
/// the same nodes with another flag are another route. Doors are not: they come
/// from the route and the layout. A robot and a fleet that compute another value
/// for the same route disagree on every release, so the vectors in the tests
/// (and in `conduit.proto`) are part of the contract. See ADR-113.
#[must_use]
pub fn route_hash(
    layout: Option<&LayoutRef>,
    starts_on_link: bool,
    rejoin: bool,
    nodes: &[String],
) -> String {
    fn put(hasher: &mut Sha256, text: &str) {
        let len = u32::try_from(text.len()).unwrap_or(u32::MAX);
        hasher.update(len.to_be_bytes());
        hasher.update(text.as_bytes());
    }
    let mut hasher = Sha256::new();
    put(
        &mut hasher,
        layout.map_or("", |layout| layout.hash.as_str()),
    );
    hasher.update([u8::from(starts_on_link), u8::from(rejoin)]);
    hasher.update(u32::try_from(nodes.len()).unwrap_or(u32::MAX).to_be_bytes());
    for node in nodes {
        put(&mut hasher, node);
    }
    let mut hash = format!("{:x}", hasher.finalize());
    hash.truncate(16);
    hash
}

/// A layout slot as the robot reports it: the slot is reported, and `layout` is
/// `None` when the robot has nothing there. An unreported slot is `None` one level
/// up, so "not told" never reads as "none".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LayoutSlot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutRef>,
}

/// Where to fetch a bundle and what it must hash to. See ADR-087.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleNotice {
    /// What the bundle is: `layout`.
    pub kind: String,
    pub map: String,
    /// SHA-256 of the bytes, hex.
    pub hash: String,
    /// Bytes.
    pub size: u64,
    /// Where the active fleet serves the bytes to the robot's client
    /// certificate; empty when it serves none.
    pub url: String,
}

/// What a robot tells about itself whenever it connects and after it boots: the
/// facts that do not change while it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RobotAnnounce {
    pub robot_id: Uuid,
    /// A new value each boot.
    pub boot_id: String,
    pub software_version: String,
    /// The conduit contract version it speaks.
    pub contract_version: u32,
    pub model: String,
    /// What is actually fitted.
    pub capabilities: Vec<String>,
    /// Fitted capabilities its channel has no way to say, whether it has them or not:
    /// for these the roster's word is taken. Empty over a channel that says them all.
    /// See ADR-088.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsaid: Vec<String>,
    /// The payload types it says it handles, by the names it is sent them under
    /// ([`TaskSpec::payload`](crate::TaskSpec::payload)): the fleet gives it no work with
    /// another. `None` from a robot that lists none, which is taken at its roster.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_types: Option<Vec<String>>,
    /// Its wall clock when it announced, Unix ms, UTC.
    pub announced_at_ms: i64,
    /// How its model drives into a dock, so the fleet gives a dock's work only
    /// to robots that can drive it. `None` from a robot that does not say: the
    /// fleet does not judge it and leaves the refusal to the robot when it
    /// takes the work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<AnnouncedDrive>,
    /// What its hardware can do at all: shown, never limited by. Beside
    /// `drive`, not in it: a robot whose kinematics this build does not know
    /// announces no drive, and would lose its ceiling with it. `None` from a
    /// robot that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<AnnouncedLimits>,
    /// What its software carries that the fleet may ask of it, by the names in
    /// [`features`]. Apart from `capabilities`, which says what is fitted. The
    /// fleet asks a robot for nothing it does not name here, so an older robot
    /// is never sent a command it would not answer; the contract version is not
    /// raised for these, since a fleet gives no work to a robot announcing a
    /// version it does not know. See ADR-091.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub software_features: Vec<String>,
    /// The identity of the chain the robot's counters store goes on, lowercase
    /// and hyphenated: what a command that writes names as its target
    /// ([`CountersTarget::chain_id`](crate::CountersTarget::chain_id)). Read from
    /// this connection's announcement, it says which controller is connected now.
    /// Empty from a robot that keeps no report chain. See ADR-091.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub counters_chain_id: String,
    /// The value the robot's computer reads from its hardware rather than its
    /// disk, lowercase and hyphenated ([`CountersTarget::host_id`](crate::CountersTarget::host_id));
    /// empty when it read none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host_id: String,
    /// The slots of its payload deck it works, as its own model file names them. Empty from
    /// a robot that does not name [`features::PAYLOAD_SLOTS`]. See ADR-115.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<String>,
}

/// The names a robot announces in [`RobotAnnounce::software_features`].
pub mod features {
    /// It answers [`CountersCommand::ChainAfter`](crate::CountersCommand::ChainAfter).
    pub const COUNTERS_CHAIN_AFTER: &str = "counters.chain_after";
    /// It answers [`CountersCommand::ReplacePart`](crate::CountersCommand::ReplacePart).
    pub const COUNTERS_REPLACE_PART: &str = "counters.replace_part";
    /// It answers [`CountersCommand::SetBaseline`](crate::CountersCommand::SetBaseline).
    pub const COUNTERS_SET_BASELINE: &str = "counters.set_baseline";
    /// It answers [`CountersCommand::Restore`](crate::CountersCommand::Restore),
    /// checking the target it names. A robot that carried a restore naming none
    /// announced another name, so it is never sent one.
    pub const COUNTERS_RESTORE_TARGET: &str = "counters.restore_target";
    /// It takes the robot settings its model's data sets beside the deviation limits
    /// and the drive settings ([`ModelSettings`](crate::ModelSettings)), and reports
    /// what it makes of them. One that does not name it is sent none: it would drop
    /// them unread and report another hash than the fleet's for good.
    pub const SETTINGS_MODEL: &str = "settings.model";
    /// Docked with a payload stuck between it and the equipment, it finishes the transfer
    /// from there ([`EquipmentStep::midway`](crate::equipment::EquipmentStep::midway)). One
    /// that does not name it is never asked: it would start the transfer over.
    pub const TRANSFER_MIDWAY: &str = "transfer.midway";
    /// It reads the identifier of a payload a pick takes on, as the dispatch's
    /// [`scan`](crate::TaskSpec::scan) asks, and reports it in its state. One that
    /// does not name it is asked to read nothing.
    pub const PAYLOAD_SCAN: &str = "payload.scan";
    /// It works each slot of its payload deck by name: it moves a payload through the slot
    /// a dispatch names ([`EquipmentStep::slot`](crate::equipment::EquipmentStep::slot)),
    /// reports what every slot senses, reads what the fleet says is aboard slot by slot,
    /// and takes the deck ([`RobotSettings::deck`](super::RobotSettings::deck)). One name
    /// for all of it, as a robot that did only a part could move a payload through another
    /// slot and answer for the one named. One that does not name it is told no slot, and
    /// is a robot of one. See ADR-115.
    pub const PAYLOAD_SLOTS: &str = "payload.slots";
    /// It stays docked after a pick or a drop where the dispatch says so
    /// ([`stay_docked`](crate::TaskSpec::stay_docked)), and starts the next one from there
    /// ([`EquipmentStep::already_docked`](crate::equipment::EquipmentStep::already_docked)).
    /// Apart from [`PAYLOAD_SLOTS`]: a robot of one slot drops and picks at one port too.
    /// A robot with a fork does not name it: docked after a drop, its fork is under the
    /// payload it just put down, and moving it for the next work could shift that payload.
    pub const TRANSFER_STAY_DOCKED: &str = "transfer.stay_docked";
}

impl RobotAnnounce {
    /// Whether the robot speaks [`CONTRACT_VERSION`], the one version a fleet of
    /// this build gives work to: it reads doors, drives by releases, drives a
    /// rejoin, reports its link and takes a speed cap. One that speaks another
    /// is taken to do none of them.
    #[must_use]
    pub const fn speaks_contract(&self) -> bool {
        self.contract_version == CONTRACT_VERSION
    }

    /// Whether the robot names `feature` among its software features.
    #[must_use]
    pub fn carries(&self, feature: &str) -> bool {
        self.software_features.iter().any(|f| f == feature)
    }
}

/// What a robot model brings to driving: the facts the fleet plans its routes
/// and docks by, the same the robot judges them by when it takes the work. See
/// ADR-094.
///
/// Angles are whole milliradians: the announcement is compared for change, and
/// a float would leave it without `Eq`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one thing a robot does or not, said apart from the others"
)]
pub struct AnnouncedDrive {
    pub kinematics: Kinematics,
    /// The faces its transfer devices work through, each as an angle from the
    /// robot's heading, counter-clockwise. Empty = one face at the front.
    #[serde(default)]
    pub transfer_sides_mrad: Vec<i32>,
    /// How far off a link's axis it can hold its heading, and how far a transfer
    /// face may point off the way into the dock.
    pub depart_mrad: u32,
    /// Whether it drives a curved link along its curve. One that does not, or
    /// does not say, is planned around curved links: driven straight, a curve
    /// would cut across whatever lies inside it. See ADR-096.
    #[serde(default)]
    pub follows_curves: bool,
    /// Whether it starts a route on a link it stands on, between the link's two
    /// nodes, driving on along the link from where it stands and turning nowhere
    /// on it ([`TaskSpec::starts_on_link`](crate::types::TaskSpec::starts_on_link)).
    /// One that does not, or does not say, is sent routes that start from a node.
    #[serde(default)]
    pub joins_links: bool,
    /// Whether it stands where a release ends between two nodes
    /// ([`TaskSpec::released_beyond_mm`](crate::types::TaskSpec::released_beyond_mm)).
    /// One that does not, or does not say, is sent a release that ends on a node.
    /// See ADR-113.
    #[serde(default)]
    pub stops_on_links: bool,
    /// Whether it holds its speed to a cap on a stretch it was already let drive
    /// ([`Interrupt::SpeedCap`](crate::Interrupt::SpeedCap)). A robot that speaks
    /// the contract does; one behind a channel with no way to say it does not, and
    /// is sent none: a cap smooths traffic, and what keeps robots apart is the
    /// release. See ADR-103.
    #[serde(default = "yes")]
    pub takes_speed_caps: bool,
}

const fn yes() -> bool {
    true
}

/// What a robot's hardware can do at all, axis by axis: the ceiling its drive
/// limits never pass. The robot alone holds its ceiling; the fleet shows it
/// (the end of a speed gauge) and never limits by it, or it would be a second
/// source of the ceiling. See ADR-099.
///
/// Whole thousandths of each axis's unit (mm/s, mm/s², mrad/s², mm/s³): the
/// announcement is compared for change, and a float would leave it without
/// `Eq`. `None` on an axis the robot does not bound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnnouncedLimits {
    pub speed_mmps: Option<u32>,
    pub accel_mmps2: Option<u32>,
    pub decel_mmps2: Option<u32>,
    pub angular_accel_mradps2: Option<u32>,
    pub lateral_accel_mmps2: Option<u32>,
    pub jerk_mmps3: Option<u32>,
    pub lateral_jerk_mmps3: Option<u32>,
}

impl AnnouncedLimits {
    /// The ceiling of `axes`, each in thousandths, rounded; an axis with no
    /// positive, finite value is left unbounded.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is positive, finite and capped at u32::MAX before the cast"
    )]
    pub fn from_axes(axes: &motion::Axes<Option<f64>>) -> Self {
        let milli = |value: &Option<f64>| {
            value
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| (v * 1_000.0).round().min(f64::from(u32::MAX)) as u32)
        };
        Self {
            speed_mmps: milli(&axes.speed_mps),
            accel_mmps2: milli(&axes.accel_mps2),
            decel_mmps2: milli(&axes.decel_mps2),
            angular_accel_mradps2: milli(&axes.angular_accel_radps2),
            lateral_accel_mmps2: milli(&axes.lateral_accel_mps2),
            jerk_mmps3: milli(&axes.jerk_mps3),
            lateral_jerk_mmps3: milli(&axes.lateral_jerk_mps3),
        }
    }

    /// The ceiling in each axis's own unit, as the motion kernel names the axes.
    #[must_use]
    pub fn axes(&self) -> motion::Axes<Option<f64>> {
        let unit = |value: Option<u32>| value.map(|v| f64::from(v) / 1_000.0);
        motion::Axes {
            speed_mps: unit(self.speed_mmps),
            accel_mps2: unit(self.accel_mmps2),
            decel_mps2: unit(self.decel_mmps2),
            angular_accel_radps2: unit(self.angular_accel_mradps2),
            lateral_accel_mps2: unit(self.lateral_accel_mmps2),
            jerk_mps3: unit(self.jerk_mmps3),
            lateral_jerk_mps3: unit(self.lateral_jerk_mmps3),
        }
    }
}

/// How a robot's wheels move it. Only a mecanum robot travels any way while
/// holding its heading; the others drive into a dock along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kinematics {
    /// Forward and backward along its heading only.
    Differential,
    /// Any way, whatever it faces.
    Mecanum,
    /// Front steering and rear drive.
    SingleSteer,
    /// Front and rear steering and drive.
    DoubleSteer,
}

/// How far a driving robot may stray from the leg it drives before it stops
/// with `PATH_DEVIATION`. Both are positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviationLimits {
    /// Farthest from the leg's line, mm.
    pub path_mm: u32,
    /// Largest heading error on a leg that holds a heading, mrad.
    pub heading_mrad: u32,
}

impl DeviationLimits {
    /// The limits of a robot model that sets them as `path_mm` and `heading_deg`;
    /// `None` unless both are above zero, as a model may leave either out.
    #[must_use]
    pub fn of_model(path_mm: u32, heading_deg: u32) -> Option<Self> {
        (path_mm > 0 && heading_deg > 0).then(|| Self {
            path_mm,
            // Whole degrees of a turn at most, so the rounded product fits.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            heading_mrad: (f64::from(heading_deg).to_radians() * 1000.0).round() as u32,
        })
    }

    /// Whether a robot that departs up to `depart_urad` off its leg's heading stays
    /// within them. It may turn off the heading by that much on purpose, and limits no
    /// wider would stop it for that.
    #[must_use]
    pub fn allow_departure(&self, depart_urad: u32) -> bool {
        u64::from(depart_urad) < u64::from(self.heading_mrad) * 1_000
    }
}

/// What the fleet sets on a robot from its model's master data: the robot
/// settings scope (ADR-088). A field left `None` is one the fleet does not set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RobotSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deviation: Option<DeviationLimits>,
    /// Boxed: every handover and sync carries the settings, and most robots'
    /// drive settings are far larger than the rest of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<Box<DriveSettings>>,
    /// The rest of what the model sets, by group. Boxed as `drive` is.
    #[serde(default, skip_serializing_if = "ModelSettings::is_empty")]
    pub model: Box<ModelSettings>,
    /// The slots of the payload deck, in one form ([`deck`](crate::robot_settings::deck)).
    /// Not among the model's own settings, which are stored as one: a slot's faces are the
    /// robot model's payload slots' to say. See ADR-115.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deck: Vec<DeckSlot>,
}

impl RobotSettings {
    /// These settings as a robot that does not name
    /// [`features::SETTINGS_MODEL`] takes them: the deviation limits and the drive
    /// settings alone.
    #[must_use]
    pub fn without_model(self) -> Self {
        Self {
            model: Box::default(),
            ..self
        }
    }

    /// These settings as a robot that does not name [`features::PAYLOAD_SLOTS`] takes
    /// them: without the deck.
    #[must_use]
    pub fn without_deck(self) -> Self {
        Self {
            deck: Vec::new(),
            ..self
        }
    }

    /// SHA-256 (hex) of the settings in a fixed text form, which names them: the
    /// fleet hands it over with the settings, the robot reports it back as it got
    /// it, and the fleet sends them again until it reads back its own. A robot
    /// works it out itself only for a fleet that hands over none.
    ///
    /// Settings that set nothing hash empty, as holding none does, so a robot
    /// never handed any and one told that a withdrawn roster's settings are
    /// gone report the same. What is not set adds nothing to the text, so
    /// settings without a part keep the hash they had before that part existed.
    #[must_use]
    pub fn hash(&self) -> String {
        if *self == Self::default() {
            return String::new();
        }
        let deviation = self.deviation.map_or_else(
            || "-".to_owned(),
            |d| format!("{}/{}", d.path_mm, d.heading_mrad),
        );
        let mut text = format!("deviation={deviation}\n");
        if let Some(drive) = &self.drive {
            // Field order is fixed by the type and `loads` is sorted by name,
            // so equal settings write equal text.
            let json = serde_json::to_string(drive).unwrap_or_default();
            text.push_str("drive=");
            text.push_str(&json);
            text.push('\n');
        }
        if !self.model.is_empty() {
            // Field order is fixed by the type, the alarm codes are sorted, and a
            // value not set writes nothing.
            let json = serde_json::to_string(&self.model).unwrap_or_default();
            text.push_str("model=");
            text.push_str(&json);
            text.push('\n');
        }
        if !self.deck.is_empty() {
            let json = serde_json::to_string(&self.deck).unwrap_or_default();
            text.push_str("deck=");
            text.push_str(&json);
            text.push('\n');
        }
        let digest = Sha256::digest(text.as_bytes());
        format!("{digest:x}")
    }
}

/// What a robot drives by from its model's master data, and every payload it
/// may carry: the inputs the motion kernel works its drive limits out from.
/// The hardware ceiling is the robot's own and never travels. See ADR-099.
///
/// `Eq` holds because a fleet hands over only settings [`DriveSettings::check`]
/// accepts and a robot takes no others: every number is finite.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DriveSettings {
    /// The site's tuning of the model's empty profile.
    pub tuned: motion::Axes<Option<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_mass_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_payload_kg: Option<f64>,
    /// What tipping is worked out from: the track, the deck's height and the
    /// empty body's centre of gravity, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support_width_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deck_height_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_cog_height_mm: Option<f64>,
    /// Share of the theoretical tipping and sliding limits to drive by; `None`
    /// = the kernel's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stability_margin: Option<f64>,
    /// Every payload the robot may carry, sorted by name: the declared payloads
    /// its slots accept. A task's load is looked up here by name; one not
    /// listed is carried as unidentified.
    #[serde(default)]
    pub loads: Vec<motion::LoadLimits>,
}

impl Eq for DriveSettings {}

impl DriveSettings {
    /// The model as the kernel takes it, under the robot's own `hardware`
    /// ceiling.
    #[must_use]
    pub const fn robot_model(
        &self,
        hardware: motion::Axes<Option<f64>>,
    ) -> motion::RobotModelLimits {
        motion::RobotModelLimits {
            hardware,
            tuned: self.tuned,
            body_mass_kg: self.body_mass_kg,
            max_payload_kg: self.max_payload_kg,
            support_width_mm: self.support_width_mm,
            deck_height_mm: self.deck_height_mm,
            body_cog_height_mm: self.body_cog_height_mm,
            stability_margin: self.stability_margin,
        }
    }

    /// Refuses settings the kernel would refuse to drive by.
    ///
    /// # Errors
    /// The first number that is not a limit, mass, length, margin, friction or
    /// band, named where it sits.
    pub fn check(&self) -> Result<(), motion::DriveLimitsError> {
        motion::drive_limits(
            &self.robot_model(motion::Axes::default()),
            &motion::Carried::Unidentified(self.loads.clone()),
        )
        .map(|_| ())
    }
}

/// What becomes of a task a robot said it holds when it came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReclaimAction {
    /// Carry on.
    Continue,
    /// Drop it.
    Cancel,
    /// Stand still: a person decides, the payload may be aboard.
    Hold,
}

/// The fleet's word on one task a robot holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReclaimVerdict {
    pub task_id: Uuid,
    pub action: ReclaimAction,
}

/// The fleet's handover for one boot of a robot. The robot takes the one whose
/// `boot_id` is its own and reports that boot back in its state frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitRobot {
    pub robot_id: Uuid,
    pub boot_id: String,
    /// The fleet run that answers; it changes when the fleet restarts or its
    /// standby takes over.
    pub fleet_epoch: String,
    pub reclaim: Vec<ReclaimVerdict>,
    /// The layout to switch on once the robot holds no work.
    pub layout_current: Option<BundleNotice>,
    /// A layout to fetch and verify, not to switch on yet.
    pub layout_next: Option<BundleNotice>,
    /// The fleet's emergency stop latch stands.
    pub emergency_stop: bool,
    /// The fleet holds the robot for traffic.
    pub paused: bool,
    /// The fleet's wall clock, Unix ms, UTC.
    pub fleet_clock_ms: i64,
    /// Why the fleet gives the robot no work, as reason codes; empty = ready.
    pub not_ready: Vec<String>,
    /// The generation of the layout scope this handover carries.
    pub layout_generation: u64,
    /// The robot settings scope. `None` = the fleet does not say, as before its
    /// solution handed over: the robot keeps the settings it holds. A fleet that
    /// sets none on the robot says so with settings that set nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub robot_settings: Option<RobotSettings>,
    /// The generation of the robot settings scope this handover carries.
    #[serde(default)]
    pub robot_settings_generation: u64,
    /// The fleet's hash of `robot_settings`, which the robot reports back as it
    /// stands. Empty for settings that set nothing, and from a fleet that does not
    /// say it: the robot then works it out with [`RobotSettings::hash`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub robot_settings_hash: String,
}

/// One scope of what changes while a robot runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum SyncScope {
    Layout {
        current: Option<BundleNotice>,
        next: Option<BundleNotice>,
    },
    RobotSettings {
        settings: RobotSettings,
    },
}

/// One scope, whole. The same hash as the last one of the scope = nothing to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncRobot {
    pub robot_id: Uuid,
    pub hash: String,
    pub scope: SyncScope,
    /// The fleet run that sent it.
    pub fleet_epoch: String,
    /// Per scope, rising within a fleet run.
    pub generation: u64,
}

/// What a robot keeps to tell a current sync from a late one: the fleet run of
/// the handover it took and, per scope, the generation it holds. Every robot
/// takes syncs by this one rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncOrder {
    epoch: Option<String>,
    layout: u64,
    robot_settings: u64,
}

/// Which scopes of a handover are current, to be applied. See
/// [`SyncOrder::take_init`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitCurrent {
    pub layout: bool,
    pub robot_settings: bool,
}

impl SyncOrder {
    /// Takes the handover of the robot's boot: its fleet run and the generations
    /// of what it carries. Returns, per scope, whether what it carries is
    /// current, to be applied: always for another run, which starts its
    /// generations over; for the run already held, only when it is not behind
    /// the generation held. A late or repeated handover of that run never
    /// lowers a generation, nor brings back the scope an update replaced.
    #[must_use]
    pub fn take_init(&mut self, init: &InitRobot) -> InitCurrent {
        if self.epoch.as_deref() == Some(init.fleet_epoch.as_str()) {
            let current = InitCurrent {
                layout: init.layout_generation >= self.layout,
                robot_settings: init.robot_settings_generation >= self.robot_settings,
            };
            self.layout = self.layout.max(init.layout_generation);
            self.robot_settings = self.robot_settings.max(init.robot_settings_generation);
            current
        } else {
            self.epoch = Some(init.fleet_epoch.clone());
            self.layout = init.layout_generation;
            self.robot_settings = init.robot_settings_generation;
            InitCurrent {
                layout: true,
                robot_settings: true,
            }
        }
    }

    /// Whether `sync` is to be applied: it comes after a handover, from that
    /// handover's fleet run, above the generation held for its scope. One that
    /// is records its generation; any other is left.
    pub fn take(&mut self, sync: &SyncRobot) -> bool {
        if self.epoch.as_deref() != Some(sync.fleet_epoch.as_str()) {
            return false;
        }
        let held = match sync.scope {
            SyncScope::Layout { .. } => &mut self.layout,
            SyncScope::RobotSettings { .. } => &mut self.robot_settings,
        };
        if sync.generation <= *held {
            return false;
        }
        *held = sync.generation;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The route hash's fixed vectors: the bytes of the first are written out,
    /// and a robot of another language reproduces all three from the rule in
    /// the doc comment alone. They are also printed in `conduit.proto`.
    #[test]
    fn the_route_hash_matches_its_published_vectors() {
        let nodes = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        let layout = LayoutRef {
            map: "hall".to_owned(),
            hash: "00ff".to_owned(),
        };
        // 00000004 "00ff" | 00 | 00 | 00000003 | 00000002 "N1" | 00000002 "N2" | 00000002 "N3"
        assert_eq!(
            route_hash(Some(&layout), false, false, &nodes(&["N1", "N2", "N3"])),
            "4277c6d141ae8379"
        );
        // 00000000 | 01 | 00 | 00000002 | 00000001 "A" | 00000001 "B"
        assert_eq!(
            route_hash(None, true, false, &nodes(&["A", "B"])),
            "ce6b404bb392c0d0"
        );
        assert_eq!(
            route_hash(Some(&layout), false, true, &nodes(&["N1"])),
            "c2d079569840bcbf"
        );
    }

    /// Nodes in another order, either flag and another layout each name another
    /// route; the map's name, which the layout's hash already stands for, does
    /// not.
    #[test]
    fn the_route_hash_follows_what_makes_a_route() {
        let layout = |map: &str, hash: &str| LayoutRef {
            map: map.to_owned(),
            hash: hash.to_owned(),
        };
        let nodes: Vec<String> = ["N1", "N2", "N3"].map(str::to_owned).to_vec();
        let base = route_hash(Some(&layout("hall", "00ff")), false, false, &nodes);
        let reversed: Vec<String> = nodes.iter().rev().cloned().collect();
        assert_ne!(
            base,
            route_hash(Some(&layout("hall", "00ff")), false, false, &reversed)
        );
        assert_ne!(
            base,
            route_hash(Some(&layout("hall", "00ff")), true, false, &nodes)
        );
        assert_ne!(
            base,
            route_hash(Some(&layout("hall", "00ff")), false, true, &nodes)
        );
        assert_ne!(
            base,
            route_hash(Some(&layout("hall", "00fe")), false, false, &nodes)
        );
        assert_ne!(base, route_hash(None, false, false, &nodes));
        assert_eq!(
            base,
            route_hash(Some(&layout("annex", "00ff")), false, false, &nodes)
        );
        // Lengths are in the bytes, so a split of the same letters differs.
        let joined = ["AB", "C"].map(str::to_owned).to_vec();
        let split = ["A", "BC"].map(str::to_owned).to_vec();
        assert_ne!(
            route_hash(None, false, false, &joined),
            route_hash(None, false, false, &split)
        );
        assert_eq!(base.len(), 16);
        assert!(
            base.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }

    /// A ceiling announced in thousandths reads back in the axes' own units;
    /// an axis with no positive, finite value is left unbounded.
    #[test]
    fn a_hardware_ceiling_round_trips_in_thousandths() {
        let axes = motion::Axes {
            speed_mps: Some(1.5),
            decel_mps2: Some(0.8004),
            jerk_mps3: Some(f64::NAN),
            lateral_accel_mps2: Some(0.0),
            ..motion::Axes::default()
        };
        let limits = AnnouncedLimits::from_axes(&axes);
        assert_eq!(limits.speed_mmps, Some(1_500));
        assert_eq!(limits.decel_mmps2, Some(800));
        assert_eq!(
            (limits.jerk_mmps3, limits.lateral_accel_mmps2),
            (None, None)
        );
        let back = limits.axes();
        assert_eq!(back.speed_mps, Some(1.5));
        assert_eq!(back.decel_mps2, Some(0.8));
        assert_eq!(back.accel_mps2, None);
    }

    fn init(epoch: &str, layout_generation: u64) -> InitRobot {
        InitRobot {
            robot_id: Uuid::nil(),
            boot_id: "b".into(),
            fleet_epoch: epoch.into(),
            reclaim: Vec::new(),
            layout_current: None,
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation,
            robot_settings: None,
            robot_settings_generation: 0,
            robot_settings_hash: String::new(),
        }
    }

    fn sync(epoch: &str, generation: u64) -> SyncRobot {
        SyncRobot {
            robot_id: Uuid::nil(),
            hash: format!("h{generation}"),
            scope: SyncScope::Layout {
                current: None,
                next: None,
            },
            fleet_epoch: epoch.into(),
            generation,
        }
    }

    /// A late update of an earlier generation, one of another fleet run, and
    /// one before any handover are left; a newer one is applied once.
    #[test]
    fn only_a_newer_sync_of_the_handover_run_applies() {
        let mut order = SyncOrder::default();
        assert!(!order.take(&sync("e2", 5)), "no handover taken yet");

        assert!(order.take_init(&init("e2", 2)).layout);
        assert!(!order.take(&sync("e1", 9)), "another fleet run");
        assert!(!order.take(&sync("e2", 2)), "what the handover carried");
        assert!(order.take(&sync("e2", 3)));
        assert!(!order.take(&sync("e2", 3)), "the same update again");
        assert!(!order.take(&sync("e2", 1)), "an earlier generation");

        assert!(
            order.take_init(&init("e3", 1)).layout,
            "a new fleet run is current"
        );
        assert!(order.take(&sync("e3", 2)), "a new fleet run starts over");
    }

    /// A handover of the same fleet run received again, late or repeated, does
    /// not lower what the robot holds.
    #[test]
    fn a_repeated_handover_of_the_run_does_not_lower_a_generation() {
        let mut order = SyncOrder::default();
        assert!(order.take_init(&init("e2", 2)).layout);
        assert!(order.take(&sync("e2", 4)));
        assert!(
            !order.take_init(&init("e2", 2)).layout,
            "behind the update applied: its scope is not current"
        );
        assert!(
            !order.take(&sync("e2", 3)),
            "a repeated init cannot lower the scope"
        );
        assert!(
            order.take_init(&init("e2", 4)).layout,
            "level with it: current"
        );
        assert!(!order.take(&sync("e2", 4)), "already applied");
        assert!(order.take(&sync("e2", 5)));
    }

    /// The two scopes keep their generations apart: an update of one neither
    /// raises nor stales the other.
    #[test]
    fn each_scope_keeps_its_own_generation() {
        let settings = |generation: u64| SyncRobot {
            scope: SyncScope::RobotSettings {
                settings: RobotSettings::default(),
            },
            ..sync("e2", generation)
        };
        let mut order = SyncOrder::default();
        let mut handover = init("e2", 1);
        handover.robot_settings_generation = 3;
        let current = order.take_init(&handover);
        assert!(current.layout && current.robot_settings);
        assert!(!order.take(&settings(3)), "what the handover carried");
        assert!(order.take(&sync("e2", 2)), "the layout scope is at 1");
        assert!(order.take(&settings(4)));

        let current = order.take_init(&handover);
        assert!(!current.layout, "behind the layout update");
        assert!(!current.robot_settings, "behind the settings update");
    }

    /// The hash names the settings: equal settings, equal hash; any limit
    /// changed, or none set, another. Nothing set hashes empty.
    #[test]
    fn the_settings_hash_follows_the_limits() {
        let limits = |path_mm, heading_mrad| RobotSettings {
            deviation: Some(DeviationLimits {
                path_mm,
                heading_mrad,
            }),
            ..RobotSettings::default()
        };
        assert_eq!(limits(500, 785).hash(), limits(500, 785).hash());
        assert_ne!(limits(500, 785).hash(), limits(501, 785).hash());
        assert_ne!(limits(500, 785).hash(), limits(500, 786).hash());
        assert_ne!(limits(500, 785).hash(), RobotSettings::default().hash());
        assert_eq!(limits(500, 785).hash().len(), 64);
        assert_eq!(RobotSettings::default().hash(), "");
    }

    fn drive(speed_mps: f64) -> DriveSettings {
        DriveSettings {
            tuned: motion::Axes {
                speed_mps: Some(speed_mps),
                ..motion::Axes::default()
            },
            body_mass_kg: Some(120.0),
            max_payload_kg: Some(300.0),
            loads: vec![motion::LoadLimits {
                payload: "tote".to_owned(),
                weight_kg: Some(20.0),
                ..motion::LoadLimits::default()
            }],
            ..DriveSettings::default()
        }
    }

    /// A robot without drive settings keeps the hash it had before they
    /// existed, so a fleet that gains them re-sends only to robots it now sets
    /// them on. Drive settings change the hash with any value in them.
    #[test]
    fn drive_settings_join_the_hash_only_when_set() {
        let deviation = Some(DeviationLimits {
            path_mm: 500,
            heading_mrad: 785,
        });
        let without = RobotSettings {
            deviation,
            ..RobotSettings::default()
        };
        let earlier = format!("{:x}", Sha256::digest(b"deviation=500/785\n"));
        assert_eq!(without.hash(), earlier);

        let with = |speed| RobotSettings {
            deviation,
            drive: Some(Box::new(drive(speed))),
            ..RobotSettings::default()
        };
        assert_ne!(with(1.2).hash(), earlier);
        assert_eq!(with(1.2).hash(), with(1.2).hash());
        assert_ne!(with(1.2).hash(), with(1.3).hash());
        let only_drive = RobotSettings {
            drive: Some(Box::new(drive(1.2))),
            ..RobotSettings::default()
        };
        assert_eq!(only_drive.hash().len(), 64);
    }

    /// The hash of settings that existed before the model's own is the value a
    /// robot or fleet of an earlier build works out for them.
    #[test]
    fn settings_of_an_earlier_build_keep_their_hash() {
        let deviation = Some(DeviationLimits {
            path_mm: 500,
            heading_mrad: 785,
        });
        let limits = RobotSettings {
            deviation,
            ..RobotSettings::default()
        };
        let both = RobotSettings {
            deviation,
            drive: Some(Box::new(drive(1.2))),
            ..RobotSettings::default()
        };
        assert_eq!(
            limits.hash(),
            "cf2a7b8077509a85f8a1248015544c7079a61be809654fd3ac9856a3885c3225"
        );
        assert_eq!(
            both.hash(),
            "7d29638a196b116e7cabd8371c58d80b980633f8f0ed4b8dc3d097816430ae37"
        );
        assert_eq!(
            serde_json::to_string(&limits).unwrap(),
            r#"{"deviation":{"path_mm":500,"heading_mrad":785}}"#
        );
    }

    /// The model's own settings change the hash with any value in them, and a robot
    /// that takes none of them is told the settings without, under the hash those had.
    #[test]
    fn the_models_settings_join_the_hash_and_can_be_left_out() {
        let set = |json| RobotSettings {
            deviation: Some(DeviationLimits {
                path_mm: 500,
                heading_mrad: 785,
            }),
            model: serde_json::from_value(json).unwrap(),
            ..RobotSettings::default()
        };
        let without = set(serde_json::json!({}));
        let warned = set(serde_json::json!({ "start_warning": { "warning_ms": 3_000 } }));
        let longer = set(serde_json::json!({ "start_warning": { "warning_ms": 4_000 } }));
        assert_ne!(warned.hash(), without.hash());
        assert_ne!(warned.hash(), longer.hash());
        assert_eq!(warned.without_model().hash(), without.hash());
    }

    /// The deck joins the hash only when it is set, and a robot that does not work by slots
    /// is told the settings without it, under the hash those had.
    #[test]
    fn a_deck_joins_the_hash_and_can_be_left_out() {
        let with = |deck| RobotSettings {
            deviation: Some(DeviationLimits {
                path_mm: 500,
                heading_mrad: 785,
            }),
            deck,
            ..RobotSettings::default()
        };
        let slot = |face| DeckSlot {
            slot: "A1".to_owned(),
            transfer_mrad: vec![face],
        };
        let without = with(Vec::new());
        assert_ne!(with(vec![slot(0)]).hash(), without.hash());
        assert_ne!(with(vec![slot(0)]).hash(), with(vec![slot(1_571)]).hash());
        assert_eq!(with(vec![slot(0)]).without_deck().hash(), without.hash());
    }

    /// The kernel's own check decides: a number it would refuse to drive by is
    /// refused here, named where it sits.
    #[test]
    fn drive_settings_are_checked_by_the_kernel() {
        assert_eq!(drive(1.2).check(), Ok(()));
        assert!(drive(f64::NAN).check().is_err());
        let mut heavy = drive(1.2);
        heavy.loads[0].weight_kg = Some(-1.0);
        let refused = heavy.check().unwrap_err().to_string();
        assert!(refused.contains("tote"), "{refused}");
    }
}

/// The robot's side of the handover as its state frame reports it. Every field is
/// `None` on a robot that does not report it: one that does not announce itself.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HandoverReport {
    /// This boot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_id: Option<String>,
    /// The boot of the last handover the robot took; equal to `boot_id` once this
    /// boot's handover is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handover_boot_id: Option<String>,
    /// Its wall clock, Unix ms, UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_clock_ms: Option<i64>,
    /// The local offset from UTC it uses now, seconds east.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utc_offset_s: Option<i32>,
    /// The layout switched on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_active: Option<LayoutSlot>,
    /// The layout received and verified, not switched on yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_ready: Option<LayoutSlot>,
    /// [`RobotSettings::hash`] of the settings it holds; empty when it holds
    /// none from a fleet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub robot_settings_hash: Option<String>,
    /// How often the robot may have booted while `boot_id` stood, counted by the adapter
    /// of a protocol that does not tell a boot. Not every one was a boot: a robot out of
    /// reach for long looks the same. 0 on a robot that tells its boots.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub untold_boots: u32,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde hands the field by reference"
)]
const fn is_zero(count: &u32) -> bool {
    *count == 0
}

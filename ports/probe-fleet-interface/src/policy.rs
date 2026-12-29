//! The site's options: the policy document a solution carries (`policy_json`).
//!
//! This is the one definition of the document's keys, vocabularies, ranges and
//! defaults. Solution checks a policy against it when one is saved or promoted,
//! the fleet reads the policy it is handed with it, and the console's form and
//! the `OpenAPI` schema are drawn from it (feature `openapi`).
//!
//! The two readers differ only on keys they do not know. Writing a policy
//! ([`PolicyDocument::parse_strict`]) refuses them, naming each: a mistyped or
//! retired key would otherwise sit in the document while the site runs on the
//! default it was meant to change. Taking one over ([`PolicyDocument::parse_lenient`])
//! drops them and names them, so a fleet and a Solution a version apart still
//! hand over, and the fleet can say what it did not act on. Both refuse a known
//! key holding a value outside its vocabulary or range: a typo must not quietly
//! run the site on a default.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The lowest evidence accepted that a held payload is still aboard (ADR-035).
/// A robot whose own load sensor reads it aboard goes on by itself once the cause
/// clears. One without a sensor waits for a person to confirm, but for L3: what is
/// known of its payload is from before it stopped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum EvidenceGrade {
    /// The robot's own load sensor.
    L1,
    /// A handover the equipment confirmed.
    #[default]
    L2,
    /// Inferred from the mission's progress.
    L3,
}

/// Whether the upstream hears that an order is held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum ExceptionReport {
    /// It keeps seeing `Processing` until the order ends.
    #[default]
    Silent,
    /// It is told `Exception` when the order is held and `Processing` when the
    /// work resumes.
    Notify,
}

/// What a graceful stop does with held missions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum HeldOnStop {
    /// The stop does not wait; the next solution resumes or settles them.
    #[default]
    Inherit,
    /// The stop waits until each is resumed and done, or settled.
    Wait,
}

/// What the fleet does when the upstream withdraws an order whose robot carries, or may
/// carry, the payload. An order with nothing aboard is cancelled whatever this says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum LadenCancel {
    /// The withdrawal is refused and the robot goes on with what it was doing.
    #[default]
    RefuseContinue,
    /// The withdrawal is refused and the robot goes to a wait node near it, held until a
    /// person says where the payload is to go. Where it can reach none it stands where it
    /// stopped.
    RefuseWait,
    /// The withdrawal is taken: the robot stops where it is, held until a person says where
    /// the payload is to go, and the order ends as cancelled.
    AcceptHold,
}

impl LadenCancel {
    /// Every choice, in the order a person is offered them.
    pub const ALL: [Self; 3] = [Self::RefuseContinue, Self::RefuseWait, Self::AcceptHold];

    /// The word it is written as.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RefuseContinue => "refuse_continue",
            Self::RefuseWait => "refuse_wait",
            Self::AcceptHold => "accept_hold",
        }
    }

    /// The choice `word` writes, or `None` for a word that names none.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.as_str() == word)
    }
}

/// What an order may call a place by: the contract with the upstream.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum TargetNaming {
    /// Node ids and port ids only.
    Id,
    /// An id first; otherwise the label of the one port that carries it.
    ///
    /// A label is a display name anyone editing the layout can change. Swap the
    /// labels of two ports and an order naming one of them goes to the other
    /// without a word, so a site wired to an MES contracts on ids.
    #[default]
    Auto,
}

/// Where a robot goes once its charge is done and it has no work. See ADR-095.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum ChargeDone {
    /// It leaves the charger for the nearest free wait node, so the charger is
    /// free for the next robot.
    #[default]
    WaitNode,
    /// It waits on the charger, for a site with a charger for each robot.
    Stay,
}

/// Which orders cut a charge short earlier than other work does. See ADR-114.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum UrgentRelease {
    /// None: every order goes by [`Charge::release_for_work_soc`].
    #[default]
    Off,
    /// Urgent orders.
    Urgent,
    /// Orders of high priority and urgent ones.
    High,
}

/// Where a robot goes once its work is done and it has none left. See ADR-104.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum WorkDone {
    /// It leaves for the nearest free wait node its model may use, so it does
    /// not stand at a dock entry or a lane's end in the way of the next robot.
    #[default]
    WaitNode,
    /// It waits where its work ended.
    Stay,
}

/// Whether a robot carrying a payload gives way to another it faces when
/// neither can go round. See ADR-103.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum LadenYield {
    /// It gives way as any robot does, after those that carry nothing.
    #[default]
    GivesWay,
    /// It never gives way: two laden robots facing each other wait under the
    /// stall alarm for a person.
    Holds,
}

/// Where a robot giving way to others it faces steps aside to. See ADR-103.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum GiveWayTo {
    /// A wait node only: with none free, the robots wait under the stall
    /// alarm for a person.
    WaitNode,
    /// A wait node first; with none free, a plain node off the others' ways
    /// that is no dock, dock entry or door side. Robots stand on plain nodes
    /// whenever traffic holds them, so this is no new place for one to stand.
    #[default]
    FreeNode,
}

/// Whether the fleet slows a robot held short of another's way so it comes to
/// the end of what it was let drive about when the other clears it, rather
/// than drive there at full speed and stand. Off, robots drive as they did:
/// the release alone stops them. Only robots that take a speed cap are slowed.
/// See ADR-103.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum SpeedCapMode {
    /// The fleet sends no speed cap.
    #[default]
    Off,
    /// The fleet caps the speed of a robot held short of another's way.
    On,
}

/// What a graceful stop does with work that has not started. Upstream systems
/// differ on what they want, so the site chooses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum UnstartedOnStop {
    /// Cancel it and tell the upstream (the order ends cancelled).
    #[default]
    Cancel,
    /// Keep it without running it: the fleet holds the order and runs it once
    /// the next solution starts.
    Hold,
}

/// What becomes of an order's urgency while it waits for a robot. See ADR-114.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum WaitingOrders {
    /// It stays as asked: a less urgent order waits as long as more urgent
    /// ones keep coming.
    #[default]
    Keep,
    /// It goes up one level each time the order has waited
    /// [`Orders::raise_after_s`] at the level it has, up to the most urgent.
    Raise,
}

/// Whether a fleet that died young twice in a row holds the orders that were
/// under way both times, for a person to look at, rather than run them again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Quarantine {
    /// It holds them and raises the crash-loop alarm.
    #[default]
    On,
    /// It runs them again.
    Off,
}

/// What becomes of a payload read to be another than the one its order names.
/// See ADR-115.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum OnMismatch {
    /// The robot takes it to a wait node and is held with it until it is said
    /// where it goes; the order fails once it is put down.
    #[default]
    Wait,
    /// The robot takes it to the site's [`PayloadHold::put_away_at`] and puts it down
    /// there, and the order fails. Where it cannot, it waits as under [`Self::Wait`].
    PutAway,
    /// The robot takes it where the order says, and the order ends as any other.
    CarryOn,
}

impl OnMismatch {
    /// Every choice, in the order a person is offered them.
    pub const ALL: [Self; 3] = [Self::Wait, Self::PutAway, Self::CarryOn];

    /// The word it is written as.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Wait => "wait",
            Self::PutAway => "put_away",
            Self::CarryOn => "carry_on",
        }
    }

    /// The choice `word` writes, or `None` for a word that names none.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.as_str() == word)
    }
}

/// `payload_hold`: how the fleet treats an order whose payload may still be
/// aboard a robot that stopped, or is not the one the order names. See ADR-035.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PayloadHold {
    /// See [`EvidenceGrade`].
    pub min_grade: EvidenceGrade,
    /// See [`ExceptionReport`].
    pub exception_report: ExceptionReport,
    /// See [`HeldOnStop`].
    pub on_stop: HeldOnStop,
    /// See [`LadenCancel`].
    pub on_cancel: LadenCancel,
    /// See [`OnMismatch`].
    pub on_mismatch: OnMismatch,
    /// The id of the port a payload is put away at where `on_mismatch`, or the payload
    /// type's own word above it, is `put_away`. Not set = the robot waits with it.
    pub put_away_at: Option<String>,
}

/// `charge`: when robots charge and what they do once charged.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Charge {
    /// See [`ChargeDone`].
    pub when_done: ChargeDone,
    /// State of charge (0 – 1) at or below which an idle robot is sent to
    /// charge.
    #[cfg_attr(
        feature = "openapi",
        schema(minimum = 0.0, maximum = 1.0, default = 0.3)
    )]
    pub low_soc: f64,
    /// State of charge (0 – 1) at which a charge ends and the charger is let
    /// go. Above `low_soc`.
    #[cfg_attr(
        feature = "openapi",
        schema(minimum = 0.0, maximum = 1.0, default = 0.9)
    )]
    pub target_soc: f64,
    /// The least state of charge (0 – 1) a charging robot needs to be let go
    /// for work no other robot can take.
    #[cfg_attr(
        feature = "openapi",
        schema(minimum = 0.0, maximum = 1.0, default = 0.8)
    )]
    pub release_for_work_soc: f64,
    /// See [`UrgentRelease`]. An order that waiting raised does not count: it is
    /// urgent to nobody who asked.
    pub release_for_urgent: UrgentRelease,
    /// The least state of charge (0 – 1) a charging robot needs to be let go
    /// for an order `release_for_urgent` names that no other robot can take.
    /// Read only where that is not `off`; above `low_soc` then, as a robot let
    /// go at or below that would go back to charge before it took the order.
    #[cfg_attr(
        feature = "openapi",
        schema(minimum = 0.0, maximum = 1.0, default = 0.5)
    )]
    pub release_for_urgent_soc: f64,
}

impl Default for Charge {
    fn default() -> Self {
        Self {
            when_done: ChargeDone::default(),
            low_soc: DEFAULT_LOW_SOC,
            target_soc: DEFAULT_TARGET_SOC,
            release_for_work_soc: DEFAULT_RELEASE_FOR_WORK_SOC,
            release_for_urgent: UrgentRelease::default(),
            release_for_urgent_soc: DEFAULT_RELEASE_FOR_URGENT_SOC,
        }
    }
}

/// Default [`Charge::low_soc`].
pub const DEFAULT_LOW_SOC: f64 = 0.3;
/// Default [`Charge::target_soc`].
pub const DEFAULT_TARGET_SOC: f64 = 0.9;
/// Default [`Charge::release_for_work_soc`].
pub const DEFAULT_RELEASE_FOR_WORK_SOC: f64 = 0.8;
/// Default [`Charge::release_for_urgent_soc`].
pub const DEFAULT_RELEASE_FOR_URGENT_SOC: f64 = 0.5;

/// `work`: what a robot does once its work is done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Work {
    /// See [`WorkDone`].
    pub when_done: WorkDone,
}

/// The most route nodes [`Traffic::release_nodes`] may name.
pub const MAX_RELEASE_NODES: u32 = 10;

/// `traffic`: how far robots are let drive, and how robots in each other's way are
/// settled. See ADR-103.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Traffic {
    /// How many route nodes from the one it drives to next a robot is let drive to
    /// where nothing holds it, at the least (1 – 10): a robot whose way to stop is
    /// longer is let drive that far. More of them keep more nodes from the other
    /// robots, and of a way already let on only the drive shadow and the robot itself
    /// keep it off one that comes to stand there.
    #[cfg_attr(feature = "openapi", schema(minimum = 1, maximum = 10, default = 3))]
    pub release_nodes: u32,
    /// How long (whole seconds) a robot waits for one that stands in its way
    /// with no way on and cannot be moved aside before it is sent round that
    /// robot: 0 = at once.
    pub reroute_after_s: u64,
    /// See [`LadenYield`].
    pub laden: LadenYield,
    /// See [`GiveWayTo`].
    pub give_way_to: GiveWayTo,
    /// See [`SpeedCapMode`].
    pub speed_cap: SpeedCapMode,
}

impl Default for Traffic {
    fn default() -> Self {
        Self {
            release_nodes: 3,
            reroute_after_s: 0,
            laden: LadenYield::default(),
            give_way_to: GiveWayTo::default(),
            speed_cap: SpeedCapMode::default(),
        }
    }
}

/// `orders`: how orders waiting for a robot are ranked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Orders {
    /// See [`WaitingOrders`].
    pub waiting: WaitingOrders,
    /// How long (whole seconds, 1 – 86400) an order waits at one level of
    /// urgency before it goes up to the next. Read only where `waiting` is
    /// `raise`.
    #[cfg_attr(
        feature = "openapi",
        schema(minimum = 1, maximum = 86400, default = 1800)
    )]
    pub raise_after_s: u64,
}

impl Default for Orders {
    fn default() -> Self {
        Self {
            waiting: WaitingOrders::default(),
            raise_after_s: DEFAULT_RAISE_AFTER_S,
        }
    }
}

/// Default [`Orders::raise_after_s`].
pub const DEFAULT_RAISE_AFTER_S: u64 = 1_800;
/// Highest [`Orders::raise_after_s`]: a day.
const MAX_RAISE_AFTER_S: u64 = 86_400;

/// `stop`: what a graceful stop does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Stop {
    /// See [`UnstartedOnStop`].
    pub unstarted: UnstartedOnStop,
}

/// `restart`: what a fleet does as it comes back up. Read at boot, before any
/// handover, so the fleet goes by the policy its last handover applied.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Restart {
    /// See [`Quarantine`].
    pub quarantine: Quarantine,
}

/// A solution's policy document. Every key may be left out for its default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PolicyDocument {
    /// See [`PayloadHold`].
    pub payload_hold: PayloadHold,
    /// See [`TargetNaming`].
    pub order_targets: TargetNaming,
    /// See [`Charge`].
    pub charge: Charge,
    /// See [`Work`].
    pub work: Work,
    /// See [`Traffic`].
    pub traffic: Traffic,
    /// See [`Orders`].
    pub orders: Orders,
    /// See [`Stop`].
    pub stop: Stop,
    /// See [`Restart`].
    pub restart: Restart,
}

/// The document's keys: each top-level key with the keys of its object, or
/// none for a key holding a single value. Must name every field of
/// [`PolicyDocument`] and its sections — a test reads a document setting each
/// one strictly.
const KNOWN_KEYS: &[(&str, &[&str])] = &[
    (
        "payload_hold",
        &[
            "min_grade",
            "exception_report",
            "on_stop",
            "on_cancel",
            "on_mismatch",
            "put_away_at",
        ],
    ),
    ("order_targets", &[]),
    (
        "charge",
        &[
            "when_done",
            "low_soc",
            "target_soc",
            "release_for_work_soc",
            "release_for_urgent",
            "release_for_urgent_soc",
        ],
    ),
    ("work", &["when_done"]),
    (
        "traffic",
        &[
            "release_nodes",
            "reroute_after_s",
            "laden",
            "give_way_to",
            "speed_cap",
        ],
    ),
    ("orders", &["waiting", "raise_after_s"]),
    ("stop", &["unstarted"]),
    ("restart", &["quarantine"]),
];

/// A policy that cannot be taken: not a JSON object, a known key holding a
/// value outside its vocabulary or range, or, written strictly, keys the
/// document does not have.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PolicyError {
    /// Keys the document does not have, each as a dotted path.
    #[error("policy_json: unknown keys {}", .0.join(", "))]
    UnknownKeys(Vec<String>),
    /// Not a JSON object, or a value outside its key's vocabulary.
    #[error("policy_json: {0}")]
    Invalid(String),
    /// A value outside its key's range.
    #[error("policy_json: {key} {why}")]
    OutOfRange {
        /// The key, as a dotted path.
        key: String,
        /// What the range is.
        why: String,
    },
}

impl PolicyDocument {
    /// Reads a policy being written: keys the document does not have are
    /// refused, each named. Empty text (a solution with no policy) is the
    /// defaults.
    ///
    /// # Errors
    /// See [`PolicyError`].
    pub fn parse_strict(raw: &str) -> Result<Self, PolicyError> {
        let (doc, unknown) = Self::parse_lenient(raw)?;
        if unknown.is_empty() {
            Ok(doc)
        } else {
            Err(PolicyError::UnknownKeys(unknown))
        }
    }

    /// Reads a policy being taken over: keys the document does not have are
    /// dropped and returned, each as a dotted path, beside what was read.
    /// Empty text is the defaults.
    ///
    /// # Errors
    /// See [`PolicyError`]; never [`PolicyError::UnknownKeys`].
    pub fn parse_lenient(raw: &str) -> Result<(Self, Vec<String>), PolicyError> {
        if raw.trim().is_empty() {
            return Ok((Self::default(), Vec::new()));
        }
        let mut value: Value =
            serde_json::from_str(raw).map_err(|e| PolicyError::Invalid(e.to_string()))?;
        let unknown = drop_unknown(&mut value)?;
        let doc: Self =
            serde_json::from_value(value).map_err(|e| PolicyError::Invalid(e.to_string()))?;
        doc.check_ranges()?;
        Ok((doc, unknown))
    }

    /// Reads a stored policy value the same way as [`Self::parse_lenient`].
    ///
    /// # Errors
    /// See [`Self::parse_lenient`].
    pub fn from_value_lenient(value: &Value) -> Result<(Self, Vec<String>), PolicyError> {
        Self::parse_lenient(&value.to_string())
    }

    fn check_ranges(&self) -> Result<(), PolicyError> {
        let unit = |key: &str, v: f64| {
            if v.is_finite() && (0.0..=1.0).contains(&v) {
                Ok(())
            } else {
                Err(PolicyError::OutOfRange {
                    key: key.to_owned(),
                    why: format!("must be between 0 and 1, got {v}"),
                })
            }
        };
        unit("charge.low_soc", self.charge.low_soc)?;
        unit("charge.target_soc", self.charge.target_soc)?;
        unit(
            "charge.release_for_work_soc",
            self.charge.release_for_work_soc,
        )?;
        unit(
            "charge.release_for_urgent_soc",
            self.charge.release_for_urgent_soc,
        )?;
        if self.charge.release_for_urgent != UrgentRelease::Off
            && self.charge.release_for_urgent_soc <= self.charge.low_soc
        {
            return Err(PolicyError::OutOfRange {
                key: "charge.release_for_urgent_soc".to_owned(),
                why: format!(
                    "must be above charge.low_soc {}, got {}",
                    self.charge.low_soc, self.charge.release_for_urgent_soc
                ),
            });
        }
        let put_away_at = self.payload_hold.put_away_at.as_deref();
        if put_away_at.is_some_and(|port| port.trim().is_empty()) {
            return Err(PolicyError::OutOfRange {
                key: "payload_hold.put_away_at".to_owned(),
                why: "must name a port, or be left out".to_owned(),
            });
        }
        if self.charge.low_soc >= self.charge.target_soc {
            return Err(PolicyError::OutOfRange {
                key: "charge.low_soc".to_owned(),
                why: format!(
                    "must be below charge.target_soc {}, got {}",
                    self.charge.target_soc, self.charge.low_soc
                ),
            });
        }
        if !(1..=MAX_RELEASE_NODES).contains(&self.traffic.release_nodes) {
            return Err(PolicyError::OutOfRange {
                key: "traffic.release_nodes".to_owned(),
                why: format!(
                    "must be between 1 and {MAX_RELEASE_NODES}, got {}",
                    self.traffic.release_nodes
                ),
            });
        }
        if !(1..=MAX_RAISE_AFTER_S).contains(&self.orders.raise_after_s) {
            return Err(PolicyError::OutOfRange {
                key: "orders.raise_after_s".to_owned(),
                why: format!(
                    "must be between 1 and {MAX_RAISE_AFTER_S}, got {}",
                    self.orders.raise_after_s
                ),
            });
        }
        Ok(())
    }
}

/// Removes from `value` the keys [`KNOWN_KEYS`] does not list and returns them
/// as dotted paths, sorted. A section holding something other
/// than an object is left for the reader to refuse.
fn drop_unknown(value: &mut Value) -> Result<Vec<String>, PolicyError> {
    let Value::Object(top) = value else {
        return Err(PolicyError::Invalid(
            "the policy must be a JSON object".to_owned(),
        ));
    };
    let mut unknown = Vec::new();
    top.retain(|key, inner| {
        let Some((_, fields)) = KNOWN_KEYS.iter().find(|(k, _)| k == key) else {
            unknown.push(key.clone());
            return false;
        };
        if let Value::Object(section) = inner
            && !fields.is_empty()
        {
            section.retain(|field, _| {
                let known = fields.contains(&field.as_str());
                if !known {
                    unknown.push(format!("{key}.{field}"));
                }
                known
            });
        }
        true
    });
    Ok(unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY_KEY: &str = r#"{
        "payload_hold": {"min_grade": "L3", "exception_report": "notify", "on_stop": "wait",
                         "on_cancel": "refuse_wait", "on_mismatch": "put_away", "put_away_at": "P-9"},
        "order_targets": "id",
        "charge": {"when_done": "stay", "low_soc": 0.2, "target_soc": 0.95, "release_for_work_soc": 0.7,
                   "release_for_urgent": "high", "release_for_urgent_soc": 0.4},
        "work": {"when_done": "stay"},
        "traffic": {"release_nodes": 5, "reroute_after_s": 10, "laden": "holds", "give_way_to": "wait_node", "speed_cap": "on"},
        "orders": {"waiting": "raise", "raise_after_s": 600},
        "stop": {"unstarted": "hold"},
        "restart": {"quarantine": "off"}
    }"#;

    /// A payload type carries the choice as a bare word, outside the document: it is the
    /// document's own.
    #[test]
    fn a_payload_types_choice_is_the_same_word_outside_the_document() {
        for choice in LadenCancel::ALL {
            assert_eq!(serde_json::json!(choice), choice.as_str());
            assert_eq!(LadenCancel::from_word(choice.as_str()), Some(choice));
        }
        assert_eq!(LadenCancel::from_word("refuse"), None);
        assert_eq!(LadenCancel::from_word(""), None);
        for choice in OnMismatch::ALL {
            assert_eq!(serde_json::json!(choice), choice.as_str());
            assert_eq!(OnMismatch::from_word(choice.as_str()), Some(choice));
        }
        assert_eq!(OnMismatch::from_word("tidy_up"), None);
    }

    #[test]
    fn nothing_set_is_the_defaults() {
        let defaults = PolicyDocument::default();
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(close(defaults.charge.low_soc, 0.3));
        assert!(close(defaults.charge.target_soc, 0.9));
        assert!(close(defaults.charge.release_for_work_soc, 0.8));
        assert_eq!(defaults.stop.unstarted, UnstartedOnStop::Cancel);
        assert_eq!(defaults.payload_hold.on_cancel, LadenCancel::RefuseContinue);
        assert_eq!(defaults.payload_hold.on_mismatch, OnMismatch::Wait);
        assert_eq!(defaults.payload_hold.put_away_at, None);
        assert_eq!(defaults.restart.quarantine, Quarantine::On);
        assert_eq!(defaults.traffic.speed_cap, SpeedCapMode::Off);
        assert_eq!(defaults.traffic.release_nodes, 3);
        assert_eq!(PolicyDocument::parse_strict("").unwrap(), defaults);
        assert_eq!(PolicyDocument::parse_strict(" {} ").unwrap(), defaults);
        assert_eq!(
            PolicyDocument::parse_strict(
                r#"{"payload_hold": {}, "charge": {}, "work": {}, "traffic": {}, "stop": {}, "restart": {}}"#
            )
            .unwrap(),
            defaults
        );
    }

    /// Every key the document has, set away from its default, reads strictly:
    /// the known-key list and the document agree.
    #[test]
    fn every_key_reads_strictly() {
        let doc = PolicyDocument::parse_strict(EVERY_KEY).unwrap();
        assert_eq!(
            doc,
            PolicyDocument {
                payload_hold: PayloadHold {
                    min_grade: EvidenceGrade::L3,
                    exception_report: ExceptionReport::Notify,
                    on_stop: HeldOnStop::Wait,
                    on_cancel: LadenCancel::RefuseWait,
                    on_mismatch: OnMismatch::PutAway,
                    put_away_at: Some("P-9".to_owned()),
                },
                order_targets: TargetNaming::Id,
                charge: Charge {
                    when_done: ChargeDone::Stay,
                    low_soc: 0.2,
                    target_soc: 0.95,
                    release_for_work_soc: 0.7,
                    release_for_urgent: UrgentRelease::High,
                    release_for_urgent_soc: 0.4,
                },
                work: Work {
                    when_done: WorkDone::Stay,
                },
                traffic: Traffic {
                    release_nodes: 5,
                    reroute_after_s: 10,
                    laden: LadenYield::Holds,
                    give_way_to: GiveWayTo::WaitNode,
                    speed_cap: SpeedCapMode::On,
                },
                orders: Orders {
                    waiting: WaitingOrders::Raise,
                    raise_after_s: 600,
                },
                stop: Stop {
                    unstarted: UnstartedOnStop::Hold,
                },
                restart: Restart {
                    quarantine: Quarantine::Off,
                },
            }
        );
        let back = serde_json::to_string(&doc).unwrap();
        assert_eq!(
            PolicyDocument::parse_strict(&back).unwrap(),
            doc,
            "round trip"
        );
    }

    #[test]
    fn unknown_keys_are_refused_when_written_and_named_when_taken_over() {
        let raw = r#"{"planner": "astar", "charge": {"lowsoc": 0.2, "when_done": "stay"}, "payload_hold": {"later": true}}"#;
        assert_eq!(
            PolicyDocument::parse_strict(raw).unwrap_err(),
            PolicyError::UnknownKeys(vec![
                "charge.lowsoc".into(),
                "payload_hold.later".into(),
                "planner".into(),
            ])
        );
        let (doc, unknown) = PolicyDocument::parse_lenient(raw).unwrap();
        assert_eq!(doc.charge.when_done, ChargeDone::Stay, "the rest is read");
        assert!(
            (doc.charge.low_soc - DEFAULT_LOW_SOC).abs() < 1e-12,
            "the mistyped key changes nothing"
        );
        assert_eq!(unknown, ["charge.lowsoc", "payload_hold.later", "planner"]);
    }

    #[test]
    fn a_value_outside_its_vocabulary_or_range_is_refused_either_way() {
        for raw in [
            r#"{"payload_hold": {"min_grade": "L4"}}"#,
            r#"{"payload_hold": {"on_stop": "linger"}}"#,
            r#"{"payload_hold": {"on_cancel": "refuse"}}"#,
            r#"{"payload_hold": {"on_mismatch": "tidy_up"}}"#,
            r#"{"payload_hold": {"put_away_at": " "}}"#,
            r#"{"payload_hold": {"put_away_at": 9}}"#,
            r#"{"order_targets": "label"}"#,
            r#"{"charge": {"when_done": "home"}}"#,
            r#"{"charge": {"low_soc": 1.5}}"#,
            r#"{"charge": {"target_soc": -0.1}}"#,
            r#"{"charge": {"release_for_work_soc": 2}}"#,
            r#"{"charge": {"low_soc": 0.9, "target_soc": 0.8}}"#,
            r#"{"work": {"when_done": "home"}}"#,
            r#"{"traffic": {"release_nodes": 0}}"#,
            r#"{"traffic": {"release_nodes": 11}}"#,
            r#"{"traffic": {"reroute_after_s": -1}}"#,
            r#"{"traffic": {"reroute_after_s": 2.5}}"#,
            r#"{"traffic": {"laden": "never"}}"#,
            r#"{"traffic": {"give_way_to": "anywhere"}}"#,
            r#"{"traffic": {"speed_cap": true}}"#,
            r#"{"stop": {"unstarted": "drop"}}"#,
            r#"{"restart": {"quarantine": true}}"#,
            r#"{"charge": "stay"}"#,
            "[1, 2]",
        ] {
            assert!(PolicyDocument::parse_strict(raw).is_err(), "{raw}");
            assert!(PolicyDocument::parse_lenient(raw).is_err(), "{raw}");
        }
        let err = PolicyDocument::parse_strict(r#"{"charge": {"low_soc": 0.95}}"#).unwrap_err();
        assert!(err.to_string().contains("charge.low_soc"), "{err}");
    }
}

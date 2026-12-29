use std::borrow::Borrow;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::equipment::{DoorPass, EquipmentStep};
pub use probe_world::TaskBinding;

/// Whether a distance is 0, which serde leaves off the wire.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
const fn is_zero(value: &u32) -> bool {
    *value == 0
}

// ── CapabilityId ────────────────────────────────────────────────────────

/// Identifier for a robot capability (Well-Known constant or vendor extension).
///
/// Well-Known IDs are defined in the [`capability`] module. A vendor's own ID
/// carries the [`capability::VENDOR_PREFIX`] (`x-`) prefix so validation can
/// tell a deliberate extension from a typo.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CapabilityId(pub String);

impl CapabilityId {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for CapabilityId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for CapabilityId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Well-Known capability ID constants (ADR-002).
pub mod capability {
    /// Autonomous navigation.
    pub const NAVIGATION: &str = "navigation";
    /// Docking station access.
    pub const DOCKING: &str = "docking";
    /// Object manipulation (robotic arm).
    pub const MANIPULATION: &str = "manipulation";
    /// Work instruction execution.
    pub const WORK_INSTRUCTION_EXECUTION: &str = "work_instruction_execution";
    /// Bipedal locomotion (humanoid).
    pub const BIPEDAL_LOCOMOTION: &str = "bipedal_locomotion";
    /// Quadrupedal locomotion (quadruped).
    pub const QUADRUPEDAL_LOCOMOTION: &str = "quadrupedal_locomotion";
    /// Unstructured terrain adaptation.
    pub const TERRAIN_ADAPTATION: &str = "terrain_adaptation";
    /// Environmental sensing (camera/LiDAR).
    pub const PERCEPTION: &str = "perception";
    /// Digital I/O control.
    pub const IO_CONTROL: &str = "io_control";
    /// Safety scanner.
    pub const SAFETY: &str = "safety";
    /// Taking a payload on and putting it down — lift, deck, fork (ADR-037).
    /// Not [`MANIPULATION`]: that is an arm, this is a vehicle receiving a load.
    pub const LOAD_HANDLING: &str = "load_handling";
    /// Reporting that a payload is present — robot load sensor, station light
    /// curtain or PIO. Declared on both sides; the pair is what ADR-035 grades.
    pub const PAYLOAD_PRESENCE_DETECTION: &str = "payload_presence_detection";
    /// The robot carries a PIO module that talks to equipment over radio (RF).
    /// A port whose protocol runs over RF is worked only by a robot with it
    /// (ADR-085).
    pub const PIO_RF: &str = "pio_rf";
    /// The robot carries a PIO module that talks to equipment by infrared line of
    /// sight (IR); the IR counterpart of [`PIO_RF`].
    pub const PIO_IR: &str = "pio_ir";
    /// The robot carries a charge contactor, which joins its battery to the
    /// contacts of a charger it works over its own PIO module. Such a charger is
    /// given only to a robot with it (ADR-085).
    pub const CHARGE_CONTACTOR: &str = "charge_contactor";

    /// Capabilities one unit of a model may carry and another may lack, which a
    /// robot that announces itself lists when they are fitted.
    ///
    /// Only these are compared with the roster: a robot announces what is bolted
    /// on, not what its software or its channel can do, so a roster entry outside
    /// this list says nothing the announcement could contradict. See ADR-088.
    pub const FITTED: &[&str] = &[
        LOAD_HANDLING,
        PAYLOAD_PRESENCE_DETECTION,
        PIO_RF,
        PIO_IR,
        CHARGE_CONTACTOR,
    ];

    /// The PIO capability a protocol's medium (`IR` or `RF`) asks of a robot;
    /// `None` for a medium that needs no PIO module, such as `NONE`.
    #[must_use]
    pub fn pio_for_medium(medium: &str) -> Option<&'static str> {
        match medium {
            "RF" => Some(PIO_RF),
            "IR" => Some(PIO_IR),
            _ => None,
        }
    }

    // ── conduit-tier capabilities (ADR-052) ──────────────────────────
    // Rich capabilities the VDA5050 channel cannot carry (its ceiling is
    // `VDA5050_CEILING` in the vda5050 adapter). A robot reaches them only over a
    // full-fidelity channel such as `conduit`. See ADR-051 for the
    // expressiveness table these three name.

    /// The channel round-trips the robot's **full** execution state: the
    /// Probe-specific mission/task detail (3-tier order→mission→task, the
    /// verbatim mission source, the order wrapper) that a VDA5050 projection
    /// drops. A [`Grain::Fidelity`] capability: a property of the
    /// (robot, adapter) pair, not the robot alone. When a robot has it the
    /// fleet can recover in-flight work from the robot's report without
    /// persisting (ADR-051, ADR-052); the fleet's `recovery_policy_for` keys on it.
    pub const FULL_FIDELITY_STATE: &str = "full_fidelity_state";
    /// The robot executes a **non-linear** mission — an arbitrary task
    /// dependency graph (fan-in / fan-out), not the linear node sequence
    /// VDA5050's `sequenceId` allows. A [`Grain::Ability`] capability.
    pub const DAG_EXECUTION: &str = "dag_execution";
    /// The robot can be coupled with another robot for a joint move (leader /
    /// follower, tandem carry) — a concept VDA5050 has no place for. A
    /// [`Grain::Ability`] capability.
    pub const MULTI_ROBOT_COUPLING: &str = "multi_robot_coupling";

    /// Capabilities only the conduit channel carries: the VDA5050 ceiling.
    pub const CONDUIT_TIER: &[&str] = &[FULL_FIDELITY_STATE, DAG_EXECUTION, MULTI_ROBOT_COUPLING];

    // ── channels (PROP-003 D3) ───────────────────────────────────────
    // The wire a robot speaks, declared like any other capability. The fleet
    // connects a robot through the richest channel it declares, and the channel
    // caps what the robot can exercise.

    /// The robot speaks VDA5050, the compatibility floor (ADR-052 D1). A
    /// [`Grain::Fidelity`] capability.
    pub const VDA5050: &str = "vda5050";
    /// The robot speaks conduit, the full-fidelity channel (ADR-052, ADR-053).
    /// A [`Grain::Fidelity`] capability; declaring it unlocks [`CONDUIT_TIER`].
    pub const CONDUIT: &str = "conduit";

    /// A declared channel.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Channel {
        /// [`CONDUIT`].
        Conduit,
        /// [`VDA5050`].
        Vda5050,
    }

    /// The channel a robot is connected through: the richest one it declares.
    #[must_use]
    pub fn declared_channel(caps: &super::Capabilities) -> Option<Channel> {
        if caps.has(CONDUIT) {
            Some(Channel::Conduit)
        } else if caps.has(VDA5050) {
            Some(Channel::Vda5050)
        } else {
            None
        }
    }

    /// `caps` limited to what its channel can carry: without [`CONDUIT`] the
    /// conduit tier is dropped, whatever else the declaration says.
    #[must_use]
    pub fn within_channel(mut caps: super::Capabilities) -> super::Capabilities {
        if !caps.has(CONDUIT) {
            for id in CONDUIT_TIER {
                caps.remove(id);
            }
        }
        caps
    }

    // ── Catalogue (ADR-038) ─────────────────────────────────────────

    /// Which grain of thing a capability is (ADR-052 §5). Splitting it keeps
    /// the rich axis from being a flat flag: a robot *ability* is the robot's
    /// property, while channel *fidelity* is the (robot, adapter) pair's.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Grain {
        /// Something the robot can do — navigate, dock, run a DAG mission.
        Ability,
        /// How faithfully the channel carries execution state.
        Fidelity,
    }

    /// What a capability can be declared on.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Subject {
        /// A robot model or robot instance.
        Robot,
        /// A piece of site equipment — a charger, a conveyor, a station.
        Equipment,
    }

    /// One entry of the known-capability catalogue.
    #[derive(Debug, Clone, Copy)]
    pub struct CapabilityDef {
        /// The contract string stored in master data and reported by adapters.
        pub id: &'static str,
        /// Whether this is a robot ability or a channel-fidelity property
        /// (ADR-052 §5).
        pub grain: Grain,
        /// Whether a robot may declare it.
        pub robot: bool,
        /// Whether equipment may declare it.
        pub equipment: bool,
    }

    impl CapabilityDef {
        /// Whether this capability may be declared on `subject`.
        #[must_use]
        pub fn allows(&self, subject: Subject) -> bool {
            match subject {
                Subject::Robot => self.robot,
                Subject::Equipment => self.equipment,
            }
        }
    }

    /// Prefix marking a vendor's own capability. Without it, a typo and a
    /// deliberate extension are the same unknown string and validation must
    /// accept or reject both.
    pub const VENDOR_PREFIX: &str = "x-";

    /// The vocabulary shared by master data, allocation and adapters (ADR-038).
    /// One list, because three would meet only by spelling.
    pub const CATALOGUE: &[CapabilityDef] = &[
        def(NAVIGATION, Grain::Ability, true, false),
        def(DOCKING, Grain::Ability, true, false),
        def(MANIPULATION, Grain::Ability, true, false),
        def(WORK_INSTRUCTION_EXECUTION, Grain::Ability, true, false),
        def(BIPEDAL_LOCOMOTION, Grain::Ability, true, false),
        def(QUADRUPEDAL_LOCOMOTION, Grain::Ability, true, false),
        def(TERRAIN_ADAPTATION, Grain::Ability, true, false),
        def(PERCEPTION, Grain::Ability, true, false),
        def(IO_CONTROL, Grain::Ability, true, false),
        def(SAFETY, Grain::Ability, true, false),
        def(LOAD_HANDLING, Grain::Ability, true, false),
        def(PAYLOAD_PRESENCE_DETECTION, Grain::Ability, true, true),
        def(PIO_RF, Grain::Ability, true, false),
        def(PIO_IR, Grain::Ability, true, false),
        def(CHARGE_CONTACTOR, Grain::Ability, true, false),
        // conduit-tier (ADR-052) — the VDA5050 channel cannot carry these.
        def(FULL_FIDELITY_STATE, Grain::Fidelity, true, false),
        def(DAG_EXECUTION, Grain::Ability, true, false),
        def(MULTI_ROBOT_COUPLING, Grain::Ability, true, false),
        // channels (PROP-003 D3)
        def(VDA5050, Grain::Fidelity, true, false),
        def(CONDUIT, Grain::Fidelity, true, false),
    ];

    const fn def(id: &'static str, grain: Grain, robot: bool, equipment: bool) -> CapabilityDef {
        CapabilityDef {
            id,
            grain,
            robot,
            equipment,
        }
    }

    /// The catalogue entry for `id`, if we define one.
    #[must_use]
    pub fn definition(id: &str) -> Option<&'static CapabilityDef> {
        CATALOGUE.iter().find(|d| d.id == id)
    }

    /// Whether `id` is declared as a vendor's own rather than one of ours.
    #[must_use]
    pub fn is_vendor_extension(id: &str) -> bool {
        id.starts_with(VENDOR_PREFIX) && id.len() > VENDOR_PREFIX.len()
    }

    /// Whether `subject` may declare `id` — catalogued for that subject, or an
    /// explicit vendor extension.
    #[must_use]
    pub fn is_declarable(id: &str, subject: Subject) -> bool {
        is_vendor_extension(id) || definition(id).is_some_and(|d| d.allows(subject))
    }

    /// Every catalogued capability `subject` may declare.
    pub fn for_subject(subject: Subject) -> impl Iterator<Item = &'static CapabilityDef> {
        CATALOGUE.iter().filter(move |d| d.allows(subject))
    }
}

// ── Capabilities ────────────────────────────────────────────────────────

/// Dynamic capability set (ADR-002).
///
/// `entries` declares which capabilities the robot has.
/// `parameters` says how far a declared capability goes, for what no typed field
/// of the contract carries: weights, slots and drive limits have their own. Each
/// value is a JSON object of named terms. A term named `max_…` or `min_…` is a
/// number the robot takes up to, or down to, that value included; any other
/// term is the one value, or the array of values, it takes. A name ends with its
/// unit, as `max_reach_mm` does. A term nobody declared is not known, and refuses
/// nothing. The fleet keeps them and does not match work by them yet. See
/// ADR-114.
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4); construct via
/// [`new`](Self::new) + [`add`](Self::add).
///
/// `PartialEq` but not `Eq`: `parameters` holds `serde_json::Value`, which has
/// no total equality. Reconciliation needs to tell "this declaration changed"
/// from "the fleet had never heard of it" (ADR-039).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Capabilities {
    pub entries: HashSet<CapabilityId>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub parameters: HashMap<CapabilityId, serde_json::Value>,
}

impl Capabilities {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a capability by Well-Known constant or custom string.
    pub fn add(&mut self, id: impl Into<String>) -> &mut Self {
        self.entries.insert(CapabilityId::new(id));
        self
    }

    /// Add a capability with a parameter value.
    pub fn add_with_param(&mut self, id: impl Into<String>, param: serde_json::Value) -> &mut Self {
        let cap_id = CapabilityId::new(id);
        self.entries.insert(cap_id.clone());
        self.parameters.insert(cap_id, param);
        self
    }

    /// Check if this set contains a capability.
    #[must_use]
    pub fn has(&self, id: &str) -> bool {
        self.entries.contains(id)
    }

    /// Remove a capability and its parameter; `true` if it was present.
    pub fn remove(&mut self, id: &str) -> bool {
        self.parameters.remove(id);
        self.entries.remove(id)
    }

    /// Refuses a capability's parameter that is not a JSON object of terms, as
    /// [`Capabilities`] defines them.
    ///
    /// # Errors
    /// What is wrong with it, naming the term.
    pub fn check_param(param: &serde_json::Value) -> Result<(), String> {
        use serde_json::Value;

        let is_plain =
            |v: &Value| matches!(v, Value::Bool(_) | Value::Number(_) | Value::String(_));
        let terms = param
            .as_object()
            .ok_or_else(|| "is not an object of named terms".to_owned())?;
        for (name, value) in terms {
            let bound = |prefix: &str| name.strip_prefix(prefix);
            if let Some(quantity) = bound("max_").or_else(|| bound("min_")) {
                if quantity.is_empty() {
                    return Err(format!("term `{name}` bounds nothing: name the quantity"));
                }
                let Some(bound) = value.as_f64() else {
                    return Err(format!("term `{name}` is a bound and must be a number"));
                };
                let most = terms
                    .get(&format!("max_{quantity}"))
                    .and_then(Value::as_f64);
                if name.starts_with("min_") && most.is_some_and(|most| most < bound) {
                    return Err(format!("term `{name}` is above `max_{quantity}`"));
                }
            } else if !(is_plain(value)
                || value
                    .as_array()
                    .is_some_and(|all| !all.is_empty() && all.iter().all(is_plain)))
            {
                return Err(format!(
                    "term `{name}` must be a string, a number, a boolean or an array of them"
                ));
            }
        }
        Ok(())
    }

    /// Get the parameter for a capability, if any.
    #[must_use]
    pub fn param(&self, id: &str) -> Option<&serde_json::Value> {
        self.parameters.get(id)
    }
}

// ── TaskSpec ────────────────────────────────────────────────────────────

/// Reserved [`TaskSpec::parameters`] key for the upstream's opaque extra data
/// (ADR-036). Verbatim; the Fleet reads none of it.
///
/// One reserved key, not a flat merge: `parameters` also holds keys we authored
/// (`target_x`, `route_points`) and the upstream does not know our key list.
pub const HOST_EXTRA_KEY: &str = "host_extra";

/// Task execution specification dispatched to a robot adapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskSpec {
    pub task_id: Uuid,
    /// Task type identifier (e.g. "navigate", "dock", "`execute_wi`").
    pub task_type: String,
    /// The node or port the task works on, typed by the Fleet against the world
    /// in force when it dispatches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<TaskBinding>,
    /// Required capabilities for this task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_capabilities: Vec<CapabilityId>,
    /// The mission this task belongs to, when the dispatch carries the grouping
    /// (ADR-052 §4, the port's full-fidelity extension).
    ///
    /// A VDA5050 Order is flat: one order = one task, with no place for the
    /// mission that groups a robot's tasks (ADR-051). A conduit dispatch
    /// carries it, so a full-fidelity robot knows which mission its task serves.
    /// `None` when the dispatch has no mission grouping (a charge task) or the
    /// producer does not set it; a VDA5050 adapter drops it either way, which
    /// is the ceiling, not a bug.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission_id: Option<Uuid>,
    /// The task's DAG dependencies: the tasks that must finish before it
    /// (ADR-052 §4). VDA5050's `sequenceId` is a linear chain and cannot express
    /// fan-in / fan-out (ADR-051), so a VDA5050 adapter drops this; a conduit
    /// dispatch carries it. Empty for a task with no dependencies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<Uuid>,
    /// The verbatim source of the mission this task belongs to: the original
    /// mission JSON a flat VDA5050 Order has no place for (ADR-051). `None`
    /// when the dispatch carries no mission source; a VDA5050 adapter drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission_source: Option<serde_json::Value>,
    /// The upstream order's external identity: the id the MES/WMS (or console)
    /// gave the order this task ultimately serves (ADR-052 §4, ADR-051). VDA5050
    /// collapses the order wrapper (its `orderId` is the task's own id), losing
    /// the upstream identity; a conduit dispatch carries it, so a full-fidelity
    /// robot or a partner system can correlate its work back to the originating
    /// order. `None` when unknown or when the producer does not set it; a VDA5050
    /// adapter drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    /// The work at an equipment port, resolved for the robot. `None` for a task
    /// that works no port. A VDA5050 adapter maps it to its standard actions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment: Option<EquipmentStep>,
    /// The doors on [`route`](Self::route), in the order the robot meets them.
    /// Sent only to a robot that speaks the contract
    /// ([`CONTRACT_VERSION`](crate::handover::CONTRACT_VERSION)). See ADR-102.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doors: Vec<DoorPass>,
    /// How far along [`route`](Self::route) the robot may drive at first: the
    /// index of the node it stops at until an [`Interrupt::Release`] lets it
    /// on. `None` = the whole route, for a robot that does not speak the contract
    /// ([`CONTRACT_VERSION`](crate::handover::CONTRACT_VERSION)). See ADR-103.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released_until: Option<u32>,
    /// How far past the node at [`released_until`](Self::released_until) the
    /// robot may drive at first, along the link to the next route node, mm. 0 =
    /// it stops on the node. Sent only as 0 to a robot that does not announce
    /// [`AnnouncedDrive::stops_on_links`](crate::handover::AnnouncedDrive::stops_on_links).
    /// See ADR-113.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub released_beyond_mm: u32,
    /// Task-specific parameters.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub parameters: HashMap<String, serde_json::Value>,
    /// Which try of this task the dispatch is: 1 the first, raised each time the
    /// work goes out again after it stopped. A report on the task gives it back,
    /// so a late report of an earlier try is told from one of this try. 0 = not
    /// numbered.
    #[serde(default)]
    pub attempt: u32,
    /// The route the fleet allows, as node ids of [`layout`](Self::layout). Empty
    /// for a task that does not drive, or a fleet that does not send one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub route: Vec<String>,
    /// The layout the route was planned on. A robot with another layout switched
    /// on refuses the dispatch (ADR-087).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<crate::handover::LayoutRef>,
    /// The robot stays on the contact node once the work at the port ends: the
    /// protocol's closing signals run and its undock drive does not. The robot
    /// leaves by the back link with its next move. Set on a pick or a drop only for a robot
    /// that says it keeps to it there
    /// ([`TRANSFER_STAY_DOCKED`](crate::handover::features::TRANSFER_STAY_DOCKED)): any
    /// other keeps to it on a charge alone. See ADR-095.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stay_docked: bool,
    /// The robot stands on the route's first link, from its first node to its
    /// second, between the two: it drives on along that link from where it
    /// stands, as the link is driven, and turns nowhere on it. Sent only to a
    /// robot that announces [`AnnouncedDrive::joins_links`](crate::handover::AnnouncedDrive::joins_links).
    /// `false` = the robot starts from the route's first node.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starts_on_link: bool,
    /// The robot stands off the route's one node, within
    /// [`REJOIN_REACH_M`](crate::handover::REJOIN_REACH_M) of it, and drives onto
    /// it from there without turning on the spot: the node is where it goes, not
    /// where it starts. Sent only to a robot that speaks the contract
    /// ([`CONTRACT_VERSION`](crate::handover::CONTRACT_VERSION)). `false` =
    /// the robot starts from the route's first node. See ADR-107.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rejoin: bool,
    /// What the fleet knows to be aboard the robot as the task starts. The robot
    /// drives by it where its own load sensor says nothing. See ADR-099.
    #[serde(default, skip_serializing_if = "LoadAboard::is_unknown")]
    pub load: LoadAboard,
    /// The payload type a pick takes on or a drop puts down, by the order's word. `None`
    /// for other work, and for an order that names none. A VDA5050 adapter names it to the
    /// robot; a conduit dispatch leaves it out, as [`load`](Self::load) carries what is
    /// aboard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<String>,
    /// What a pick is to read of the payload it takes on. `None` for other work,
    /// for a payload type that is not read and for a robot that does not announce
    /// [`PAYLOAD_SCAN`](crate::handover::features::PAYLOAD_SCAN). See ADR-115.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan: Option<crate::scan::ScanRequest>,
}

/// What a robot carries as a task starts, as far as the fleet knows. See
/// ADR-099.
///
/// The fleet says `Empty` only on evidence that the robot was emptied: a drop
/// the equipment's handshake confirmed, or a person who said so. Its memory of
/// the robot's last order alone stays `Unknown`, which the robot drives as the
/// strictest load it may carry: wrongly widened limits would carry a load at an
/// empty robot's speed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", content = "payloads", rename_all = "snake_case")]
pub enum LoadAboard {
    /// Not known, or a fleet that does not say.
    #[default]
    Unknown,
    /// Nothing aboard.
    Empty,
    /// The payloads aboard; empty when the fleet knows something is aboard but
    /// not what.
    Laden(Vec<AboardPayload>),
    /// Of a robot with several slots, some are known and others are not. Made by
    /// [`LoadAboard::of_slots`] alone, so what the other states say is said by them.
    PartlyKnown(SlotsAboard),
}

/// What the slots of a payload deck hold when the fleet does not know it of every slot.
/// A slot among neither the payloads nor the unknown is empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "SlotsRead")]
pub struct SlotsAboard {
    payloads: Vec<AboardPayload>,
    unknown_slots: Vec<String>,
}

impl SlotsAboard {
    /// The payloads known to be aboard; there may be none.
    #[must_use]
    pub fn payloads(&self) -> &[AboardPayload] {
        &self.payloads
    }

    /// The slots that may hold a payload or not, by the robot model's names: at least
    /// one, sorted.
    #[must_use]
    pub fn unknown_slots(&self) -> &[String] {
        &self.unknown_slots
    }
}

/// [`SlotsAboard`] as it is written, before it is known to leave a slot unknown.
#[derive(Deserialize)]
struct SlotsRead {
    payloads: Vec<AboardPayload>,
    unknown_slots: Vec<String>,
}

impl TryFrom<SlotsRead> for SlotsAboard {
    type Error = &'static str;

    fn try_from(read: SlotsRead) -> Result<Self, Self::Error> {
        match LoadAboard::of_slots(read.payloads, read.unknown_slots) {
            LoadAboard::PartlyKnown(slots) => Ok(slots),
            _ => Err("a load partly known names the slots that are not"),
        }
    }
}

/// One payload aboard a robot, and where it sits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AboardPayload {
    /// Its payload type. `None` = not known what.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<String>,
    /// The slot of the robot model's payload deck it sits in. `None` = not known
    /// which.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
}

impl AboardPayload {
    /// A payload of type `payload` in slot `slot`, each `None` when not known.
    #[must_use]
    pub const fn new(payload: Option<String>, slot: Option<String>) -> Self {
        Self { payload, slot }
    }

    /// A payload of a known type, in a slot not known.
    #[must_use]
    pub fn named(payload: impl Into<String>) -> Self {
        Self {
            payload: Some(payload.into()),
            slot: None,
        }
    }
}

impl LoadAboard {
    /// What a robot carries whose slots hold `payloads`, but for `unknown_slots`, of which
    /// nobody knows; every other slot is known to be empty.
    ///
    /// A slot named as both holds its payload. An unknown slot without a name may be any
    /// of them, so nothing is then known of any slot.
    #[must_use]
    pub fn of_slots(payloads: Vec<AboardPayload>, mut unknown_slots: Vec<String>) -> Self {
        if unknown_slots.iter().any(String::is_empty) {
            return if payloads.is_empty() {
                Self::Unknown
            } else {
                Self::Laden(Vec::new())
            };
        }
        unknown_slots.retain(|slot| !payloads.iter().any(|p| p.slot.as_ref() == Some(slot)));
        unknown_slots.sort_unstable();
        unknown_slots.dedup();
        match (payloads.is_empty(), unknown_slots.is_empty()) {
            (true, true) => Self::Empty,
            (false, true) => Self::Laden(payloads),
            (_, false) => Self::PartlyKnown(SlotsAboard {
                payloads,
                unknown_slots,
            }),
        }
    }

    /// What this says of the slot `slot` alone, by the robot model's name.
    ///
    /// A payload in a slot not known may be in any that holds no other, so none of those is
    /// then known to be empty.
    #[must_use]
    pub fn in_slot(&self, slot: &str) -> Self {
        let (payloads, unknown_slots) = match self {
            Self::Unknown => return Self::Unknown,
            Self::Empty => return Self::Empty,
            Self::Laden(payloads) if payloads.is_empty() => return Self::Unknown,
            Self::Laden(payloads) => (payloads.as_slice(), [].as_slice()),
            Self::PartlyKnown(slots) => (slots.payloads(), slots.unknown_slots()),
        };
        let held: Vec<AboardPayload> = payloads
            .iter()
            .filter(|payload| payload.slot.as_deref() == Some(slot))
            .cloned()
            .collect();
        if !held.is_empty() {
            Self::Laden(held)
        } else if payloads.iter().any(|payload| payload.slot.is_none())
            || unknown_slots.iter().any(|unknown| unknown == slot)
        {
            Self::Unknown
        } else {
            Self::Empty
        }
    }

    /// Whether this says nothing.
    #[must_use]
    pub fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown)
    }
}

impl TaskSpec {
    #[must_use]
    pub fn new(task_id: Uuid, task_type: impl Into<String>) -> Self {
        Self {
            task_id,
            task_type: task_type.into(),
            target: None,
            required_capabilities: Vec::new(),
            mission_id: None,
            depends_on: Vec::new(),
            mission_source: None,
            external_id: None,
            equipment: None,
            doors: Vec::new(),
            released_until: None,
            released_beyond_mm: 0,
            parameters: HashMap::new(),
            attempt: 0,
            route: Vec::new(),
            layout: None,
            stay_docked: false,
            starts_on_link: false,
            rejoin: false,
            load: LoadAboard::Unknown,
            payload: None,
            scan: None,
        }
    }

    /// Attach the mission this task belongs to — the full-fidelity grouping a
    /// conduit dispatch carries and a VDA5050 one cannot (ADR-052 §4).
    #[must_use]
    pub fn with_mission(mut self, mission_id: Uuid) -> Self {
        self.mission_id = Some(mission_id);
        self
    }

    /// Attach the verbatim mission source — the full-fidelity original a conduit
    /// dispatch carries and a VDA5050 one drops (ADR-052 §4).
    #[must_use]
    pub fn with_mission_source(mut self, source: serde_json::Value) -> Self {
        self.mission_source = Some(source);
        self
    }

    /// Attach the upstream order's external id: the order-wrapper identity a
    /// conduit dispatch carries and a VDA5050 one collapses (ADR-052 §4).
    #[must_use]
    pub fn with_external_id(mut self, external_id: impl Into<String>) -> Self {
        self.external_id = Some(external_id.into());
        self
    }

    /// Attach the work at an equipment port.
    #[must_use]
    pub fn with_equipment(mut self, equipment: EquipmentStep) -> Self {
        self.equipment = Some(equipment);
        self
    }

    /// Attach the doors on the route.
    #[must_use]
    pub fn with_doors(mut self, doors: Vec<DoorPass>) -> Self {
        self.doors = doors;
        self
    }

    /// Number the try this dispatch is.
    #[must_use]
    pub fn with_attempt(mut self, attempt: u32) -> Self {
        self.attempt = attempt;
        self
    }

    /// Attach the route the fleet allows and the layout it was planned on.
    #[must_use]
    pub fn with_route(mut self, route: Vec<String>, layout: crate::handover::LayoutRef) -> Self {
        self.route = route;
        self.layout = Some(layout);
        self
    }

    #[must_use]
    pub fn with_target(mut self, target: TaskBinding) -> Self {
        self.target = Some(target);
        self
    }

    #[must_use]
    pub fn with_param(mut self, key: impl Into<String>, value: serde_json::Value) -> Self {
        self.parameters.insert(key.into(), value);
        self
    }
}

// ── AdapterAck ──────────────────────────────────────────────────────────

/// Acknowledgment from an adapter — receipt confirmation, not execution result.
///
/// Execution results are delivered via the event stream (BR-002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AdapterAck {
    Accepted,
    Rejected { reason: String },
}

impl AdapterAck {
    #[must_use]
    pub fn is_accepted(&self) -> bool {
        matches!(self, Self::Accepted)
    }
}

// ── Interrupt ───────────────────────────────────────────────────────────

/// Reverse-direction intervention from Core to Robot (ADR-001).
///
/// New intervention types are added as enum variants — no Trait change needed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Interrupt {
    CancelTask {
        task_id: Uuid,
    },
    EmergencyStop,
    Pause,
    Resume,
    /// Lets the robot drive `task_id`'s route on up to the node at index
    /// `released_until`, and `released_beyond_mm` past it. It only ever grows: a
    /// robot drops a release for another try of the task or one that reaches no
    /// further than it holds (by `released_until`, then `released_beyond_mm`,
    /// not by `revision`), so a lost or repeated one does no harm and the fleet
    /// sends the latest again until the robot reports it. See ADR-103 and
    /// ADR-113.
    Release {
        task_id: Uuid,
        attempt: u32,
        revision: u32,
        released_until: u32,
        /// How far past the node at `released_until`, along the link to the next
        /// route node, mm. 0 = up to the node.
        #[serde(default, skip_serializing_if = "is_zero")]
        released_beyond_mm: u32,
        /// [`route_hash`](crate::route_hash) of the route the index counts in. A
        /// robot that holds another route drops the release.
        route_hash: String,
    },
    /// Asks the robot for the route it holds for its executing task: it answers
    /// with a [`RobotTaskEvent::RouteReport`](crate::RobotTaskEvent::RouteReport).
    /// Not waited for: the fleet asks again until the answer comes. Never sent to
    /// a robot whose state does not say what route it holds. See ADR-113.
    SayRoute,
    /// Holds the robot's speed to at most `speed_cap_mmps` while it drives
    /// `task_id`'s route; `None` lifts the cap, `Some(0)` stands it on the path,
    /// slowing as it normally does. A flow cap, not a stop: the robot keeps its
    /// task and run state and still stops where its release ends.
    ///
    /// Numbered as [`Self::Release`] is, apart from it: a robot drops a cap for
    /// another try of the task or one whose `revision` is not above the one it
    /// holds, and the fleet sends the latest again until the robot echoes it.
    /// mm/s in whole numbers so the enum keeps `Eq`. Sent only to a robot that
    /// speaks the contract ([`CONTRACT_VERSION`](crate::handover::CONTRACT_VERSION)).
    /// See ADR-103.
    SpeedCap {
        task_id: Uuid,
        attempt: u32,
        revision: u32,
        speed_cap_mmps: Option<u32>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── CapabilityId ────────────────────────────────────────────────

    #[test]
    fn a_typo_is_refused_where_a_vendor_extension_passes() {
        use capability::Subject;
        assert!(capability::is_declarable(
            capability::NAVIGATION,
            Subject::Robot
        ));
        assert!(!capability::is_declarable("navigatoin", Subject::Robot));
        assert!(capability::is_declarable(
            "x-acme-tilt-tray",
            Subject::Robot
        ));
        // The prefix alone is not a name.
        assert!(!capability::is_declarable("x-", Subject::Robot));
    }

    #[test]
    fn the_catalogue_separates_robot_and_equipment_vocabulary() {
        use capability::Subject;
        assert!(!capability::is_declarable(
            capability::NAVIGATION,
            Subject::Equipment
        ));
        for subject in [Subject::Robot, Subject::Equipment] {
            assert!(capability::is_declarable(
                capability::PAYLOAD_PRESENCE_DETECTION,
                subject
            ));
        }
        assert!(capability::for_subject(Subject::Equipment).count() >= 1);
    }

    #[test]
    fn conduit_tier_capabilities_are_catalogued_with_the_right_grain() {
        use capability::{DAG_EXECUTION, FULL_FIDELITY_STATE, Grain, MULTI_ROBOT_COUPLING};
        // full-fidelity-state is a channel property (ADR-052 §5), the DAG and
        // coupling ones are robot abilities.
        let fidelity = capability::definition(FULL_FIDELITY_STATE).unwrap();
        assert_eq!(fidelity.grain, Grain::Fidelity);
        for id in [DAG_EXECUTION, MULTI_ROBOT_COUPLING] {
            assert_eq!(capability::definition(id).unwrap().grain, Grain::Ability);
        }
    }

    #[test]
    fn no_catalogue_entry_is_unreachable() {
        for def in capability::CATALOGUE {
            assert!(
                def.robot || def.equipment,
                "{} is declarable on nothing",
                def.id
            );
            assert!(
                !capability::is_vendor_extension(def.id),
                "{} collides with the vendor-extension prefix",
                def.id
            );
        }
    }

    /// A protocol's medium names the robot capability that can run it, and both
    /// are robot abilities the forms offer. See ADR-085.
    #[test]
    fn a_protocol_medium_asks_for_its_pio_capability() {
        use capability::{Grain, Subject};
        assert_eq!(capability::pio_for_medium("RF"), Some(capability::PIO_RF));
        assert_eq!(capability::pio_for_medium("IR"), Some(capability::PIO_IR));
        assert_eq!(capability::pio_for_medium("rf"), None);
        assert_eq!(capability::pio_for_medium("NONE"), None);
        for id in [capability::PIO_RF, capability::PIO_IR] {
            let def = capability::definition(id).unwrap();
            assert_eq!(def.grain, Grain::Ability);
            assert!(capability::is_declarable(id, Subject::Robot));
            assert!(!capability::is_declarable(id, Subject::Equipment));
        }
    }

    #[test]
    fn capability_id_equality() {
        let a = CapabilityId::new(capability::NAVIGATION);
        let b = CapabilityId::new("navigation");
        assert_eq!(a, b);
    }

    #[test]
    fn capability_id_display() {
        let id = CapabilityId::new(capability::DOCKING);
        assert_eq!(id.to_string(), "docking");
    }

    #[test]
    fn capability_id_serde_roundtrip() {
        let id = CapabilityId::new("custom:vendor_xyz");
        let json = serde_json::to_string(&id).unwrap();
        let parsed: CapabilityId = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, id);
    }

    // ── Capabilities ────────────────────────────────────────────────

    #[test]
    fn capabilities_add_and_has() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION).add(capability::DOCKING);
        assert!(caps.has(capability::NAVIGATION));
        assert!(caps.has(capability::DOCKING));
        assert!(!caps.has(capability::MANIPULATION));
    }

    #[test]
    fn capabilities_with_param() {
        let mut caps = Capabilities::new();
        caps.add_with_param(
            capability::MANIPULATION,
            serde_json::json!({"max_payload_kg": 10}),
        );
        assert!(caps.has(capability::MANIPULATION));
        let param = caps.param(capability::MANIPULATION).unwrap();
        assert_eq!(param["max_payload_kg"], 10);
    }

    #[test]
    fn capabilities_custom_namespace() {
        let mut caps = Capabilities::new();
        caps.add("custom:acme_turbo_lift");
        assert!(caps.has("custom:acme_turbo_lift"));
    }

    #[test]
    fn capabilities_serde_roundtrip() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION).add_with_param(
            capability::SAFETY,
            serde_json::json!({"scanner_range_m": 3.0}),
        );
        let json = serde_json::to_string(&caps).unwrap();
        let parsed: Capabilities = serde_json::from_str(&json).unwrap();
        assert!(parsed.has(capability::NAVIGATION));
        assert!(parsed.has(capability::SAFETY));
        assert_eq!(
            parsed.param(capability::SAFETY).unwrap()["scanner_range_m"],
            3.0
        );
    }

    #[test]
    fn capabilities_empty_default() {
        let caps = Capabilities::new();
        assert!(!caps.has(capability::NAVIGATION));
        assert!(caps.entries.is_empty());
        assert!(caps.parameters.is_empty());
    }

    // ── TaskSpec ────────────────────────────────────────────────────

    /// What is said of one slot is what is known of that one: a payload in a slot not known
    /// may be in any that holds no other.
    #[test]
    fn a_load_says_of_each_slot_what_is_known_of_it() {
        use LoadAboard::{Empty, Laden, Unknown};
        let tote =
            |slot: Option<&str>| AboardPayload::new(Some("tote".into()), slot.map(str::to_owned));
        let a1 = || tote(Some("A1"));
        let of_slots = LoadAboard::of_slots;
        for (load, in_a1, in_a2) in [
            (Unknown, Unknown, Unknown),
            (Empty, Empty, Empty),
            (Laden(vec![]), Unknown, Unknown),
            (Laden(vec![a1()]), Laden(vec![a1()]), Empty),
            (Laden(vec![tote(None)]), Unknown, Unknown),
            (Laden(vec![a1(), tote(None)]), Laden(vec![a1()]), Unknown),
            (
                of_slots(vec![a1()], vec!["A2".into()]),
                Laden(vec![a1()]),
                Unknown,
            ),
            (of_slots(vec![], vec!["A2".into()]), Empty, Unknown),
        ] {
            assert_eq!(load.in_slot("A1"), in_a1, "{load:?}");
            assert_eq!(load.in_slot("A2"), in_a2, "{load:?}");
        }
    }

    /// Each load has one form, however its slots were listed, and the forms a robot of one
    /// slot is told in are written as before.
    #[test]
    fn a_load_of_several_slots_has_one_form() {
        let tote = || AboardPayload::new(Some("tote".into()), Some("A1".into()));
        let unknown = |slots: &[&str]| slots.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
        let of = LoadAboard::of_slots;
        assert_eq!(of(vec![], vec![]), LoadAboard::Empty);
        assert_eq!(of(vec![tote()], vec![]), LoadAboard::Laden(vec![tote()]));
        assert_eq!(
            of(vec![tote()], unknown(&["A1"])),
            LoadAboard::Laden(vec![tote()]),
            "a slot whose payload is known"
        );
        assert_eq!(
            of(vec![tote()], unknown(&["A3", "A2", "A3"])),
            of(vec![tote()], unknown(&["A2", "A3"]))
        );
        assert_eq!(of(vec![], unknown(&["A2", ""])), LoadAboard::Unknown);
        assert_eq!(
            of(vec![tote()], unknown(&[""])),
            LoadAboard::Laden(vec![]),
            "something aboard, and nothing known of any slot"
        );

        let partly = of(vec![tote()], unknown(&["A2"]));
        let LoadAboard::PartlyKnown(slots) = &partly else {
            panic!("partly known: {partly:?}");
        };
        assert_eq!(slots.payloads(), [tote()]);
        assert_eq!(slots.unknown_slots(), ["A2"]);
        let json = serde_json::to_value(&partly).unwrap();
        assert_eq!(serde_json::from_value::<LoadAboard>(json).unwrap(), partly);
        let none_unknown = serde_json::json!({
            "state": "partly_known", "payloads": { "payloads": [], "unknown_slots": [] }
        });
        assert!(serde_json::from_value::<LoadAboard>(none_unknown).is_err());

        let written = |load: &LoadAboard| serde_json::to_string(load).unwrap();
        assert_eq!(written(&LoadAboard::Empty), r#"{"state":"empty"}"#);
        assert_eq!(
            written(&LoadAboard::Laden(vec![AboardPayload::named("tote")])),
            r#"{"state":"laden","payloads":[{"payload":"tote"}]}"#
        );
    }

    #[test]
    fn task_spec_builder() {
        let id = Uuid::new_v4();
        let spec = TaskSpec::new(id, "navigate")
            .with_target(TaskBinding::node("NODE-A"))
            .with_param("speed", serde_json::json!(1.5));
        assert_eq!(spec.task_id, id);
        assert_eq!(spec.task_type, "navigate");
        assert_eq!(spec.target, Some(TaskBinding::node("NODE-A")));
        assert_eq!(spec.parameters["speed"], 1.5);
    }

    #[test]
    fn task_spec_serde_roundtrip() {
        // Every optional field is populated, so a field that is dropped or
        // renamed on the wire cannot round-trip by accident.
        let mut spec = TaskSpec::new(Uuid::new_v4(), "pick")
            .with_target(TaskBinding::Port {
                equipment_id: Some("EQ-1".to_owned()),
                port: "P-1".to_owned(),
            })
            .with_mission(Uuid::new_v4())
            .with_mission_source(serde_json::json!({"steps": ["pick"]}))
            .with_external_id("ORD-7")
            .with_equipment(crate::equipment::EquipmentStep {
                slot: None,
                midway: false,
                already_docked: false,
                equipment_id: "EQ-1".to_owned(),
                port: "P-1".to_owned(),
                contact_node: "N-1".to_owned(),
                level: Some(1),
                contact_offset: None,
                dock_tolerance: None,
                direction: Some(crate::equipment::TransferDirection::Receive),
                protocol: None,
                comm_id: Some("RF-1".to_owned()),
                retries: 1,
            })
            .with_param("speed", serde_json::json!(1.5));
        spec.required_capabilities = vec![CapabilityId::new(capability::DOCKING)];
        spec.depends_on = vec![Uuid::new_v4()];
        let json = serde_json::to_string(&spec).unwrap();
        let parsed: TaskSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, spec);
    }

    // ── AdapterAck ──────────────────────────────────────────────────

    #[test]
    fn adapter_ack_accepted() {
        let ack = AdapterAck::Accepted;
        assert!(ack.is_accepted());
    }

    #[test]
    fn adapter_ack_rejected() {
        let ack = AdapterAck::Rejected {
            reason: "busy".into(),
        };
        assert!(!ack.is_accepted());
    }

    #[test]
    fn adapter_ack_serde_roundtrip() {
        let ack = AdapterAck::Rejected {
            reason: "no capability".into(),
        };
        let json = serde_json::to_string(&ack).unwrap();
        let parsed: AdapterAck = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, ack);
    }

    // ── Interrupt ───────────────────────────────────────────────────

    #[test]
    fn interrupt_cancel_task() {
        let id = Uuid::new_v4();
        let int = Interrupt::CancelTask { task_id: id };
        assert!(matches!(int, Interrupt::CancelTask { task_id } if task_id == id));
    }

    #[test]
    fn interrupt_serde_roundtrip() {
        let variants: Vec<Interrupt> = vec![
            Interrupt::CancelTask {
                task_id: Uuid::new_v4(),
            },
            Interrupt::EmergencyStop,
            Interrupt::Pause,
            Interrupt::Resume,
            Interrupt::SayRoute,
            Interrupt::Release {
                task_id: Uuid::new_v4(),
                attempt: 2,
                revision: 3,
                released_until: 4,
                released_beyond_mm: 250,
                route_hash: "4277c6d141ae8379".to_owned(),
            },
        ];
        for int in &variants {
            let json = serde_json::to_string(int).unwrap();
            let parsed: Interrupt = serde_json::from_str(&json).unwrap();
            assert_eq!(&parsed, int);
        }
    }

    /// A release to a node leaves the distance off the wire, and one without it
    /// reads as to the node; the route hash is never left off.
    #[test]
    fn a_release_to_a_node_carries_no_distance() {
        let release = Interrupt::Release {
            task_id: Uuid::nil(),
            attempt: 1,
            revision: 1,
            released_until: 2,
            released_beyond_mm: 0,
            route_hash: "h".to_owned(),
        };
        let json = serde_json::to_string(&release).unwrap();
        assert!(!json.contains("released_beyond_mm"), "{json}");
        assert_eq!(serde_json::from_str::<Interrupt>(&json).unwrap(), release);
        let no_hash = json.replace(r#","route_hash":"h""#, "");
        assert!(serde_json::from_str::<Interrupt>(&no_hash).is_err());
    }

    // ── Channels (PROP-003 D3) ──────────────────────────────────────

    fn caps(ids: &[&str]) -> Capabilities {
        let mut c = Capabilities::new();
        for id in ids {
            c.add(*id);
        }
        c
    }

    #[test]
    fn a_robot_is_connected_through_the_richest_channel_it_declares() {
        use capability::{CONDUIT, Channel, VDA5050, declared_channel};
        assert_eq!(
            declared_channel(&caps(&[VDA5050, CONDUIT])),
            Some(Channel::Conduit)
        );
        assert_eq!(declared_channel(&caps(&[VDA5050])), Some(Channel::Vda5050));
        assert_eq!(declared_channel(&caps(&[capability::NAVIGATION])), None);
    }

    #[test]
    fn the_conduit_tier_needs_the_conduit_channel() {
        use capability::{CONDUIT, DAG_EXECUTION, NAVIGATION, VDA5050, within_channel};
        let over_vda = within_channel(caps(&[VDA5050, NAVIGATION, DAG_EXECUTION]));
        assert!(over_vda.has(NAVIGATION));
        assert!(
            !over_vda.has(DAG_EXECUTION),
            "VDA5050 cannot carry a task DAG"
        );
        let undeclared = within_channel(caps(&[NAVIGATION, DAG_EXECUTION]));
        assert!(
            !undeclared.has(DAG_EXECUTION),
            "no channel, no conduit tier"
        );
        let over_conduit = within_channel(caps(&[CONDUIT, DAG_EXECUTION]));
        assert!(over_conduit.has(DAG_EXECUTION));
    }

    #[test]
    fn channels_are_declarable_on_robots_only() {
        use capability::{CONDUIT, Subject, VDA5050, is_declarable};
        for id in [VDA5050, CONDUIT] {
            assert!(is_declarable(id, Subject::Robot));
            assert!(!is_declarable(id, Subject::Equipment));
        }
    }
}

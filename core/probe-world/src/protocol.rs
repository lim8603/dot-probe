//! The body of a direct-communication protocol: the equipment↔robot handshake a
//! port runs.
//!
//! The body is authored and versioned as Solution master data, pinned at
//! promotion, carried to the Fleet in the world pack and handed to the robot
//! with each task. Every hop parses this one shape, so an author's protocol
//! means the same thing wherever it runs. See ADR-063 and ADR-085.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Signal behaviour classes. There is no pulse/edge class: every progress
/// signal of the handshakes modelled here is level-held.
pub const BEHAVIORS: [&str; 5] = ["LEVEL_HOLD", "REQ", "STATE_MIRROR", "FAULT", "DONT_CARE"];

/// One signal line: its bit in the direction's byte and how it behaves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Signal {
    /// Bit position `0..=7` within the direction's byte.
    pub bit: u8,
    pub name: String,
    /// One of [`BEHAVIORS`].
    pub behavior: String,
    /// What the executor must know this signal as, whatever the author named it.
    /// A name cannot carry this: a site renames `MAT` and the handshake would
    /// lose its payload sensor. Absent = an ordinary handshake signal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<SignalRole>,
}

/// A signal the executor treats by meaning rather than by stage. See ADR-085.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SignalRole {
    /// The equipment's payload sensor (`STATE_MIRROR`). A retry is allowed only
    /// while it still reads as it did before the transfer began.
    Material,
    /// The equipment holds the handshake (`FAULT`): a stage's clock stops while
    /// it is on.
    Pause,
    /// The side's own fault (`FAULT`): the equipment's fails the handshake at
    /// once; the robot raises its own while it is in an emergency stop.
    Error,
    /// The charger is delivering power (`STATE_MIRROR`). The robot opens its
    /// charge contactor only once this is off, so the contactor never breaks a
    /// live current, whether the charge ended normally or was stopped.
    Charging,
    /// The door stands open (`STATE_MIRROR`). A run called off before its pass
    /// asks the door closed again only once it has seen it open; otherwise it
    /// drops its lines and leaves the door to itself.
    DoorOpen,
    /// The door stands closed (`STATE_MIRROR`).
    DoorClosed,
}

/// The two directions' signal maps — bit layouts differ per direction.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SignalMap {
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub robot_to_equipment: Vec<Signal>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub equipment_to_robot: Vec<Signal>,
}

/// One handshake stage: what the robot expects from the equipment, what it
/// outputs, and how long it waits before the handshake fails.
///
/// The robot enters a stage by driving `output`, then waits until the
/// equipment's signals match. A match means: every signal in `expect` is on;
/// every `REQ` or `LEVEL_HOLD` signal not in `expect` is off; a `STATE_MIRROR`
/// signal is looked at only when the stage names it, in `expect` (on) or
/// `expect_off` (off); `DONT_CARE` is ignored and `FAULT` is handled apart from
/// matching. Signals that already match the next stage count as this stage's
/// answer, since fast equipment answers before the robot looks again. Where the
/// shared stages end, the equipment's answer is what picks the branch: if the
/// last shared stage matched by itself, the one branch whose `when` signals are
/// all on is taken; if the equipment has already answered past it, the branch
/// must also match its first stage, and that answer counts for the last shared
/// stage. Two candidates pick none and the stage waits for its clock. A stage
/// with an `action` also waits for that action. See ADR-085.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Stage {
    pub name: String,
    /// Equipment→robot signals expected on (names from the signal map).
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub expect: Vec<String>,
    /// Equipment→robot signals expected off that matching would otherwise not
    /// look at: a `STATE_MIRROR` signal such as the equipment's payload sensor.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expect_off: Vec<String>,
    /// Robot→equipment signals driven on (names from the signal map).
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub output: Vec<String>,
    /// Seconds before the stage times out.
    pub timeout_s: u32,
    /// What the robot does in this stage besides signalling. Absent = the stage
    /// only exchanges signals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<StageAction>,
}

/// What the robot does in a stage. A run passes each at most once, in this
/// order, and either moves a payload, charges or passes a door, never two of
/// these. See ADR-085.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum StageAction {
    /// Drive the entry link from the entry node into the contact node, as the
    /// layout draws it; the stage ends when the robot has stopped on the contact
    /// node within its tolerance. See ADR-094.
    Dock,
    /// Start the transfer device. The stage does not wait for it: the device
    /// stops by itself when the robot's load sensor reads its goal.
    Transfer,
    /// No motion: the stage's outputs wait until the transfer device has
    /// stopped with the robot's load sensor at its goal.
    TransferDone,
    /// No motion: once the stage's expected signals are on (the charger's
    /// contacts touch the robot), close the robot's charge contactor; the
    /// stage's outputs wait until it reads closed, so the charger is asked for
    /// power only into a closed circuit.
    ChargeConnect,
    /// No motion: once the charger's output (the signal with the `charging`
    /// role) is off, open the charge contactor; the stage's outputs wait until
    /// it reads open. Stopping a charge early comes through here too: the robot
    /// drops its request for power, opens the contactor once the output is off,
    /// and goes on to the next stage without waiting for the charger's end of
    /// charge this stage would otherwise wait for. A charge stopped after the
    /// contacts touched but before power was asked for ends the same way, with
    /// no output to wait for: the charger, given the robot's completion,
    /// withdraws its contacts and says the robot may leave, and the robot stays
    /// docked until it does. See ADR-085.
    ChargeDisconnect,
    /// Drive the link back out of the contact node to the entry node; the robot
    /// drops its lines there, outside the equipment's light curtain.
    Undock,
    /// Drive the route through a door, from the node before it to the node past
    /// it; the stage ends once the robot stands past it. The stages before run
    /// at the node before the door and those after at the node past it, and the
    /// robot holds its lines up all the way through: dropped inside, they would
    /// let the door close on it.
    Pass,
}

/// One fork of a bidirectional handshake (ADR-063).
///
/// The robot speaks first (the shared `stages` raise `VALID`); which way the
/// exchange then goes is the equipment's answer. `when` names the
/// equipment→robot signals that pick this branch, and `stages` carries the
/// sequence from there — the same eleven-stage shape the one-way protocols
/// use, minus the opening the branches share.
///
/// The way is settled at the entry node, before the robot drives into the
/// dock: the shared stages carry no action, and each branch names the
/// equipment's material signal (found by its role) in `expect` or
/// `expect_off` by the stage that starts its transfer. On there means the
/// equipment hands the payload over, off that it takes one; that is how the
/// robot tells the branch going its task's way from the one going the other.
///
/// The stages are **copied in, not referenced**: a pin is one protocol, so
/// borrowing another protocol's body would spread a pin across three rows and
/// let an edit to one change the other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Branch {
    /// Stable key — `load` · `transfer` on the seeded template.
    pub key: String,
    /// What the operator reads on the stage grid.
    pub name: String,
    /// Equipment→robot signals that send the exchange down this branch.
    /// Must not be empty, no two branches may name the same set, and the
    /// branch's first stage expects every one of them.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub when: Vec<String>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub stages: Vec<Stage>,
}

/// What a transfer makes of a person who turns the robot's key away from automatic
/// while the payload changes hands. See ADR-085.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TakenOver {
    /// It is an operating error: the robot raises its error signal at once and people
    /// clear up.
    #[default]
    Error,
    /// The robot holds its signals as they are while the person moves the payload the
    /// rest of the way, and goes on once it is back on automatic, within the step's
    /// time, with the payload where it was to go. Anything else is an error. Only for
    /// equipment that trades signals: without them nothing tells how long to wait.
    Wait,
}

impl TakenOver {
    #[must_use]
    pub const fn is_error(&self) -> bool {
        matches!(self, Self::Error)
    }
}

/// The protocol body — the part a version snapshots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ProtocolBody {
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub signals: SignalMap,
    /// Stages every run passes through. On a one-way protocol this is the
    /// whole handshake; on a bidirectional one it is the shared opening, which
    /// carries no action.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub stages: Vec<Stage>,
    /// Forks that follow `stages`. Empty on a one-way protocol.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<Branch>,
    /// How long one pause of the equipment may hold a step up, s; past it the
    /// step times out. `None` = the robot's own limit. Set in the copy a port
    /// runs, from the port's own (see [`PinnedProtocol::with_pause_limit`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_limit_s: Option<u32>,
    /// What a person taking the robot over during a transfer makes of it. Left out, it
    /// is an error.
    #[serde(default, skip_serializing_if = "TakenOver::is_error")]
    pub taken_over: TakenOver,
    /// Whether the equipment takes up a transfer that stopped with the payload between it
    /// and the robot: the handshake runs again from its first stage with the robot docked
    /// and the payload part way, and the transfer goes on from there. Left out, it does
    /// not, and people clear such a payload up. See ADR-085.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub finish_midway: bool,
    /// Whether the equipment takes up another transfer with a robot that stayed docked
    /// after the one before: the handshake runs again from its first stage with the robot
    /// where it stands. Left out, it does not, and the robot drives out and in again
    /// between the two.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_on: bool,
}

/// Which ways a run of a protocol can move a payload. See ADR-085.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PayloadWays {
    /// The equipment hands the payload to the robot: a pick.
    pub to_robot: bool,
    /// The robot hands the payload to the equipment: a drop.
    pub to_equipment: bool,
}

impl PayloadWays {
    /// Whether a run can move a payload to the robot (`to_robot`) or to the
    /// equipment. A body that says neither way, a charger's or one with no
    /// signal of the material role, refuses nothing: whether it fits is not
    /// known from it.
    #[must_use]
    pub const fn allows(self, to_robot: bool) -> bool {
        if !self.to_robot && !self.to_equipment {
            return true;
        }
        if to_robot {
            self.to_robot
        } else {
            self.to_equipment
        }
    }
}

impl ProtocolBody {
    /// The ways its runs move a payload: one for a one-way protocol, one per
    /// branch of a bidirectional one. A run's way is read where its stages first
    /// name the equipment's material signal (found by its role) before the
    /// transfer starts: expected on, the equipment holds the payload and hands
    /// it over; expected off, the robot brings it. The executor reads a branch's
    /// way by the same rule.
    #[must_use]
    pub fn payload_ways(&self) -> PayloadWays {
        let Some(material) = self
            .signals
            .equipment_to_robot
            .iter()
            .find(|s| s.role == Some(SignalRole::Material))
            .map(|s| s.name.as_str())
        else {
            return PayloadWays::default();
        };
        let way_of = |stages: &[Stage]| {
            for stage in stages {
                if stage.expect.iter().any(|n| n == material) {
                    return Some(true);
                }
                if stage.expect_off.iter().any(|n| n == material) {
                    return Some(false);
                }
                if stage.action == Some(StageAction::Transfer) {
                    break;
                }
            }
            None
        };
        let runs: Vec<Option<bool>> = if self.branches.is_empty() {
            vec![way_of(&self.stages)]
        } else {
            self.branches.iter().map(|b| way_of(&b.stages)).collect()
        };
        PayloadWays {
            to_robot: runs.contains(&Some(true)),
            to_equipment: runs.contains(&Some(false)),
        }
    }

    /// Whether a run of it takes the robot through a door: a stage drives the
    /// route through it ([`StageAction::Pass`]). A port running such a protocol
    /// stands on one side of a door on the route, not at a dock. See ADR-102.
    #[must_use]
    pub fn passes_door(&self) -> bool {
        self.stages
            .iter()
            .any(|s| s.action == Some(StageAction::Pass))
    }

    /// The longest one pass of the handshake may take before a stage times
    /// out, in seconds: the shared stages and the slowest branch. Past it the
    /// robot has ended the pass on its own, done or failed.
    #[must_use]
    pub fn longest_pass_s(&self) -> u64 {
        let sum = |stages: &[Stage]| stages.iter().map(|s| u64::from(s.timeout_s)).sum::<u64>();
        let slowest_branch = self
            .branches
            .iter()
            .map(|b| sum(&b.stages))
            .max()
            .unwrap_or(0);
        sum(&self.stages) + slowest_branch
    }
}

/// A protocol version as promotion pinned it, carried in the world IR so the
/// Fleet runs exactly the body the solution went live with. See ADR-085.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedProtocol {
    /// `protocols.id` of the Solution master data, as ports reference it.
    pub id: String,
    pub version: u32,
    /// `IR` or `RF`: the PIO module the robot talks through. `NONE`: the
    /// equipment trades no signals, and the body maps none. See ADR-085.
    pub medium: String,
    /// Signals are asserted by a low line.
    #[serde(default)]
    pub active_low: bool,
    pub body: ProtocolBody,
    /// [`digest`] of `body`, so a robot can report which body it ran.
    pub digest: String,
}

impl PinnedProtocol {
    /// A pinned version with its digest computed.
    #[must_use]
    pub fn new(
        id: String,
        version: u32,
        medium: String,
        active_low: bool,
        body: ProtocolBody,
    ) -> Self {
        let digest = digest(&body);
        Self {
            id,
            version,
            medium,
            active_low,
            body,
            digest,
        }
    }

    /// This version as a port runs it, with the port's stage timeouts written
    /// into the body. `digest` stays the pinned body's, so it still names the
    /// version.
    ///
    /// Stages are numbered from 0 through the shared ones; a branch's stages are
    /// numbered on after them, so an index past the shared stages sets that
    /// place in every branch. An index past every stage sets nothing.
    #[must_use]
    pub fn with_stage_timeouts(&self, overrides: &BTreeMap<u32, u32>) -> Self {
        let mut resolved = self.clone();
        if overrides.is_empty() {
            return resolved;
        }
        let set = |stages: &mut [Stage], first: usize| {
            for (i, stage) in stages.iter_mut().enumerate() {
                let index = u32::try_from(first + i).unwrap_or(u32::MAX);
                if let Some(seconds) = overrides.get(&index) {
                    stage.timeout_s = *seconds;
                }
            }
        };
        let shared = resolved.body.stages.len();
        set(&mut resolved.body.stages, 0);
        for branch in &mut resolved.body.branches {
            set(&mut branch.stages, shared);
        }
        resolved
    }

    /// This version as a port runs it, with the port's pause limit written into
    /// the body. The port is the only source: `None` clears any limit the
    /// pinned body names, so the robot runs its own. `digest` stays the pinned
    /// body's. See ADR-085.
    #[must_use]
    pub fn with_pause_limit(&self, seconds: Option<u32>) -> Self {
        let mut resolved = self.clone();
        resolved.body.pause_limit_s = seconds;
        resolved
    }
}

/// SHA-256 of the body in canonical JSON (sorted keys, no whitespace), hex.
/// The same canonical form the world pack hash keys on, so two hops that hold
/// the same body agree on its digest.
#[must_use]
pub fn digest(body: &ProtocolBody) -> String {
    use sha2::{Digest as _, Sha256};
    let canonical = serde_json::to_value(body).map_or_else(|_| String::new(), |v| v.to_string());
    hex::encode(Sha256::digest(canonical.as_bytes()))
}

/// The body of the system protocol `name` as the Solution's migrations leave
/// it, `sql` being their text in order: what tests run to exercise the
/// standard protocols as they ship. `None` when `sql` writes no protocol by
/// that name or its body does not parse.
///
/// Reads the `INSERT INTO public.protocols` rows and the
/// `UPDATE public.protocols SET name = …, body = …` statements that move a
/// protocol to its next version, each body quoted `$j$…$j$`: an update wins
/// over the insert, and a later update over an earlier one. The pinned
/// versions in `protocol_versions` are not read.
#[must_use]
pub fn seeded_body(sql: &str, name: &str) -> Option<ProtocolBody> {
    let quoted = format!("'{}'", name.replace('\'', "''"));
    let inserted = format!("({quoted},");
    let renamed = format!("SET name = {quoted},");
    let mut found = None;
    for statement in sql.split("INSERT INTO public.protocols (").skip(1) {
        if let Some((_, row)) = statement.split_once("VALUES\n  ")
            && row.starts_with(&inserted)
        {
            found = row.split("$j$").nth(1);
        }
    }
    for statement in sql.split("UPDATE public.protocols\n").skip(1) {
        if statement.trim_start().starts_with(&renamed) {
            found = statement.split("$j$").nth(1);
        }
    }
    serde_json::from_str(found?).ok()
}

#[cfg(test)]
mod tests {

    fn seeded(name: &str) -> ProtocolBody {
        const SEED: &str = crate::seeded::SOLUTION_MIGRATIONS;
        let name = match name {
            "transfer" => "Probe standard transfer IR",
            "load" => "Probe standard load IR",
            "both" => "Probe standard bidirectional IR",
            "charger" => "Probe standard charger",
            other => other,
        };
        super::seeded_body(SEED, name).unwrap()
    }

    /// The standard bodies say which way they move a payload: the transfer to
    /// the robot, the load to the equipment, the bidirectional one both; the
    /// charger moves none and so refuses nothing.
    #[test]
    fn the_standard_bodies_say_which_way_they_move_a_payload() {
        let transfer = seeded("transfer").payload_ways();
        assert_eq!(
            transfer,
            PayloadWays {
                to_robot: true,
                to_equipment: false
            }
        );
        assert!(transfer.allows(true));
        assert!(!transfer.allows(false));

        let load = seeded("load").payload_ways();
        assert!(!load.allows(true));
        assert!(load.allows(false));

        let both = seeded("both").payload_ways();
        assert!(both.allows(true) && both.allows(false));

        let charger = seeded("charger").payload_ways();
        assert_eq!(charger, PayloadWays::default());
        assert!(charger.allows(true) && charger.allows(false));
    }

    /// Without the material role the way is not known, and nothing is refused.
    #[test]
    fn a_body_without_the_material_role_refuses_nothing() {
        let mut transfer = seeded("transfer");
        for signal in &mut transfer.signals.equipment_to_robot {
            signal.role = None;
        }
        assert_eq!(transfer.payload_ways(), PayloadWays::default());
        assert!(transfer.payload_ways().allows(false));
    }
    use super::*;
    use crate::WorldModel;

    fn body(timeout_s: u32) -> ProtocolBody {
        ProtocolBody {
            stages: vec![Stage {
                name: "s".into(),
                expect: Vec::new(),
                expect_off: Vec::new(),
                output: Vec::new(),
                timeout_s,
                action: None,
            }],
            ..ProtocolBody::default()
        }
    }

    /// A port's timeouts land on the stage they number, in the shared stages and
    /// at the same place in every branch, and the digest still names the pinned
    /// body.
    #[test]
    fn a_port_writes_its_stage_timeouts_into_the_body() {
        let mut forked = body(10);
        forked.branches = vec![
            Branch {
                key: "load".into(),
                name: "load".into(),
                when: Vec::new(),
                stages: body(60).stages,
            },
            Branch {
                key: "transfer".into(),
                name: "transfer".into(),
                when: Vec::new(),
                stages: body(70).stages,
            },
        ];
        let pinned = PinnedProtocol::new("p".into(), 1, "RF".into(), false, forked);
        let resolved = pinned.with_stage_timeouts(&BTreeMap::from([(0, 15), (1, 240), (9, 1)]));
        assert_eq!(resolved.body.stages[0].timeout_s, 15);
        assert_eq!(resolved.body.branches[0].stages[0].timeout_s, 240);
        assert_eq!(resolved.body.branches[1].stages[0].timeout_s, 240);
        assert_eq!(resolved.digest, pinned.digest);
        assert_eq!(pinned.with_stage_timeouts(&BTreeMap::new()), pinned);
    }

    /// A port's pause limit is written into the copy it runs, the digest still
    /// names the pinned body, and a body without one says nothing of it on the
    /// wire, so its digest is what it was.
    #[test]
    fn a_port_writes_its_pause_limit_into_the_body() {
        let pinned = PinnedProtocol::new("p".into(), 1, "RF".into(), false, body(10));
        let resolved = pinned.with_pause_limit(Some(90));
        assert_eq!(resolved.body.pause_limit_s, Some(90));
        assert_eq!(resolved.digest, pinned.digest);
        assert_eq!(pinned.with_pause_limit(None), pinned);
        let wire = serde_json::to_value(&pinned.body).unwrap();
        assert!(wire.get("pause_limit_s").is_none());
    }

    /// The port is the only source of the limit: a pinned body that names one,
    /// such as an authored body that got past the master-data check, does not
    /// reach a port that left its own empty.
    #[test]
    fn a_port_without_a_limit_runs_the_robots_own_whatever_the_body_says() {
        let mut authored = body(10);
        authored.pause_limit_s = Some(2);
        let pinned = PinnedProtocol::new("p".into(), 1, "RF".into(), false, authored);
        assert_eq!(pinned.with_pause_limit(None).body.pause_limit_s, None);
        assert_eq!(
            pinned.with_pause_limit(Some(90)).body.pause_limit_s,
            Some(90)
        );
    }

    #[test]
    fn the_longest_pass_is_the_shared_stages_and_the_slowest_branch() {
        assert_eq!(body(10).longest_pass_s(), 10);
        let mut forked = body(10);
        forked.stages.extend(body(5).stages);
        forked.branches = vec![
            Branch {
                key: "load".into(),
                name: "load".into(),
                when: Vec::new(),
                stages: [body(60).stages, body(30).stages].concat(),
            },
            Branch {
                key: "transfer".into(),
                name: "transfer".into(),
                when: Vec::new(),
                stages: body(70).stages,
            },
        ];
        assert_eq!(forked.longest_pass_s(), 15 + 90);
        assert_eq!(ProtocolBody::default().longest_pass_s(), 0);
    }

    /// The digest is a function of the body alone, and the canonical form does
    /// not depend on how the body was spelled on the wire.
    #[test]
    fn the_digest_follows_the_body_and_not_its_spelling() {
        assert_eq!(digest(&body(10)), digest(&body(10)));
        assert_ne!(digest(&body(10)), digest(&body(11)));
        let reordered: ProtocolBody = serde_json::from_str(
            r#"{"stages":[{"timeout_s":10,"output":[],"name":"s","expect":[]}],
                "signals":{"equipment_to_robot":[],"robot_to_equipment":[]}}"#,
        )
        .unwrap();
        assert_eq!(digest(&reordered), digest(&body(10)));
        assert_eq!(digest(&body(10)).len(), 64);
    }

    /// A body that makes none of the later choices keeps the digest an earlier build gave
    /// it: a pinned version is found by it.
    #[test]
    fn a_body_of_an_earlier_build_keeps_its_digest() {
        assert_eq!(
            digest(&body(10)),
            "0438d8cbea5c1ad2b05011ff909f8b1b13d59d03481c53ad3e14518d3e2637b1"
        );
    }

    /// A world without protocols writes no `protocols` key, so packs assembled
    /// before protocols travelled keep their hash; one with them finds a pin by id.
    #[test]
    fn a_world_carries_its_pinned_protocols_only_when_it_has_some() {
        let empty = WorldModel::default();
        let json = serde_json::to_value(&empty).unwrap();
        assert!(json.get("protocols").is_none());

        let mut with = WorldModel::default();
        with.protocols.push(PinnedProtocol::new(
            "p-1".into(),
            2,
            "RF".into(),
            false,
            body(10),
        ));
        let text = serde_json::to_string(&with).unwrap();
        let back = WorldModel::from_json(&text).unwrap();
        let pin = back.protocol("p-1").unwrap();
        assert_eq!(pin.version, 2);
        assert_eq!(pin.digest, digest(&body(10)));
        assert!(back.protocol("p-2").is_none());
    }
}

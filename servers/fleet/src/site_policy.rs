//! The site's options a solution sets in `InitFleet.policy_json`.
//!
//! The document is the solution's policy as a whole; this reads the parts the
//! fleet acts on today, the `payload_hold`, `charge`, `work` and `traffic` objects and `order_targets`. Keys it does not know are
//! ignored and a missing key keeps its default, so other consumers can grow the
//! document without the fleet refusing it. A known key with a value outside its
//! vocabulary refuses the hand-over: a typo must not quietly run the site on a
//! default.

use serde::Deserialize;

use crate::payload_hold::EvidenceGrade;

/// Whether the upstream hears that an order is held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExceptionReport {
    /// It keeps seeing `Processing` until the order ends.
    #[default]
    Silent,
    /// It is told `Exception` when the order is held and `Processing` when the
    /// work resumes.
    Notify,
}

/// What a graceful stop does with held missions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldOnStop {
    /// The stop does not wait; the next solution resumes or settles them.
    #[default]
    Inherit,
    /// The stop waits until each is resumed and done, or settled.
    Wait,
}

/// What an order may call a place by: the contract with the upstream.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeDone {
    /// It leaves the charger for the nearest free wait node, so the charger is
    /// free for the next robot.
    #[default]
    WaitNode,
    /// It waits on the charger, for a site with a charger for each robot.
    Stay,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Charge {
    when_done: ChargeDone,
}

/// Where a robot goes once its work is done and it has none left. See ADR-104.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkDone {
    /// It leaves for the nearest free wait node its model may use, so it does
    /// not stand at a dock entry or a lane's end in the way of the next robot.
    #[default]
    WaitNode,
    /// It waits where its work ended.
    Stay,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Work {
    when_done: WorkDone,
}

/// Whether a robot carrying a payload gives way to another it faces when
/// neither can go round. See ADR-103.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadenYield {
    /// It gives way as any robot does, after those that carry nothing.
    #[default]
    GivesWay,
    /// It never gives way: two laden robots facing each other wait under the
    /// stall alarm for a person.
    Holds,
}

/// Where a robot giving way to others it faces steps aside to. See ADR-103.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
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

#[derive(Default, Deserialize)]
#[serde(default)]
struct Traffic {
    reroute_after_s: u64,
    laden: LadenYield,
    give_way_to: GiveWayTo,
}

/// The site's options the fleet acts on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SitePolicy {
    /// The lowest evidence accepted that a held payload is still aboard (ADR-035).
    pub min_grade: EvidenceGrade,
    /// See [`ExceptionReport`].
    pub exception_report: ExceptionReport,
    /// See [`HeldOnStop`].
    pub on_stop: HeldOnStop,
    /// See [`TargetNaming`]. A top-level key of the document, not part of
    /// `payload_hold`.
    #[serde(skip)]
    pub order_targets: TargetNaming,
    /// See [`ChargeDone`]. `when_done` of the document's `charge` object.
    #[serde(skip)]
    pub charge_done: ChargeDone,
    /// See [`WorkDone`]. `when_done` of the document's `work` object.
    #[serde(skip)]
    pub work_done: WorkDone,
    /// How long (ms) a robot waits for one that stands in its way with no way
    /// on and cannot be moved aside before it is sent round that robot: 0 =
    /// at once, the robot standing having nothing to move it. A site whose
    /// robots stand only briefly where their work ends may wait for them
    /// instead. `reroute_after_s` of the document's `traffic` object, in whole
    /// seconds. See ADR-103.
    #[serde(skip)]
    pub reroute_after_ms: u64,
    /// See [`LadenYield`]. `laden` of the document's `traffic` object.
    #[serde(skip)]
    pub laden_yield: LadenYield,
    /// See [`GiveWayTo`]. `give_way_to` of the document's `traffic` object.
    #[serde(skip)]
    pub give_way_to: GiveWayTo,
}

#[derive(Deserialize)]
struct Document {
    #[serde(default)]
    payload_hold: SitePolicy,
    #[serde(default)]
    order_targets: TargetNaming,
    #[serde(default)]
    charge: Charge,
    #[serde(default)]
    work: Work,
    #[serde(default)]
    traffic: Traffic,
}

impl SitePolicy {
    /// Read the policy document. Empty text (a solution with no policy) is the
    /// defaults.
    ///
    /// # Errors
    /// The text is not a JSON object, or a known key holds a value outside its
    /// vocabulary.
    pub fn parse(raw: &str) -> Result<Self, String> {
        if raw.trim().is_empty() {
            return Ok(Self::default());
        }
        serde_json::from_str::<Document>(raw)
            .map(|doc| SitePolicy {
                order_targets: doc.order_targets,
                charge_done: doc.charge.when_done,
                work_done: doc.work.when_done,
                reroute_after_ms: doc.traffic.reroute_after_s.saturating_mul(1_000),
                laden_yield: doc.traffic.laden,
                give_way_to: doc.traffic.give_way_to,
                ..doc.payload_hold
            })
            .map_err(|e| format!("policy_json: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_set_is_the_defaults() {
        let defaults = SitePolicy {
            min_grade: EvidenceGrade::L2,
            exception_report: ExceptionReport::Silent,
            on_stop: HeldOnStop::Inherit,
            order_targets: TargetNaming::Auto,
            charge_done: ChargeDone::WaitNode,
            work_done: WorkDone::WaitNode,
            reroute_after_ms: 0,
            laden_yield: LadenYield::GivesWay,
            give_way_to: GiveWayTo::FreeNode,
        };
        assert_eq!(SitePolicy::parse("").unwrap(), defaults);
        assert_eq!(SitePolicy::parse("{}").unwrap(), defaults);
        assert_eq!(
            SitePolicy::parse(r#"{"payload_hold": {}, "charge": {}, "work": {}, "traffic": {}}"#)
                .unwrap(),
            defaults
        );
    }

    #[test]
    fn reads_every_option_and_ignores_what_it_does_not_know() {
        let policy = SitePolicy::parse(
            r#"{
                "planner": "astar",
                "order_targets": "id",
                "charge": {"when_done": "stay", "low_soc": 0.2},
                "work": {"when_done": "stay"},
                "traffic": {"reroute_after_s": 10, "laden": "holds", "give_way_to": "wait_node"},
                "payload_hold": {
                    "min_grade": "L3",
                    "exception_report": "notify",
                    "on_stop": "wait",
                    "later": true
                }
            }"#,
        )
        .unwrap();
        assert_eq!(
            policy,
            SitePolicy {
                min_grade: EvidenceGrade::L3,
                exception_report: ExceptionReport::Notify,
                on_stop: HeldOnStop::Wait,
                order_targets: TargetNaming::Id,
                charge_done: ChargeDone::Stay,
                work_done: WorkDone::Stay,
                reroute_after_ms: 10_000,
                laden_yield: LadenYield::Holds,
                give_way_to: GiveWayTo::WaitNode,
            }
        );
    }

    #[test]
    fn a_value_outside_the_vocabulary_is_refused() {
        let err = SitePolicy::parse(r#"{"payload_hold": {"min_grade": "L4"}}"#).unwrap_err();
        assert!(err.contains("policy_json"), "{err}");
        assert!(SitePolicy::parse(r#"{"payload_hold": {"on_stop": "linger"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"order_targets": "label"}"#).is_err());
        assert!(SitePolicy::parse(r#"{"charge": {"when_done": "home"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"work": {"when_done": "home"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"traffic": {"reroute_after_s": -1}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"traffic": {"reroute_after_s": 2.5}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"traffic": {"laden": "never"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"traffic": {"give_way_to": "anywhere"}}"#).is_err());
        assert!(SitePolicy::parse("[1, 2]").is_err());
    }
}

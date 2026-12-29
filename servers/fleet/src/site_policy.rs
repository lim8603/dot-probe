//! The site's options a solution sets in `InitFleet.policy_json`.
//!
//! The document, its vocabularies and defaults are defined once, in
//! [`probe_fleet_interface::policy`]. The fleet takes a policy over leniently:
//! keys it does not know are dropped and named, so a Solution a version apart
//! still hands over and the site hears what was not acted on. A known key with
//! a value outside its vocabulary or range refuses the hand-over: a typo must
//! not quietly run the site on a default.

use serde_json::Value;

pub use probe_fleet_interface::policy::{
    Charge, ChargeDone, EvidenceGrade, ExceptionReport, GiveWayTo, HeldOnStop, LadenCancel,
    LadenYield, OnMismatch, PolicyDocument, Quarantine, SpeedCapMode, TargetNaming,
    UnstartedOnStop, WaitingOrders, WorkDone,
};

/// The site's options the fleet core acts on at every tick, read out of the
/// document's sections into one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitePolicy {
    /// The lowest evidence accepted that a held payload is still aboard (ADR-035).
    pub min_grade: EvidenceGrade,
    /// See [`ExceptionReport`].
    pub exception_report: ExceptionReport,
    /// See [`HeldOnStop`].
    pub on_stop: HeldOnStop,
    /// See [`LadenCancel`].
    pub on_cancel: LadenCancel,
    /// See [`OnMismatch`].
    pub on_mismatch: OnMismatch,
    /// The id of the port a payload that is not the order's is put away at, if the site
    /// names one.
    pub put_away_at: Option<String>,
    /// See [`TargetNaming`].
    pub order_targets: TargetNaming,
    /// See [`ChargeDone`]. `when_done` of the document's `charge` object.
    pub charge_done: ChargeDone,
    /// See [`WorkDone`]. `when_done` of the document's `work` object.
    pub work_done: WorkDone,
    /// How many route nodes ahead a robot is let drive at the least. `release_nodes`
    /// of the document's `traffic` object. See ADR-103.
    pub release_nodes: usize,
    /// How long (ms) a robot waits for one that stands in its way with no way
    /// on and cannot be moved aside before it is sent round that robot: 0 =
    /// at once, the robot standing having nothing to move it. A site whose
    /// robots stand only briefly where their work ends may wait for them
    /// instead. `reroute_after_s` of the document's `traffic` object, in whole
    /// seconds. See ADR-103.
    pub reroute_after_ms: u64,
    /// See [`LadenYield`]. `laden` of the document's `traffic` object.
    pub laden_yield: LadenYield,
    /// See [`GiveWayTo`]. `give_way_to` of the document's `traffic` object.
    pub give_way_to: GiveWayTo,
    /// See [`SpeedCapMode`]. `speed_cap` of the document's `traffic` object.
    pub speed_cap: SpeedCapMode,
    /// How long (ms) an order waits for a robot at one level of urgency before
    /// it goes up to the next; `None` = it stays as asked. The document's
    /// `orders` object.
    pub raise_after_ms: Option<u64>,
}

/// What a document that sets nothing says, so each default has one place.
impl Default for SitePolicy {
    fn default() -> Self {
        Self::from(&PolicyDocument::default())
    }
}

impl From<&PolicyDocument> for SitePolicy {
    fn from(doc: &PolicyDocument) -> Self {
        Self {
            min_grade: doc.payload_hold.min_grade,
            exception_report: doc.payload_hold.exception_report,
            on_stop: doc.payload_hold.on_stop,
            on_cancel: doc.payload_hold.on_cancel,
            on_mismatch: doc.payload_hold.on_mismatch,
            put_away_at: doc.payload_hold.put_away_at.clone(),
            order_targets: doc.order_targets,
            charge_done: doc.charge.when_done,
            work_done: doc.work.when_done,
            release_nodes: usize::try_from(doc.traffic.release_nodes).unwrap_or(usize::MAX),
            reroute_after_ms: doc.traffic.reroute_after_s.saturating_mul(1_000),
            laden_yield: doc.traffic.laden,
            give_way_to: doc.traffic.give_way_to,
            speed_cap: doc.traffic.speed_cap,
            raise_after_ms: match doc.orders.waiting {
                WaitingOrders::Keep => None,
                WaitingOrders::Raise => Some(doc.orders.raise_after_s.saturating_mul(1_000)),
            },
        }
    }
}

impl SitePolicy {
    /// Read the policy document leniently. Empty text (a solution with no
    /// policy) is the defaults.
    ///
    /// # Errors
    /// The text is not a JSON object, or a known key holds a value outside its
    /// vocabulary or range.
    pub fn parse(raw: &str) -> Result<Self, String> {
        AppliedPolicy::read(raw).map(|applied| applied.site)
    }
}

/// A policy as a hand-over brought it: the document read, the options the core
/// acts on, and the keys dropped.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedPolicy {
    /// The document, every key filled in.
    pub document: PolicyDocument,
    /// See [`SitePolicy`].
    pub site: SitePolicy,
    /// Keys the document has that the fleet does not know, as dotted paths.
    pub ignored: Vec<String>,
    /// The text as the hand-over carried it. The run record keeps this, not
    /// the filled-in document, so the next boot can tell an option the policy
    /// set from one it left to its default.
    pub source: String,
}

impl AppliedPolicy {
    /// Read the policy text a hand-over carries. Empty text is the defaults.
    ///
    /// # Errors
    /// The text is not a JSON object, or a known key holds a value outside its
    /// vocabulary or range.
    pub fn read(raw: &str) -> Result<Self, String> {
        let (document, ignored) = PolicyDocument::parse_lenient(raw).map_err(|e| e.to_string())?;
        Ok(Self {
            site: SitePolicy::from(&document),
            document,
            ignored,
            source: raw.to_owned(),
        })
    }
}

/// Whether the policy text sets the key at JSON `pointer`, rather than leave it
/// to its default.
#[must_use]
pub fn sets(raw: &str, pointer: &str) -> bool {
    serde_json::from_str::<Value>(raw)
        .ok()
        .is_some_and(|v| v.pointer(pointer).is_some())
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
            on_cancel: LadenCancel::RefuseContinue,
            on_mismatch: OnMismatch::Wait,
            put_away_at: None,
            order_targets: TargetNaming::Auto,
            charge_done: ChargeDone::WaitNode,
            work_done: WorkDone::WaitNode,
            release_nodes: 3,
            reroute_after_ms: 0,
            laden_yield: LadenYield::GivesWay,
            give_way_to: GiveWayTo::FreeNode,
            speed_cap: SpeedCapMode::Off,
            raise_after_ms: None,
        };
        assert_eq!(SitePolicy::default(), defaults);
        assert_eq!(SitePolicy::parse("").unwrap(), defaults);
        assert_eq!(SitePolicy::parse("{}").unwrap(), defaults);
        assert_eq!(
            SitePolicy::parse(r#"{"payload_hold": {}, "charge": {}, "work": {}, "traffic": {}}"#)
                .unwrap(),
            defaults
        );
    }

    /// Every option is read, and keys the fleet does not know are dropped and
    /// named rather than refusing the hand-over.
    #[test]
    fn reads_every_option_and_names_what_it_does_not_know() {
        let applied = AppliedPolicy::read(
            r#"{
                "planner": "astar",
                "order_targets": "id",
                "charge": {"when_done": "stay", "low_soc": 0.2, "lowsoc": 0.1},
                "work": {"when_done": "stay"},
                "traffic": {
                    "release_nodes": 5,
                    "reroute_after_s": 10,
                    "laden": "holds",
                    "give_way_to": "wait_node",
                    "speed_cap": "on"
                },
                "stop": {"unstarted": "hold"},
                "payload_hold": {
                    "min_grade": "L3",
                    "exception_report": "notify",
                    "on_stop": "wait",
                    "on_cancel": "accept_hold",
                    "on_mismatch": "put_away",
                    "put_away_at": "P-9",
                    "later": true
                }
            }"#,
        )
        .unwrap();
        assert_eq!(
            applied.site,
            SitePolicy {
                min_grade: EvidenceGrade::L3,
                exception_report: ExceptionReport::Notify,
                on_stop: HeldOnStop::Wait,
                on_cancel: LadenCancel::AcceptHold,
                on_mismatch: OnMismatch::PutAway,
                put_away_at: Some("P-9".to_owned()),
                order_targets: TargetNaming::Id,
                charge_done: ChargeDone::Stay,
                work_done: WorkDone::Stay,
                release_nodes: 5,
                reroute_after_ms: 10_000,
                laden_yield: LadenYield::Holds,
                give_way_to: GiveWayTo::WaitNode,
                speed_cap: SpeedCapMode::On,
                raise_after_ms: None,
            }
        );
        assert!((applied.document.charge.low_soc - 0.2).abs() < 1e-12);
        assert_eq!(applied.document.stop.unstarted, UnstartedOnStop::Hold);
        assert_eq!(
            applied.ignored,
            ["charge.lowsoc", "payload_hold.later", "planner"]
        );
        assert_eq!(
            AppliedPolicy::read("{}").unwrap().document.stop.unstarted,
            UnstartedOnStop::default()
        );
    }

    #[test]
    fn a_value_outside_the_vocabulary_is_refused() {
        let err = SitePolicy::parse(r#"{"payload_hold": {"min_grade": "L4"}}"#).unwrap_err();
        assert!(err.contains("policy_json"), "{err}");
        assert!(SitePolicy::parse(r#"{"payload_hold": {"on_stop": "linger"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"payload_hold": {"on_cancel": "refuse"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"order_targets": "label"}"#).is_err());
        assert!(SitePolicy::parse(r#"{"charge": {"when_done": "home"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"charge": {"low_soc": 1.2}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"work": {"when_done": "home"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"traffic": {"reroute_after_s": -1}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"traffic": {"reroute_after_s": 2.5}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"traffic": {"laden": "never"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"traffic": {"give_way_to": "anywhere"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"traffic": {"speed_cap": "fast"}}"#).is_err());
        assert!(SitePolicy::parse(r#"{"stop": {"unstarted": "drop"}}"#).is_err());
        assert!(SitePolicy::parse("[1, 2]").is_err());
    }
}

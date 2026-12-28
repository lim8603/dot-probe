//! The live `enabled` layer as the fleet holds it.
//!
//! `enabled` has two layers. The **design value** rides in on the world IR —
//! on zones, equipments, ports, nodes and links — and changes only at a
//! promotion. The **operational override** is set from the fleet map on a live
//! solution and takes effect at once: equipment goes in for repair, the link
//! past it is cut, robots stop going near it, and nobody had to cut a release.
//!
//! **Effective value = the override when one exists, the design value
//! otherwise.** That is the whole rule, and it is why removing an override is
//! how an object goes back to its design value rather than a second verb.
//!
//! Robots are the one kind with no design layer: they reach a solution by
//! assignment, not by layout, so `enabled` for a robot is the override or
//! nothing — and "nothing" means available. A robot row names the robot by its
//! instance id. See ADR-068.

use std::collections::HashMap;

use uuid::Uuid;

/// The six objects an override may name, as the wire spells them. The
/// Solution-side vocabulary and the DB CHECK constraint use the same six strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverrideKind {
    Zone,
    Node,
    Link,
    Port,
    Equipment,
    Robot,
}

impl OverrideKind {
    /// Parse the wire spelling. Unknown kinds are dropped rather than refused:
    /// a fleet that rejected a whole push because one row named a kind it does
    /// not know yet would turn a forward-compatible addition into an outage.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "zone" => Self::Zone,
            "node" => Self::Node,
            "link" => Self::Link,
            "port" => Self::Port,
            "equipment" => Self::Equipment,
            "robot" => Self::Robot,
            _ => return None,
        })
    }

    /// The wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Zone => "zone",
            Self::Node => "node",
            Self::Link => "link",
            Self::Port => "port",
            Self::Equipment => "equipment",
            Self::Robot => "robot",
        }
    }
}

/// What the live site has turned off (or back on), by object.
///
/// A whole-snapshot swap like the roster: the solution server sends the list it
/// has, and that list *is* the state. Merging would make "this override was
/// removed" unsayable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overrides {
    set: HashMap<(OverrideKind, String), bool>,
}

impl Overrides {
    /// Build from the wire's `(kind, object_id, enabled)` triples. Rows naming
    /// an unknown kind are skipped (see [`OverrideKind::parse`]), and so is a
    /// robot row whose `object_id` is not a UUID, with a warning: the gRPC
    /// entrance refuses a set holding one.
    pub fn from_wire<I, S>(rows: I) -> Self
    where
        I: IntoIterator<Item = (S, S, bool)>,
        S: AsRef<str>,
    {
        let set = rows
            .into_iter()
            .filter_map(|(kind, id, enabled)| {
                let kind = OverrideKind::parse(kind.as_ref())?;
                Some(((kind, Self::held_as(kind, id.as_ref())?), enabled))
            })
            .collect();
        Self { set }
    }

    /// The id a row is held under: a robot's in one spelling, any other object's
    /// as sent.
    fn held_as(kind: OverrideKind, id: &str) -> Option<String> {
        if kind != OverrideKind::Robot {
            return Some(id.to_owned());
        }
        let robot = Uuid::parse_str(id).ok();
        if robot.is_none() {
            tracing::warn!(
                object_id = %id,
                "a robot override does not name a robot id: the row is dropped"
            );
        }
        robot.map(|robot| robot.to_string())
    }

    /// The effective value: the override if there is one, else the design value.
    #[must_use]
    pub fn effective(&self, kind: OverrideKind, id: &str, design: bool) -> bool {
        self.set
            .get(&(kind, id.to_owned()))
            .copied()
            .unwrap_or(design)
    }

    /// Whether a robot may be given work. Robots have no design layer, so an
    /// absent override means available.
    #[must_use]
    pub fn robot_available(&self, robot: Uuid) -> bool {
        self.effective(OverrideKind::Robot, &robot.to_string(), true)
    }

    /// How many overrides are in force. The console's "currently off" count
    /// covers only the off ones; this counts all of them (an override may switch
    /// something back *on*).
    #[must_use]
    pub fn len(&self) -> usize {
        self.set.len()
    }

    /// Whether the site is running entirely on its design values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    /// What changes if `next` replaces the set in force.
    ///
    /// The fleet reports these three back on a sync so the log says what
    /// actually happened rather than only that a snapshot arrived. It also
    /// makes a content hash unnecessary for this scope: the set is small enough
    /// that comparing it *is* the cheap check.
    #[must_use]
    pub fn diff(&self, next: &Self) -> OverrideDiff {
        let mut diff = OverrideDiff::default();
        for (key, enabled) in &next.set {
            match self.set.get(key) {
                None => diff.added += 1,
                Some(before) if before != enabled => diff.updated += 1,
                Some(_) => {}
            }
        }
        diff.removed = self
            .set
            .keys()
            .filter(|k| !next.set.contains_key(*k))
            .count();
        diff
    }
}

/// How one override snapshot differs from the one it replaces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OverrideDiff {
    /// Objects that had no override and now have one.
    pub added: usize,
    /// Objects whose override flipped.
    pub updated: usize,
    /// Objects whose override is gone — they are back on their design value.
    pub removed: usize,
}

impl OverrideDiff {
    /// Whether the snapshot changed nothing.
    #[must_use]
    pub const fn is_noop(self) -> bool {
        self.added == 0 && self.updated == 0 && self.removed == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_override_wins_and_its_absence_falls_back() {
        let ov = Overrides::from_wire([("link", "L1", false), ("node", "N9", true)]);
        // Switched off: the override wins even when the design value is on.
        assert!(!ov.effective(OverrideKind::Link, "L1", true));
        // Switched back on: an override is not only for turning things off.
        assert!(ov.effective(OverrideKind::Node, "N9", false));
        // No override: the design value stands.
        assert!(ov.effective(OverrideKind::Link, "L2", true));
        assert!(!ov.effective(OverrideKind::Link, "L3", false));
    }

    #[test]
    fn kinds_do_not_collide_on_a_shared_id() {
        // A zone and a node may share an id string, so the key includes the kind.
        let ov = Overrides::from_wire([("zone", "A", false)]);
        assert!(!ov.effective(OverrideKind::Zone, "A", true));
        assert!(
            ov.effective(OverrideKind::Node, "A", true),
            "a node is not a zone"
        );
    }

    #[test]
    fn an_unknown_kind_is_dropped_not_fatal() {
        let ov = Overrides::from_wire([("aisle", "X", false), ("port", "P1", false)]);
        assert_eq!(ov.len(), 1, "the known row survives");
        assert!(!ov.effective(OverrideKind::Port, "P1", true));
    }

    #[test]
    fn a_diff_says_what_a_snapshot_changed() {
        let before = Overrides::from_wire([("link", "L1", false), ("node", "N1", false)]);
        // L1 is unchanged, N1 is switched back on, and P1 is newly off.
        let after = Overrides::from_wire([
            ("link", "L1", false),
            ("node", "N1", true),
            ("port", "P1", false),
        ]);
        let diff = before.diff(&after);
        assert_eq!(diff.added, 1);
        assert_eq!(diff.updated, 1);
        assert_eq!(diff.removed, 0);

        // Clearing returns objects to their design value; that is what `removed` counts.
        let cleared = before.diff(&Overrides::default());
        assert_eq!(cleared.removed, 2);
        assert!(cleared.added == 0 && cleared.updated == 0);

        assert!(
            before.diff(&before.clone()).is_noop(),
            "the same set is free"
        );
    }

    #[test]
    fn a_robot_row_that_names_no_id_is_dropped() {
        let ov = Overrides::from_wire([("robot", "AMR-1", false), ("port", "P1", false)]);
        assert_eq!(ov.len(), 1, "the other row survives");
    }

    #[test]
    fn a_robot_id_counts_in_whatever_letters_it_is_spelled() {
        let robot = Uuid::new_v4();
        let spelled = robot.to_string().to_uppercase();
        let ov = Overrides::from_wire([("robot", spelled.as_str(), false)]);
        assert!(!ov.robot_available(robot));
    }

    #[test]
    fn a_robot_with_no_override_is_available() {
        let down = Uuid::new_v4();
        let spelled = down.to_string();
        let ov = Overrides::from_wire([("robot", spelled.as_str(), false)]);
        assert!(!ov.robot_available(down));
        assert!(
            ov.robot_available(Uuid::new_v4()),
            "no design layer means available"
        );
    }
}

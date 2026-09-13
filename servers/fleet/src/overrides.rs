//! The live `enabled` layer as the fleet holds it (ADR-068, TASK-179 S1).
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
//! Robots are the one kind with no design layer (결정 3): they reach a solution
//! by assignment, not by layout, so `enabled` for a robot is the override or
//! nothing — and "nothing" means available.

use std::collections::HashMap;

/// The six objects an override may name (ADR-068 결정 3), as the wire spells
/// them. Solution-side vocabulary and DB CHECK use the same six strings.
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
    /// an unknown kind are skipped (see [`OverrideKind::parse`]).
    pub fn from_wire<I, S>(rows: I) -> Self
    where
        I: IntoIterator<Item = (S, S, bool)>,
        S: AsRef<str>,
    {
        let set = rows
            .into_iter()
            .filter_map(|(kind, id, enabled)| {
                OverrideKind::parse(kind.as_ref()).map(|k| ((k, id.as_ref().to_owned()), enabled))
            })
            .collect();
        Self { set }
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
    /// absent override means available (결정 3).
    #[must_use]
    pub fn robot_available(&self, robot_id: &str) -> bool {
        self.effective(OverrideKind::Robot, robot_id, true)
    }

    /// How many overrides are in force — the console's "지금 꺼진 것 n" counts
    /// the off ones, this counts all of them (an override may switch something
    /// back *on*).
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
        // 꺼진 것 — 설계값이 켜짐이어도 오버라이드가 이긴다.
        assert!(!ov.effective(OverrideKind::Link, "L1", true));
        // **되살린 것** — 오버라이드는 끄기 전용이 아니다(결정 1).
        assert!(ov.effective(OverrideKind::Node, "N9", false));
        // 없으면 설계값 그대로.
        assert!(ov.effective(OverrideKind::Link, "L2", true));
        assert!(!ov.effective(OverrideKind::Link, "L3", false));
    }

    #[test]
    fn kinds_do_not_collide_on_a_shared_id() {
        // 존과 노드가 같은 id 문자열을 쓸 수 있다 — 키는 종류를 포함한다.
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
        // L1 은 그대로, N1 은 되살아났고, P1 이 새로 꺼졌다.
        let after = Overrides::from_wire([
            ("link", "L1", false),
            ("node", "N1", true),
            ("port", "P1", false),
        ]);
        let diff = before.diff(&after);
        assert_eq!(diff.added, 1);
        assert_eq!(diff.updated, 1);
        assert_eq!(diff.removed, 0);

        // 지우면 설계값으로 돌아간다 — 그것이 이 축의 removed 다.
        let cleared = before.diff(&Overrides::default());
        assert_eq!(cleared.removed, 2);
        assert!(cleared.added == 0 && cleared.updated == 0);

        assert!(
            before.diff(&before.clone()).is_noop(),
            "the same set is free"
        );
    }

    #[test]
    fn a_robot_with_no_override_is_available() {
        let ov = Overrides::from_wire([("robot", "R-down", false)]);
        assert!(!ov.robot_available("R-down"));
        assert!(
            ov.robot_available("R-fine"),
            "no design layer means available"
        );
    }
}

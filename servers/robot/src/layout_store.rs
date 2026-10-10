//! The layouts a robot holds: bundles received and checked against their hash,
//! and the one switched on, whose node coordinates every path is read from.
//!
//! The fleet names a `current` layout to run on and may name a `next` to fetch
//! ahead. The robot checks every bundle it receives and keeps it as received; it
//! switches the fleet's `current` on only while it holds no task, since a task it
//! still holds was planned on the node coordinates of the layout already on. A
//! dispatch names the layout its path was planned on, and the robot refuses one
//! planned on any other. See ADR-087.

use probe_robot::types::Waypoint;
use probe_world::{BUNDLE_KIND_LAYOUT, BundleRef, LayoutBundle};
use sha2::{Digest, Sha256};

/// Why received bytes were not kept.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReceiveError {
    #[error("bundle kind `{0}` is not a layout")]
    NotLayout(String),
    #[error("bytes hash to {got}, the notice named {expected}")]
    HashMismatch { expected: String, got: String },
    #[error("the bytes are not a layout this robot can read: {0}")]
    Unreadable(String),
    #[error("the bundle is for map `{got}`, the notice named `{expected}`")]
    MapMismatch { expected: String, got: String },
}

/// Why a dispatch's path cannot be driven on the layout switched on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathRefusal {
    /// The path was planned on a layout other than the one switched on, or the
    /// robot has none on: it does not set off before it has the fleet's layout.
    #[error("the path was planned on another layout")]
    LayoutMismatch,
    /// A path came without the layout it was planned on.
    #[error("the path names no layout")]
    NoLayout,
    /// A node of the path is not in the layout switched on.
    #[error("node `{0}` is not in the layout")]
    UnknownNode(String),
}

/// The layouts this robot holds. See the module documentation.
#[derive(Debug, Default)]
pub struct LayoutStore {
    /// Every bundle received and checked that is still on, wanted or ahead.
    held: Vec<(BundleRef, LayoutBundle)>,
    active: Option<BundleRef>,
    /// The fleet's `current`.
    wanted: Option<BundleRef>,
    /// The fleet's `next`.
    ahead: Option<BundleRef>,
}

impl LayoutStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the fleet's notice and returns the bundles to fetch, `current`
    /// first. Bundles neither on nor named any more are let go.
    pub fn notice(
        &mut self,
        current: Option<BundleRef>,
        next: Option<BundleRef>,
    ) -> Vec<BundleRef> {
        self.wanted = current;
        self.ahead = next;
        let keep = [&self.active, &self.wanted, &self.ahead];
        self.held
            .retain(|(id, _)| keep.iter().any(|k| k.as_ref() == Some(id)));
        [&self.wanted, &self.ahead]
            .into_iter()
            .flatten()
            .filter(|id| !self.holds(id))
            .cloned()
            .collect()
    }

    /// Checks `bytes`, fetched for `expected`, and keeps them as received.
    ///
    /// # Errors
    /// A bundle that is not a layout, whose bytes do not hash to `expected`, that
    /// this build cannot read, or that is drawn for another map. Nothing is kept
    /// then; the robot fetches again.
    pub fn receive(&mut self, expected: &BundleRef, bytes: &[u8]) -> Result<(), ReceiveError> {
        if expected.kind != BUNDLE_KIND_LAYOUT {
            return Err(ReceiveError::NotLayout(expected.kind.clone()));
        }
        let got = hex::encode(Sha256::digest(bytes));
        if got != expected.hash {
            return Err(ReceiveError::HashMismatch {
                expected: expected.hash.clone(),
                got,
            });
        }
        let bundle =
            LayoutBundle::from_bytes(bytes).map_err(|e| ReceiveError::Unreadable(e.to_string()))?;
        if bundle.map != expected.map {
            return Err(ReceiveError::MapMismatch {
                expected: expected.map.clone(),
                got: bundle.map,
            });
        }
        if !self.holds(expected) {
            self.held.push((expected.clone(), bundle));
        }
        Ok(())
    }

    /// Switches the fleet's `current` on when it is received and the robot holds
    /// no task. Returns whether the layout switched on changed.
    pub fn settle(&mut self, holding_task: bool) -> bool {
        let Some(wanted) = &self.wanted else {
            return false;
        };
        if holding_task || self.active.as_ref() == Some(wanted) || !self.holds(wanted) {
            return false;
        }
        self.active = Some(wanted.clone());
        true
    }

    /// The layout switched on.
    #[must_use]
    pub fn active(&self) -> Option<&BundleRef> {
        self.active.as_ref()
    }

    /// Every layout received and checked, to report to the fleet.
    pub fn received(&self) -> impl Iterator<Item = &BundleRef> {
        self.held.iter().map(|(id, _)| id)
    }

    /// The layout received and checked that waits to be switched on: the
    /// fleet's `current` while a task keeps it off, else its `next`.
    #[must_use]
    pub fn ready(&self) -> Option<&BundleRef> {
        [&self.wanted, &self.ahead]
            .into_iter()
            .flatten()
            .find(|id| self.active.as_ref() != Some(*id) && self.holds(id))
    }

    /// The path through `nodes`, planned on `layout`, read on the layout switched
    /// on. A task without a path checks only the layout.
    ///
    /// # Errors
    /// [`PathRefusal`] for a path planned on another layout, or on none while
    /// it has nodes, or naming a node the layout does not have.
    pub fn path(
        &self,
        layout: Option<&BundleRef>,
        nodes: &[String],
    ) -> Result<Vec<Waypoint>, PathRefusal> {
        let Some(layout) = layout else {
            return if nodes.is_empty() {
                Ok(Vec::new())
            } else {
                Err(PathRefusal::NoLayout)
            };
        };
        if self.active.as_ref() != Some(layout) {
            return Err(PathRefusal::LayoutMismatch);
        }
        let Some((_, bundle)) = self.held.iter().find(|(id, _)| id == layout) else {
            return Err(PathRefusal::LayoutMismatch);
        };
        nodes
            .iter()
            .map(|id| {
                bundle
                    .nodes
                    .iter()
                    .find(|n| n.id == *id)
                    .map(|n| Waypoint::new(n.x, n.y))
                    .ok_or_else(|| PathRefusal::UnknownNode(id.clone()))
            })
            .collect()
    }

    /// Where node `id` stands on `layout`, when `layout` is the one switched on
    /// and has the node.
    #[must_use]
    pub fn node(&self, layout: Option<&BundleRef>, id: &str) -> Option<(f64, f64)> {
        let layout = layout.filter(|l| self.active.as_ref() == Some(*l))?;
        let (_, bundle) = self.held.iter().find(|(held, _)| held == layout)?;
        bundle.nodes.iter().find(|n| n.id == id).map(|n| (n.x, n.y))
    }

    /// Whether the fleet names `id`, as current or next, and it is not received.
    #[must_use]
    pub fn wants(&self, id: &BundleRef) -> bool {
        [&self.wanted, &self.ahead]
            .into_iter()
            .any(|w| w.as_ref() == Some(id))
            && !self.holds(id)
    }

    fn holds(&self, id: &BundleRef) -> bool {
        self.held.iter().any(|(held, _)| held == id)
    }
}

#[cfg(test)]
mod tests;

//! `TransformTree` — frame graph for coordinate transformations.
//!
//! Manages parent→child relationships between coordinate frames and
//! provides chain lookup to transform points or poses between any two
//! connected frames.
//!
//! # Standard frames for AGV
//!
//! ```text
//! map            ← absolute world coordinates
//!  └── odom      ← odometry accumulation (drifts over time)
//!       └── base_link  ← robot center
//!            ├── scanner_front
//!            ├── scanner_rear
//!            └── imu
//! ```
//!
//! - `map → odom`: updated by localization (drift correction)
//! - `odom → base_link`: updated by odometry (FK integration)
//! - `base_link → sensor_*`: static mounting offsets (calibration)

use std::collections::HashMap;
use probe_math::transform::Transform3D;

// ── Well-known frame names ───────────────────────────────────────────

/// Standard frame name constants for AGV.
pub mod frame {
    pub const MAP: &str = "map";
    pub const ODOM: &str = "odom";
    pub const BASE_LINK: &str = "base_link";
}

// ── Stamped transform ────────────────────────────────────────────────

/// A transform with a timestamp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StampedTransform {
    pub transform: Transform3D,
    /// Monotonic timestamp in milliseconds when this transform was computed.
    pub timestamp_ms: u64,
}

impl StampedTransform {
    #[must_use]
    pub fn new(transform: Transform3D, timestamp_ms: u64) -> Self {
        Self { transform, timestamp_ms }
    }

    #[must_use]
    pub fn identity() -> Self {
        Self { transform: Transform3D::IDENTITY, timestamp_ms: 0 }
    }
}

// ── Edge key ─────────────────────────────────────────────────────────

/// A directed edge: parent→child.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct EdgeKey {
    parent: String,
    child: String,
}

// ── TransformTree ────────────────────────────────────────────────────

/// A directed tree of coordinate frames with transform lookup.
///
/// Each edge stores the transform from parent to child frame.
/// Chain lookup composes transforms along the path between any two frames.
///
/// # Thread safety
///
/// Not thread-safe by itself. Use `Arc<Mutex<TransformTree>>` or a
/// watch channel for cross-thread access (same pattern as port outputs).
#[derive(Debug)]
pub struct TransformTree {
    /// parent→child transform for each edge.
    edges: HashMap<EdgeKey, StampedTransform>,
    /// child → parent mapping for tree traversal.
    parents: HashMap<String, String>,
}

impl TransformTree {
    /// Create an empty transform tree.
    #[must_use]
    pub fn new() -> Self {
        Self {
            edges: HashMap::new(),
            parents: HashMap::new(),
        }
    }

    /// Create a tree pre-populated with the standard AGV frame chain:
    /// `map → odom → base_link` (all identity transforms).
    #[must_use]
    pub fn with_default_agv_frames() -> Self {
        let mut tree = Self::new();
        tree.set(frame::MAP, frame::ODOM, StampedTransform::identity());
        tree.set(frame::ODOM, frame::BASE_LINK, StampedTransform::identity());
        tree
    }

    /// Set (or update) the transform from `parent` to `child`.
    ///
    /// If the edge already exists, the transform is updated.
    /// If the child already has a different parent, it is **re-parented**.
    pub fn set(&mut self, parent: &str, child: &str, stamped: StampedTransform) {
        let key = EdgeKey {
            parent: parent.to_string(),
            child: child.to_string(),
        };
        self.edges.insert(key, stamped);
        self.parents.insert(child.to_string(), parent.to_string());
    }

    /// Get the direct transform from `parent` to `child`.
    ///
    /// Returns `None` if no direct edge exists.
    #[must_use]
    pub fn get(&self, parent: &str, child: &str) -> Option<&StampedTransform> {
        let key = EdgeKey {
            parent: parent.to_string(),
            child: child.to_string(),
        };
        self.edges.get(&key)
    }

    /// Look up the composed transform from `source` to `target`.
    ///
    /// Finds the path through the tree by walking both frames up to
    /// their common ancestor, then composes the transforms.
    ///
    /// Returns `None` if the frames are not connected.
    #[must_use]
    pub fn lookup(&self, source: &str, target: &str) -> Option<StampedTransform> {
        if source == target {
            return Some(StampedTransform::identity());
        }

        // Collect ancestors of source (including itself)
        let source_chain = self.ancestors(source);
        let target_chain = self.ancestors(target);

        // Find common ancestor
        let common = source_chain.iter()
            .find(|s| target_chain.contains(s))?;

        // Compose source → common (inverse direction: child→parent)
        let mut transform = Transform3D::IDENTITY;
        let mut min_ts = u64::MAX;
        for w in source_chain.windows(2) {
            let (child, parent) = (&w[0], &w[1]);
            let edge = self.get(parent, child)?;
            transform = edge.transform.inverse().compose(&transform);
            min_ts = min_ts.min(edge.timestamp_ms);
            if parent == common {
                break;
            }
        }

        // Compose common → target (forward direction: parent→child)
        let target_to_common: Vec<&String> = target_chain.iter()
            .take_while(|s| *s != common)
            .collect();

        // We need to compose in reverse: common→...→target
        // target_to_common is [target, ..., child_of_common]
        // We walk it in reverse to go common→...→target
        for w in target_chain.windows(2) {
            let (child, parent) = (&w[0], &w[1]);
            if !target_to_common.contains(&&child.to_string()) && child != target {
                continue;
            }
            let edge = self.get(parent, child)?;
            transform = transform.compose(&edge.transform);
            min_ts = min_ts.min(edge.timestamp_ms);
            if parent == common {
                // We've reached common from target side — but we need to
                // walk from common to target, so let's use a cleaner approach.
            }
        }

        // Cleaner re-implementation: walk from common down to target
        let mut common_to_target = Vec::new();
        {
            let idx = target_chain.iter().position(|s| s == common)?;
            // target_chain is [target, parent(target), ..., common, ..., root]
            // Elements from 0..idx are the path from target up to common
            // Reversed: common → ... → target
            for i in (0..idx).rev() {
                common_to_target.push(&target_chain[i]);
            }
        }

        // Reset and recompute properly
        let mut result = Transform3D::IDENTITY;
        let mut result_ts = u64::MAX;

        // source → common: walk up, compose inverses
        {
            let idx = source_chain.iter().position(|s| s == common)?;
            for i in 0..idx {
                let child = &source_chain[i];
                let parent = &source_chain[i + 1];
                let edge = self.get(parent, child)?;
                result = edge.transform.inverse().compose(&result);
                result_ts = result_ts.min(edge.timestamp_ms);
            }
        }

        // common → target: walk down, compose forwards
        let mut current = common.clone();
        for next in &common_to_target {
            let edge = self.get(&current, next)?;
            result = result.compose(&edge.transform);
            result_ts = result_ts.min(edge.timestamp_ms);
            current = (*next).clone();
        }

        Some(StampedTransform::new(result, if result_ts == u64::MAX { 0 } else { result_ts }))
    }

    /// List all registered frame names.
    #[must_use]
    pub fn frames(&self) -> Vec<String> {
        let mut names: Vec<String> = self.parents.keys().cloned().collect();
        // Add root frames (frames that are parents but not children)
        for key in self.edges.keys() {
            if !names.contains(&key.parent) {
                names.push(key.parent.clone());
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Get the parent of a frame. Returns `None` for root frames.
    #[must_use]
    pub fn parent_of(&self, frame_name: &str) -> Option<&str> {
        self.parents.get(frame_name).map(|s| s.as_str())
    }

    /// Get the chain of ancestors from `frame` to root (inclusive).
    fn ancestors(&self, frame_name: &str) -> Vec<String> {
        let mut chain = vec![frame_name.to_string()];
        let mut current = frame_name.to_string();
        // Limit to prevent infinite loops in case of cycles
        for _ in 0..100 {
            match self.parents.get(&current) {
                Some(parent) => {
                    chain.push(parent.clone());
                    current = parent.clone();
                }
                None => break,
            }
        }
        chain
    }
}

impl Default for TransformTree {
    fn default() -> Self { Self::new() }
}

// ── Tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use probe_math::transform::{Quaternion, Transform3D};
    use std::f64::consts::FRAC_PI_2;

    const TOL: f64 = 1e-10;

    fn tf_2d(x: f64, y: f64, yaw: f64) -> StampedTransform {
        StampedTransform::new(Transform3D::from_2d(x, y, yaw), 100)
    }

    #[test]
    fn empty_tree() {
        let tree = TransformTree::new();
        assert!(tree.frames().is_empty());
    }

    #[test]
    fn default_agv_frames() {
        let tree = TransformTree::with_default_agv_frames();
        let frames = tree.frames();
        assert!(frames.contains(&"map".to_string()));
        assert!(frames.contains(&"odom".to_string()));
        assert!(frames.contains(&"base_link".to_string()));
    }

    #[test]
    fn set_and_get_direct() {
        let mut tree = TransformTree::new();
        tree.set("map", "odom", tf_2d(1.0, 2.0, 0.0));
        let tf = tree.get("map", "odom").unwrap();
        assert!((tf.transform.x() - 1.0).abs() < TOL);
        assert!((tf.transform.y() - 2.0).abs() < TOL);
    }

    #[test]
    fn get_missing_returns_none() {
        let tree = TransformTree::new();
        assert!(tree.get("map", "odom").is_none());
    }

    #[test]
    fn lookup_same_frame() {
        let tree = TransformTree::with_default_agv_frames();
        let tf = tree.lookup("map", "map").unwrap();
        assert!((tf.transform.x()).abs() < TOL);
        assert!((tf.transform.y()).abs() < TOL);
    }

    #[test]
    fn lookup_direct_parent_child() {
        let mut tree = TransformTree::new();
        tree.set("map", "odom", tf_2d(5.0, 3.0, 0.0));
        let tf = tree.lookup("map", "odom").unwrap();
        assert!((tf.transform.x() - 5.0).abs() < TOL);
        assert!((tf.transform.y() - 3.0).abs() < TOL);
    }

    #[test]
    fn lookup_child_to_parent() {
        let mut tree = TransformTree::new();
        tree.set("map", "odom", tf_2d(5.0, 3.0, 0.0));
        let tf = tree.lookup("odom", "map").unwrap();
        // Inverse: (-5, -3)
        assert!((tf.transform.x() - (-5.0)).abs() < TOL);
        assert!((tf.transform.y() - (-3.0)).abs() < TOL);
    }

    #[test]
    fn lookup_chain_three_frames() {
        let mut tree = TransformTree::new();
        tree.set("map", "odom", tf_2d(10.0, 0.0, 0.0));
        tree.set("odom", "base_link", tf_2d(1.0, 0.0, FRAC_PI_2));

        let tf = tree.lookup("map", "base_link").unwrap();
        let (x, y, yaw) = tf.transform.to_2d();
        assert!((x - 11.0).abs() < TOL, "x={x}");
        assert!(y.abs() < TOL, "y={y}");
        assert!((yaw - FRAC_PI_2).abs() < TOL, "yaw={yaw}");
    }

    #[test]
    fn lookup_reverse_chain() {
        let mut tree = TransformTree::new();
        tree.set("map", "odom", tf_2d(10.0, 0.0, 0.0));
        tree.set("odom", "base_link", tf_2d(1.0, 0.0, 0.0));

        let tf = tree.lookup("base_link", "map").unwrap();
        let (x, y, _) = tf.transform.to_2d();
        assert!((x - (-11.0)).abs() < TOL, "x={x}");
    }

    #[test]
    fn lookup_with_rotation() {
        let mut tree = TransformTree::new();
        // Robot at (2, 3) heading 90°
        tree.set("map", "base_link", tf_2d(2.0, 3.0, FRAC_PI_2));
        // Scanner at (0.5, 0, 0) in robot frame
        tree.set("base_link", "scanner", tf_2d(0.5, 0.0, 0.0));

        let tf = tree.lookup("map", "scanner").unwrap();
        let (sx, sy, _) = tf.transform.to_2d();
        // Scanner world pos: (2, 3) + rot90(0.5, 0) = (2, 3.5)
        assert!((sx - 2.0).abs() < TOL, "sx={sx}");
        assert!((sy - 3.5).abs() < TOL, "sy={sy}");
    }

    #[test]
    fn lookup_sibling_frames() {
        let mut tree = TransformTree::new();
        tree.set("base_link", "scanner_front", tf_2d(0.5, 0.0, 0.0));
        tree.set("base_link", "scanner_rear", tf_2d(-0.5, 0.0, std::f64::consts::PI));

        // scanner_front → base_link → scanner_rear
        let tf = tree.lookup("scanner_front", "scanner_rear").unwrap();
        let (x, y, _) = tf.transform.to_2d();
        // front at 0.5, rear at -0.5 → relative = -1.0
        assert!((x - (-1.0)).abs() < TOL, "x={x}");
    }

    #[test]
    fn lookup_disconnected_returns_none() {
        let mut tree = TransformTree::new();
        tree.set("map", "odom", tf_2d(1.0, 0.0, 0.0));
        tree.set("other_root", "other_child", tf_2d(2.0, 0.0, 0.0));

        assert!(tree.lookup("map", "other_child").is_none());
    }

    #[test]
    fn update_transform() {
        let mut tree = TransformTree::new();
        tree.set("map", "odom", tf_2d(1.0, 0.0, 0.0));
        tree.set("map", "odom", tf_2d(5.0, 0.0, 0.0));

        let tf = tree.get("map", "odom").unwrap();
        assert!((tf.transform.x() - 5.0).abs() < TOL);
    }

    #[test]
    fn parent_of() {
        let tree = TransformTree::with_default_agv_frames();
        assert_eq!(tree.parent_of("odom"), Some("map"));
        assert_eq!(tree.parent_of("base_link"), Some("odom"));
        assert_eq!(tree.parent_of("map"), None);
    }

    #[test]
    fn timestamp_propagation() {
        let mut tree = TransformTree::new();
        tree.set("map", "odom", StampedTransform::new(Transform3D::IDENTITY, 100));
        tree.set("odom", "base_link", StampedTransform::new(Transform3D::IDENTITY, 200));

        let tf = tree.lookup("map", "base_link").unwrap();
        // Should report the oldest timestamp in the chain
        assert_eq!(tf.timestamp_ms, 100);
    }

    #[test]
    fn transform_3d_in_tree() {
        let mut tree = TransformTree::new();
        // 3D transform: sensor tilted 30° down (pitch)
        let sensor_tf = Transform3D::new(
            0.3, 0.0, 0.5,
            Quaternion::from_euler(0.0, -0.5, 0.0),
        );
        tree.set("base_link", "lidar_3d", StampedTransform::new(sensor_tf, 100));

        let tf = tree.get("base_link", "lidar_3d").unwrap();
        assert!((tf.transform.z() - 0.5).abs() < TOL);
    }
}

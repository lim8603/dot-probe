//! `LocalizationFusion` — multi-source localization framework.
//!
//! Combines multiple `LocalizationPort` implementations into a single fused
//! output. Itself implements `LocalizationPort` so the runtime sees it as
//! just another localization algorithm.
//!
//! # Strategy: source selection
//!
//! Sources are ordered by priority. Each cycle, all sources receive the same
//! input, and the output is taken whole from one source chosen by
//! [`FusionPolicy`]; estimates are not blended.
//!
//! # Not implemented
//!
//! - Weighted fusion (EKF / complementary filter)
//! - Dynamic TF between SLAM and reflector frames
//! - Drift correction with absolute anchors

use probe_localization::{
    LocalizationError, LocalizationEstimate, LocalizationInput, LocalizationPort, PoseQuality,
};
use probe_robot::Pose;

// ── Configuration ────────────────────────────────────────────────────

/// Fusion source selection policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FusionPolicy {
    /// Always pick the source with the best `PoseQuality`, breaking ties by
    /// priority order. Switches immediately when a better source appears.
    BestQuality,
    /// Stick with the current source while it reports `Tracking` or `Degraded`
    /// fresh this cycle. Switch (by best quality) only when it errors, reports
    /// `Lost` or times out.
    Sticky,
    /// Force a specific source by index, regardless of quality.
    /// Useful for operator override, testing, or diagnostics.
    Selected(usize),
}

/// Configuration for `LocalizationFusion`.
#[derive(Debug, Clone)]
pub struct FusionConfig {
    /// Source selection policy.
    pub policy: FusionPolicy,
    /// Number of consecutive Lost cycles before a source is skipped entirely.
    /// `0` means never hard-skip (always keep the source as a fallback candidate).
    ///
    /// Independent of this timeout, a source in an active error/lost streak is
    /// demoted to the lowest rank so it can never outrank a source that is
    /// healthy this cycle. That makes `0` safe: the port contract freezes a
    /// failed source's last-good pose (and thus its stale `PoseQuality`), but a
    /// frozen-`Tracking` dead source cannot permanently beat a live backup.
    pub lost_timeout_cycles: u32,
}

impl Default for FusionConfig {
    fn default() -> Self {
        Self {
            policy: FusionPolicy::BestQuality,
            lost_timeout_cycles: 20, // ~1 second at 50ms cycle
        }
    }
}

// ── Source wrapper ───────────────────────────────────────────────────

/// Internal state tracked per source.
struct SourceEntry {
    port: Box<dyn LocalizationPort>,
    consecutive_lost: u32,
    /// Why this cycle's update failed, `None` when it completed.
    failed: Option<LocalizationError>,
}

// ── Diagnostics ──────────────────────────────────────────────────────

/// Per-source diagnostic snapshot, read by tests only.
#[cfg(test)]
#[derive(Debug, Clone)]
pub struct SourceDiagnostic {
    /// Source name (from `LocalizationPort::name()`).
    pub name: String,
    /// Latest quality reported by this source.
    pub quality: PoseQuality,
    /// Whether this source is currently the active (selected) one.
    pub active: bool,
    /// Consecutive lost cycle count.
    pub consecutive_lost: u32,
}

// ── LocalizationFusion ──────────────────────────────────────────────

/// Multi-source localization that selects the best available source.
///
/// Sources are provided in priority order (index 0 = highest priority).
/// Each cycle, all sources are updated, then the best output is selected
/// based on `FusionConfig::policy`.
pub struct LocalizationFusion {
    config: FusionConfig,
    sources: Vec<SourceEntry>,
    /// Index of the currently active source.
    active_idx: usize,
    estimate: LocalizationEstimate,
}

impl LocalizationFusion {
    /// Creates a fusion over the given sources (priority order: first = highest).
    ///
    /// # Panics
    ///
    /// Panics if `sources` is empty.
    #[must_use]
    pub fn new(config: FusionConfig, sources: Vec<Box<dyn LocalizationPort>>) -> Self {
        assert!(
            !sources.is_empty(),
            "LocalizationFusion requires at least one source"
        );
        let entries: Vec<SourceEntry> = sources
            .into_iter()
            .map(|port| SourceEntry {
                port,
                consecutive_lost: 0,
                failed: None,
            })
            .collect();
        Self {
            config,
            sources: entries,
            active_idx: 0,
            estimate: LocalizationEstimate {
                pose: Pose::ORIGIN,
                quality: PoseQuality::Lost,
                accuracy: None,
                timestamp_ms: 0,
            },
        }
    }

    /// Number of sources (tests only).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn source_count(&self) -> usize {
        self.sources.len()
    }

    /// Index of the currently active source (tests only).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn active_index(&self) -> usize {
        self.active_idx
    }

    /// Name of the currently active source (tests only).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn active_name(&self) -> &str {
        self.sources[self.active_idx].port.name()
    }

    /// Diagnostic snapshot of all sources (tests only).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn diagnostics(&self) -> Vec<SourceDiagnostic> {
        self.sources
            .iter()
            .enumerate()
            .map(|(i, s)| SourceDiagnostic {
                name: s.port.name().to_string(),
                quality: s.port.output().quality,
                active: i == self.active_idx,
                consecutive_lost: s.consecutive_lost,
            })
            .collect()
    }

    /// Selects the source index according to the policy.
    fn select_source(&self) -> usize {
        match self.config.policy {
            FusionPolicy::BestQuality => self.select_best_quality(),
            FusionPolicy::Sticky => self.select_sticky(),
            FusionPolicy::Selected(idx) => idx.min(self.sources.len() - 1),
        }
    }

    /// Changes the fusion policy (tests only).
    #[cfg(test)]
    pub(crate) fn set_policy(&mut self, policy: FusionPolicy) {
        self.config.policy = policy;
    }

    fn select_best_quality(&self) -> usize {
        let mut best_idx = 0;
        let mut best_quality = if self.is_timed_out(&self.sources[0]) {
            0 // timed-out source treated as lowest rank
        } else {
            effective_rank(&self.sources[0])
        };

        for (i, entry) in self.sources.iter().enumerate().skip(1) {
            if self.is_timed_out(entry) {
                continue;
            }
            let q = effective_rank(entry);
            if q > best_quality {
                best_quality = q;
                best_idx = i;
            }
            // Equal quality: keep lower index (higher priority)
        }

        best_idx
    }

    fn select_sticky(&self) -> usize {
        let current = &self.sources[self.active_idx];
        let q = current.port.output().quality;
        // Hold the current source only while it is genuinely healthy this cycle.
        // `consecutive_lost == 0` means it neither errored nor reported Lost this
        // cycle, so its quality label is fresh (not a frozen-stale value from the
        // port's on-error freeze); otherwise release and re-select.
        if current.consecutive_lost == 0
            && matches!(q, PoseQuality::Tracking | PoseQuality::Degraded)
            && !self.is_timed_out(current)
        {
            return self.active_idx;
        }
        // Current source unhealthy — fall back to best quality
        self.select_best_quality()
    }

    fn is_timed_out(&self, entry: &SourceEntry) -> bool {
        self.config.lost_timeout_cycles > 0
            && entry.consecutive_lost >= self.config.lost_timeout_cycles
    }
}

impl LocalizationPort for LocalizationFusion {
    fn name(&self) -> &'static str {
        "LocalizationFusion"
    }

    fn interval_ms(&self) -> u64 {
        // Use the fastest source's interval
        self.sources
            .iter()
            .map(|s| s.port.interval_ms())
            .min()
            .unwrap_or(50)
    }

    fn update(&mut self, input: &LocalizationInput) -> Result<(), LocalizationError> {
        // 1. Update all sources. A source that errors this cycle counts as a
        // lost cycle for selection purposes, so a live source takes over from it.
        for entry in &mut self.sources {
            entry.failed = entry.port.update(input).err();

            // Track consecutive lost cycles
            if entry.failed.is_some() || entry.port.output().quality == PoseQuality::Lost {
                entry.consecutive_lost = entry.consecutive_lost.saturating_add(1);
            } else {
                entry.consecutive_lost = 0;
            }
        }

        // 2. Select best source
        self.active_idx = self.select_source();

        // 3. Output from selected source. When even the selected one failed there
        // is no new estimate: the cycle fails with its error, and past the timeout
        // the estimate it froze at is no longer called good.
        let selected = &self.sources[self.active_idx];
        self.estimate = selected.port.output();
        let Some(failed) = selected.failed.clone() else {
            return Ok(());
        };
        if self.is_timed_out(selected) {
            self.estimate.quality = PoseQuality::Lost;
        }
        Err(failed)
    }

    fn output(&self) -> LocalizationEstimate {
        self.estimate
    }

    fn reset(&mut self, pose: Pose) {
        for entry in &mut self.sources {
            entry.port.reset(pose);
            entry.consecutive_lost = 0;
            entry.failed = None;
        }
        self.active_idx = 0;
        self.estimate = LocalizationEstimate {
            pose,
            quality: PoseQuality::Lost,
            accuracy: None,
            timestamp_ms: 0,
        };
    }
}

/// Effective ranking quality for source selection.
///
/// A source in an active error/lost streak (`consecutive_lost > 0`) is floored
/// to the lowest rank so it can never outrank a source that is healthy *this*
/// cycle, even though the port contract freezes its last-good pose, and thus
/// its stale `PoseQuality`, on error. The source stays a selectable fallback
/// (only `is_timed_out` removes it), so when every source is down the
/// highest-priority frozen pose is still surfaced rather than nothing.
fn effective_rank(entry: &SourceEntry) -> u8 {
    if entry.consecutive_lost > 0 {
        0
    } else {
        quality_rank(entry.port.output().quality)
    }
}

/// Rank `PoseQuality` for comparison (higher = better).
fn quality_rank(q: PoseQuality) -> u8 {
    match q {
        PoseQuality::Tracking => 2,
        PoseQuality::Degraded => 1,
        // Lost, and any future level of the `#[non_exhaustive]` enum, ranks
        // lowest (trust it least).
        _ => 0,
    }
}

// ── Tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use probe_localization::StubLocalization;

    /// Test source that returns a fixed quality.
    struct FixedQualitySource {
        label: String,
        quality: PoseQuality,
        pose: Pose,
    }

    impl FixedQualitySource {
        fn new(label: &str, quality: PoseQuality, x: f64, y: f64) -> Self {
            Self {
                label: label.to_string(),
                quality,
                pose: Pose::new(x, y, 0.0),
            }
        }
    }

    impl LocalizationPort for FixedQualitySource {
        fn name(&self) -> &str {
            &self.label
        }
        fn interval_ms(&self) -> u64 {
            50
        }
        fn update(&mut self, _input: &LocalizationInput) -> Result<(), LocalizationError> {
            Ok(())
        }
        fn output(&self) -> LocalizationEstimate {
            LocalizationEstimate {
                pose: self.pose,
                quality: self.quality,
                accuracy: None,
                timestamp_ms: 0,
            }
        }
        fn reset(&mut self, pose: Pose) {
            self.pose = pose;
        }
    }

    /// Source that errors every `update` but freezes a high-quality output —
    /// reproduces the port-contract freeze where a failed source keeps
    /// reporting a stale `Tracking`/`Degraded` label.
    struct FrozenErroringSource {
        label: String,
        frozen_quality: PoseQuality,
        pose: Pose,
    }

    impl FrozenErroringSource {
        fn new(label: &str, frozen_quality: PoseQuality, x: f64, y: f64) -> Self {
            Self {
                label: label.to_string(),
                frozen_quality,
                pose: Pose::new(x, y, 0.0),
            }
        }
    }

    impl LocalizationPort for FrozenErroringSource {
        fn name(&self) -> &str {
            &self.label
        }
        fn interval_ms(&self) -> u64 {
            50
        }
        fn update(&mut self, _input: &LocalizationInput) -> Result<(), LocalizationError> {
            Err(LocalizationError::MissingInput {
                what: "test-induced failure",
            })
        }
        fn output(&self) -> LocalizationEstimate {
            // On error the port leaves the previous (frozen) estimate untouched.
            LocalizationEstimate {
                pose: self.pose,
                quality: self.frozen_quality,
                accuracy: None,
                timestamp_ms: 0,
            }
        }
        fn reset(&mut self, pose: Pose) {
            self.pose = pose;
        }
    }

    fn make_input() -> LocalizationInput {
        LocalizationInput {
            odometry_pose: Pose::ORIGIN,
            scan: None,
            scan_health: None,
            imu: None,
            imu_health: None,
            timestamp_ms: 100,
        }
    }

    #[test]
    fn selects_highest_quality() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FixedQualitySource::new(
                "degraded",
                PoseQuality::Degraded,
                1.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new(
                "tracking",
                PoseQuality::Tracking,
                2.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new("lost", PoseQuality::Lost, 3.0, 0.0)),
        ];
        let mut fusion = LocalizationFusion::new(FusionConfig::default(), sources);
        fusion.update(&make_input()).expect("fusion update");

        assert_eq!(fusion.active_name(), "tracking");
        assert_eq!(fusion.output().quality, PoseQuality::Tracking);
        assert!((fusion.output().pose.x - 2.0).abs() < 1e-10);
    }

    #[test]
    fn priority_breaks_ties() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FixedQualitySource::new(
                "first",
                PoseQuality::Tracking,
                1.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new(
                "second",
                PoseQuality::Tracking,
                2.0,
                0.0,
            )),
        ];
        let mut fusion = LocalizationFusion::new(FusionConfig::default(), sources);
        fusion.update(&make_input()).expect("fusion update");

        // Same quality → first (higher priority) wins
        assert_eq!(fusion.active_name(), "first");
    }

    #[test]
    fn fallback_when_primary_lost() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FixedQualitySource::new(
                "primary",
                PoseQuality::Lost,
                1.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new(
                "backup",
                PoseQuality::Degraded,
                2.0,
                0.0,
            )),
        ];
        let mut fusion = LocalizationFusion::new(FusionConfig::default(), sources);
        fusion.update(&make_input()).expect("fusion update");

        assert_eq!(fusion.active_name(), "backup");
        assert_eq!(fusion.output().quality, PoseQuality::Degraded);
    }

    #[test]
    fn sticky_policy_keeps_current() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FixedQualitySource::new(
                "A",
                PoseQuality::Tracking,
                1.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new(
                "B",
                PoseQuality::Tracking,
                2.0,
                0.0,
            )),
        ];
        let config = FusionConfig {
            policy: FusionPolicy::Sticky,
            ..Default::default()
        };
        let mut fusion = LocalizationFusion::new(config, sources);
        fusion.update(&make_input()).expect("fusion update");

        assert_eq!(fusion.active_name(), "A");
        // Even though B is also Tracking, sticky keeps A
        fusion.update(&make_input()).expect("fusion update");
        assert_eq!(fusion.active_name(), "A");
    }

    #[test]
    fn sticky_switches_on_degradation() {
        struct DegradingSource {
            cycle: u32,
        }
        impl LocalizationPort for DegradingSource {
            fn name(&self) -> &'static str {
                "degrading"
            }
            fn interval_ms(&self) -> u64 {
                50
            }
            fn update(&mut self, _input: &LocalizationInput) -> Result<(), LocalizationError> {
                self.cycle += 1;
                Ok(())
            }
            fn output(&self) -> LocalizationEstimate {
                let q = if self.cycle < 3 {
                    PoseQuality::Tracking
                } else {
                    PoseQuality::Lost
                };
                LocalizationEstimate {
                    pose: Pose::new(1.0, 0.0, 0.0),
                    quality: q,
                    accuracy: None,
                    timestamp_ms: 0,
                }
            }
            fn reset(&mut self, _pose: Pose) {
                self.cycle = 0;
            }
        }

        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(DegradingSource { cycle: 0 }),
            Box::new(FixedQualitySource::new(
                "backup",
                PoseQuality::Tracking,
                2.0,
                0.0,
            )),
        ];
        let config = FusionConfig {
            policy: FusionPolicy::Sticky,
            ..Default::default()
        };
        let mut fusion = LocalizationFusion::new(config, sources);

        // First 2 cycles: degrading source is Tracking → stays active
        fusion.update(&make_input()).expect("fusion update");
        assert_eq!(fusion.active_name(), "degrading");
        fusion.update(&make_input()).expect("fusion update");
        assert_eq!(fusion.active_name(), "degrading");

        // Cycle 3+: degrading → Lost, should switch to backup
        fusion.update(&make_input()).expect("fusion update");
        assert_eq!(fusion.active_name(), "backup");
    }

    #[test]
    fn lost_timeout_skips_source() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FixedQualitySource::new(
                "always_lost",
                PoseQuality::Lost,
                1.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new(
                "backup",
                PoseQuality::Degraded,
                2.0,
                0.0,
            )),
        ];
        let config = FusionConfig {
            lost_timeout_cycles: 3,
            ..Default::default()
        };
        let mut fusion = LocalizationFusion::new(config, sources);

        // After 3 cycles, always_lost should be timed out → backup selected
        for _ in 0..3 {
            fusion.update(&make_input()).expect("fusion update");
        }
        assert_eq!(fusion.active_name(), "backup");
    }

    #[test]
    fn errored_source_does_not_outrank_live_backup() {
        // The primary errors every cycle but freezes a stale `Tracking`
        // label; the backup is genuinely `Degraded`. Even with
        // `lost_timeout_cycles = 0` (hard-skip disabled — the permanence case),
        // the frozen-Tracking primary must NOT win.
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FrozenErroringSource::new(
                "frozen_primary",
                PoseQuality::Tracking,
                1.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new(
                "live_backup",
                PoseQuality::Degraded,
                2.0,
                0.0,
            )),
        ];
        let config = FusionConfig {
            lost_timeout_cycles: 0,
            ..Default::default()
        };
        let mut fusion = LocalizationFusion::new(config, sources);

        // The frozen source never recovers and timeout never fires; the live
        // backup must be selected on every cycle.
        for _ in 0..50 {
            fusion.update(&make_input()).expect("fusion update");
            assert_eq!(fusion.active_name(), "live_backup");
        }
        assert_eq!(fusion.output().quality, PoseQuality::Degraded);
        assert!((fusion.output().pose.x - 2.0).abs() < 1e-10);
    }

    #[test]
    fn all_sources_down_keeps_highest_priority_fallback() {
        // When every source is in an error streak (all demoted to
        // rank 0), the highest-priority source is kept as the last-resort
        // fallback rather than dropping the estimate entirely.
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FrozenErroringSource::new(
                "primary",
                PoseQuality::Tracking,
                1.0,
                0.0,
            )),
            Box::new(FrozenErroringSource::new(
                "secondary",
                PoseQuality::Tracking,
                2.0,
                0.0,
            )),
        ];
        let config = FusionConfig {
            lost_timeout_cycles: 0,
            ..Default::default()
        };
        let mut fusion = LocalizationFusion::new(config, sources);
        for _ in 0..10 {
            assert!(fusion.update(&make_input()).is_err());
        }
        assert_eq!(fusion.active_name(), "primary");
    }

    #[test]
    fn no_source_computing_is_no_new_estimate_and_lost_past_the_timeout() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FrozenErroringSource::new(
                "primary",
                PoseQuality::Tracking,
                1.0,
                0.0,
            )),
            Box::new(FrozenErroringSource::new(
                "secondary",
                PoseQuality::Tracking,
                2.0,
                0.0,
            )),
        ];
        let config = FusionConfig {
            lost_timeout_cycles: 3,
            ..Default::default()
        };
        let mut fusion = LocalizationFusion::new(config, sources);
        for _ in 0..2 {
            assert!(fusion.update(&make_input()).is_err(), "nothing computed");
            assert_eq!(fusion.output().quality, PoseQuality::Tracking);
        }
        assert!(fusion.update(&make_input()).is_err());
        assert_eq!(fusion.output().quality, PoseQuality::Lost);
        assert!(
            (fusion.output().pose.x - 1.0).abs() < 1e-9,
            "the pose is kept"
        );
    }

    #[test]
    fn sticky_releases_errored_frozen_source() {
        // Sticky must not hold a source whose quality label is frozen by an
        // error streak — it should release to a genuinely-live backup.
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FrozenErroringSource::new(
                "frozen_primary",
                PoseQuality::Tracking,
                1.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new(
                "live_backup",
                PoseQuality::Tracking,
                2.0,
                0.0,
            )),
        ];
        let config = FusionConfig {
            policy: FusionPolicy::Sticky,
            lost_timeout_cycles: 0,
        };
        let mut fusion = LocalizationFusion::new(config, sources);
        for _ in 0..5 {
            fusion.update(&make_input()).expect("fusion update");
        }
        assert_eq!(fusion.active_name(), "live_backup");
    }

    #[test]
    fn reset_resets_all_sources() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FixedQualitySource::new("A", PoseQuality::Lost, 0.0, 0.0)),
            Box::new(FixedQualitySource::new(
                "B",
                PoseQuality::Tracking,
                5.0,
                5.0,
            )),
        ];
        let mut fusion = LocalizationFusion::new(FusionConfig::default(), sources);
        fusion.update(&make_input()).expect("fusion update");
        assert_eq!(fusion.active_index(), 1); // B is Tracking

        fusion.reset(Pose::new(10.0, 10.0, 0.0));
        assert_eq!(fusion.active_index(), 0); // Reset to first
        assert_eq!(fusion.output().pose, Pose::new(10.0, 10.0, 0.0));
    }

    #[test]
    fn diagnostics_reports_all_sources() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FixedQualitySource::new(
                "reflector",
                PoseQuality::Tracking,
                0.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new("slam", PoseQuality::Lost, 0.0, 0.0)),
        ];
        let mut fusion = LocalizationFusion::new(FusionConfig::default(), sources);
        fusion.update(&make_input()).expect("fusion update");

        let diag = fusion.diagnostics();
        assert_eq!(diag.len(), 2);
        assert_eq!(diag[0].name, "reflector");
        assert!(diag[0].active);
        assert_eq!(diag[1].name, "slam");
        assert!(!diag[1].active);
    }

    #[test]
    fn single_source_works() {
        let sources: Vec<Box<dyn LocalizationPort>> =
            vec![Box::new(StubLocalization::new(Pose::ORIGIN))];
        let mut fusion = LocalizationFusion::new(FusionConfig::default(), sources);
        fusion.update(&make_input()).expect("fusion update");
        assert_eq!(fusion.active_name(), "StubLocalization");
        assert_eq!(fusion.source_count(), 1);
    }

    #[test]
    fn interval_uses_fastest_source() {
        struct FastSource;
        impl LocalizationPort for FastSource {
            fn name(&self) -> &'static str {
                "fast"
            }
            fn interval_ms(&self) -> u64 {
                20
            }
            fn update(&mut self, _: &LocalizationInput) -> Result<(), LocalizationError> {
                Ok(())
            }
            fn output(&self) -> LocalizationEstimate {
                LocalizationEstimate {
                    pose: Pose::ORIGIN,
                    quality: PoseQuality::Lost,
                    accuracy: None,
                    timestamp_ms: 0,
                }
            }
            fn reset(&mut self, _: Pose) {}
        }

        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(StubLocalization::new(Pose::ORIGIN)), // 50ms
            Box::new(FastSource),                          // 20ms
        ];
        let fusion = LocalizationFusion::new(FusionConfig::default(), sources);
        assert_eq!(fusion.interval_ms(), 20);
    }

    #[test]
    fn selected_forces_specific_source() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FixedQualitySource::new(
                "best",
                PoseQuality::Tracking,
                1.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new(
                "forced",
                PoseQuality::Lost,
                2.0,
                0.0,
            )),
        ];
        let config = FusionConfig {
            policy: FusionPolicy::Selected(1),
            ..Default::default()
        };
        let mut fusion = LocalizationFusion::new(config, sources);
        fusion.update(&make_input()).expect("fusion update");

        // Forces index 1 even though index 0 has better quality
        assert_eq!(fusion.active_name(), "forced");
        assert_eq!(fusion.output().quality, PoseQuality::Lost);
        assert!((fusion.output().pose.x - 2.0).abs() < 1e-10);
    }

    #[test]
    fn selected_clamps_out_of_bounds() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![Box::new(FixedQualitySource::new(
            "only",
            PoseQuality::Tracking,
            1.0,
            0.0,
        ))];
        let config = FusionConfig {
            policy: FusionPolicy::Selected(99),
            ..Default::default()
        };
        let mut fusion = LocalizationFusion::new(config, sources);
        fusion.update(&make_input()).expect("fusion update");

        // Clamped to last valid index (0)
        assert_eq!(fusion.active_name(), "only");
    }

    #[test]
    fn set_policy_runtime_switch() {
        let sources: Vec<Box<dyn LocalizationPort>> = vec![
            Box::new(FixedQualitySource::new(
                "A",
                PoseQuality::Tracking,
                1.0,
                0.0,
            )),
            Box::new(FixedQualitySource::new("B", PoseQuality::Lost, 2.0, 0.0)),
        ];
        let mut fusion = LocalizationFusion::new(FusionConfig::default(), sources);
        fusion.update(&make_input()).expect("fusion update");
        assert_eq!(fusion.active_name(), "A"); // BestQuality picks A

        // Operator override: force B
        fusion.set_policy(FusionPolicy::Selected(1));
        fusion.update(&make_input()).expect("fusion update");
        assert_eq!(fusion.active_name(), "B");

        // Operator releases: back to auto
        fusion.set_policy(FusionPolicy::BestQuality);
        fusion.update(&make_input()).expect("fusion update");
        assert_eq!(fusion.active_name(), "A");
    }

    #[test]
    fn trait_object_safe() {
        let sources: Vec<Box<dyn LocalizationPort>> =
            vec![Box::new(StubLocalization::new(Pose::ORIGIN))];
        let fusion: Box<dyn LocalizationPort> =
            Box::new(LocalizationFusion::new(FusionConfig::default(), sources));
        assert_eq!(fusion.name(), "LocalizationFusion");
    }
}

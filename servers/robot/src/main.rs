//! Robot Control Server — thin vertical slice (ADR-016 Part C).
//!
//! Proves the target 4-layer wiring compiles and runs in the new layout:
//!
//! ```text
//! core/probe-robot (domain types: Pose)
//!   -> ports/probe-localization (LocalizationPort contract)
//!     -> plugins/strategies/localizations/...-reflector (impl)
//!       -> servers/robot (this binary: hexagon entry)
//! ```
//!
//! Validates ADR-016 rules R1 (servers/ = hexagon), R2 (ports/ separated from
//! core/), R3 (plugins grouped by kind: strategies/), R4 (no unnecessary crate
//! split). On a successful build + tick, ADR-016 graduates Proposed -> Accepted.

use probe_localization::{LocalizationInput, LocalizationPort};
use probe_localization_reflector::{
    Landmark, ReflectorConfig, ReflectorLocalization, ReflectorMap, ReflectorType,
};
use probe_robot::Pose;

fn main() {
    // ── plugins/strategies layer: pick a concrete localization strategy ──
    let config = ReflectorConfig::default();
    let map = ReflectorMap::new(vec![
        Landmark {
            id: 1,
            x: 0.0,
            y: 0.0,
            reflector_type: ReflectorType::Cylindrical,
        },
        Landmark {
            id: 2,
            x: 5.0,
            y: 0.0,
            reflector_type: ReflectorType::Cylindrical,
        },
        Landmark {
            id: 3,
            x: 0.0,
            y: 5.0,
            reflector_type: ReflectorType::Cylindrical,
        },
    ]);

    // ── ports layer: consume the strategy through the Port contract only ──
    let mut localization: Box<dyn LocalizationPort> =
        Box::new(ReflectorLocalization::new(config, map));

    // ── servers/robot hexagon: run one localization tick ──
    // No scanner is wired in this slice; the reflector strategy yields a
    // graceful `Lost` estimate on `scan: None` (no panic) — sufficient to
    // prove the cross-layer dynamic dispatch links and runs.
    let input = LocalizationInput {
        odometry_pose: Pose::new(1.0, 2.0, 0.5),
        scan: None,
        scan_health: None,
        imu: None,
        imu_health: None,
        timestamp_ms: 0,
    };
    localization.update(&input);
    let est = localization.output();

    println!(
        "[robot-hexagon slice] strategy={} interval_ms={}",
        localization.name(),
        localization.interval_ms()
    );
    println!(
        "[robot-hexagon slice] tick#1 -> pose=({:.3}, {:.3}, {:.3}) quality={:?} ts={}",
        est.pose.x, est.pose.y, est.pose.theta, est.quality, est.timestamp_ms
    );
    println!(
        "[robot-hexagon slice] OK — core -> ports -> plugins/strategies -> servers wiring proven (ADR-016 R1-R4)"
    );
}

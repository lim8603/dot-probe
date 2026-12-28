//! Stateful watcher that detects a charging session that is not making
//! progress.
//!
//! Two independent failure modes are covered:
//!
//! 1. **`SoC` stagnation** — `ChargeState::Charging` persists for longer
//!    than `stagnation_window_ms` without the `SoC` rising by at least
//!    `soc_delta_threshold`. Catches slow-degradation failures such as
//!    contact-resistance buildup, stuck `SoC` estimators, or end-of-life
//!    packs that no longer accept charge.
//! 2. **No current flow** — `ChargeState::Charging` persists for longer
//!    than `no_current_window_ms` while `pack_current_a` stays within
//!    `no_current_threshold_a` of zero. Catches fast failures such as
//!    a welded-open charge contactor, a charger cable disconnect, or an
//!    external supply shutoff.
//!
//! 3. **`SoC` ahead of the charge** — within `ahead_window_ms` the `SoC` rose
//!    more than `ahead_margin` past what the current that flowed explains,
//!    `|pack_current_a|` integrated over the pack's `capacity_ah`; without a
//!    capacity, it rose `soc_delta_threshold` while no current flowed at all.
//!    Catches an estimator that jumps or runs ahead of the pack. The charge is
//!    not the fault, so it goes on; the `SoC` it is judged by is not trusted.
//!
//! To avoid false positives in the CV trickle phase, stagnation
//! detection is suppressed above `suppress_above_soc` — the top-of-
//! charge plateau is expected to be slow.
//!
//! Faults are not latched: [`ChargeProgressMonitor::update`] reports one on every tick
//! while its window stays expired. Leaving `Charging` (`Idle` / `Fault` / `Discharging`)
//! resets tracking; a `SoC` rise or current flow restarts the matching window, and a
//! `SoC` above the suppression band silences stagnation detection.

use probe_device::bms::ChargeState;

use crate::snapshot::BatteryStatus;
use crate::types::AlarmGrade;

/// Configuration for the charge-progress monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChargeProgressConfig {
    /// `SoC` must rise by at least this much for the stagnation timer to
    /// reset. `0.01` = 1 % `SoC`.
    pub soc_delta_threshold: f32,
    /// Window after which sustained `SoC` stagnation is treated as a
    /// fault. `300_000` ms = 5 minutes.
    pub stagnation_window_ms: u64,
    /// `SoC` above which stagnation detection is suppressed (CV trickle
    /// phase). `0.95` = 95 %.
    pub suppress_above_soc: f32,
    /// Window after which sustained near-zero pack current is treated
    /// as a fault while `Charging`. `30_000` ms = 30 s.
    pub no_current_window_ms: u64,
    /// Threshold below which `|pack_current_a|` is treated as "no
    /// flow". `0.5` A.
    pub no_current_threshold_a: f32,
    /// The pack's capacity, Ah, which turns the current that flowed into the
    /// `SoC` it explains. `None` when the model does not say: only a rise with
    /// no current at all is judged ahead.
    pub capacity_ah: Option<f32>,
    /// Window the `SoC` rise is set against the charge that flowed in.
    /// `60_000` ms = 1 minute.
    pub ahead_window_ms: u64,
    /// How far the `SoC` may rise past what the charge explains within the
    /// window. `0.02` = 2 % `SoC`.
    pub ahead_margin: f32,
}

/// A gap between battery samples longer than this, ms, restarts the ahead
/// window: no current was read across it, so no rise across it can be judged.
const MAX_SAMPLE_GAP_MS: u64 = 5_000;

impl Default for ChargeProgressConfig {
    fn default() -> Self {
        Self {
            soc_delta_threshold: 0.01,
            stagnation_window_ms: 300_000,
            suppress_above_soc: 0.95,
            no_current_window_ms: 30_000,
            no_current_threshold_a: 0.5,
            capacity_ah: None,
            ahead_window_ms: 60_000,
            ahead_margin: 0.02,
        }
    }
}

/// Active fault classification. Produced by
/// [`ChargeProgressMonitor::update`] whenever a window expires.
///
/// Not `Eq` nor `Hash`: [`Self::SocAhead`] carries the `SoC` it read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChargeProgressFault {
    /// `SoC` failed to rise by `soc_delta_threshold` within
    /// `stagnation_window_ms` — suspect degraded charger / stuck
    /// estimator / end-of-life pack.
    SocStagnant { elapsed_ms: u64 },
    /// Pack current stayed below `no_current_threshold_a` for
    /// `no_current_window_ms` while Charging — suspect welded-open
    /// contactor / charger off / cable disconnect.
    NoCurrentFlow { elapsed_ms: u64 },
    /// The `SoC` rose `gained` within `ahead_window_ms` where the charge that
    /// flowed explains `explained` (`0.0` without a capacity) — suspect an
    /// estimator that jumped or runs ahead of the pack.
    SocAhead { gained: f32, explained: f32 },
}

impl ChargeProgressFault {
    /// Alarm grade a progress fault should raise. Both variants map to
    /// [`AlarmGrade::Warning`]: the pack is still safe to operate, but
    /// the fleet must take action (release this charger, schedule a
    /// service check) before the pack gets stranded at low `SoC`.
    ///
    /// The grade is intentionally the same for both variants — they
    /// are different diagnoses of the same "charge session is not
    /// working" symptom, and consumers rarely need to discriminate via
    /// the grade itself (they inspect the enum variant directly).
    #[must_use]
    pub fn grade(self) -> AlarmGrade {
        self.code().spec().grade
    }

    /// The catalog alarm this fault raises.
    #[must_use]
    pub const fn code(self) -> crate::alarm::AlarmCode {
        match self {
            Self::SocStagnant { .. } => crate::alarm::codes::CHARGE_SOC_STAGNANT,
            Self::NoCurrentFlow { .. } => crate::alarm::codes::CHARGE_NO_CURRENT,
            Self::SocAhead { .. } => crate::alarm::codes::CHARGE_SOC_AHEAD,
        }
    }
}

/// Internal tracking state. `Inactive` while the pack is not charging;
/// `Tracking` while the stagnation / no-current timers are ticking.
#[derive(Debug, Clone, Copy, PartialEq)]
enum TrackingState {
    Inactive,
    Tracking {
        /// Timestamp at which `Charging` was first observed.
        entered_charging_ms: u64,
        /// Timestamp of the most recent meaningful `SoC` rise, or
        /// `entered_charging_ms` if none yet.
        last_soc_rise_ms: u64,
        /// `SoC` at the most recent meaningful rise point (baseline for
        /// the next comparison).
        baseline_soc: f32,
        /// Timestamp of the most recent frame with current flow above
        /// `no_current_threshold_a`, or `entered_charging_ms` if none
        /// yet.
        last_current_flow_ms: u64,
        /// The ahead window under way.
        ahead: AheadWindow,
    },
}

/// The `SoC` rise and the charge that flowed in since a window began.
#[derive(Debug, Clone, Copy, PartialEq)]
struct AheadWindow {
    started_ms: u64,
    /// `SoC` when the window began.
    base_soc: f32,
    /// Charge that flowed in since, Ah.
    charged_ah: f32,
    /// Whether any sample since read current above `no_current_threshold_a`.
    flowed: bool,
    /// The latest sample's time, ms.
    last_ms: u64,
    /// The latest sample's `SoC`: a window rolling over starts from it, so the
    /// first sample of the next window is still set against the charge that
    /// flowed with it.
    last_soc: f32,
    /// The fault last found and until when, ms, it stands: a rise found just
    /// before the window rolls over would otherwise stand for one sample, too
    /// short for the alarm's debounce to let it through.
    held: Option<(u64, ChargeProgressFault)>,
}

impl AheadWindow {
    const fn new(now_ms: u64, soc: f32) -> Self {
        Self {
            started_ms: now_ms,
            base_soc: soc,
            charged_ah: 0.0,
            flowed: false,
            last_ms: now_ms,
            last_soc: soc,
            held: None,
        }
    }

    /// Takes a sample; the fault while a rise ahead of the charge was found
    /// within the last `ahead_window_ms`.
    fn sample(
        &mut self,
        config: &ChargeProgressConfig,
        now_ms: u64,
        soc: f32,
        current_a: f32,
    ) -> Option<ChargeProgressFault> {
        if let Some(fault) = self.judge(config, now_ms, soc, current_a) {
            self.held = Some((now_ms.saturating_add(config.ahead_window_ms), fault));
            return Some(fault);
        }
        match self.held {
            Some((until_ms, fault)) if now_ms < until_ms => Some(fault),
            _ => {
                self.held = None;
                None
            }
        }
    }

    /// The fault when this sample's rise runs ahead of the charge.
    fn judge(
        &mut self,
        config: &ChargeProgressConfig,
        now_ms: u64,
        soc: f32,
        current_a: f32,
    ) -> Option<ChargeProgressFault> {
        let gap_ms = now_ms.saturating_sub(self.last_ms);
        if gap_ms > MAX_SAMPLE_GAP_MS {
            *self = Self {
                held: self.held,
                ..Self::new(now_ms, soc)
            };
            return None;
        }
        if now_ms.saturating_sub(self.started_ms) >= config.ahead_window_ms {
            // Rolled over from the sample before, so a rise on this one is still
            // judged: started from this one, the rise would be its base.
            *self = Self {
                held: self.held,
                ..Self::new(self.last_ms, self.last_soc)
            };
        }
        // A gap is at most MAX_SAMPLE_GAP_MS, which f32 holds exactly.
        #[allow(clippy::cast_precision_loss)]
        let hours = gap_ms as f32 / 3_600_000.0;
        // While charging the current flows into the pack whichever sign a BMS
        // gives it.
        self.charged_ah += current_a.abs() * hours;
        self.flowed |= current_a.abs() >= config.no_current_threshold_a;
        self.last_ms = now_ms;
        self.last_soc = soc;
        let gained = soc - self.base_soc;
        let capacity = config.capacity_ah.filter(|c| *c > 0.0);
        let explained = capacity.map_or(0.0, |c| self.charged_ah / c);
        let ahead_of_charge = capacity.is_some() && gained > explained + config.ahead_margin;
        let rose_without_current = !self.flowed && gained >= config.soc_delta_threshold;
        (ahead_of_charge || rose_without_current)
            .then_some(ChargeProgressFault::SocAhead { gained, explained })
    }
}

/// Progress monitor — call [`update`](Self::update) once per safety
/// tick with the latest [`BatteryStatus`].
#[derive(Debug, Clone, Copy)]
pub struct ChargeProgressMonitor {
    config: ChargeProgressConfig,
    state: TrackingState,
}

impl ChargeProgressMonitor {
    /// Construct a new monitor.
    #[must_use]
    pub const fn new(config: ChargeProgressConfig) -> Self {
        Self {
            config,
            state: TrackingState::Inactive,
        }
    }

    /// Reset to `Inactive` (e.g., after driver re-init).
    pub fn reset(&mut self) {
        self.state = TrackingState::Inactive;
    }

    /// Feed the latest [`BatteryStatus`] and receive any fault detected
    /// on this tick. Returns `None` either because the pack is not
    /// charging or because no window has expired yet.
    pub fn update(&mut self, battery: &BatteryStatus) -> Option<ChargeProgressFault> {
        let now_ms = battery.timestamp_ms;
        let soc = battery.preferred_soc;
        let current = battery.pack_current_a;
        let is_charging = battery.charge_state == ChargeState::Charging;

        if !is_charging {
            self.state = TrackingState::Inactive;
            return None;
        }

        // Enter tracking on the first Charging frame we see.
        let TrackingState::Tracking {
            entered_charging_ms: _,
            last_soc_rise_ms,
            baseline_soc,
            last_current_flow_ms,
            ahead,
        } = &mut self.state
        else {
            self.state = TrackingState::Tracking {
                entered_charging_ms: now_ms,
                last_soc_rise_ms: now_ms,
                baseline_soc: soc,
                last_current_flow_ms: now_ms,
                ahead: AheadWindow::new(now_ms, soc),
            };
            return None;
        };
        let ahead_fault = ahead.sample(&self.config, now_ms, soc, current);

        // SoC rise refreshes the stagnation baseline.
        if soc >= *baseline_soc + self.config.soc_delta_threshold {
            *baseline_soc = soc;
            *last_soc_rise_ms = now_ms;
        }

        // Current flow refreshes the no-current baseline.
        if current.abs() >= self.config.no_current_threshold_a {
            *last_current_flow_ms = now_ms;
        }

        // No-current is evaluated first — it's the faster failure mode
        // and doesn't interact with SoC suppression.
        let no_current_elapsed = now_ms.saturating_sub(*last_current_flow_ms);
        if no_current_elapsed >= self.config.no_current_window_ms {
            return Some(ChargeProgressFault::NoCurrentFlow {
                elapsed_ms: no_current_elapsed,
            });
        }

        if ahead_fault.is_some() {
            return ahead_fault;
        }

        // Stagnation detection is suppressed near the top of charge
        // (CV trickle plateau is expected to be slow).
        if soc >= self.config.suppress_above_soc {
            return None;
        }

        let stagnation_elapsed = now_ms.saturating_sub(*last_soc_rise_ms);
        if stagnation_elapsed >= self.config.stagnation_window_ms {
            return Some(ChargeProgressFault::SocStagnant {
                elapsed_ms: stagnation_elapsed,
            });
        }

        None
    }

    /// Current configuration snapshot.
    #[must_use]
    pub fn config(&self) -> ChargeProgressConfig {
        self.config
    }
}

impl Default for ChargeProgressMonitor {
    fn default() -> Self {
        Self::new(ChargeProgressConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery_charging(ts_ms: u64, soc: f32, current_a: f32) -> BatteryStatus {
        BatteryStatus {
            timestamp_ms: ts_ms,
            preferred_soc: soc,
            pack_current_a: current_a,
            charge_state: ChargeState::Charging,
            ..BatteryStatus::UNKNOWN
        }
    }

    #[test]
    fn monitor_inactive_when_not_charging() {
        let mut m = ChargeProgressMonitor::default();
        let idle = BatteryStatus {
            charge_state: ChargeState::Idle,
            timestamp_ms: 0,
            ..BatteryStatus::UNKNOWN
        };
        assert_eq!(m.update(&idle), None);
    }

    #[test]
    fn monitor_starts_tracking_on_charging_entry() {
        let mut m = ChargeProgressMonitor::default();
        // First Charging frame seeds the tracker; no fault yet.
        assert_eq!(m.update(&battery_charging(0, 0.5, -5.0)), None);
        // Tiny time delta — still within windows.
        assert_eq!(m.update(&battery_charging(1_000, 0.5, -5.0)), None);
    }

    #[test]
    fn monitor_resets_on_transition_out_of_charging() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, -5.0));
        let idle = BatteryStatus {
            charge_state: ChargeState::Idle,
            ..BatteryStatus::UNKNOWN
        };
        assert_eq!(m.update(&idle), None);
        // Re-entering Charging begins a new tracking session.
        assert_eq!(m.update(&battery_charging(1_000_000, 0.5, -5.0)), None);
    }

    // ── SoC stagnation ────────────────────────────────────────────────

    #[test]
    fn stagnation_triggers_after_window_with_flat_soc() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, -5.0));
        // 4 minutes 59 seconds of flat SoC with meaningful current —
        // stagnation window not yet expired.
        assert_eq!(m.update(&battery_charging(299_000, 0.5, -5.0)), None);
        // 5 minutes: the window expires and the fault is reported.
        let fault = m.update(&battery_charging(300_000, 0.5, -5.0));
        assert!(matches!(
            fault,
            Some(ChargeProgressFault::SocStagnant { .. })
        ));
    }

    #[test]
    fn stagnation_resets_on_soc_rise() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, -5.0));
        // Rise 2 % after 4 min — resets stagnation timer.
        assert_eq!(m.update(&battery_charging(240_000, 0.52, -5.0)), None);
        // Another 4 min 59 s from the rise → still OK (not 5 min since rise).
        assert_eq!(m.update(&battery_charging(539_000, 0.52, -5.0)), None);
    }

    #[test]
    fn stagnation_suppressed_above_cv_threshold() {
        let mut m = ChargeProgressMonitor::default();
        // Start near top of charge — SoC already above suppression band.
        let _ = m.update(&battery_charging(0, 0.96, -1.0));
        // 10 minutes later, still at 96 %. CV trickle is expected to be slow.
        assert_eq!(m.update(&battery_charging(600_000, 0.96, -1.0)), None);
    }

    #[test]
    fn stagnation_tiny_rise_below_threshold_does_not_reset() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, -5.0));
        // 0.5 % rise — below default 1 % threshold.
        assert_eq!(m.update(&battery_charging(240_000, 0.505, -5.0)), None);
        // After another minute, stagnation window expires.
        let fault = m.update(&battery_charging(300_001, 0.505, -5.0));
        assert!(matches!(
            fault,
            Some(ChargeProgressFault::SocStagnant { .. })
        ));
    }

    // ── No-current flow ───────────────────────────────────────────────

    #[test]
    fn no_current_triggers_after_30s() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, -5.0));
        // 29 s with near-zero current — still within window.
        assert_eq!(m.update(&battery_charging(29_000, 0.5, 0.1)), None);
        // 30 s: the fault is reported.
        let fault = m.update(&battery_charging(30_000, 0.5, 0.0));
        assert!(matches!(
            fault,
            Some(ChargeProgressFault::NoCurrentFlow { .. })
        ));
    }

    #[test]
    fn no_current_ignores_direction_sign() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, 0.0));
        // Negative current (charging) also counts as flow.
        assert_eq!(m.update(&battery_charging(15_000, 0.5, -2.0)), None);
        // 20 s later, still well within refresh window.
        assert_eq!(m.update(&battery_charging(34_000, 0.5, -2.0)), None);
    }

    #[test]
    fn no_current_resets_on_flow_resumption() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, 0.0));
        // Small flow, under threshold — does not reset.
        assert_eq!(m.update(&battery_charging(20_000, 0.5, 0.2)), None);
        // Meaningful flow — resets the timer.
        assert_eq!(m.update(&battery_charging(25_000, 0.5, -3.0)), None);
        // 25 s after reset — still within window.
        assert_eq!(m.update(&battery_charging(50_000, 0.5, 0.0)), None);
    }

    #[test]
    fn no_current_not_suppressed_by_cv_plateau() {
        // Even at 97 % SoC, a welded-open charge contactor must still
        // register as NoCurrentFlow — stagnation suppression only
        // protects SoC-based detection.
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.97, 0.0));
        let fault = m.update(&battery_charging(30_000, 0.97, 0.0));
        assert!(matches!(
            fault,
            Some(ChargeProgressFault::NoCurrentFlow { .. })
        ));
    }

    #[test]
    fn no_current_priority_over_stagnation() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, 0.0));
        // 5 min with no current and no rise → both windows expire;
        // no-current is reported first (faster / more actionable).
        let fault = m.update(&battery_charging(400_000, 0.5, 0.0));
        assert!(matches!(
            fault,
            Some(ChargeProgressFault::NoCurrentFlow { .. })
        ));
    }

    #[test]
    fn reset_returns_to_inactive() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, -5.0));
        m.reset();
        // After reset, next Charging frame starts a fresh session.
        let fault_at_300k = m.update(&battery_charging(300_000, 0.5, -5.0));
        assert_eq!(fault_at_300k, None);
    }

    // ── SoC ahead of the charge ───────────────────────────────────────

    /// A 100 Ah pack: 1 % `SoC` is 1 Ah, so 60 A for a minute is 1 %.
    fn with_capacity() -> ChargeProgressMonitor {
        ChargeProgressMonitor::new(ChargeProgressConfig {
            capacity_ah: Some(100.0),
            ..ChargeProgressConfig::default()
        })
    }

    /// Feeds one sample a second from `from_s` to `to_s`, the `SoC` rising
    /// `per_s` each second at `current_a`; the last fault seen.
    fn charge_for(
        m: &mut ChargeProgressMonitor,
        (from_s, to_s): (u16, u16),
        soc_at: impl Fn(f32) -> f32,
        current_a: f32,
    ) -> Option<ChargeProgressFault> {
        let mut last = None;
        for s in from_s..=to_s {
            let ts_ms = u64::from(s) * 1_000;
            last = m.update(&battery_charging(ts_ms, soc_at(f32::from(s)), current_a));
        }
        last
    }

    #[test]
    fn a_soc_rising_as_the_charge_explains_is_not_ahead() {
        let mut m = with_capacity();
        // 60 A into 100 Ah: 1 % a minute, as the current says.
        let fault = charge_for(&mut m, (0, 59), |s| 0.5 + s / 6_000.0, -60.0);
        assert_eq!(fault, None);
    }

    #[test]
    fn a_soc_jump_past_the_charge_is_ahead() {
        let mut m = with_capacity();
        let _ = charge_for(&mut m, (0, 20), |s| 0.5 + s / 6_000.0, -60.0);
        // The estimate jumps 5 % in a second the current does not explain.
        let fault = m.update(&battery_charging(
            21_000,
            0.5 + 21.0 / 6_000.0 + 0.05,
            -60.0,
        ));
        let Some(ChargeProgressFault::SocAhead { gained, explained }) = fault else {
            panic!("expected SocAhead, got {fault:?}");
        };
        assert!(
            gained > explained + 0.02,
            "gained {gained}, explained {explained}"
        );
    }

    #[test]
    fn a_soc_rising_with_no_current_is_ahead_without_a_capacity() {
        let mut m = ChargeProgressMonitor::default();
        let _ = m.update(&battery_charging(0, 0.5, 0.0));
        assert_eq!(m.update(&battery_charging(1_000, 0.505, 0.0)), None);
        let fault = m.update(&battery_charging(2_000, 0.52, 0.0));
        assert!(matches!(fault, Some(ChargeProgressFault::SocAhead { .. })));
    }

    #[test]
    fn a_soc_rising_with_current_is_not_judged_without_a_capacity() {
        let mut m = ChargeProgressMonitor::default();
        let fault = charge_for(&mut m, (0, 10), |s| 0.5 + s * 0.01, -5.0);
        assert_eq!(fault, None);
    }

    #[test]
    fn a_gap_in_the_samples_restarts_the_ahead_window() {
        let mut m = with_capacity();
        let _ = m.update(&battery_charging(0, 0.5, -60.0));
        // Six seconds unread, the SoC 5 % on: nothing was read across the gap.
        assert_eq!(m.update(&battery_charging(6_000, 0.55, -60.0)), None);
        assert_eq!(m.update(&battery_charging(7_000, 0.55, -60.0)), None);
    }

    #[test]
    fn a_rise_ahead_clears_once_the_window_moves_past_it() {
        let mut m = with_capacity();
        let _ = m.update(&battery_charging(0, 0.5, -60.0));
        let jumped = m.update(&battery_charging(1_000, 0.56, -60.0));
        assert!(matches!(jumped, Some(ChargeProgressFault::SocAhead { .. })));
        // The window that saw the jump finds it up to 59 s; it stands a window on.
        let standing = charge_for(&mut m, (2, 118), |s| 0.56 + s / 6_000.0, -60.0);
        assert!(matches!(
            standing,
            Some(ChargeProgressFault::SocAhead { .. })
        ));
        let fault = m.update(&battery_charging(119_000, 0.56 + 119.0 / 6_000.0, -60.0));
        assert_eq!(fault, None, "a new window starts from the jumped SoC");
    }

    #[test]
    fn a_rise_found_as_the_window_rolls_over_stands_a_window() {
        let mut m = with_capacity();
        let _ = charge_for(&mut m, (0, 58), |s| 0.5 + s / 6_000.0, -60.0);
        let jumped = m.update(&battery_charging(59_000, 0.6, -60.0));
        assert!(matches!(jumped, Some(ChargeProgressFault::SocAhead { .. })));
        // The window rolls over at 60 s; the rise found at 59 s still stands.
        let rolled = charge_for(&mut m, (60, 118), |s| 0.6 + (s - 59.0) / 6_000.0, -60.0);
        assert!(matches!(rolled, Some(ChargeProgressFault::SocAhead { .. })));
        let cleared = m.update(&battery_charging(119_000, 0.6 + 60.0 / 6_000.0, -60.0));
        assert_eq!(cleared, None);
    }

    /// The first sample of a new window is set against the one before it: a jump
    /// on it is not taken as the new window's base.
    #[test]
    fn a_rise_on_the_sample_the_window_rolls_over_on_is_ahead() {
        let mut m = with_capacity();
        assert_eq!(
            charge_for(&mut m, (0, 59), |s| 0.5 + s / 6_000.0, -60.0),
            None
        );
        let at_roll = m.update(&battery_charging(60_000, 0.56, -60.0));
        assert!(
            matches!(at_roll, Some(ChargeProgressFault::SocAhead { .. })),
            "{at_roll:?}"
        );
    }

    #[test]
    fn no_current_priority_over_soc_ahead() {
        let mut m = ChargeProgressMonitor::default();
        let _ = charge_for(&mut m, (0, 29), |s| 0.5 + s * 0.001, 0.0);
        let fault = m.update(&battery_charging(30_000, 0.53, 0.0));
        assert!(matches!(
            fault,
            Some(ChargeProgressFault::NoCurrentFlow { .. })
        ));
    }

    #[test]
    fn config_accessor_roundtrips() {
        let cfg = ChargeProgressConfig {
            stagnation_window_ms: 120_000,
            ..ChargeProgressConfig::default()
        };
        let m = ChargeProgressMonitor::new(cfg);
        assert_eq!(m.config().stagnation_window_ms, 120_000);
    }
}

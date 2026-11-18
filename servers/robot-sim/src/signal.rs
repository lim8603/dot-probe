//! The simulated wireless field: what each robot's link reads where it stands, and
//! where the link fades out. See ADR-110.
//!
//! A signal file places access points and cells on the map, each with the power it
//! radiates, and walls or racks that take some of it away. Each cycle every linked
//! robot reads the field at its true pose: the strongest point it may roam to, how
//! strong and how clean that point's signal is there, and running totals of the
//! retries and failures a weak signal costs. The robot reports that reading in its
//! state frames, as one on site reports what its radio reads. Below the file's drop
//! line the robot's relay turns silent, as a faded wireless link does, until the
//! signal comes back above it with a margin.
//!
//! The field is a simulation input, not site data: no layout or roster names it,
//! and without a file no robot reads a link and none fades.

use std::path::Path;
use std::time::Duration;

use probe_device_link_virtual::{LinkCause, LinkState};
use probe_fleet_interface_conduit::pb;
use probe_runtime::control_thread::MotionSample;
use serde::Deserialize;
use tokio::sync::watch;

/// How often the field is read for every robot.
const CYCLE: Duration = Duration::from_millis(100);

/// How much stronger another point must read before a robot roams to it, dB: a
/// radio does not hop between two points that read about the same.
const ROAM_MARGIN_DB: f64 = 5.0;

/// How far above the drop line the signal must come back before the link does,
/// dB, so a robot at the edge of a weak spot does not flicker in and out.
const RECOVER_MARGIN_DB: f64 = 3.0;

/// Where a signal counts as clean, dBm: no retries above it.
const CLEAN_DBM: f64 = -67.0;

/// The signal file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignalField {
    /// How fast the signal falls with distance: 2 in free space, about 3 on a
    /// shop floor among racks.
    #[serde(default = "default_exponent")]
    pub path_loss_exponent: f64,
    /// The noise the radio hears under any signal, dBm: the quality a sample
    /// reports is the signal above it.
    #[serde(default = "default_noise_floor")]
    pub noise_floor_dbm: f64,
    /// Below this, dBm, the link fades out: nothing passes until the signal is
    /// back [`RECOVER_MARGIN_DB`] above it.
    #[serde(default = "default_drop_below")]
    pub drop_below_dbm: f64,
    /// How far a reading strays from the field, dB, one standard deviation.
    #[serde(default = "default_jitter")]
    pub jitter_db: f64,
    #[serde(rename = "ap", default)]
    pub points: Vec<AccessPoint>,
    #[serde(rename = "shadow", default)]
    pub shadows: Vec<Shadow>,
}

/// An access point, or a cell of a cellular network, on the map.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessPoint {
    pub x: f64,
    pub y: f64,
    /// The signal one metre off, dBm.
    pub tx_dbm: f64,
    pub medium: Medium,
    /// The BSSID of an access point, the id of a cell.
    pub attach_id: String,
    /// The channel of an access point, as "ch36"; the band of a cell, as "n78".
    #[serde(default)]
    pub band: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Medium {
    Wifi,
    Cellular,
}

/// A stretch of the map the signal loses `loss_db` in, from every point: walls,
/// racks of metal, a lift shaft. The robot inside it reads that much less.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub loss_db: f64,
}

const fn default_exponent() -> f64 {
    3.0
}
const fn default_noise_floor() -> f64 {
    -95.0
}
const fn default_drop_below() -> f64 {
    -85.0
}
const fn default_jitter() -> f64 {
    2.0
}

impl SignalField {
    /// Reads a signal file.
    ///
    /// # Errors
    /// The file cannot be read, does not parse, or places no point.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("signal file {}: {e}", path.display()))?;
        let field: Self =
            toml::from_str(&text).map_err(|e| format!("signal file {}: {e}", path.display()))?;
        if field.points.is_empty() {
            return Err(format!("signal file {}: no [[ap]] placed", path.display()));
        }
        Ok(field)
    }

    /// The signal point `index` gives at (`x`, `y`), dBm, before any jitter.
    #[must_use]
    pub fn strength(&self, index: usize, x: f64, y: f64) -> f64 {
        let point = &self.points[index];
        let distance = (point.x - x).hypot(point.y - y).max(1.0);
        let shadowed: f64 = self
            .shadows
            .iter()
            .filter(|s| (s.min_x..=s.max_x).contains(&x) && (s.min_y..=s.max_y).contains(&y))
            .map(|s| s.loss_db)
            .sum();
        point.tx_dbm - 10.0 * self.path_loss_exponent * distance.log10() - shadowed
    }
}

/// One robot's radio in the field: which point it is on, its running totals, and
/// whether its link has faded out.
pub struct Radio {
    attached: Option<usize>,
    retries: u64,
    failures: u64,
    attach_changes: u64,
    faded: bool,
    rng: u64,
}

impl Radio {
    /// A radio not yet on any point, its jitter drawn from `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            attached: None,
            retries: 0,
            failures: 0,
            attach_changes: 0,
            faded: false,
            // Zero would keep the generator at zero.
            rng: seed | 1,
        }
    }

    /// Reads `field` at (`x`, `y`): the sample the robot reports, and whether the
    /// link has faded out there.
    pub fn read(&mut self, field: &SignalField, x: f64, y: f64) -> (pb::LinkReport, bool) {
        let strengths: Vec<f64> = (0..field.points.len())
            .map(|i| field.strength(i, x, y))
            .collect();
        let best = strengths
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map_or(0, |(i, _)| i);
        let roam = match self.attached {
            None => true,
            Some(on) => on != best && strengths[best] > strengths[on] + ROAM_MARGIN_DB,
        };
        if roam {
            if self.attached.is_some() {
                self.attach_changes += 1;
            }
            self.attached = Some(best);
        }
        let on = self.attached.unwrap_or(best);
        let signal = strengths[on] + field.jitter_db * self.gaussian();

        self.faded = if self.faded {
            signal < field.drop_below_dbm + RECOVER_MARGIN_DB
        } else {
            signal < field.drop_below_dbm
        };
        // A weak signal costs retries, more the weaker it is; a faded one fails.
        let weak_by = (CLEAN_DBM - signal).max(0.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a few retries a cycle, never negative"
        )]
        let retries = (weak_by / 4.0).round() as u64;
        self.retries += retries;
        if self.faded {
            self.failures += 1;
        }

        let point = &field.points[on];
        #[expect(
            clippy::cast_possible_truncation,
            reason = "signal and quality are a few dozen dB either side of zero"
        )]
        let report = pb::LinkReport {
            medium: match point.medium {
                Medium::Wifi => pb::LinkMedium::Wifi,
                Medium::Cellular => pb::LinkMedium::Cellular,
            }
            .into(),
            signal_dbm: Some(signal.round() as i32),
            quality_db: Some((signal - field.noise_floor_dbm).round() as i32),
            rsrq_db: None,
            attach_id: point.attach_id.clone(),
            band: point.band.clone(),
            retries: Some(self.retries),
            failures: Some(self.failures),
            attach_changes: Some(self.attach_changes),
        };
        (report, self.faded)
    }

    /// A standard normal draw: twelve uniforms summed, less six.
    fn gaussian(&mut self) -> f64 {
        (0..12).map(|_| self.uniform()).sum::<f64>() - 6.0
    }

    /// A uniform draw in [0, 1), by xorshift.
    fn uniform(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        #[expect(clippy::cast_precision_loss, reason = "53 bits of a 64-bit draw")]
        let unit = (self.rng >> 11) as f64 / (1_u64 << 53) as f64;
        unit
    }
}

/// One linked robot the field is read for.
pub struct FieldRobot {
    pub motion: watch::Receiver<MotionSample>,
    /// Where its readings go, for its state frames.
    pub link: watch::Sender<Option<pb::LinkReport>>,
    /// Its relay's radio side: silent while its link has faded out.
    pub radio: LinkCause,
    pub seed: u64,
}

/// Reads `field` for every robot each [`CYCLE`], for as long as the process runs.
pub async fn run(field: SignalField, robots: Vec<FieldRobot>) {
    let mut radios: Vec<Radio> = robots.iter().map(|r| Radio::new(r.seed)).collect();
    let mut cycle = tokio::time::interval(CYCLE);
    loop {
        cycle.tick().await;
        for (robot, radio) in robots.iter().zip(&mut radios) {
            let pose = robot.motion.borrow().pose;
            let (report, faded) = radio.read(&field, pose.x, pose.y);
            robot.link.send_replace(Some(report));
            robot.radio.set(if faded {
                LinkState::Silent
            } else {
                LinkState::Up
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> SignalField {
        toml::from_str(
            r#"
            jitter_db = 0.0
            [[ap]]
            x = 0.0
            y = 0.0
            tx_dbm = -30.0
            medium = "wifi"
            attach_id = "aa:aa"
            band = "ch36"
            [[ap]]
            x = 40.0
            y = 0.0
            tx_dbm = -30.0
            medium = "wifi"
            attach_id = "bb:bb"
            band = "ch1"
            [[shadow]]
            min_x = 18.0
            min_y = -2.0
            max_x = 22.0
            max_y = 2.0
            loss_db = 40.0
            "#,
        )
        .unwrap()
    }

    #[test]
    fn the_signal_falls_with_distance_and_in_a_shadow() {
        let field = field();
        assert!(
            (field.strength(0, 1.0, 0.0) + 30.0).abs() < 1e-9,
            "one metre off"
        );
        assert!(
            (field.strength(0, 10.0, 0.0) + 60.0).abs() < 1e-9,
            "30 dB a decade"
        );
        assert!(
            (field.strength(0, 20.0, 0.0) - (-30.0 - 30.0 * 20_f64.log10() - 40.0)).abs() < 1e-9,
            "the shadow takes its loss"
        );
    }

    #[test]
    fn a_robot_driving_across_roams_once_and_fades_in_the_shadow_until_well_out() {
        let field = field();
        let mut radio = Radio::new(7);
        let mut faded_at = Vec::new();
        let mut attached = Vec::new();
        for step in 0..=80 {
            let x = f64::from(step) * 0.5;
            let (report, faded) = radio.read(&field, x, 0.0);
            if faded {
                faded_at.push(x);
            }
            attached.push(report.attach_id);
        }
        assert_eq!(faded_at.first(), Some(&18.0), "faded entering the shadow");
        assert_eq!(faded_at.last(), Some(&22.0), "back once out of it");
        assert_eq!(attached.first().map(String::as_str), Some("aa:aa"));
        assert_eq!(attached.last().map(String::as_str), Some("bb:bb"));
        let (report, _) = radio.read(&field, 40.0, 0.0);
        assert_eq!(report.attach_changes, Some(1), "one roam, past the margin");
        assert!(report.retries.unwrap() > 0, "the weak stretch cost retries");
        assert!(report.failures.unwrap() > 0, "the faded stretch failed");
    }

    #[test]
    fn readings_stray_by_the_seed_alone() {
        let mut field = field();
        field.jitter_db = 2.0;
        let read = |seed| {
            let mut radio = Radio::new(seed);
            (0..20)
                .map(|_| radio.read(&field, 5.0, 0.0).0.signal_dbm)
                .collect::<Vec<_>>()
        };
        assert_eq!(read(3), read(3), "the same seed reads the same");
        assert_ne!(read(3), read(4));
    }
}

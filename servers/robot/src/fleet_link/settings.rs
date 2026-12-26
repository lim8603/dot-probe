//! The settings the fleet set on the robot from its model, as the link holds them.
//! See ADR-088.

use probe_fleet_interface::robot_settings::{RobotSettingsReport, SettingRefused, refusal};
use probe_fleet_interface_conduit::{pb, settings_from_pb};

use super::RobotSettings;

/// The name the drive settings are refused by.
const DRIVE: &str = "drive";

/// What the fleet set, the hash it named it by, and what of it the robot refused.
#[derive(Debug, Default)]
pub(super) struct HeldSettings {
    /// `None` until a fleet sets any.
    settings: Option<RobotSettings>,
    hash: String,
    refused: Vec<SettingRefused>,
}

impl HeldSettings {
    /// What the fleet set, without what the robot refused of it.
    pub(super) const fn settings(&self) -> Option<&RobotSettings> {
        self.settings.as_ref()
    }

    /// The hash of the settings held, which goes back in every state frame: that they
    /// arrived, whatever of them was refused.
    pub(super) fn hash(&self) -> &str {
        &self.hash
    }

    /// Whether the robot could not take the drive settings sent last.
    pub(super) fn refuses_drive(&self) -> bool {
        self.refused.iter().any(|refused| refused.path == DRIVE)
    }

    /// Takes the settings the fleet sent under `hash`, and returns those the robot
    /// runs by now when they are others than before. A fleet that names no hash is
    /// answered with the one worked out from the settings.
    ///
    /// Drive settings it cannot take leave those it held in force, for the work it is
    /// on: its own file knows neither the site's speeds nor what each payload allows,
    /// and may let it drive faster. New work is refused meanwhile.
    ///
    /// Beside the deviation limits and the drive settings the robot runs by its own
    /// file yet, so it refuses the model's other groups, each by name: the fleet shows
    /// them as not taken rather than set.
    pub(super) fn take(&mut self, sent: &pb::RobotSettings, hash: &str) -> Option<RobotSettings> {
        let (mut settings, mut refused) = settings_from_pb(sent);
        self.hash = if hash.is_empty() {
            settings.hash()
        } else {
            hash.to_owned()
        };
        refused.extend(
            settings
                .model
                .groups()
                .into_iter()
                .map(|group| SettingRefused::new(group, refusal::UNSUPPORTED)),
        );
        if refused != self.refused && !refused.is_empty() {
            tracing::warn!(
                ?refused,
                "fleet link: refused some of the settings the fleet sent"
            );
        }
        self.refused = refused;
        if self.refuses_drive() {
            settings.drive = self.settings.as_ref().and_then(|held| held.drive.clone());
        }
        let settings = settings.without_model();
        if self.settings.as_ref() == Some(&settings) {
            return None;
        }
        self.settings = Some(settings.clone());
        Some(settings)
    }

    /// What the robot makes of them, as `boot_id` reports it. It does not say what it
    /// runs by.
    pub(super) fn report(&self, boot_id: String) -> RobotSettingsReport {
        RobotSettingsReport {
            boot_id,
            hash: self.hash.clone(),
            in_force: None,
            refused: self.refused.clone(),
            waiting: Vec::new(),
        }
    }
}

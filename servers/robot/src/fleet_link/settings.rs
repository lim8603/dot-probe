//! The settings the fleet set on the robot from its model, as the link holds them, and
//! the model the robot runs by with them. See ADR-088.

use std::time::Duration;

use probe_fleet_interface::DeviationLimits;
use probe_fleet_interface::robot_settings::{
    DeckSlot, ModelSettings, RobotSettingsReport, SettingRefused, SettingWait, SettingWaiting,
    refusal,
};
use probe_fleet_interface_conduit::{pb, settings_from_pb, settings_to_pb};
use probe_math::angle::delta_theta;
use probe_robot::{ActiveAlarms, TransferSide};
use probe_runtime::config::ModelConfig;
use probe_runtime::model_settings::Fitted;

use super::RobotSettings;
use crate::kept_settings::KeptSettings;

/// The name the drive settings are refused by.
const DRIVE: &str = "drive";

/// The name the payload deck is refused by.
const DECK: &str = "deck";

/// Two faces no farther apart are one: a setting names it in whole milliradians.
const SAME_FACE_RAD: f64 = 0.002;

/// How long a robot looks for its first pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirstPose {
    /// As this start did.
    pub now: Duration,
    /// As the localization algorithm does where neither the file nor the fleet says.
    pub algorithm: Duration,
}

/// The robot's model as it runs: its own file, with what the fleet set laid over it.
#[derive(Debug, Clone)]
pub struct ModelInForce {
    file: ModelConfig,
    fitted: Fitted,
    first_pose: FirstPose,
    /// The file with the settings held laid over it.
    laid: ModelConfig,
    /// The same but for the values that wait for the robot to stand with no work.
    runs: ModelConfig,
}

impl ModelInForce {
    /// The model of `file` with nothing set yet, on a robot that has what `fitted`
    /// says.
    #[must_use]
    pub fn new(file: ModelConfig, fitted: Fitted, first_pose: FirstPose) -> Self {
        Self {
            laid: file.clone(),
            runs: file.clone(),
            file,
            fitted,
            first_pose,
        }
    }

    /// The model the robot runs by, but for what waits for its next start.
    #[must_use]
    pub const fn model(&self) -> &ModelConfig {
        &self.runs
    }

    /// Lays `set` over the file, to run by from now on but for what waits for the robot
    /// to stand; what it refuses, some of it for the `deviation` limits beside, is taken
    /// out of `set`.
    fn lay(
        &mut self,
        set: &mut ModelSettings,
        deviation: Option<DeviationLimits>,
    ) -> Vec<SettingRefused> {
        let (laid, refused) = self.file.overlaid(set, deviation, self.fitted);
        let mut runs = laid.clone();
        runs.hold_back_from(&self.runs);
        self.laid = laid;
        self.runs = runs;
        refused
    }

    /// Runs by what waited for the robot to stand with no work, which it does with the
    /// alarms of `raised`, but for what waits on: how it docks while it `carries` a
    /// payload, which it took in as it docks now, and any of `raised` it would grade worse,
    /// which must not stop it for an alarm it stood by. One graded milder does not wait, so
    /// a grade set by mistake can be taken back under the very alarm it holds the robot by.
    fn stand(&mut self, carries: bool, raised: &ActiveAlarms) {
        // Both were checked as the file was read or the setting taken.
        let table = |model: &ModelConfig| model.alarm_table().unwrap_or_default();
        let (laid, runs) = (table(&self.laid), table(&self.runs));
        let mut next = self.laid.clone();
        if carries {
            next.hold_docking_back_from(&self.runs);
        }
        for code in raised.iter() {
            if laid.grade(code) > runs.grade(code) {
                next.hold_alarm_back_from(&self.runs, code);
            }
        }
        self.runs = next;
    }

    /// Docks as it did by `set`, which it took before.
    fn dock_by(&mut self, set: &ModelSettings) {
        // Nothing of `set` is judged again: what was refused is out of it already.
        let (docked, _) = self.file.overlaid(&mut set.clone(), None, self.fitted);
        self.runs.hold_docking_back_from(&docked);
    }

    /// What the robot holds and does not run by yet: until it stands with no work
    /// ([`stand`](Self::stand)), or its next start.
    fn waiting(&self) -> Vec<SettingWaiting> {
        let mut waiting: Vec<_> = self
            .laid
            .held_back(&self.runs)
            .into_iter()
            .map(|path| SettingWaiting {
                path,
                until: SettingWait::Standing,
            })
            .collect();
        let next = self
            .laid
            .first_pose_timeout()
            .ok()
            .flatten()
            .unwrap_or(self.first_pose.algorithm);
        if next != self.first_pose.now {
            waiting.push(SettingWaiting {
                path: "start_up.first_pose_timeout_ms".to_owned(),
                until: SettingWait::NextStart,
            });
        }
        waiting
    }
}

/// What the fleet set, the hash it named it by, and what of it the robot refused.
#[derive(Debug, Default)]
pub(super) struct HeldSettings {
    /// `None` until a fleet sets any.
    settings: Option<RobotSettings>,
    /// The same as the fleet sent it, what the robot refused among it: another build of
    /// the robot may take more.
    sent: Option<pb::RobotSettings>,
    hash: String,
    refused: Vec<SettingRefused>,
    /// `None` for a robot that runs by no model file, which refuses the model's groups.
    model: Option<ModelInForce>,
    /// The groups that say how the robot docks now, as it took them; those of `settings`
    /// once they no longer wait.
    docks_by: ModelSettings,
    /// The slots of the payload deck the robot goes by now: those of `settings` once they no
    /// longer wait, as how it docks does.
    deck: Vec<DeckSlot>,
    /// The slots of the payload deck whose faces the robot could not take.
    unfaced: Vec<String>,
}

/// The groups of `set` with a value that how the robot docks is held back in.
fn docking_of(set: &ModelSettings) -> ModelSettings {
    ModelSettings {
        fork: set.fork,
        faces: set.faces.clone(),
        precise_drive: set.precise_drive,
        ..ModelSettings::default()
    }
}

/// The slots of `deck` with a face the transfer devices of `model` do not work through:
/// turned to the equipment by it, the robot would have none there.
fn faced_away(model: &ModelConfig, deck: &[DeckSlot]) -> Vec<String> {
    // Checked as the file was read and the setting taken; none is a device at the front.
    let mut faces = model.transfer_sides().unwrap_or_default();
    if faces.is_empty() {
        faces.push(TransferSide::FRONT);
    }
    let has = |mrad: i32| {
        let face = f64::from(mrad) / 1_000.0;
        let near = |side: &TransferSide| delta_theta(side.angle_rad, face).abs() < SAME_FACE_RAD;
        faces.iter().any(near)
    };
    let away = |slot: &&DeckSlot| !slot.transfer_mrad.iter().all(|&mrad| has(mrad));
    let slots = deck.iter().filter(away);
    slots.map(|slot| slot.slot.clone()).collect()
}

/// The slots `model` names; none for one of a single payload.
fn slots_of(model: &ModelConfig) -> impl Iterator<Item = &str> {
    model.transfer_devices().filter_map(|(slot, _)| slot)
}

/// The slots of `model` that `deck` does not name, where it names one the model does not
/// have: a name written wrong would leave the slot it was meant for with every face.
fn misnamed(model: &ModelConfig, deck: &[DeckSlot]) -> Vec<String> {
    let has: Vec<&str> = slots_of(model).collect();
    if has.is_empty() || deck.iter().all(|set| has.contains(&set.slot.as_str())) {
        return Vec::new();
    }
    let unset = |name: &&str| !deck.iter().any(|set| set.slot == *name);
    let slots = has.into_iter().filter(unset);
    slots.map(str::to_owned).collect()
}

impl HeldSettings {
    /// Lays the model's groups over `model` from now on.
    pub(super) fn run_by(&mut self, model: ModelInForce) {
        self.model = Some(model);
    }

    /// The model the robot runs by; `None` for a robot without a model file.
    pub(super) const fn model(&self) -> Option<&ModelInForce> {
        self.model.as_ref()
    }

    /// Whether the robot still departs by an angle the limits `set` do not allow, and
    /// waits to depart by one they do.
    pub(super) fn departure_waits(&self, set: Option<DeviationLimits>) -> bool {
        let Some((model, limits)) = self.model.as_ref().zip(set) else {
            return false;
        };
        let fits = |model: &ModelConfig| {
            model
                .depart_urad()
                .is_none_or(|urad| limits.allow_departure(urad))
        };
        !fits(&model.runs) && fits(&model.laid)
    }

    /// The robot stands with no work: it runs by what waited for that. See
    /// [`ModelInForce::stand`].
    pub(super) fn stand(&mut self, carries: bool, raised: &ActiveAlarms) {
        if !carries {
            self.docks_by = self.docking_set();
            self.deck = self.deck_set();
        }
        if let Some(model) = &mut self.model {
            model.stand(carries, raised);
        }
    }

    /// How the robot is to dock by the settings held.
    fn docking_set(&self) -> ModelSettings {
        self.settings
            .as_ref()
            .map(|held| docking_of(&held.model))
            .unwrap_or_default()
    }

    /// The slots of the payload deck by the settings held.
    fn deck_set(&self) -> Vec<DeckSlot> {
        let held = self.settings.as_ref();
        held.map(|held| held.deck.clone()).unwrap_or_default()
    }

    /// The faces the payload of the slot `slot` passes through, as the fleet set them; none
    /// for one it set none for, which works through every face of the model.
    pub(super) fn faces_of(&self, slot: &str) -> &[i32] {
        let mut deck = self.deck.iter();
        let set = deck.find(|set| set.slot == slot);
        set.map_or(&[], |set| set.transfer_mrad.as_slice())
    }

    /// Whether the robot could not take the faces the fleet set for the slot `slot`. Which
    /// face its payload passes through is not known then, and no transfer may guess one.
    pub(super) fn refuses_faces_of(&self, slot: &str) -> bool {
        self.unfaced.iter().any(|unfaced| unfaced == slot)
    }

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
    /// and may let it drive faster. New work is refused meanwhile. Any other group it
    /// cannot take leaves the robot to its file for that group, but for the faces of a
    /// slot: the file knows none, and the slot takes no work until it is set right. A deck
    /// refused as it was read says nothing of any slot, and all of them wait.
    pub(super) fn take(&mut self, sent: &pb::RobotSettings, hash: &str) -> Option<RobotSettings> {
        let (mut settings, mut refused) = settings_from_pb(sent);
        self.hash = if hash.is_empty() {
            settings.hash()
        } else {
            hash.to_owned()
        };
        self.sent = Some(sent.clone());
        let unfit = match &mut self.model {
            Some(model) => model.lay(&mut settings.model, settings.deviation),
            None => std::mem::take(&mut settings.model)
                .groups()
                .into_iter()
                .map(|group| SettingRefused::new(group, refusal::UNSUPPORTED))
                .collect(),
        };
        self.unfaced.clear();
        if let Some(model) = &self.model
            && refused.iter().any(|why| why.path == DECK)
        {
            self.unfaced = slots_of(&model.laid).map(str::to_owned).collect();
        } else if let Some(model) = &self.model {
            let mut away = faced_away(&model.laid, &settings.deck);
            away.extend(misnamed(&model.laid, &settings.deck));
            if !away.is_empty() {
                settings.deck.retain(|slot| !away.contains(&slot.slot));
                refused.push(SettingRefused::new(DECK, refusal::CONFLICTS));
            }
            self.unfaced = away;
        }
        // A departure angle refused as it was read is refused again where the file's own
        // does not fit either.
        for why in unfit {
            if !refused.contains(&why) {
                refused.push(why);
            }
        }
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
        if self.settings.as_ref() == Some(&settings) {
            return None;
        }
        self.settings = Some(settings.clone());
        Some(settings)
    }

    /// What of them must outlive the program, on a robot that is `laden` or may be and
    /// goes by the limits `deviation`; `None` before a fleet set any.
    ///
    /// The drive settings in force are kept beside the ones sent while the robot
    /// refuses those, so a start in between neither drives by its file nor takes work.
    /// So is how it docks while what was sent waits, and the limits that go with it.
    pub(super) fn kept(
        &self,
        laden: bool,
        deviation: Option<DeviationLimits>,
    ) -> Option<KeptSettings> {
        let sent = self.sent.clone()?;
        let drive = self
            .settings
            .as_ref()
            .filter(|_| self.refuses_drive())
            .map(settings_to_pb)
            .and_then(|held| held.drive);
        let waits = self.docks_by != self.docking_set() || self.deck != self.deck_set();
        let docks_by = waits.then(|| {
            settings_to_pb(&RobotSettings {
                model: Box::new(self.docks_by.clone()),
                deck: self.deck.clone(),
                deviation,
                ..RobotSettings::default()
            })
        });
        Some(KeptSettings {
            model: self
                .model
                .as_ref()
                .map(|m| m.file.robot.name.clone())
                .unwrap_or_default(),
            hash: self.hash.clone(),
            settings: Some(sent),
            drive,
            docks_by,
            laden,
        })
    }

    /// Takes back what an earlier run [`kept`](Self::kept), as if the fleet sent it
    /// again, on a robot that docks as it did then. Returns the deviation limits it went
    /// by.
    pub(super) fn take_back(&mut self, kept: &KeptSettings) -> Option<DeviationLimits> {
        if kept.drive.is_some() {
            let (held, _) = settings_from_pb(&pb::RobotSettings {
                drive: kept.drive.clone(),
                ..pb::RobotSettings::default()
            });
            self.settings = Some(held);
        }
        self.take(&kept.settings.clone().unwrap_or_default(), &kept.hash);
        let went_by = kept.docks_by.as_ref().map(|by| {
            let limits = pb::RobotSettings {
                deviation: by.deviation,
                ..pb::RobotSettings::default()
            };
            // Read apart: how it docks was taken before those limits were set.
            let docking = pb::RobotSettings {
                deviation: None,
                ..by.clone()
            };
            let docking = settings_from_pb(&docking).0;
            (
                *docking.model,
                docking.deck,
                settings_from_pb(&limits).0.deviation,
            )
        });
        let (docks_by, deck, deviation) = went_by.unwrap_or_else(|| {
            let set = self.settings.as_ref().and_then(|held| held.deviation);
            (self.docking_set(), self.deck_set(), set)
        });
        self.deck = deck;
        if let Some(model) = &mut self.model {
            model.dock_by(&docks_by);
        }
        self.docks_by = docks_by;
        deviation
    }

    /// What the robot makes of them and the values it runs by, as `boot_id` reports it.
    pub(super) fn report(&self, boot_id: String) -> RobotSettingsReport {
        let deck = (self.deck != self.deck_set()).then(|| SettingWaiting {
            path: DECK.to_owned(),
            until: SettingWait::Standing,
        });
        let waiting = self.model.as_ref().map(ModelInForce::waiting);
        RobotSettingsReport {
            boot_id,
            hash: self.hash.clone(),
            in_force: self
                .model
                .as_ref()
                .map(|m| m.runs.in_force(m.first_pose.now)),
            refused: self.refused.clone(),
            waiting: waiting.into_iter().flatten().chain(deck).collect(),
        }
    }
}

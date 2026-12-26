//! The settings a robot model sets on its robots, on the fleet's side: read from the
//! roster, cut to what a robot takes, and the words for what was refused. See
//! ADR-088.

use std::collections::BTreeMap;

use probe_fleet_interface::handover::features;
use probe_fleet_interface::robot_settings::refusal;
use probe_fleet_interface::{ModelSettings, RobotAnnounce, RobotSettings, SettingRefused};

/// What a roster sets on one robot beside its deviation limits and drive settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeclaredSettings {
    /// What the fleet hands the robot.
    pub settings: ModelSettings,
    /// What the fleet refused of what the roster says, and hands no robot: a model
    /// with one wrong value costs its robots that group, not the site its roster.
    pub refused: Vec<SettingRefused>,
}

/// The settings a roster's entry carries. `deviation` is the limits it sets beside
/// them.
#[cfg(feature = "serve")]
#[must_use]
pub fn declared_from_wire(
    settings: Option<&probe_proto::fleet::RobotModelSettings>,
    deviation: Option<probe_fleet_interface::DeviationLimits>,
) -> DeclaredSettings {
    use prost::Message as _;

    let Some(settings) = settings else {
        return DeclaredSettings::default();
    };
    // The roster's message has the numbers and types of conduit's, so its bytes read
    // as conduit's and the two are read by one function.
    let bytes = settings.encode_to_vec();
    match probe_fleet_interface_conduit::pb::RobotSettings::decode(bytes.as_slice()) {
        Ok(read) => {
            let (settings, refused) =
                probe_fleet_interface_conduit::model_settings_from_pb(&read, deviation);
            DeclaredSettings { settings, refused }
        }
        Err(_) => DeclaredSettings {
            settings: ModelSettings::default(),
            refused: vec![SettingRefused::new("settings", refusal::OUT_OF_RANGE)],
        },
    }
}

/// Whether the robot that announced itself so takes the model's own settings.
#[must_use]
pub fn takes_model(announce: Option<&RobotAnnounce>) -> bool {
    announce.is_some_and(|announce| announce.carries(features::SETTINGS_MODEL))
}

/// What of `declared` is handed to the robot that announced itself so. One that does
/// not take the model's own settings is handed the rest alone, and its hash is of
/// that: told more, it would drop it unread and never report the fleet's hash.
///
/// The one place that decides it: what is handed over, what is sent again and what a
/// robot is taken to hold are compared by hash, so they are cut alike.
#[must_use]
pub fn handed_to(
    declared: Option<&RobotSettings>,
    announce: Option<&RobotAnnounce>,
) -> RobotSettings {
    let declared = declared.cloned().unwrap_or_default();
    if takes_model(announce) {
        declared
    } else {
        declared.without_model()
    }
}

/// How many names an alarm lists before it counts the rest.
const NAMED: usize = 6;

/// `names` in one line, those past the first few counted.
fn listed(names: &[String]) -> String {
    let line = names[..names.len().min(NAMED)].join(", ");
    match names.len().saturating_sub(NAMED) {
        0 => line,
        more => format!("{line}, +{more}"),
    }
}

/// The text and params of the alarm for `refused`; `None` for nothing refused.
///
/// `reason` is the one reason they share; where they differ, or it is a word this
/// build does not know, it is `several` and each path carries its own.
#[must_use]
pub fn refused_text(refused: &[SettingRefused]) -> Option<(String, BTreeMap<String, String>)> {
    let first = refused.first()?;
    let shared = refusal::ALL
        .into_iter()
        .find(|word| *word == first.reason)
        .filter(|word| refused.iter().all(|r| r.reason == *word));
    let paths: Vec<String> = refused
        .iter()
        .map(|r| match shared {
            Some(_) => r.path.clone(),
            None => format!("{} ({})", r.path, r.reason),
        })
        .collect();
    let path = listed(&paths);
    let reason = shared.unwrap_or("several");
    Some((
        format!(
            "the robot does not run by some of its model's settings: {path} ({reason}) — it \
             keeps its work and runs by its own file's values for them, but takes no new work \
             while its drive settings are among them; correct them on the robot model"
        ),
        BTreeMap::from([
            ("path".to_owned(), path),
            ("reason".to_owned(), reason.to_owned()),
        ]),
    ))
}

/// The text and params of the alarm for a robot whose software takes none of the
/// `groups` its model sets; `None` when it sets none.
#[must_use]
pub fn unsupported_text(groups: &[&str]) -> Option<(String, BTreeMap<String, String>)> {
    if groups.is_empty() {
        return None;
    }
    let groups: Vec<String> = groups.iter().map(|group| (*group).to_owned()).collect();
    let path = listed(&groups);
    Some((
        format!(
            "the robot's software does not take some of its model's settings: {path} — it keeps \
             its work and runs by its own file's values for them; update the robot's software"
        ),
        BTreeMap::from([("path".to_owned(), path)]),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_of_one_reason_share_it_and_others_each_carry_theirs() {
        assert_eq!(refused_text(&[]), None);
        let params = |refused: &[(&str, &str)]| {
            let refused: Vec<SettingRefused> = refused
                .iter()
                .map(|(path, reason)| SettingRefused::new(*path, reason))
                .collect();
            let (_, params) = refused_text(&refused).expect("an alarm");
            (params["path"].clone(), params["reason"].clone())
        };
        let said = |path: &str, reason: &str| (path.to_owned(), reason.to_owned());
        assert_eq!(
            params(&[("fork", "not_fitted"), ("faces", "not_fitted")]),
            said("fork, faces", "not_fitted")
        );
        assert_eq!(
            params(&[("fork", "not_fitted"), ("panel", "unsupported")]),
            said("fork (not_fitted), panel (unsupported)", "several")
        );
        assert_eq!(
            params(&[("fork", "a_newer_word")]),
            said("fork (a_newer_word)", "several")
        );
        assert_eq!(
            params(&[("p", "conflicts"); 9]),
            said("p, p, p, p, p, p, +3", "conflicts")
        );
    }

    /// The roster's settings are read as conduit's: the two messages say the same
    /// fields under the same numbers, so what one writes the other loses nothing of.
    #[cfg(feature = "serve")]
    #[test]
    fn the_rosters_settings_are_conduits_field_for_field() {
        use prost::Message as _;

        let mut settings: ModelSettings = serde_json::from_value(serde_json::json!({
            "start_warning": { "standstill_ms": 10_000, "warning_ms": 2_000 },
            "start_up": { "block_work_until_tested": true, "first_pose_timeout_ms": 180_000 },
            "after_charge": { "contactor": true, "steer": true, "every_charges": 3 },
            "docking": { "position_um": 10_000, "heading_urad": 20_000 },
            "fork": {
                "leave": { "within_mm": 50 }, "wait_ms": 30_000, "under_mm": 20, "over_mm": 30
            },
            "panel": { "long_press_ms": 10_000 },
            "battery_temperature": {
                "warning_c": 50, "danger_c": 55, "emergency_c": 60, "low_c": -10
            },
            "alarms": {
                "codes": [{
                    "code": "A", "grade": "Danger", "debounce_ms": 500, "stop": "immediate",
                    "resume_hold_ms": 4_000, "slow_permille": 400, "blocks_work": true
                }],
                "resume_hold_ms": 3_000
            },
            "faces": { "transfer_mrad": [1_571], "charge_mrad": [-1_571] },
            "braking": { "without_regen": true },
            "precise_drive": {
                "align_urad": 8_727, "depart_urad": 87_266, "approach_zone_mm": 250,
                "creep_mmps": 50, "settle_mmps": 10, "stop_um": 2_000, "node_stop_um": 10_000,
                "arrive_offset_um": 5_000
            }
        }))
        .unwrap();
        let round = |settings: &ModelSettings| {
            let bytes =
                probe_fleet_interface_conduit::model_settings_to_pb(settings).encode_to_vec();
            let wire = probe_proto::fleet::RobotModelSettings::decode(bytes.as_slice()).unwrap();
            // A field the roster's message lacks, or reads as another type, is gone.
            assert_eq!(wire.encode_to_vec(), bytes);
            declared_from_wire(Some(&wire), None)
        };
        let whole = |settings: &ModelSettings| DeclaredSettings {
            settings: settings.clone(),
            refused: Vec::new(),
        };
        assert_eq!(round(&settings), whole(&settings));
        let fork = settings.fork.as_mut().unwrap();
        fork.leave = Some(probe_fleet_interface::robot_settings::ForkLeave::AtOnce);
        assert_eq!(round(&settings), whole(&settings));
        assert_eq!(declared_from_wire(None, None), DeclaredSettings::default());
    }
}

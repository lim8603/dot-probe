//! The defaults a console is shown for a robot model's settings are what a robot runs by
//! when its model's file says nothing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use probe_fleet_interface::robot_settings::{
    AfterChargeSettings, AlarmSettings, BrakingSettings, Faces, ForkLeave, ForkSettings,
    ModelSettings, PanelSettings, PreciseDriveSettings, StartUpSettings, StartWarningSettings,
    defaults,
};
use probe_runtime::config::{BehaviorCheckSection, ModelConfig};

/// `value` of a unit in the whole numbers the settings are written in, `per` to the unit.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(value: f64, per: f64) -> u32 {
    (value * per).round() as u32
}

#[test]
fn the_defaults_shown_are_what_a_model_file_that_says_nothing_gives() {
    let model = ModelConfig::from_toml_str(
        "[robot]\nname = \"r\"\n[self_test]\nbrake = \"none\"\nbrake_release_test = false\n\
         main_contactor = \"none\"\nlocalization_motion = \"none\"\n\
         [fork]\nlowered_mm = 80\nraised_mm = 200\nunder_mm = 20\nover_mm = 30\n\
         tolerance_mm = 5\nwait_s = 30.0\n",
    )
    .expect("a model");
    let warning = model.start_warning().unwrap();
    let tuning = model.leg_tuning().unwrap();
    let battery = defaults().battery_temperature.expect("all four are shown");
    let limits = probe_robot::BatteryTemperatureLimits::new(
        f64::from(battery.warning_c),
        f64::from(battery.danger_c),
        f64::from(battery.emergency_c),
        f64::from(battery.low_c),
    );
    assert_eq!(limits, Ok(model.battery_temperature().unwrap()));
    assert_eq!(
        model.behavior_check, None,
        "it checks nothing after a charge"
    );
    let checks: BehaviorCheckSection = toml::from_str("after_charge = []").unwrap();
    // The faces it takes for a model that names none: one device, at the front.
    assert!(model.transfer_sides().unwrap().is_empty() && model.charge_sides().unwrap().is_empty());
    assert_eq!(
        model.fork().unwrap().expect("a fork").leave_within_mm,
        None,
        "it leaves without waiting"
    );

    let from_file = ModelSettings {
        start_warning: Some(StartWarningSettings {
            standstill_ms: u32::try_from(warning.standstill_ms).ok(),
            warning_ms: u32::try_from(warning.warning_ms).ok(),
        }),
        start_up: Some(StartUpSettings {
            block_work_until_tested: Some(model.self_test.block_work_until_tested),
            first_pose_timeout_ms: u32::try_from(
                probe_localization::DEFAULT_INITIAL_POSE_TIMEOUT.as_millis(),
            )
            .ok(),
        }),
        after_charge: Some(AfterChargeSettings {
            contactor: Some(false),
            steer: Some(false),
            every_charges: Some(checks.every_charges),
        }),
        docking: None,
        fork: Some(ForkSettings {
            leave: Some(ForkLeave::AtOnce),
            ..ForkSettings::default()
        }),
        panel: Some(PanelSettings {
            long_press_ms: u32::try_from(model.long_press_ms().unwrap()).ok(),
        }),
        // Held against the model's above.
        battery_temperature: Some(battery),
        alarms: Some(AlarmSettings {
            codes: Vec::new(),
            resume_hold_ms: Some(probe_robot::alarm::DEFAULT_RESUME_HOLD_MS),
            // No model's to set, so none of a model's defaults.
            blocked_danger_ms: None,
        }),
        faces: Some(Faces {
            transfer_mrad: Some(vec![0]),
            charge_mrad: Some(vec![0]),
        }),
        braking: Some(BrakingSettings {
            without_regen: Some(model.brakes_without_regen()),
        }),
        precise_drive: Some(PreciseDriveSettings {
            align_urad: Some(whole(tuning.align_rad, 1e6)),
            depart_urad: Some(whole(tuning.depart_rad, 1e6)),
            approach_zone_mm: Some(whole(tuning.approach_zone_m, 1e3)),
            creep_mmps: Some(whole(tuning.creep_mps, 1e3)),
            settle_mmps: Some(whole(tuning.settle_mps, 1e3)),
            stop_um: Some(whole(tuning.stop_m, 1e6)),
            node_stop_um: Some(whole(tuning.node_stop_m, 1e6)),
            arrive_offset_um: Some(whole(tuning.arrive_offset_m, 1e6)),
        }),
    };
    assert_eq!(defaults(), from_file);
}

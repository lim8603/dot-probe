//! What a robot model sets on its robots, in the master data: written by its own route
//! alone, against the version it was read at, and refused with every wrong value named.
//! See ADR-088.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeSet;

use axum::http::StatusCode;
use probe_robot::alarm::{CATALOG, Clears};
use probe_solution_server::fleet_client::own_roster;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{Fixture, admin_request, fixture, send};

/// A model of this suite, with the deviation limits `heading_deg` and 500 mm, and the
/// body a save of it sends: a client that knows nothing of the settings.
async fn model(fx: &Fixture, tag: &str, heading_deg: u32) -> (Uuid, Value) {
    let body = json!({
        "name": common::name(tag),
        "capabilities": ["navigation"],
        "path_deviation_mm": 500,
        "heading_deviation_deg": heading_deg,
        "body_mass_kg": 150.0,
    });
    let (status, row) = send(&fx.app, "POST", "/api/v1/robot-models", Some(body.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{row}");
    (row["id"].as_str().unwrap().parse().unwrap(), body)
}

fn path(model: Uuid) -> String {
    format!("/api/v1/robot-models/{model}/robot-settings")
}

async fn save(fx: &Fixture, model: Uuid, settings: &Value) -> (StatusCode, Value) {
    let body = json!({ "settings": settings });
    send(&fx.app, "PUT", &path(model), Some(body)).await
}

async fn held(fx: &Fixture, model: Uuid) -> Value {
    let (status, row) = send(&fx.app, "GET", &path(model), None).await;
    assert_eq!(status, StatusCode::OK, "{row}");
    row["settings"].clone()
}

/// The path and the reason of everything `answer` refuses, sorted.
fn refused(answer: &Value) -> Vec<(String, String)> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let mut refused: Vec<_> = answer["refused"]
        .as_array()
        .unwrap_or_else(|| panic!("no list of what is refused: {answer}"))
        .iter()
        .map(|r| (text(&r["path"]), text(&r["reason"])))
        .collect();
    refused.sort();
    refused
}

#[tokio::test]
async fn a_model_keeps_what_it_sets_and_is_read_with_its_limits_and_defaults() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (id, _) = model(&fx, "kept", 45).await;
    let (status, bare) = send(&fx.app, "GET", &path(id), None).await;
    assert_eq!(status, StatusCode::OK, "{bare}");
    assert_eq!(
        bare["settings"],
        json!({}),
        "a model sets nothing of itself"
    );

    // The limits and the defaults are in the units the values are written in.
    let limits = bare["limits"].as_array().unwrap();
    let limit = |path: &str| limits.iter().find(|l| l["path"] == path).unwrap().clone();
    assert_eq!(
        limit("start_warning.warning_ms"),
        json!({ "path": "start_warning.warning_ms", "min": 1_000, "max": 30_000 })
    );
    assert_eq!(limit("docking.heading_urad")["max"], 175_000);
    let defaults = &bare["defaults"];
    assert_eq!(defaults["start_warning"]["warning_ms"], 2_000);
    assert_eq!(defaults["fork"], json!({ "leave": "at_once" }));
    assert_eq!(defaults.get("docking"), None, "no default to show");

    let settings = json!({
        "start_warning": { "warning_ms": 3_000 },
        "after_charge": { "contactor": true, "every_charges": 5 },
        "fork": { "leave": { "within_mm": 50 } },
    });
    let (status, saved) = save(&fx, id, &settings).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["settings"], settings);
    assert_eq!(held(&fx, id).await, settings);

    // A save replaces them all: a value left out is no longer set.
    let fewer = json!({ "start_warning": { "warning_ms": 3_000 } });
    save(&fx, id, &fewer).await;
    assert_eq!(held(&fx, id).await, fewer);

    // Who changed what is on record.
    let trail: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log
          WHERE target_type = 'robot_model' AND target_id = $1
            AND action = 'robot_model.robot_settings' ORDER BY id",
    )
    .bind(id)
    .fetch_all(&fx.pool)
    .await
    .unwrap();
    assert_eq!(
        trail,
        [
            json!({ "before": {}, "after": settings }),
            json!({ "before": settings, "after": fewer }),
        ]
    );

    let (status, _) = send(&fx.app, "GET", &path(Uuid::new_v4()), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = save(&fx, Uuid::new_v4(), &json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Neither save erases what the other wrote, though a save of the model replaces the row.
#[tokio::test]
async fn neither_a_save_of_the_model_nor_of_its_settings_clears_the_other() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (id, mut body) = model(&fx, "apart", 45).await;
    let settings = json!({ "panel": { "long_press_ms": 6_000 } });
    let (status, saved) = save(&fx, id, &settings).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let model_path = format!("/api/v1/robot-models/{id}");
    let (_, row) = send(&fx.app, "GET", &model_path, None).await;
    assert_eq!(row["body_mass_kg"], 150.0);
    assert_eq!(row["path_deviation_mm"], 500);

    body["body_mass_kg"] = json!(170.0);
    let (status, row) = send(&fx.app, "PUT", &model_path, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{row}");
    assert_eq!(row["body_mass_kg"], 170.0);
    assert_eq!(held(&fx, id).await, settings);
}

#[tokio::test]
async fn a_save_over_a_version_since_replaced_is_refused() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (id, body) = model(&fx, "version", 45).await;
    let put = |ms: u32, seen: Option<String>| {
        let (fx, path) = (&fx, path(id));
        async move {
            let body = json!({ "settings": { "panel": { "long_press_ms": ms } } });
            admin_request(&fx.app, "PUT", &path, Some(body), seen.as_deref()).await
        }
    };
    let read = admin_request(&fx.app, "GET", &path(id), None, None).await;
    let seen = read.etag().expect("etag");
    let first = put(6_000, Some(seen.clone())).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let second = put(7_000, Some(seen.clone())).await;
    assert_eq!(second.status, StatusCode::PRECONDITION_FAILED);
    assert_eq!(second.body["reason_code"], "resource.changed");
    assert_eq!(held(&fx, id).await["panel"]["long_press_ms"], 6_000);

    // The version is the model's: a save of either one is seen by the other.
    let model_path = format!("/api/v1/robot-models/{id}");
    let stale = admin_request(&fx.app, "PUT", &model_path, Some(body.clone()), Some(&seen)).await;
    assert_eq!(stale.status, StatusCode::PRECONDITION_FAILED);
    let current = first.etag().expect("etag");
    let model = admin_request(&fx.app, "PUT", &model_path, Some(body), Some(&current)).await;
    assert_eq!(model.status, StatusCode::OK, "{}", model.body);
    assert_eq!(
        put(7_000, Some(current)).await.status,
        StatusCode::PRECONDITION_FAILED
    );
    assert_eq!(put(7_000, model.etag()).await.status, StatusCode::OK);
}

/// Everything wrong with a body is in the one answer, whichever check finds it: a key
/// there is none of, another type, a number past its limit, values that do not go
/// together. Nothing of it is stored.
#[tokio::test]
async fn every_wrong_value_is_named_in_one_answer() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (id, _) = model(&fx, "wrong", 5).await;
    let before = json!({ "start_warning": { "warning_ms": 3_000 } });
    save(&fx, id, &before).await;
    let (status, answer) = save(
        &fx,
        id,
        &json!({
            "start_warning": { "warning_ms": 0, "standstill_ms": "ten" },
            "panel": { "colour": 1 },
            "docking": { "position_um": 5_000 },
            "battery_temperature": {
                "warning_c": 50, "danger_c": 51, "emergency_c": 60, "low_c": -10
            },
            "alarms": { "codes": [{ "code": "IMU_COMM_LOSS", "debounce_ms": 90_000 }] },
            "precise_drive": { "depart_urad": 87_266 },
        }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    let named: Vec<(String, String)> = [
        ("alarms.codes.debounce_ms", "out_of_range"),
        ("battery_temperature.danger_c", "conflicts"),
        ("docking", "conflicts"),
        ("precise_drive.depart_urad", "conflicts"),
        ("start_warning.standstill_ms", "out_of_range"),
        ("start_warning.warning_ms", "out_of_range"),
        ("unknown", "unsupported"),
    ]
    .map(|(path, reason)| (path.to_owned(), reason.to_owned()))
    .to_vec();
    assert_eq!(refused(&answer), named);
    let of = |path: &str| {
        let all = answer["refused"].as_array().unwrap();
        all.iter().find(|r| r["path"] == path).unwrap().clone()
    };
    assert_eq!(of("alarms.codes.debounce_ms")["code"], "IMU_COMM_LOSS");
    assert_eq!(of("unknown")["name"], "panel.colour");
    assert_eq!(answer["reason_code"], "robot_model.settings_refused");
    assert_eq!(answer["reason_params"]["count"], "7");
    assert_eq!(held(&fx, id).await, before, "nothing of it is stored");

    // A body that leaves the settings out is not one that sets nothing.
    for body in [json!({}), before.clone()] {
        let (status, err) = send(&fx.app, "PUT", &path(id), Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{err}");
    }
    let (_, answer) = save(&fx, id, &Value::Null).await;
    assert_eq!(
        refused(&answer),
        [("settings".to_owned(), "out_of_range".to_owned())]
    );
    assert_eq!(held(&fx, id).await, before);
}

/// What a robot would refuse of its alarms is refused at the save, by the same rule, and
/// nothing that came with it is stored.
#[tokio::test]
async fn an_alarm_is_set_only_as_a_robot_takes_it() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (id, _) = model(&fx, "alarms", 45).await;
    let before = json!({ "panel": { "long_press_ms": 6_000 } });
    save(&fx, id, &before).await;
    let with = |codes: Vec<Value>| json!({ "panel": { "long_press_ms": 7_000 }, "alarms": { "codes": codes } });
    let named = |answer: &Value| -> BTreeSet<(String, String, String)> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let refused = answer["refused"].as_array().unwrap().iter();
        let refused = refused.map(|r| (text(&r["code"]), text(&r["path"]), text(&r["reason"])));
        refused.collect()
    };

    let wrong = [
        // A stop lowered.
        (
            json!({ "code": "BATTERY_SOC_EMERGENCY", "grade": "Danger" }),
            &[("alarms.codes.grade", "stop_lowered")][..],
        ),
        // A pause lowered, made later and out of its limit: each value is named once.
        (
            json!({ "code": "LOCALIZATION_LOST", "grade": "Warning", "debounce_ms": 90_000 }),
            &[
                ("alarms.codes.grade", "safety_bound"),
                ("alarms.codes.debounce_ms", "out_of_range"),
            ],
        ),
        (
            json!({ "code": "BATTERY_TEMP_DANGER", "debounce_ms": 1 }),
            &[("alarms.codes.debounce_ms", "safety_bound")],
        ),
        // The brake and the safety sensors, whatever is set of them.
        (
            json!({ "code": "BRAKE_FAULT", "grade": "Emergency" }),
            &[("alarms.codes", "safety_bound")],
        ),
        (
            json!({ "code": "SAFETY_FIELD_SW_PROTECTIVE", "resume_hold_ms": 5_000 }),
            &[("alarms.codes", "safety_bound")],
        ),
        // A warning the robot ends its charge on.
        (
            json!({ "code": "BMS_CELL_OV_WARNING", "grade": "Caution" }),
            &[("alarms.codes.grade", "safety_bound")],
        ),
        (
            json!({ "code": "FLEET_LINK_LOST", "grade": "Emergency" }),
            &[("alarms.codes.grade", "out_of_range")],
        ),
        (
            json!({ "code": "NO_SUCH_ALARM", "grade": "Danger" }),
            &[("alarms.codes", "unknown_alarm")],
        ),
        (
            json!({ "code": "PIO_TIMEOUT", "grade": "Danger" }),
            &[("alarms.codes", "unknown_alarm")],
        ),
    ];
    let mut all = BTreeSet::new();
    for (alarm, why) in &wrong {
        let (status, answer) = save(&fx, id, &with(vec![alarm.clone()])).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{alarm}");
        let code = alarm["code"].as_str().unwrap();
        let why: BTreeSet<_> = why
            .iter()
            .map(|(path, reason)| (code.to_owned(), (*path).to_owned(), (*reason).to_owned()))
            .collect();
        assert_eq!(named(&answer), why, "{alarm}");
        assert_eq!(answer["refused"].as_array().unwrap().len(), why.len());
        all.extend(why);
    }
    let codes = wrong.iter().map(|(alarm, _)| alarm.clone()).collect();
    let (_, answer) = save(&fx, id, &with(codes)).await;
    assert_eq!(named(&answer), all, "all in one answer");
    assert_eq!(held(&fx, id).await, before, "nothing of it is stored");

    // Raised, and a pause made sooner or longer, goes through.
    let taken = with(vec![
        json!({ "code": "BATTERY_SOC_EMERGENCY", "grade": "Critical" }),
        json!({ "code": "LOCALIZATION_LOST", "stop": "immediate", "resume_hold_ms": 5_000 }),
    ]);
    let (status, saved) = save(&fx, id, &taken).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(held(&fx, id).await, taken);
}

/// Over the whole catalog: a grade the catalog offers is saved, and one it does not is
/// refused.
#[tokio::test]
async fn the_grades_the_alarm_catalog_offers_are_the_grades_that_are_saved() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (id, _) = model(&fx, "offered", 45).await;
    let (status, catalog) = send(&fx.app, "GET", "/api/v1/robot-alarm-catalog", None).await;
    assert_eq!(status, StatusCode::OK, "{catalog}");
    let listed = catalog["alarms"].as_array().unwrap();
    let known: Vec<&str> = listed.iter().map(|a| a["code"].as_str().unwrap()).collect();
    let raised = CATALOG.iter().filter(|spec| spec.clears != Clears::Retired);
    assert_eq!(known, raised.map(|spec| spec.name).collect::<Vec<_>>());

    for grade in ["Caution", "Warning", "Danger", "Emergency", "Critical"] {
        let offered: BTreeSet<&str> = listed
            .iter()
            .filter(|alarm| {
                let choices = alarm["choices"].as_array().unwrap();
                choices.iter().any(|choice| choice["grade"] == grade)
            })
            .map(|alarm| alarm["code"].as_str().unwrap())
            .collect();
        let all: BTreeSet<&str> = CATALOG.iter().map(|spec| spec.name).collect();
        let graded = |codes: &BTreeSet<&str>| {
            let codes: Vec<Value> = codes
                .iter()
                .map(|code| json!({ "code": code, "grade": grade }))
                .collect();
            json!({ "alarms": { "codes": codes } })
        };
        let (status, answer) = save(&fx, id, &graded(&all)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{grade}");
        let refused: BTreeSet<&str> = answer["refused"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["code"].as_str().unwrap())
            .collect();
        let left_out: BTreeSet<&str> = all.difference(&offered).copied().collect();
        assert_eq!(refused, left_out, "{grade}");

        let (status, saved) = save(&fx, id, &graded(&offered)).await;
        assert_eq!(status, StatusCode::OK, "{grade}: {saved}");
        assert_eq!(held(&fx, id).await, graded(&offered), "{grade}");
    }
}

/// The departure angle and the heading deviation are saved apart, and neither save may
/// leave them crossed: the fleet would leave the precise drive out, unseen here.
#[tokio::test]
async fn the_heading_deviation_is_not_narrowed_under_the_departure_angle() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (id, mut body) = model(&fx, "departure", 10).await;
    let settings = json!({ "precise_drive": { "depart_urad": 87_266 } });
    let (status, saved) = save(&fx, id, &settings).await;
    assert_eq!(status, StatusCode::OK, "{saved}");

    let model_path = format!("/api/v1/robot-models/{id}");
    body["heading_deviation_deg"] = json!(5);
    body["body_mass_kg"] = json!(200.0);
    let (status, answer) = send(&fx.app, "PUT", &model_path, Some(body.clone())).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(
        answer["reason_code"],
        "robot_model.heading_deviation_within_departure"
    );
    assert_eq!(
        answer["reason_params"],
        json!({ "depart": "5.0", "least": "6" })
    );
    let (_, row) = send(&fx.app, "GET", &model_path, None).await;
    assert_eq!(row["heading_deviation_deg"], 10, "nothing of it is stored");
    assert_eq!(row["body_mass_kg"], 150.0);

    // Wide enough, or no limit at all, goes through.
    for heading in [json!(6), Value::Null] {
        body["heading_deviation_deg"] = heading;
        let (status, row) = send(&fx.app, "PUT", &model_path, Some(body.clone())).await;
        assert_eq!(status, StatusCode::OK, "{row}");
    }
    // Entered again, it is judged again.
    body["heading_deviation_deg"] = json!(4);
    let (status, _) = send(&fx.app, "PUT", &model_path, Some(body)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn an_administrator_sets_them_and_everyone_reads_them() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (id, _) = model(&fx, "roles", 45).await;
    for (role, allowed) in [("Operator", false), ("Manager", false), ("Developer", true)] {
        let token = common::role_token(&fx, &role.to_lowercase(), role).await;
        let opts = || common::Opts {
            token: Some(&token),
            ..common::Opts::default()
        };
        let read = common::request(&fx.app, "GET", &path(id), None, opts()).await;
        assert_eq!(read.status, StatusCode::OK, "{role}");
        let body = json!({ "settings": { "braking": { "without_regen": true } } });
        let saved = common::request(&fx.app, "PUT", &path(id), Some(body), opts()).await;
        let expected = if allowed {
            StatusCode::OK
        } else {
            StatusCode::FORBIDDEN
        };
        assert_eq!(saved.status, expected, "{role}: {}", saved.body);
    }
}

/// The roster carries what each robot's model sets, and nothing for one that sets
/// nothing. A value this build does not read, as a newer server may have stored, does
/// not cost the robot the rest or the solution its roster.
#[tokio::test]
async fn the_roster_carries_what_each_robots_model_sets() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (sets, _) = model(&fx, "roster-sets", 45).await;
    let (bare, _) = model(&fx, "roster-bare", 45).await;
    let (status, saved) = save(
        &fx,
        sets,
        &json!({ "start_up": { "first_pose_timeout_ms": 60_000 } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let mut assigned = Vec::new();
    for (model, tag) in [(sets, "a"), (bare, "b")] {
        let body = json!({ "model_id": model, "serial_number": common::name(tag) });
        let (status, robot) = send(&fx.app, "POST", "/api/v1/robot-instances", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{robot}");
        assigned.push(json!({ "model_id": model, "instances": [robot["id"]] }));
    }
    let map: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(common::name("map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let solution: Uuid = sqlx::query_scalar(
        "INSERT INTO solutions (name, map_id, robot_assignments) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(common::name("sol"))
    .bind(map)
    .bind(json!(assigned))
    .fetch_one(&fx.pool)
    .await
    .unwrap();

    let settings = |roster: Vec<probe_proto::fleet::RobotConfig>, model: Uuid| {
        let robot = roster
            .into_iter()
            .find(|robot| robot.model_id == model.to_string());
        robot.expect("declared").settings
    };
    let roster = own_roster(&fx.pool, solution).await.unwrap().unwrap();
    assert_eq!(settings(roster.clone(), bare), None);
    let start_up = settings(roster, sets).expect("set").start_up.expect("set");
    assert_eq!(start_up.first_pose_timeout_ms, Some(60_000));

    sqlx::query(
        "UPDATE robot_models
            SET robot_settings = robot_settings || '{\"newer\": {\"value\": 1}}' WHERE id = $1",
    )
    .bind(sets)
    .execute(&fx.pool)
    .await
    .unwrap();
    let roster = own_roster(&fx.pool, solution).await.unwrap().unwrap();
    assert!(settings(roster, sets).expect("set").start_up.is_some());
    assert_eq!(
        held(&fx, sets).await,
        json!({ "start_up": { "first_pose_timeout_ms": 60_000 } })
    );
}

/// A heading deviation without a distance is no limit: the fleet hands a model's limits over
/// only when it has both, so no departure angle can be too wide for it. It is judged by the
/// save that adds the distance.
#[tokio::test]
async fn a_heading_deviation_is_judged_once_its_distance_makes_it_a_limit() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (id, mut body) = model(&fx, "heading-only", 1).await;
    let uri = format!("/api/v1/robot-models/{id}");
    body["path_deviation_mm"] = Value::Null;
    let (status, row) = send(&fx.app, "PUT", &uri, Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK, "{row}");
    let wide = json!({ "precise_drive": { "depart_urad": 87_266 } });
    let (status, answer) = save(&fx, id, &wide).await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    body["path_deviation_mm"] = json!(500);
    let (status, row) = send(&fx.app, "PUT", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{row}");
    assert_eq!(
        row["reason_code"],
        "robot_model.heading_deviation_within_departure"
    );
}

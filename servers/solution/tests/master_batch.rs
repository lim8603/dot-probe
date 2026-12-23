//! Master-data contracts (ADR-066): robot model envelope, kind, drive and
//! payload slots with the field-value suggestions; all-or-nothing batch creation
//! of robot, equipment and tracked payload instances with the default serial
//! prefix; user contact, manual lock, password change and activity lanes.
//!
//! Skips when `TEST_DATABASE_URL` is unset, like every other suite here.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use axum::Router;
use axum::http::StatusCode;
use common::{Fixture, Opts};
use serde_json::{Value, json};

async fn create_model(app: &Router, body: Value) -> Value {
    let (status, created) = common::send(app, "POST", "/api/v1/robot-models", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn robot_model_carries_envelope_kind_and_slots_and_suggests_field_values() {
    let Some(Fixture { app, .. }) = common::fixture().await else {
        return;
    };
    let battery = common::name("li-ion");
    let created = create_model(
        &app,
        json!({
            "name": common::name("model"),
            "robot_type": "AMR",
            "width_mm": 900, "depth_mm": 600, "height_mm": 350,
            "max_payload_kg": 150.0,
            "battery": format!("  {battery}  "),
            "comm": "Wi-Fi 6",
            "multi_load": true,
            "payload_slots": { "rows": 1, "cols": 2, "levels": 1,
                "cells": [ { "id": "A1", "row": 0, "col": 0, "level": 0 },
                           { "id": "A2", "row": 0, "col": 1, "level": 0 } ] }
        }),
    )
    .await;
    // Defaults and tidy-up: kind falls back to amr, free text is trimmed.
    assert_eq!(created["robot_kind"], "amr");
    assert_eq!(created["multi_load"], true);
    assert_eq!(created["battery"], battery);
    assert_eq!(
        created["payload_slots"]["cells"].as_array().unwrap().len(),
        2
    );
    assert_eq!(created["width_mm"], 900);

    // A slot array whose cells leave the declared grid is a 422, as is a kind
    // outside the list or a non-positive dimension.
    for bad in [
        json!({ "name": common::name("bad"), "robot_type": "AMR",
                "payload_slots": { "rows": 1, "cols": 1, "levels": 1,
                    "cells": [ { "id": "B1", "row": 1, "col": 0, "level": 0 } ] } }),
        json!({ "name": common::name("bad"), "robot_type": "ARM", "robot_kind": "flying" }),
        json!({ "name": common::name("bad"), "robot_type": "AMR", "width_mm": 0 }),
        // A fixed kind has no drive; a mobile kind only its family's drives.
        json!({ "name": common::name("bad"), "robot_kind": "cobot", "drive": "differential" }),
        json!({ "name": common::name("bad"), "robot_kind": "amr", "drive": "bipedal" }),
        // Two slots with multi-load off is a slip.
        json!({ "name": common::name("bad"), "robot_kind": "amr",
                "payload_slots": { "rows": 1, "cols": 2, "levels": 1,
                    "cells": [ { "id": "A1", "row": 0, "col": 0, "level": 0 },
                               { "id": "A2", "row": 0, "col": 1, "level": 0 } ] } }),
    ] {
        let (status, body) = common::send(&app, "POST", "/api/v1/robot-models", Some(bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    // A fixed robot: no slots at all, no drive, and its kind filters. A mobile
    // kind stores its drive; `robot_type` is optional.
    let fixed = create_model(
        &app,
        json!({ "name": common::name("cobot"), "robot_kind": "cobot" }),
    )
    .await;
    assert_eq!(fixed["payload_slots"]["cells"], json!([]));
    assert_eq!(fixed["drive"], Value::Null);
    assert_eq!(fixed["robot_type"], Value::Null);
    let mecanum = create_model(
        &app,
        json!({ "name": common::name("mecanum"), "robot_kind": "agv", "drive": "mecanum" }),
    )
    .await;
    assert_eq!(mecanum["drive"], "mecanum");
    assert_eq!(mecanum["multi_load"], false);

    // The catalogue the form is built from: seven kinds with their drive sets.
    let (status, catalog) = common::send(&app, "GET", "/api/v1/robot-catalog", None).await;
    assert_eq!(status, StatusCode::OK, "{catalog}");
    let kinds = catalog["kinds"].as_array().unwrap();
    assert_eq!(kinds.len(), 7);
    let by_id = |id: &str| kinds.iter().find(|k| k["id"] == id).unwrap().clone();
    assert_eq!(
        by_id("agv")["drives"],
        json!(["differential", "steering", "mecanum", "omni"])
    );
    assert_eq!(by_id("cobot")["drives"], json!([]));
    assert_eq!(by_id("cobot")["family"], "fixed");
    assert_eq!(by_id("humanoid")["drives"], json!(["bipedal"]));
    assert!(catalog["batteries"].as_array().unwrap().len() >= 4);
    assert!(
        catalog["comms"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "Wi-Fi 7")
    );
    let (status, page) = common::send(
        &app,
        "GET",
        &format!(
            "/api/v1/robot-models?filter[robot_kind]=cobot&filter[name]={}",
            fixed["name"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 1);

    // The suggestion list is the distinct values the site has typed.
    let (status, values) = common::send(
        &app,
        "GET",
        "/api/v1/robot-models/field-values/battery",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        values
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == &json!(battery)),
        "{values}"
    );
    let (status, _) =
        common::send(&app, "GET", "/api/v1/robot-models/field-values/name", None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "only the free-vocabulary columns suggest"
    );
}

#[tokio::test]
async fn robot_instances_batch_is_all_or_nothing() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let model = create_model(
        &app,
        json!({ "name": common::name("batch-model"), "robot_type": "AMR" }),
    )
    .await;
    let prefix = format!("{}-", common::name("amr"));

    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/robot-instances/batch",
        Some(
            json!({ "model_id": model["id"], "serial_prefix": prefix, "start_no": 8,
                     "count": 3, "digits": 3 }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let serials: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["serial_number"].as_str().unwrap())
        .collect();
    assert_eq!(
        serials,
        [
            format!("{prefix}008"),
            format!("{prefix}009"),
            format!("{prefix}010")
        ]
    );

    // Overlapping the existing run: 409 naming the taken serials, and the
    // non-colliding ones are *not* created either.
    let before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM robot_instances WHERE model_id = $1::uuid")
            .bind(model["id"].as_str().unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/robot-instances/batch",
        Some(
            json!({ "model_id": model["id"], "serial_prefix": prefix, "start_no": 10,
                     "count": 2, "digits": 3 }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["reason_code"], "batch.serials_taken", "{body}");
    assert!(
        body["reason_params"]["serials"]
            .as_str()
            .unwrap_or_default()
            .contains(&format!("{prefix}010")),
        "{body}"
    );
    let after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM robot_instances WHERE model_id = $1::uuid")
            .bind(model["id"].as_str().unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(before, after, "a refused batch creates nothing");

    // A zero count or an unknown model is a 422. A missing prefix is not: it falls
    // back to the solution setting (`a_batch_without_a_prefix_uses_the_solution_setting`).
    for bad in [
        json!({ "model_id": model["id"], "serial_prefix": prefix, "start_no": 1, "count": 0 }),
        json!({ "model_id": uuid::Uuid::nil(), "serial_prefix": prefix, "start_no": 1, "count": 1 }),
    ] {
        let (status, body) =
            common::send(&app, "POST", "/api/v1/robot-instances/batch", Some(bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
}

#[tokio::test]
async fn equipments_batch_names_units_from_a_prefix() {
    let Some(Fixture { app, .. }) = common::fixture().await else {
        return;
    };
    let (status, kind) = common::send(
        &app,
        "POST",
        "/api/v1/equipment-types",
        Some(
            json!({ "name": common::name("conveyor-type"), "kind": "Conveyor",
                     "width_mm": 3000, "depth_mm": 600,
                     "ports": { "rows": 1, "cols": 2, "levels": 1,
                        "cells": [ { "id": "A1", "row": 0, "col": 0, "level": 0 },
                                   { "id": "A2", "row": 0, "col": 1, "level": 0 } ] } }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{kind}");
    assert_eq!(kind["ports"]["cells"].as_array().unwrap().len(), 2);
    // Envelope: per-axis columns, an unset axis reads as null; a non-positive axis
    // is a 422 like the robot model's.
    assert_eq!(kind["width_mm"], 3000);
    assert_eq!(kind["depth_mm"], 600);
    assert!(kind["height_mm"].is_null());
    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({ "name": common::name("bad-type"), "kind": "Conveyor", "height_mm": 0 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let prefix = format!("{}-", common::name("cv"));
    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/equipments/batch",
        Some(json!({ "type_id": kind["id"], "serial_prefix": prefix, "start_no": 1, "count": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let rows = body.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["name"], format!("{prefix}1"));
    assert_eq!(rows[1]["type_name"], kind["name"]);
    assert_eq!(rows[1]["placed"], false);

    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/equipments/batch",
        Some(json!({ "type_id": kind["id"], "serial_prefix": prefix, "start_no": 2, "count": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

#[tokio::test]
async fn payload_instances_batch_requires_a_tracked_type() {
    let Some(Fixture { app, .. }) = common::fixture().await else {
        return;
    };
    let (status, untracked) = common::send(
        &app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": common::name("pallet"), "instance_tracking": false })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{untracked}");
    let prefix = format!("{}-", common::name("plt"));
    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/payload-instances/batch",
        Some(json!({ "payload_id": untracked["id"], "serial_prefix": prefix, "start_no": 1, "count": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let (status, tracked) = common::send(
        &app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": common::name("foup"), "instance_tracking": true })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{tracked}");
    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/payload-instances/batch",
        Some(
            json!({ "payload_id": tracked["id"], "serial_prefix": prefix, "start_no": 1,
                     "count": 2, "max_usage": 500 }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let rows = body.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["state"], "Active");
    assert_eq!(rows[0]["max_usage"], 500);
}

async fn login(app: &Router, username: &str, password: &str) -> common::Reply {
    common::request(
        app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": password })),
        Opts::default(),
    )
    .await
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn users_contact_lock_password_and_activity_lanes() {
    let Some(Fixture { app, .. }) = common::fixture().await else {
        return;
    };
    let username = common::name("op");
    let (status, user) = common::send(
        &app,
        "POST",
        "/api/v1/users",
        Some(
            json!({ "username": username, "password": "Op3rator!pass", "role": "Operator",
                     "contact": " ext. 4021 " }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{user}");
    assert_eq!(user["contact"], "ext. 4021");
    let id = user["id"].as_str().unwrap().to_owned();

    // Login works, and lands in the account's own history as `login`.
    assert_eq!(
        login(&app, &username, "Op3rator!pass").await.status,
        StatusCode::OK
    );

    // A manual lock refuses login; the unlock restores it.
    let locked = common::admin_request(
        &app,
        "PUT",
        &format!("/api/v1/users/{id}/lock"),
        Some(json!({ "locked": true })),
        None,
    )
    .await;
    assert_eq!(locked.status, StatusCode::OK, "{:?}", locked.body);
    assert!(locked.body["locked_until"].is_string());
    assert_eq!(
        login(&app, &username, "Op3rator!pass").await.status,
        StatusCode::LOCKED
    );
    let unlocked = common::admin_request(
        &app,
        "PUT",
        &format!("/api/v1/users/{id}/lock"),
        Some(json!({ "locked": false })),
        None,
    )
    .await;
    assert_eq!(unlocked.status, StatusCode::OK);
    assert!(unlocked.body["locked_until"].is_null());

    // The administrator sets a new password — no mail involved.
    let changed = common::admin_request(
        &app,
        "PUT",
        &format!("/api/v1/users/{id}/password"),
        Some(json!({ "password": "N3w!password-ok" })),
        None,
    )
    .await;
    assert_eq!(changed.status, StatusCode::NO_CONTENT, "{:?}", changed.body);
    assert_eq!(
        login(&app, &username, "Op3rator!pass").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login(&app, &username, "N3w!password-ok").await.status,
        StatusCode::OK
    );

    // A role change on the account is a `permission` row in *the admin's*
    // history (the actor), and the plain update keeps `contact`.
    let fetched =
        common::admin_request(&app, "GET", &format!("/api/v1/users/{id}"), None, None).await;
    let etag = fetched.headers["etag"].to_str().unwrap().to_owned();
    let promoted = common::admin_request(
        &app,
        "PUT",
        &format!("/api/v1/users/{id}"),
        Some(json!({ "username": username, "role": "Manager", "contact": "ext. 4021" })),
        Some(&etag),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{:?}", promoted.body);
    assert_eq!(promoted.body["contact"], "ext. 4021");

    // The operator's own lanes: its logins (successful and failed), no actions.
    let (status, page) = common::send(
        &app,
        "GET",
        &format!("/api/v1/users/{id}/activities?kind=login"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page["total"].as_i64().unwrap() >= 3, "{page}");
    assert!(
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["kind"] == "login")
    );
    let (_, actions) = common::send(
        &app,
        "GET",
        &format!("/api/v1/users/{id}/activities?kind=action"),
        None,
    )
    .await;
    assert_eq!(actions["total"], 0, "{actions}");
    let (status, _) = common::send(
        &app,
        "GET",
        &format!("/api/v1/users/{id}/activities?kind=mail"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The administrator's history shows the promotion as a permission row.
    let token = common::auth_token().await;
    let me = common::request(
        &app,
        "GET",
        "/api/v1/auth/me",
        None,
        Opts {
            token: Some(&token),
            ..Opts::default()
        },
    )
    .await;
    let admin_id = me.body["user_id"].as_str().unwrap().to_owned();
    let (status, perms) = common::send(
        &app,
        "GET",
        &format!("/api/v1/users/{admin_id}/activities?kind=permission&page_size=5"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{perms}");
    assert!(
        perms["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["target_id"] == user["id"] && r["detail"]["role"] == "Manager"),
        "{perms}"
    );
}

/// A payload type carries outer dimensions and two **closed** vocabularies.
///
/// Handling and identification are codes: a value outside the set is refused at the
/// request, and neither is suggested back (`field-values` answers `material`, not
/// these). Dimensions must be positive, as must a robot model's `reach_mm` and
/// `turning_radius_mm`. See ADR-074.
#[tokio::test]
async fn payload_dimensions_handling_label_rule_and_field_values() {
    let Some(Fixture { app, .. }) = common::fixture().await else {
        return;
    };
    let (status, created) = common::send(
        &app,
        "POST",
        "/api/v1/payloads",
        Some(json!({
            "name": common::name("tote"), "length_mm": 400, "width_mm": 300, "height_mm": 150,
            "weight_kg": 5.0, "handling": "standard_single", "label_rule": "qr"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["length_mm"], 400);
    assert_eq!(created["handling"], "standard_single");
    assert_eq!(created["label_rule"], "qr");

    // A label string is not a code — the enum refuses it before the database does.
    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": common::name("free"), "label_rule": "QR label, top left" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": common::name("bad"), "width_mm": 0 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let (status, values) =
        common::send(&app, "GET", "/api/v1/payloads/field-values/material", None).await;
    assert_eq!(status, StatusCode::OK, "{values}");
    assert!(values.is_array(), "{values}");
    for closed in ["handling", "label_rule", "name"] {
        let (status, _) = common::send(
            &app,
            "GET",
            &format!("/api/v1/payloads/field-values/{closed}"),
            None,
        )
        .await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{closed} is not a suggested field"
        );
    }

    let model = create_model(
        &app,
        json!({ "name": common::name("arm"), "robot_type": "cobot", "robot_kind": "manipulator", "reach_mm": 1200 }),
    )
    .await;
    assert_eq!(model["reach_mm"], 1200);
    // A steering model's turning radius is stored the same way.
    let truck = create_model(
        &app,
        json!({ "name": common::name("truck"), "robot_kind": "amr", "drive": "steering", "turning_radius_mm": 1500 }),
    )
    .await;
    assert_eq!(truck["turning_radius_mm"], 1500);
    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({ "name": common::name("truck0"), "turning_radius_mm": 0 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = common::send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({ "name": common::name("arm0"), "robot_type": "cobot", "reach_mm": -1 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    // The battery cycle is answered by field name, not by the database's constraint.
    for field in ["runtime_min", "charge_time_min"] {
        let (status, body) = common::send(
            &app,
            "POST",
            "/api/v1/robot-models",
            Some(json!({ "name": common::name("cycle0"), field: 0 })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(
            body.to_string()
                .contains(&format!("{field} must be positive")),
            "{body}"
        );
    }
}

/// A batch without `serial_prefix` takes the solution-wide default.
///
/// The default is a setting an Administrator edits, only known keys with a usable
/// value are accepted, and a model's own prefix outranks the setting.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn a_batch_without_a_prefix_uses_the_solution_setting() {
    let Some(Fixture { app, .. }) = common::fixture().await else {
        return;
    };
    let model = create_model(
        &app,
        json!({ "name": common::name("model"), "robot_type": "AMR" }),
    )
    .await;
    let model_id = model["id"].as_str().unwrap();

    // The seeded default is listed, and an Administrator can change it.
    let (status, all) = common::send(&app, "GET", "/api/v1/settings", None).await;
    assert_eq!(status, StatusCode::OK, "{all}");
    let keys: Vec<&str> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["key"].as_str().unwrap())
        .collect();
    assert!(keys.contains(&"batch.default_prefix.robot"), "{keys:?}");

    let prefix = common::name("dflt-");
    let (status, set) = common::send(
        &app,
        "PUT",
        "/api/v1/settings/batch.default_prefix.robot",
        Some(json!({ "value": format!(" {prefix} ") })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{set}");
    assert_eq!(set["value"], prefix, "the value is trimmed");

    // No prefix in the body → the setting names the serials.
    let (status, rows) = common::send(
        &app,
        "POST",
        "/api/v1/robot-instances/batch",
        Some(json!({ "model_id": model_id, "start_no": 7, "count": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{rows}");
    let serials: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["serial_number"].as_str().unwrap())
        .collect();
    assert_eq!(serials, [format!("{prefix}7"), format!("{prefix}8")]);
    // The rows come back through the view: unplaced, no software yet.
    assert_eq!(rows[0]["placements"], json!([]));
    assert_eq!(rows[0]["software"], json!([]));

    // Unknown key = 404, a blank or non-string value = 422.
    let (status, _) = common::send(
        &app,
        "PUT",
        "/api/v1/settings/batch.default_prefix.spaceship",
        Some(json!({ "value": "X-" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for bad in [json!({ "value": "   " }), json!({ "value": 3 })] {
        let (status, body) = common::send(
            &app,
            "PUT",
            "/api/v1/settings/batch.default_prefix.robot",
            Some(bad),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    // Put the default back so sibling suites see the seeded value.
    let (status, _) = common::send(
        &app,
        "PUT",
        "/api/v1/settings/batch.default_prefix.robot",
        Some(json!({ "value": "RBT-" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // A model's own prefix sits between the body and the setting: model > setting,
    // and a prefix in the body still wins.
    let own = common::name("mdl-");
    let branded = create_model(
        &app,
        json!({ "name": common::name("branded"), "serial_prefix": format!(" {own} ") }),
    )
    .await;
    assert_eq!(
        branded["serial_prefix"], own,
        "trimmed like the other labels"
    );
    let (status, rows) = common::send(
        &app,
        "POST",
        "/api/v1/robot-instances/batch",
        Some(json!({ "model_id": branded["id"], "start_no": 1, "count": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{rows}");
    assert_eq!(rows[0]["serial_number"], format!("{own}1"));
    let typed = common::name("typed-");
    let (status, rows) = common::send(
        &app,
        "POST",
        "/api/v1/robot-instances/batch",
        Some(
            json!({ "model_id": branded["id"], "serial_prefix": typed, "start_no": 1, "count": 1 }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{rows}");
    assert_eq!(rows[0]["serial_number"], format!("{typed}1"));
}

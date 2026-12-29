//! Drive limits in the master data (ADR-099): a robot model's tuned profile and
//! body facts, site-made payload tags, the numbers a payload pins, and the
//! (robot model × payload) overrides — each stored only in the shape and within
//! the bounds the motion kernel accepts.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{fixture, router, send};

async fn create(app: &axum::Router, path: &str, body: Value) -> Value {
    let (status, created) = send(app, "POST", path, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created
}

fn id(row: &Value) -> &str {
    row["id"].as_str().unwrap()
}

#[tokio::test]
async fn a_robot_model_keeps_its_tuned_profile_and_body_facts() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let name = common::name("drive-amr");
    let model = create(
        &app,
        "/api/v1/robot-models",
        json!({
            "name": name,
            "drive_profile": { "speed_mps": 1.2, "accel_mps2": 0.6 },
            "body_mass_kg": 180.0,
            "support_width_mm": 520,
            "deck_height_mm": 0,
            "body_cog_height_mm": 210
        }),
    )
    .await;
    assert_eq!(
        model["drive_profile"],
        json!({ "speed_mps": 1.2, "accel_mps2": 0.6 }),
        "only entered axes are stored"
    );
    assert_eq!(model["body_mass_kg"], 180.0);
    assert_eq!(model["deck_height_mm"], 0);

    let path = format!("/api/v1/robot-models/{}", id(&model));
    for (body, field) in [
        (
            json!({ "drive_profile": { "accel_mps2": 0.0 } }),
            "accel_mps2",
        ),
        (json!({ "drive_profile": { "speed": 1.0 } }), "speed"),
        (json!({ "body_mass_kg": 0.0 }), "body_mass_kg"),
        (json!({ "support_width_mm": 0 }), "support_width_mm"),
        (json!({ "deck_height_mm": -1 }), "deck_height_mm"),
    ] {
        let mut full = body.clone();
        full["name"] = json!(name);
        let (status, err) = send(&app, "PUT", &path, Some(full)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {err}");
        assert!(err.to_string().contains(field), "{body}: {err}");
    }

    // A whole-row replace without the profile leaves the model untuned.
    let (status, replaced) = send(&app, "PUT", &path, Some(json!({ "name": name }))).await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(replaced["drive_profile"], json!({}));
    assert_eq!(replaced["body_mass_kg"], Value::Null);
}

#[tokio::test]
async fn a_tag_carries_presets_and_stays_while_a_payload_carries_it() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let tag_name = common::name("liquid");
    let tag = create(
        &app,
        "/api/v1/payload-tags",
        json!({
            "name": format!("  {tag_name} "),
            "drive_limits": {
                "limits": { "accel_mps2": 0.3, "jerk_mps3": 0.5 },
                "bands": [{ "low_mps": 0.4, "high_mps": 0.6, "min_accel_mps2": 0.5 }]
            },
            "friction": 0.4
        }),
    )
    .await;
    assert_eq!(tag["name"], json!(tag_name), "the name is trimmed");
    assert_eq!(tag["drive_limits"]["limits"]["jerk_mps3"], 0.5);
    assert_eq!(tag["drive_limits"]["bands"][0]["min_accel_mps2"], 0.5);
    assert_eq!(tag["payload_count"], 0);

    for (body, expected) in [
        (json!({ "name": tag_name }), StatusCode::CONFLICT),
        (json!({ "name": " " }), StatusCode::UNPROCESSABLE_ENTITY),
        (
            json!({ "name": common::name("t"), "friction": 0.0 }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "name": common::name("t"),
                    "drive_limits": { "bands": [{ "low_mps": 0.6, "high_mps": 0.4, "min_accel_mps2": 0.5 }] } }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, err) = send(&app, "POST", "/api/v1/payload-tags", Some(body.clone())).await;
        assert_eq!(status, expected, "{body}: {err}");
    }

    let payload = create(
        &app,
        "/api/v1/payloads",
        json!({ "name": common::name("tank"), "tag_ids": [tag["id"], tag["id"]] }),
    )
    .await;
    assert_eq!(payload["tag_ids"], json!([tag["id"]]), "repeats collapse");

    let tag_path = format!("/api/v1/payload-tags/{}", id(&tag));
    let (_, carried) = send(&app, "GET", &tag_path, None).await;
    assert_eq!(carried["payload_count"], 1);
    let (status, err) = send(&app, "DELETE", &tag_path, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{err}");

    // Dropping the tag from the payload frees it.
    let (status, untagged) = send(
        &app,
        "PUT",
        &format!("/api/v1/payloads/{}", id(&payload)),
        Some(json!({ "name": payload["name"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{untagged}");
    assert_eq!(untagged["tag_ids"], json!([]));
    let (status, _) = send(&app, "DELETE", &tag_path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn a_payload_pins_limits_and_a_centre_of_gravity_within_bounds() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let name = common::name("glass");
    let payload = create(
        &app,
        "/api/v1/payloads",
        json!({
            "name": name,
            "height_mm": 800,
            "cog_height_mm": 300,
            "drive_limits": { "limits": { "speed_mps": 0.8 } }
        }),
    )
    .await;
    assert_eq!(payload["drive_limits"]["limits"]["speed_mps"], 0.8);
    assert_eq!(payload["cog_height_mm"], 300);

    let path = format!("/api/v1/payloads/{}", id(&payload));
    for body in [
        json!({ "name": name, "height_mm": 800, "cog_height_mm": 900 }),
        json!({ "name": name, "cog_height_mm": 0 }),
        json!({ "name": name, "drive_limits": { "limits": { "speed_mps": -1.0 } } }),
        json!({ "name": name, "drive_limits": { "limit": { "speed_mps": 1.0 } } }),
        json!({ "name": name, "tag_ids": [Uuid::new_v4()] }),
    ] {
        let (status, err) = send(&app, "PUT", &path, Some(body.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {err}");
    }
    // A refused write changed nothing.
    let (_, kept) = send(&app, "GET", &path, None).await;
    assert_eq!(kept["drive_limits"]["limits"]["speed_mps"], 0.8);
}

#[tokio::test]
async fn a_robot_model_overrides_limits_for_one_payload() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let model = create(
        &app,
        "/api/v1/robot-models",
        json!({ "name": common::name("pair-amr") }),
    )
    .await;
    let payload = create(
        &app,
        "/api/v1/payloads",
        json!({ "name": common::name("roll") }),
    )
    .await;
    let list = format!("/api/v1/robot-models/{}/payload-limits", id(&model));
    let pair = format!("{list}/{}", id(&payload));

    let (status, row) = send(
        &app,
        "PUT",
        &pair,
        Some(json!({ "drive_limits": { "limits": { "accel_mps2": 0.8 } } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{row}");
    assert_eq!(row["drive_limits"]["limits"]["accel_mps2"], 0.8);

    // Put again replaces.
    let (status, row) = send(
        &app,
        "PUT",
        &pair,
        Some(json!({ "drive_limits": { "limits": { "decel_mps2": 0.9 } } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{row}");
    assert_eq!(row["drive_limits"]["limits"]["accel_mps2"], Value::Null);

    let (status, rows) = send(&app, "GET", &list, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rows.as_array().unwrap().len(), 1);

    let (status, err) = send(
        &app,
        "PUT",
        &pair,
        Some(json!({ "drive_limits": { "limits": { "decel_mps2": 0.0 } } })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{err}");
    for path in [
        format!("{list}/{}", Uuid::new_v4()),
        format!(
            "/api/v1/robot-models/{}/payload-limits/{}",
            Uuid::new_v4(),
            id(&payload)
        ),
    ] {
        let (status, _) = send(&app, "PUT", &path, Some(json!({ "drive_limits": {} }))).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }

    // A delete over a version since replaced leaves the newer one in place.
    let seen = common::admin_request(
        &app,
        "PUT",
        &pair,
        Some(json!({ "drive_limits": { "limits": { "decel_mps2": 0.9 } } })),
        None,
    )
    .await;
    let stale = seen.etag().expect("etag");
    let newer = common::admin_request(
        &app,
        "PUT",
        &pair,
        Some(json!({ "drive_limits": { "limits": { "decel_mps2": 0.7 } } })),
        None,
    )
    .await;
    assert_ne!(newer.etag().expect("etag"), stale);
    let refused = common::admin_request(&app, "DELETE", &pair, None, Some(&stale)).await;
    assert_eq!(refused.status, StatusCode::PRECONDITION_FAILED);
    let (_, rows) = send(&app, "GET", &list, None).await;
    assert_eq!(rows[0]["drive_limits"]["limits"]["decel_mps2"], 0.7);
    let current = newer.etag().expect("etag");
    let gone = common::admin_request(&app, "DELETE", &pair, None, Some(&current)).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    send(&app, "PUT", &pair, Some(json!({ "drive_limits": {} }))).await;

    let (status, _) = send(&app, "DELETE", &pair, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&app, "DELETE", &pair, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Deleting the payload takes its overrides with it.
    send(&app, "PUT", &pair, Some(json!({ "drive_limits": {} }))).await;
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/payloads/{}", id(&payload)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, rows) = send(&app, "GET", &list, None).await;
    assert_eq!(rows, json!([]));
}

/// What a fleet is handed to drive by: the payloads the solution declares,
/// each tag's presets written out, and each robot model's tuning, body, deck
/// and pair overrides, payloads named by name.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn a_fleet_is_handed_the_declared_payloads_and_each_models_drive_facts() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let tag = create(
        app,
        "/api/v1/payload-tags",
        json!({
            "name": common::name("sloshing"),
            "drive_limits": { "limits": { "speed_mps": 0.6 } },
            "friction": 0.4
        }),
    )
    .await;
    let declared_name = common::name("drum");
    let declared = create(
        app,
        "/api/v1/payloads",
        json!({
            "name": declared_name,
            "weight_kg": 80.0,
            "drive_limits": {
                "limits": { "accel_mps2": 0.5 },
                "bands": [{ "low_mps": 0.3, "high_mps": 0.45, "min_accel_mps2": 0.4 }]
            },
            "tag_ids": [tag["id"]]
        }),
    )
    .await;
    let other = create(
        app,
        "/api/v1/payloads",
        json!({ "name": common::name("not-declared") }),
    )
    .await;
    let model = create(
        app,
        "/api/v1/robot-models",
        json!({
            "name": common::name("drive-fleet-amr"),
            "drive_profile": { "speed_mps": 1.4 },
            "body_mass_kg": 150.0,
            "support_width_mm": 520,
            "deck_height_mm": 310,
            "body_cog_height_mm": 240,
            "stability_margin": 0.6,
            "max_payload_kg": 300.0,
            "multi_load": true,
            "payload_slots": {
                "rows": 1, "cols": 2, "levels": 1,
                "cells": [
                    { "id": "A1", "row": 0, "col": 0, "level": 0, "payload_ids": [declared["id"]],
                      "body_offset": { "x_mm": 350, "y_mm": -20, "z_mm": 620 },
                      "transfer_mrad": [1_571, -1_571] },
                    { "id": "A2", "row": 0, "col": 1, "level": 0, "enabled": false }
                ]
            }
        }),
    )
    .await;
    let pair = format!(
        "/api/v1/robot-models/{}/payload-limits/{}",
        id(&model),
        id(&declared)
    );
    let (status, row) = send(
        app,
        "PUT",
        &pair,
        Some(json!({ "drive_limits": { "limits": { "speed_mps": 0.9 } } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{row}");
    let instance = create(
        app,
        "/api/v1/robot-instances",
        json!({ "model_id": model["id"], "serial_number": common::name("drive-fleet-r") }),
    )
    .await;

    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(common::name("drive-fleet-map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let solution: Uuid = sqlx::query_scalar(
        "INSERT INTO solutions (name, map_id, payload_ids, robot_assignments)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(common::name("drive-fleet-sol"))
    .bind(map_id)
    .bind(json!([declared["id"]]))
    .bind(json!([{ "model_id": model["id"], "instances": [instance["id"]] }]))
    .fetch_one(&fx.pool)
    .await
    .unwrap();

    // The catalog holds the declared payload only, its tag written out, and
    // carries its exposure limit and what becomes of a withdrawal while it is aboard:
    // the fleet reads them from it alone.
    sqlx::query(
        "UPDATE payloads SET max_exposure_secs = 120, on_cancel = 'accept_hold',
                instance_tracking = true, label_rule = 'barcode',
                on_mismatch = 'put_away', carry_unread = true
          WHERE id = $1::uuid",
    )
    .bind(declared["id"].as_str().unwrap())
    .execute(&fx.pool)
    .await
    .unwrap();
    let catalog = probe_solution_server::fleet_drive::payload_catalog(&fx.pool, solution)
        .await
        .unwrap();
    assert_eq!(catalog.payloads.len(), 1, "{catalog:?}");
    let drum = &catalog.payloads[0];
    assert_eq!(drum.name, declared_name);
    assert_eq!(drum.weight_kg, Some(80.0));
    assert_eq!(drum.max_exposure_secs, Some(120));
    assert_eq!(drum.on_cancel, "accept_hold");
    assert_eq!(
        (drum.instance_tracking, drum.label_rule.as_str()),
        (true, "barcode")
    );
    assert_eq!(
        (drum.on_mismatch.as_str(), drum.carry_unread),
        ("put_away", true)
    );
    let pinned = drum.pinned.as_ref().unwrap();
    assert_eq!(pinned.limits.unwrap().accel_mps2, Some(0.5));
    assert_eq!(pinned.limits.unwrap().speed_mps, None);
    assert!((pinned.bands[0].min_accel_mps2 - 0.4).abs() < f64::EPSILON);
    assert_eq!(drum.tags.len(), 1);
    assert_eq!(drum.tags[0].name, tag["name"].as_str().unwrap());
    assert_eq!(drum.tags[0].friction, Some(0.4));
    assert_eq!(
        drum.tags[0]
            .declared
            .as_ref()
            .unwrap()
            .limits
            .unwrap()
            .speed_mps,
        Some(0.6)
    );

    // The robot carries its model's drive facts; the deck and the pair name
    // payloads by name, an undeclared one as much as a declared one.
    let roster = probe_solution_server::fleet_client::own_roster(&fx.pool, solution)
        .await
        .unwrap()
        .expect("a roster");
    let robot = &roster[0];
    assert_eq!(robot.max_payload_kg, Some(300.0));
    let drive = robot.drive.unwrap();
    assert_eq!(drive.tuned.unwrap().speed_mps, Some(1.4));
    assert_eq!(drive.body_mass_kg, Some(150.0));
    assert_eq!(
        (
            drive.support_width_mm,
            drive.deck_height_mm,
            drive.body_cog_height_mm
        ),
        (Some(520), Some(310), Some(240))
    );
    assert_eq!(drive.stability_margin, Some(0.6));
    assert_eq!(robot.slots.len(), 2);
    assert_eq!(
        robot.slots[0].payloads,
        std::slice::from_ref(&declared_name)
    );
    assert!(robot.slots[0].enabled);
    let at = robot.slots[0].body_offset.expect("measured");
    assert_eq!((at.x_mm, at.y_mm, at.z_mm), (350, -20, 620));
    assert_eq!(robot.slots[0].transfer_mrad, [1_571, -1_571]);
    assert_eq!(robot.slots[1].body_offset, None);
    assert!(robot.slots[1].transfer_mrad.is_empty());
    assert!(!robot.slots[1].enabled);
    assert_eq!(robot.pair_limits.len(), 1);
    assert_eq!(robot.pair_limits[0].payload, declared_name);

    // A pair for a payload the solution does not declare still goes: declaring
    // it later needs no roster to follow.
    let (status, _) = send(
        app,
        "PUT",
        &format!(
            "/api/v1/robot-models/{}/payload-limits/{}",
            id(&model),
            id(&other)
        ),
        Some(json!({ "drive_limits": { "limits": { "speed_mps": 0.7 } } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let roster = probe_solution_server::fleet_client::own_roster(&fx.pool, solution)
        .await
        .unwrap()
        .expect("a roster");
    assert_eq!(roster[0].pair_limits.len(), 2);
}

/// A robot model's stability margin is a share in (0, 1]; none leaves the
/// kernel's default.
#[tokio::test]
async fn a_stability_margin_is_a_share_up_to_one() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let model = create(
        &app,
        "/api/v1/robot-models",
        json!({ "name": common::name("margin-amr") }),
    )
    .await;
    assert_eq!(
        model["stability_margin"],
        Value::Null,
        "the kernel's default"
    );
    for margin in [0.0, 1.2, -0.5] {
        let (status, err) = send(
            &app,
            "POST",
            "/api/v1/robot-models",
            Some(json!({ "name": common::name("margin-bad"), "stability_margin": margin })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{margin}: {err}");
    }
    let whole = create(
        &app,
        "/api/v1/robot-models",
        json!({ "name": common::name("margin-one"), "stability_margin": 1.0 }),
    )
    .await;
    assert_eq!(whole["stability_margin"], 1.0);
}

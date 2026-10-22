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
use common::{router, send};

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

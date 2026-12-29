//! Robot ↔ payload reference in the master data (ADR-086 D1 · D2): a payload's
//! name is unique, a robot slot names only payloads that exist, and an equipment
//! type's ports name none.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{router, send};

/// One enabled slot, `A1`, taking `payload_ids`.
fn one_slot(payload_ids: &[Value]) -> Value {
    json!({
        "rows": 1, "cols": 1, "levels": 1,
        "cells": [{ "id": "A1", "row": 0, "col": 0, "level": 0, "payload_ids": payload_ids }]
    })
}

async fn payload(app: &axum::Router, stem: &str) -> Value {
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": common::name(stem) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created
}

#[tokio::test]
async fn a_payload_name_is_used_once() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let first = payload(&app, "tote").await;

    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": first["name"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // Renaming another payload onto the name is refused the same way.
    let second = payload(&app, "tote").await;
    let (status, body) = send(
        &app,
        "PUT",
        &format!("/api/v1/payloads/{}", second["id"].as_str().unwrap()),
        Some(json!({ "name": first["name"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

/// What becomes of the upstream's withdrawal while the payload is aboard is kept with
/// its type: a word that is none of the choices is refused and changes nothing, a save
/// of the row as it was read keeps it beside every other value, and `null` gives it back
/// to the solution's policy.
#[tokio::test]
async fn a_payload_keeps_what_becomes_of_a_withdrawal() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let plain = payload(&app, "tote").await;
    assert_eq!(plain["on_cancel"], Value::Null, "by the policy");

    let path = format!("/api/v1/payloads/{}", plain["id"].as_str().unwrap());
    let set = json!({
        "name": plain["name"], "weight_kg": 12.5, "max_exposure_secs": 90, "handling": "fork_stacked",
        "height_mm": 800, "cog_height_mm": 300, "drive_limits": { "limits": { "speed_mps": 0.8 } },
        "on_cancel": "refuse_wait",
    });
    let (status, saved) = send(&app, "PUT", &path, Some(set)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["on_cancel"], "refuse_wait");

    for word in ["ask_first", "", "RefuseWait"] {
        let mut body = saved.clone();
        body["on_cancel"] = json!(word);
        let (status, refused) = send(&app, "PUT", &path, Some(body.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        body["name"] = json!(common::name("other"));
        let (status, refused) = send(&app, "POST", "/api/v1/payloads", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    }

    // As the reference loader sends it: the whole row, one value changed.
    let mut body = saved.clone();
    body["weight_kg"] = json!(13.0);
    let (status, again) = send(&app, "PUT", &path, Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    body["updated_at"] = again["updated_at"].clone();
    assert_eq!(again, body, "every other value is as it was");

    body["on_cancel"] = Value::Null;
    let (status, given_back) = send(&app, "PUT", &path, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{given_back}");
    assert_eq!(given_back["on_cancel"], Value::Null);
    assert_eq!(given_back["max_exposure_secs"], 90);
}

/// So are what becomes of one that is not its order's, and whether one nobody could read is
/// carried on. A body that leaves them out, as a console of before sends, takes both back to
/// their defaults.
#[tokio::test]
async fn a_payload_keeps_what_becomes_of_a_wrong_and_an_unread_one() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let said = |row: &Value| (row["on_mismatch"].clone(), row["carry_unread"].clone());
    let plain = payload(&app, "tote").await;
    assert_eq!(said(&plain), (Value::Null, json!(false)));

    let path = format!("/api/v1/payloads/{}", plain["id"].as_str().unwrap());
    for word in ["wait", "put_away", "carry_on"] {
        let mut body = plain.clone();
        (body["on_mismatch"], body["carry_unread"]) = (json!(word), json!(true));
        let (status, saved) = send(&app, "PUT", &path, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        assert_eq!(said(&saved), (json!(word), json!(true)));

        let mut again = saved.clone();
        again["name"] = json!(common::name("other"));
        let (status, created) = send(&app, "POST", "/api/v1/payloads", Some(again)).await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert_eq!(said(&created), said(&saved));
    }
    let mut body = plain.clone();
    body["on_mismatch"] = json!("tidy_up");
    let (status, refused) = send(&app, "PUT", &path, Some(body)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");

    let bare = json!({ "name": plain["name"] });
    let (status, given_back) = send(&app, "PUT", &path, Some(bare)).await;
    assert_eq!(status, StatusCode::OK, "{given_back}");
    assert_eq!(said(&given_back), said(&plain));
}

#[tokio::test]
async fn a_robot_slot_names_only_payloads_that_exist() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let known = payload(&app, "foup").await;

    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": common::name("slot-amr"),
            "payload_slots": one_slot(&[known["id"].clone()])
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(
        created["payload_slots"]["cells"][0]["payload_ids"],
        json!([known["id"]])
    );

    let unknown = Uuid::new_v4().to_string();
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": common::name("slot-amr"),
            "payload_slots": one_slot(&[json!(unknown)])
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.to_string().contains(&unknown), "{body}");

    // An empty list means any payload, as every slot before the field did.
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({ "name": common::name("slot-amr"), "payload_slots": one_slot(&[]) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let ids = &body["payload_slots"]["cells"][0]["payload_ids"];
    assert!(ids.is_null() || ids == &json!([]), "{body}");
}

#[tokio::test]
async fn an_equipment_type_port_names_no_payload() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let known = payload(&app, "magazine").await;

    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({
            "name": common::name("port-type"),
            "kind": "Charger",
            "ports": one_slot(&[known["id"].clone()])
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({
            "name": common::name("port-type"),
            "kind": "Charger",
            "ports": one_slot(&[])
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

/// A payload type a live solution declares keeps its name: orders name it. Its
/// other values still change, and a type only a draft declares is renamed.
#[tokio::test]
async fn a_payload_a_live_solution_declares_keeps_its_name() {
    let Some(fx) = common::fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let tote = payload(&fx.app, "tote").await;
    let id = tote["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/payloads/{id}");
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(common::name("payload-map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": common::name("payload-sol"), "map_id": map_id, "payload_ids": [id] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{sol}");

    let renamed = common::name("crate");
    let (status, body) = send(&fx.app, "PUT", &path, Some(json!({ "name": renamed }))).await;
    assert_eq!(status, StatusCode::OK, "a draft's type is renamed: {body}");

    sqlx::query("UPDATE solutions SET lifecycle = 'live' WHERE id = $1::uuid")
        .bind(sol["id"].as_str().unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, body) = send(
        &fx.app,
        "PUT",
        &path,
        Some(json!({ "name": common::name("bin") })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, body) = send(
        &fx.app,
        "PUT",
        &path,
        Some(json!({ "name": renamed, "weight_kg": 12.5 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "its other values change: {body}");
    assert_eq!(body["weight_kg"], 12.5);
}

/// Where a slot sits on the body and the faces its payload passes through are a robot
/// slot's to say: an equipment type's port with either is refused. The faces are judged as
/// the model's own transfer faces are, and what is saved is read back as it was.
#[tokio::test]
async fn a_robot_slot_says_where_it_sits_and_a_port_does_not() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let slot = |value: &Value| {
        let mut array = one_slot(&[]);
        let cell = array["cells"][0].as_object_mut().unwrap();
        cell.extend(value.as_object().unwrap().clone());
        array
    };
    let offset = json!({ "body_offset": { "x_mm": 0, "y_mm": 0, "z_mm": 620 } });
    let faces = json!({ "transfer_mrad": [1_571] });
    for value in [&offset, &faces] {
        let (status, body) = send(
            &app,
            "POST",
            "/api/v1/equipment-types",
            Some(json!({
                "name": common::name("port-type"), "kind": "Charger", "ports": slot(value)
            })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{value}: {body}");
        assert!(body.to_string().contains("A1"), "{body}");
    }

    let model = async |value: &Value| {
        send(
            &app,
            "POST",
            "/api/v1/robot-models",
            Some(json!({ "name": common::name("slot-amr"), "payload_slots": slot(value) })),
        )
        .await
    };
    for value in [&offset, &faces] {
        let (status, body) = model(value).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let saved = &body["payload_slots"]["cells"][0];
        for (key, value) in value.as_object().unwrap() {
            assert_eq!(&saved[key], value, "{saved}");
        }
    }
    for angles in [vec![3_143], vec![0; 9]] {
        let (status, body) = model(&json!({ "transfer_mrad": angles })).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(body.to_string().contains("A1"), "{body}");
    }
}

/// A job template of one drive whose orders carry `payload_id`; `null` leaves it unsaid.
fn template_body(name: &str, payload_id: &Value) -> Value {
    json!({
        "name": name,
        "payload_id": payload_id,
        "mission_skeleton": [{ "kind": "Primitive", "action": "move", "target": "N1" }]
    })
}

/// A job template says which payload type its orders carry: one that exists, or none. Every
/// version keeps what was said, and an old one restored says it again.
#[tokio::test]
async fn a_job_template_names_a_payload_that_exists() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let cart = payload(&app, "cart").await;
    let stem = common::name("jt-cart");
    let list = "/api/v1/job-templates";

    let (status, body) = send(&app, "POST", list, Some(template_body(&stem, &cart["id"]))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["payload_id"], cart["id"]);
    let path = format!("{list}/{}", body["id"].as_str().unwrap());

    let unknown = json!(Uuid::new_v4());
    for (method, at) in [("POST", list), ("PUT", path.as_str())] {
        let (status, body) = send(&app, method, at, Some(template_body(&stem, &unknown))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    let (status, body) = send(&app, "PUT", &path, Some(template_body(&stem, &Value::Null))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["payload_id"], Value::Null);
    let (_, versions) = send(&app, "GET", &format!("{path}/versions"), None).await;
    let said: Vec<&Value> = versions
        .as_array()
        .unwrap()
        .iter()
        .map(|v| &v["payload_id"])
        .collect();
    assert_eq!(said, [&cart["id"], &Value::Null]);

    let (status, body) = send(&app, "POST", &format!("{path}/versions/1/restore"), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["payload_id"], cart["id"]);
}

/// A payload type a job template names is not deleted. One only an earlier version names is,
/// and that version is restored no more.
#[tokio::test]
async fn a_payload_a_job_template_names_is_not_deleted() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let cart = payload(&app, "cart").await;
    let cart_path = format!("/api/v1/payloads/{}", cart["id"].as_str().unwrap());
    let stem = common::name("jt-cart");
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/job-templates",
        Some(template_body(&stem, &cart["id"])),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let path = format!("/api/v1/job-templates/{}", body["id"].as_str().unwrap());

    let (status, body) = send(&app, "DELETE", &cart_path, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let (status, body) = send(&app, "PUT", &path, Some(template_body(&stem, &Value::Null))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = send(&app, "DELETE", &cart_path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, body) = send(&app, "POST", &format!("{path}/versions/1/restore"), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
}

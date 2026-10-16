//! Unit ports: which ports exist belongs to the type, what each port is belongs
//! to the unit (ADR-066).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test equipment_ports
//! ```
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::Executor;
use uuid::Uuid;

mod common;
use common::{fixture, name, send};

/// A single-level cell array `A1` … `An`; the first cell declares an alias, a
/// direction and an offset so a copied value can be told from a unit's own.
fn cells(n: u32) -> Value {
    let cells: Vec<Value> = (0..n)
        .map(|i| {
            let mut cell = json!({ "id": format!("A{}", i + 1), "row": 0, "col": i, "level": 0,
                                   "enabled": true });
            if i == 0 {
                cell["label"] = json!("Inbound");
                cell["direction"] = json!("In");
                cell["contact_offset"] = json!({ "x": 0, "y": -300, "z": 900 });
            }
            cell
        })
        .collect();
    json!({ "rows": 1, "cols": n, "levels": 1, "cells": cells })
}

async fn new_type(app: &axum::Router, n: u32) -> Value {
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({ "name": name("port-type"), "kind": "Conveyor", "ports": cells(n) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created
}

/// `PUT /equipment-types/{id}` with `n` cells — status and body.
async fn resize_type(app: &axum::Router, ty: &Value, n: u32) -> (StatusCode, Value) {
    send(
        app,
        "PUT",
        &format!("/api/v1/equipment-types/{}", ty["id"].as_str().unwrap()),
        Some(json!({ "name": ty["name"], "kind": ty["kind"], "manufacturer_id": ty["manufacturer_id"],
                     "spec": ty["spec"], "ports": cells(n) })),
    )
    .await
}

async fn new_unit(app: &axum::Router, ty: &Value, extra: Value) -> (StatusCode, Value) {
    let mut body = json!({ "name": name("port-unit"), "type_id": ty["id"] });
    if let (Some(dst), Some(src)) = (body.as_object_mut(), extra.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    send(app, "POST", "/api/v1/equipments", Some(body)).await
}

async fn get_unit(app: &axum::Router, unit: &Value) -> Value {
    let (status, body) = send(
        app,
        "GET",
        &format!("/api/v1/equipments/{}", unit["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

fn keys(unit: &Value) -> Vec<&str> {
    unit["ports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect()
}

fn upsert_body(unit: &Value, type_id: &Value, ports: Option<Value>) -> Value {
    let mut body = json!({
        "name": unit["name"],
        "type_id": type_id,
        "properties": unit["properties"],
        "capabilities": unit["capabilities"],
        "organization_id": unit["organization_id"],
    });
    if let Some(ports) = ports {
        body["ports"] = ports;
    }
    body
}

async fn put_unit(app: &axum::Router, unit: &Value, body: Value) -> (StatusCode, Value) {
    send(
        app,
        "PUT",
        &format!("/api/v1/equipments/{}", unit["id"].as_str().unwrap()),
        Some(body),
    )
    .await
}

async fn delete(app: &axum::Router, path: &str, row: &Value) {
    let uri = format!("/api/v1/{path}/{}", row["id"].as_str().unwrap());
    let (status, body) = send(app, "DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{uri}: {body}");
}

/// Registration fills the list from the cells; after that a unit edits its
/// ports' values (alias, `enabled`, comm id) but never their number, and whatever
/// order it sends them in, they stay in the type's order.
#[tokio::test]
async fn a_unit_edits_its_ports_but_not_their_number() {
    let Some(fx) = fixture().await else { return };
    let ty = new_type(&fx.app, 2).await;

    let (status, unit) = new_unit(&fx.app, &ty, json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{unit}");
    assert_eq!(keys(&unit), ["A1", "A2"]);
    assert_eq!(
        unit["ports"][0]["label"], "Inbound",
        "the cell's initial value"
    );
    assert_eq!(unit["ports"][0]["direction"], "In");
    assert_eq!(
        unit["ports"][0]["contact_offset"],
        json!({ "x": 0, "y": -300, "z": 900 })
    );
    assert!(
        unit.get("ports_mismatch").is_none(),
        "the state cannot occur any more"
    );

    let (status, body) = new_unit(&fx.app, &ty, json!({ "ports": [{ "id": "IN" }] })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.to_string().contains("ports follow the type"), "{body}");

    // The same keys in another order, with new values — kept, in the type's order.
    let (status, edited) = put_unit(
        &fx.app,
        &unit,
        upsert_body(
            &unit,
            &ty["id"],
            Some(json!([
                { "id": "A2", "comm_id": "STK-A2", "enabled": false },
                { "id": "A1", "label": "Left" }
            ])),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(keys(&edited), ["A1", "A2"]);
    assert_eq!(edited["ports"][0]["label"], "Left");
    assert_eq!(edited["ports"][1]["comm_id"], "STK-A2");
    assert_eq!(edited["ports"][1]["enabled"], false);

    for (bad, why) in [
        (
            json!([{ "id": "A1" }, { "id": "A2" }, { "id": "A3" }]),
            "ports follow the type",
        ),
        (json!([{ "id": "A1" }]), "ports follow the type"),
        (
            json!([{ "id": "A1" }, { "id": "A1" }]),
            "used more than once",
        ),
        (
            json!([{ "id": "A1", "comm_id": "" }, { "id": "A2" }]),
            "comm_id",
        ),
        (
            json!([{ "id": "A1", "comm_id": "ABCDEFGHIJKLMNOPQ" }, { "id": "A2" }]),
            "at most 16 bytes",
        ),
    ] {
        let (status, body) =
            put_unit(&fx.app, &unit, upsert_body(&unit, &ty["id"], Some(bad))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{why}: {body}");
        assert!(body.to_string().contains(why), "{why}: {body}");
    }

    delete(&fx.app, "equipments", &unit).await;
    delete(&fx.app, "equipment-types", &ty).await;
}

/// A change to the type's cells reaches its units: a new cell becomes a port
/// with the cell's initial values, a surviving port keeps the unit's values, a
/// cut cell's port is gone.
#[tokio::test]
async fn a_types_cells_reach_its_units() {
    let Some(fx) = fixture().await else { return };
    let ty = new_type(&fx.app, 2).await;
    let (_, unit) = new_unit(&fx.app, &ty, json!({})).await;
    let (status, _) = put_unit(
        &fx.app,
        &unit,
        upsert_body(
            &unit,
            &ty["id"],
            Some(json!([{ "id": "A1", "label": "Left" }, { "id": "A2" }])),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, grown) = resize_type(&fx.app, &ty, 3).await;
    assert_eq!(status, StatusCode::OK, "{grown}");
    let after = get_unit(&fx.app, &unit).await;
    assert_eq!(keys(&after), ["A1", "A2", "A3"]);
    assert_eq!(
        after["ports"][0]["label"], "Left",
        "the unit's value, not the cell's"
    );
    assert_eq!(after["ports"][2]["enabled"], true);

    let (status, _) = resize_type(&fx.app, &grown, 1).await;
    assert_eq!(status, StatusCode::OK);
    let after = get_unit(&fx.app, &unit).await;
    assert_eq!(keys(&after), ["A1"]);
    assert_eq!(after["ports"][0]["label"], "Left");

    delete(&fx.app, "equipments", &unit).await;
    delete(&fx.app, "equipment-types", &ty).await;
}

/// Payload sensing is kept per port, and the unit's `payload_presence_detection`
/// follows it: a cell that senses gives a new unit the capability, a unit whose
/// ports stop sensing loses it, and a value sent for the capability itself is
/// not kept.
#[tokio::test]
async fn a_units_payload_sensing_follows_its_ports() {
    let Some(fx) = fixture().await else { return };
    let mut array = cells(2);
    array["cells"][1]["senses_payload"] = json!(true);
    let (status, ty) = send(
        &fx.app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({ "name": name("sensing-type"), "kind": "Conveyor", "ports": array })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{ty}");
    let caps = |unit: &Value| -> Vec<String> {
        unit["capabilities"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };

    let (status, unit) = new_unit(&fx.app, &ty, json!({ "capabilities": ["x-tagged"] })).await;
    assert_eq!(status, StatusCode::CREATED, "{unit}");
    assert_eq!(unit["ports"][1]["senses_payload"], true);
    assert!(unit["ports"][0].get("senses_payload").is_none());
    assert_eq!(caps(&unit), ["x-tagged", "payload_presence_detection"]);

    let mut body = upsert_body(
        &unit,
        &ty["id"],
        Some(json!([{ "id": "A1" }, { "id": "A2", "senses_payload": false }])),
    );
    body["capabilities"] = json!(["x-tagged", "payload_presence_detection"]);
    let (status, quiet) = put_unit(&fx.app, &unit, body).await;
    assert_eq!(status, StatusCode::OK, "{quiet}");
    assert_eq!(
        caps(&quiet),
        ["x-tagged"],
        "no port senses, so the unit does not"
    );

    let (status, back) = put_unit(
        &fx.app,
        &quiet,
        upsert_body(
            &quiet,
            &ty["id"],
            Some(json!([{ "id": "A1", "senses_payload": true }, { "id": "A2" }])),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{back}");
    assert_eq!(caps(&back), ["x-tagged", "payload_presence_detection"]);

    delete(&fx.app, "equipments", &back).await;
    delete(&fx.app, "equipment-types", &ty).await;
}

/// Cutting a cell whose port a layout wires to a node is refused and names the
/// unit, the port and the solution, so the reason is visible; once unwired it
/// goes.
#[tokio::test]
async fn cutting_a_wired_cell_is_refused_and_named() {
    let Some(fx) = fixture().await else { return };
    let ty = new_type(&fx.app, 2).await;
    let (_, unit) = new_unit(&fx.app, &ty, json!({})).await;

    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("port-cut-map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let solution_name = name("port-cut-sol");
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(
            json!({ "name": solution_name, "map_id": map_id, "environment_profile": "SIMULATION" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{sol}");
    let solution_id = Uuid::parse_str(sol["id"].as_str().unwrap()).unwrap();
    let wired = |node: Value| {
        json!({
            "nodes": [{ "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "equipments": [{ "id": "pl-1", "equipment_id": unit["id"],
                             "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "ports": [{ "id": "pl-1-A2", "equip_id": "pl-1", "equipment_port_id": "A2", "node_id": node }]
        })
    };
    let store = |data: Value| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO overlays (solution_id, data) VALUES ($1, $2::jsonb)
                 ON CONFLICT (solution_id) DO UPDATE SET data = EXCLUDED.data",
            )
            .bind(solution_id)
            .bind(data.to_string())
            .execute(&pool)
            .await
            .unwrap();
        }
    };

    store(wired(json!("N1"))).await;
    let (status, body) = resize_type(&fx.app, &ty, 1).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let text = body.to_string();
    for part in [unit["name"].as_str().unwrap(), "A2", solution_name.as_str()] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert_eq!(
        keys(&get_unit(&fx.app, &unit).await),
        ["A1", "A2"],
        "nothing moved"
    );

    store(wired(Value::Null)).await;
    let (status, _) = resize_type(&fx.app, &ty, 1).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a reference without a contact does not hold a cell"
    );
    assert_eq!(keys(&get_unit(&fx.app, &unit).await), ["A1"]);

    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(solution_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(map_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    delete(&fx.app, "equipments", &unit).await;
    delete(&fx.app, "equipment-types", &ty).await;
}

/// A type swap (ADR-069) takes the new type's cells and keeps the values of the
/// keys both types share.
#[tokio::test]
async fn a_type_swap_takes_the_new_cells_and_keeps_shared_values() {
    let Some(fx) = fixture().await else { return };
    let two = new_type(&fx.app, 2).await;
    let three = new_type(&fx.app, 3).await;
    let (_, unit) = new_unit(&fx.app, &two, json!({})).await;
    let (status, _) = put_unit(
        &fx.app,
        &unit,
        upsert_body(
            &unit,
            &two["id"],
            Some(json!([{ "id": "A1", "label": "Left" }, { "id": "A2" }])),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, swapped) = put_unit(&fx.app, &unit, upsert_body(&unit, &three["id"], None)).await;
    assert_eq!(status, StatusCode::OK, "{swapped}");
    assert_eq!(keys(&swapped), ["A1", "A2", "A3"]);
    assert_eq!(swapped["ports"][0]["label"], "Left");

    let (status, back) = put_unit(&fx.app, &unit, upsert_body(&unit, &two["id"], None)).await;
    assert_eq!(status, StatusCode::OK, "{back}");
    assert_eq!(keys(&back), ["A1", "A2"]);

    delete(&fx.app, "equipments", &unit).await;
    delete(&fx.app, "equipment-types", &two).await;
    delete(&fx.app, "equipment-types", &three).await;
}

/// Migration 0067 fits a list written under the old rule to its type: a shared key keeps
/// its values, a missing cell is filled, a stray key goes. Replayed up to the
/// view change only — the DDL would disturb the other tests running alongside.
#[tokio::test]
async fn migration_0067_fits_old_lists_to_their_types() {
    let Some(fx) = fixture().await else { return };
    let ty = new_type(&fx.app, 2).await;
    let (_, unit) = new_unit(&fx.app, &ty, json!({})).await;
    let unit_id = Uuid::parse_str(unit["id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE equipments SET ports = $2::jsonb WHERE id = $1")
        .bind(unit_id)
        .bind(json!([{ "id": "A1", "label": "Old" }, { "id": "X9", "comm_id": "OLD" }]).to_string())
        .execute(&fx.pool)
        .await
        .unwrap();

    let migration = include_str!("../migrations/0067_unit_ports_follow_the_type.sql");
    let (data_part, _) = migration
        .split_once("DROP VIEW equipment_rows;")
        .expect("the migration changes the view after the data");
    fx.pool.execute(data_part).await.unwrap();

    let after = get_unit(&fx.app, &unit).await;
    assert_eq!(keys(&after), ["A1", "A2"]);
    assert_eq!(
        after["ports"][0]["label"], "Old",
        "a shared key keeps the unit's value"
    );
    assert_eq!(
        after["ports"][1]["enabled"], true,
        "a missing cell is filled"
    );

    delete(&fx.app, "equipments", &unit).await;
    delete(&fx.app, "equipment-types", &ty).await;
}

/// A type may lay its ports out one after another (`P1` …, `mode: "list"`
/// instead of a grid). Units take those keys, and switching the type between the
/// two modes re-keys its units like any other change of cells.
#[tokio::test]
async fn a_list_type_gives_its_units_numbered_ports() {
    let Some(fx) = fixture().await else { return };
    let list = json!({ "rows": 1, "cols": 2, "levels": 1, "mode": "list", "cells": [
        { "id": "P1", "row": 0, "col": 0, "level": 0, "enabled": true },
        { "id": "P2", "row": 0, "col": 1, "level": 0, "enabled": true },
    ] });
    let (status, ty) = send(
        &fx.app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({ "name": name("list-type"), "kind": "Conveyor", "ports": list })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{ty}");
    assert_eq!(ty["ports"]["mode"], "list");
    let (status, unit) = new_unit(&fx.app, &ty, json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{unit}");
    assert_eq!(keys(&get_unit(&fx.app, &unit).await), ["P1", "P2"]);

    // A list that is not one row is not a list.
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({ "name": name("list-bad"), "kind": "Conveyor",
                     "ports": { "rows": 2, "cols": 1, "levels": 1, "mode": "list", "cells": [
                         { "id": "P1", "row": 0, "col": 0, "level": 0 },
                         { "id": "P2", "row": 1, "col": 0, "level": 0 } ] } })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    // Back to a grid: the unit follows the new keys.
    let (status, body) = resize_type(&fx.app, &ty, 2).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(keys(&get_unit(&fx.app, &unit).await), ["A1", "A2"]);

    delete(&fx.app, "equipments", &unit).await;
    delete(&fx.app, "equipment-types", &ty).await;
}

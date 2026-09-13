//! Unit-owned ports (ADR-066 Amendment 2, TASK-178 S0 ①, 0055).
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

mod common;
use common::{fixture, name, send};

/// A unit registered under the system Conveyor type (one cell, `A1`).
async fn conveyor_unit(app: &axum::Router, extra: Value) -> Value {
    let (status, types) = send(
        app,
        "GET",
        "/api/v1/equipment-types?filter[kind]=Conveyor&filter[is_system]=true",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{types}");
    let type_id = types["items"][0]["id"].as_str().unwrap().to_owned();
    let mut body = json!({ "name": name("port-unit"), "type_id": type_id });
    if let (Some(dst), Some(src)) = (body.as_object_mut(), extra.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    let (status, unit) = send(app, "POST", "/api/v1/equipments", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{unit}");
    unit
}

async fn delete_unit(app: &axum::Router, unit: &Value) {
    let id = unit["id"].as_str().unwrap();
    let (status, _) = send(app, "DELETE", &format!("/api/v1/equipments/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

fn upsert_body(unit: &Value, ports: Option<Value>) -> Value {
    let mut body = json!({
        "name": unit["name"],
        "type_id": unit["type_id"],
        "properties": unit["properties"],
        "capabilities": unit["capabilities"],
        "organization_id": unit["organization_id"],
    });
    if let Some(ports) = ports {
        body["ports"] = ports;
    }
    body
}

/// Registration seeds the list from the type's cell array; a given list is
/// taken as is; the row says whether the list still matches the type.
#[tokio::test]
async fn a_unit_starts_with_its_types_cells_as_ports() {
    let Some(fx) = fixture().await else { return };

    let seeded = conveyor_unit(&fx.app, json!({})).await;
    assert_eq!(
        seeded["ports"],
        json!([{ "id": "A1", "enabled": true }]),
        "one port per cell, level omitted on a single-level array"
    );
    assert_eq!(seeded["ports_mismatch"], false);

    let given = conveyor_unit(
        &fx.app,
        json!({ "ports": [
            { "id": "IN", "label": "입고", "comm_id": "STK-IN" },
            { "id": "OUT", "enabled": false }
        ] }),
    )
    .await;
    assert_eq!(given["ports"][0]["label"], "입고");
    assert_eq!(given["ports"][0]["comm_id"], "STK-IN");
    assert_eq!(given["ports"][1]["enabled"], false);
    assert_eq!(
        given["ports_mismatch"], true,
        "two ports against a one-cell type"
    );

    delete_unit(&fx.app, &seeded).await;
    delete_unit(&fx.app, &given).await;
}

/// ADR-066 Amendment 4 결정 24: the type's cell array declares each cell's
/// alias · 사용 · **direction · offset**, and registering a unit copies them into
/// its port rows. After that the unit is the truth — editing the type's array
/// never reaches a registered unit (Amendment 2 결정 10).
#[tokio::test]
async fn a_types_cells_carry_direction_and_offset_into_the_unit() {
    let Some(fx) = fixture().await else { return };

    let (status, kinds) = send(&fx.app, "GET", "/api/v1/equipment-kinds", None).await;
    assert_eq!(status, StatusCode::OK, "{kinds}");
    let type_name = name("port-type");
    let (status, kind_type) = send(
        &fx.app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({
            "name": type_name,
            "kind": "Conveyor",
            "ports": { "rows": 1, "cols": 2, "levels": 1, "cells": [
                { "id": "A1", "row": 0, "col": 0, "level": 0, "label": "입고",
                  "enabled": true, "direction": "In",
                  "offset": { "x": 0, "y": -300, "z": 900 } },
                { "id": "A2", "row": 0, "col": 1, "level": 0,
                  "enabled": false, "direction": "Out" }
            ] }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{kind_type}");
    let type_id = kind_type["id"].as_str().unwrap().to_owned();

    let (status, unit) = send(
        &fx.app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": name("port-cells"), "type_id": type_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{unit}");
    let ports = unit["ports"].as_array().unwrap();
    assert_eq!(ports.len(), 2, "{ports:?}");
    assert_eq!(ports[0]["direction"], "In");
    assert_eq!(ports[0]["offset"], json!({ "x": 0, "y": -300, "z": 900 }));
    assert_eq!(ports[0]["label"], "입고");
    assert_eq!(ports[1]["direction"], "Out");
    assert_eq!(ports[1]["enabled"], false);
    assert!(
        ports[1].get("offset").is_none(),
        "선언하지 않은 칸은 오프셋도 없다: {}",
        ports[1]
    );

    delete_unit(&fx.app, &unit).await;
    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/equipment-types/{type_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// The unit is the truth once registered: an update without `ports` keeps the
/// list (a type swap included); with `ports` it is replaced as a whole; a bad
/// list is a 422 that names the row.
#[tokio::test]
async fn the_units_list_is_kept_unless_replaced() {
    let Some(fx) = fixture().await else { return };
    let unit = conveyor_unit(&fx.app, json!({})).await;
    let uri = format!("/api/v1/equipments/{}", unit["id"].as_str().unwrap());

    // No `ports` key — the seeded list survives an otherwise full rewrite.
    let (status, kept) = send(&fx.app, "PUT", &uri, Some(upsert_body(&unit, None))).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    assert_eq!(kept["ports"], unit["ports"]);

    // Replaced as a whole — an added port, an alias, a switched-off port.
    let (status, replaced) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(upsert_body(
            &unit,
            Some(json!([
                { "id": "A1", "label": "좌측", "enabled": false },
                { "id": "A2" }
            ])),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{replaced}");
    assert_eq!(replaced["ports"][0]["label"], "좌측");
    assert_eq!(replaced["ports"][0]["enabled"], false);
    assert_eq!(replaced["ports"][1]["id"], "A2");
    assert_eq!(replaced["ports_mismatch"], true);

    for (bad, why) in [
        (
            json!([{ "id": "A1" }, { "id": "A1" }]),
            "used more than once",
        ),
        (json!([{ "id": " " }]), "non-empty"),
        (json!([{ "id": "A1", "comm_id": "" }]), "comm_id"),
    ] {
        let (status, body) = send(&fx.app, "PUT", &uri, Some(upsert_body(&unit, Some(bad)))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{why}: {body}");
        assert!(body.to_string().contains(why), "{why}: {body}");
    }

    delete_unit(&fx.app, &unit).await;
}

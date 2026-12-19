//! `GET /solutions/{id}/reference-sheet`, the integration reference sheet.
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test reference_sheet
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt as _;
use serde_json::json;
use tower::ServiceExt as _;
use uuid::Uuid;

mod common;
use common::{Fixture, fixture, name, send};

struct Seed {
    solution: String,
    map: Uuid,
    unit: String,
    payload: String,
    template: String,
}

/// A map with one published version, a registered unit of the system
/// Conveyor type, one payload type, one job template with two slots, and a
/// draft solution whose overlay places the unit with two ports.
#[expect(
    clippy::too_many_lines,
    reason = "one site seeded end to end — unit, payload, template, solution, overlay"
)]
async fn seed(fx: &Fixture) -> Seed {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("rs-map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    common::seed_map_version(&fx.pool, map_id, 1).await;

    let (status, types) = send(
        &fx.app,
        "GET",
        "/api/v1/equipment-types?filter[kind]=Conveyor&filter[is_system]=true",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{types}");
    let type_id = types["items"][0]["id"].as_str().unwrap().to_owned();
    let (status, unit) = send(
        &fx.app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": name("rs-unit"), "type_id": type_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{unit}");
    let unit_id = unit["id"].as_str().unwrap().to_owned();
    // The alias is the unit port's (ADR-066): the placement only references `A1`;
    // what the sheet prints for it comes from here.
    let (status, unit) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/equipments/{unit_id}"),
        Some(json!({ "name": unit["name"], "type_id": unit["type_id"],
                     // The unit port carries the direction (ADR-066).
                     "ports": [ { "id": "A1", "label": "Left inbound", "direction": "In",
                                  "contact_offset": { "x": 400, "y": 0, "z": 700 } } ] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{unit}");

    let (status, payload) = send(
        &fx.app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": name("rs-tote") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{payload}");
    let payload_id = payload["id"].as_str().unwrap().to_owned();

    let (status, template) = send(
        &fx.app,
        "POST",
        "/api/v1/job-templates",
        Some(json!({
            "name": name("rs-milkrun"),
            "mission_skeleton": [
                { "kind": "Primitive", "action": "pick", "target": "{from_port}" },
                { "kind": "Primitive", "action": "drop", "target": "{to_port}" },
                { "kind": "Primitive", "action": "pick", "target": "{from_port}" }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{template}");
    let template_id = template["id"].as_str().unwrap().to_owned();

    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": name("rs-sol"),
            "map_id": map_id,
            "robot_assignments": common::seed_roster(&fx.pool).await,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{sol}");
    let solution_id = sol["id"].as_str().unwrap().to_owned();

    let pose = |x: f64| json!({ "x": x, "y": 0.0, "theta": 0.0 });
    let (status, overlay) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{solution_id}/overlay"),
        Some(json!({ "data": {
            "zones": [ { "id": "z1", "name": "Work, A", "taxonomy": "work",
                         "polygon": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]] } ],
            // N1 is a dock off N2 (ADR-094): driven in forwards, backed out.
            "nodes": [ { "id": "N1", "label": "Inbound", "position": pose(0.0),
                         "constraints": ["dock", "no-rotation"] },
                       { "id": "N2", "position": pose(2.0) } ],
            "links": [ { "id": "L1", "from": "N1", "to": "N2",
                         "drive": { "orientation": std::f64::consts::PI, "precise": true } },
                       { "id": "L1~r", "from": "N2", "to": "N1", "drive": { "precise": true } } ],
            "equipments": [ { "id": "pl-1", "equipment_id": unit_id, "pose": pose(1.0) } ],
            "ports": [
                // A reference to the unit's `A1`; alias and enabled are read from the unit.
                { "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1", "equipment_port_id": "A1" },
                // A physical-only port of the placement (the unit has no `A2`).
                { "id": "pl-1-A2", "node_id": "N2", "level": 0, "equip_id": "pl-1", "enabled": false }
            ]
        } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{overlay}");

    Seed {
        solution: solution_id,
        map: map_id,
        unit: unit_id,
        payload: payload_id,
        template: template_id,
    }
}

async fn teardown(fx: &Fixture, seed: &Seed) {
    let sol = Uuid::parse_str(&seed.solution).unwrap();
    for sql in [
        "DELETE FROM promotion_gates WHERE solution_id = $1",
        "DELETE FROM audit_log WHERE target_type = 'solution' AND target_id = $1",
        "DELETE FROM solutions WHERE id = $1",
    ] {
        sqlx::query(sql).bind(sol).execute(&fx.pool).await.unwrap();
    }
    // Map delete cascades the versions and the promotion's pack.
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(seed.map)
        .execute(&fx.pool)
        .await
        .unwrap();
    for (entity, id) in [
        ("equipments", &seed.unit),
        ("payloads", &seed.payload),
        ("job-templates", &seed.template),
    ] {
        let (status, body) = send(&fx.app, "DELETE", &format!("/api/v1/{entity}/{id}"), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{entity}: {body}");
    }
}

/// A GET whose body is bytes, not JSON (`common::raw` parses JSON only).
async fn raw_get(fx: &Fixture, uri: &str) -> (StatusCode, String, Vec<u8>) {
    let token = common::auth_token().await;
    let request = Request::builder()
        .method("GET")
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let response = fx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, content_type, bytes.to_vec())
}

#[tokio::test]
async fn draft_then_live_three_formats() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let seed = seed(&fx).await;
    let base = format!("/api/v1/solutions/{}/reference-sheet", seed.solution);

    // A draft exports too: the header says so, and there is no pack yet.
    let (status, body) = send(&fx.app, "GET", &base, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["solution"]["lifecycle"], "draft", "{body}");
    assert!(body["solution"]["world_pack_hash"].is_null(), "{body}");
    assert!(
        body["solution"]["overlay_version"].as_i64().unwrap() >= 1,
        "{body}"
    );

    // An unknown format is refused before any work.
    let (status, _) = send(&fx.app, "GET", &format!("{base}?format=pdf"), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    common::ensure_live_fleet(&fx.pool, &seed.solution).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{}/promote", seed.solution),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{outcome}");
    assert_eq!(outcome["promoted"], true, "{outcome}");
    let hash = outcome["solution"]["world_pack_hash"]
        .as_str()
        .unwrap()
        .to_owned();

    // json — the object, sections filled from the overlay + master data.
    let (status, sheet) = send(&fx.app, "GET", &base, None).await;
    assert_eq!(status, StatusCode::OK, "{sheet}");
    assert_eq!(sheet["solution"]["world_pack_hash"], hash);
    assert_eq!(sheet["solution"]["lifecycle"], "live");
    assert_eq!(sheet["zones"][0]["name"], "Work, A");
    assert_eq!(sheet["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(sheet["nodes"][0]["label"], "Inbound");
    let eq = &sheet["equipments"][0];
    assert_eq!(eq["id"], "pl-1");
    assert_eq!(eq["equipment_id"], seed.unit);
    assert_eq!(eq["kind"], "Conveyor");
    assert!(eq["name"].as_str().unwrap().starts_with("t-"), "{eq}");
    let ports = sheet["ports"].as_array().unwrap();
    assert_eq!(ports.len(), 2);
    assert_eq!(ports[0]["alias"], "Left inbound");
    assert_eq!(ports[0]["direction"], "In");
    assert_eq!(ports[1]["direction"], "Both");
    assert_eq!(ports[1]["enabled"], false);
    assert!(
        sheet["payload_types"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == seed.payload),
        "{sheet}"
    );
    let template = sheet["job_templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == seed.template)
        .expect("template listed");
    assert_eq!(
        template["slots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["from_port", "to_port"]
    );

    // csv — one file, BOM + CRLF, section column first.
    let (status, content_type, bytes) = raw_get(&fx, &format!("{base}?format=csv")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.starts_with("text/csv"), "{content_type}");
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.starts_with("\u{FEFF}section,id,name,"), "{text}");
    assert!(
        text.contains(&format!("\r\nsolution,{},", seed.solution)) && text.contains(",live,,,,,,"),
        "{text}"
    );
    assert!(text.contains("\r\nzone,z1,\"Work, A\",work,"), "{text}");
    assert!(
        text.contains("\r\nport,pl-1-A1,Left inbound,,In,pl-1,N1,,true,,"),
        "{text}"
    );
    assert!(text.contains("job_template_slot,from_port,"), "{text}");

    // xlsx — a zip.
    let (status, content_type, bytes) = raw_get(&fx, &format!("{base}?format=xlsx")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.contains("spreadsheetml"), "{content_type}");
    assert_eq!(&bytes[..2], b"PK");

    teardown(&fx, &seed).await;
}

#[tokio::test]
async fn unknown_solution_is_404() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, _) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{}/reference-sheet", Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

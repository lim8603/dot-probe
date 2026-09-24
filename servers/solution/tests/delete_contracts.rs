//! Delete contracts.
//!
//! Deleting a ledger row **says why and how many when it is refused** (equipment
//! types set the precedent, see `equipment_types.rs`):
//!
//! 1. **Robot model**: 409 with the instance count while instances exist, and 409
//!    with the solution count while a solution's robot assignment points at it.
//!    Assignments are JSON with no FK, so without this check a model under a
//!    roster would silently disappear.
//! 2. **Payload type**: 409 with the instance count while instances exist, not the
//!    FK's generic 422.
//! 3. **Background**: the row carries `solution_count` (view `maps_rows`), and the
//!    delete also removes the version folder (`<root>/maps/<map_id>`).
//!
//! Skips without `TEST_DATABASE_URL`.
//!
//! ```bash
//! cargo test -p probe-solution-server --test delete_contracts
//! ```
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};

mod common;
use common::{fixture, name};

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let reply = common::admin_request(app, method, uri, body, None).await;
    (reply.status, reply.body)
}

async fn create(app: &Router, uri: &str, body: Value) -> String {
    let (status, row) = send(app, "POST", uri, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{uri}: {row}");
    row["id"].as_str().expect("id").to_owned()
}

async fn delete(app: &Router, uri: &str) -> (StatusCode, Value) {
    send(app, "DELETE", uri, None).await
}

/// Rule 1: a robot model is not deleted while instances exist or a solution
/// assignment points at it.
#[tokio::test]
async fn a_robot_model_in_use_refuses_deletion_and_names_what_holds_it() {
    let Some(fx) = fixture().await else { return };
    let app = &fx.app;
    let model = create(
        app,
        "/api/v1/robot-models",
        json!({ "name": name("del-model"), "robot_kind": "amr" }),
    )
    .await;
    let robot = create(
        app,
        "/api/v1/robot-instances",
        json!({ "model_id": model, "serial_number": name("del-robot") }),
    )
    .await;

    // 1. Instances hold it: 409 with the count.
    let (status, body) = delete(app, &format!("/api/v1/robot-models/{model}")).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert!(
        body.to_string().contains("1 robot instance"),
        "names the count: {body}"
    );

    // 2. A solution assignment points at it: still 409, with the solution count,
    //    after the instance goes.
    let map = create(app, "/api/v1/maps", json!({ "name": name("del-map") })).await;
    let solution = create(
        app,
        "/api/v1/solutions",
        json!({
            "name": name("del-sol"),
            "map_id": map,
            "robot_assignments": [{ "model_id": model, "instances": [robot] }]
        }),
    )
    .await;
    let (status, _) = delete(app, &format!("/api/v1/robot-instances/{robot}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "the instance itself goes");
    let (status, body) = delete(app, &format!("/api/v1/robot-models/{model}")).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert!(
        body.to_string().contains("1 solution"),
        "names the solution count: {body}"
    );

    // 3. Once nothing points at it, it is deleted.
    let (status, _) = delete(app, &format!("/api/v1/solutions/{solution}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = delete(app, &format!("/api/v1/robot-models/{model}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    let (status, _) = delete(app, &format!("/api/v1/maps/{map}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// Rule 2: a payload type with instances answers 409 with the count.
#[tokio::test]
async fn a_payload_type_in_use_refuses_deletion_with_the_count() {
    let Some(fx) = fixture().await else { return };
    let app = &fx.app;
    let payload = create(
        app,
        "/api/v1/payloads",
        json!({ "name": name("del-payload"), "instance_tracking": true }),
    )
    .await;
    let instance = create(
        app,
        "/api/v1/payload-instances",
        json!({ "payload_id": payload, "serial_number": name("del-tote") }),
    )
    .await;

    let (status, body) = delete(app, &format!("/api/v1/payloads/{payload}")).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert!(
        body.to_string().contains("1 payload instance"),
        "names the count, not a bare FK error: {body}"
    );

    let (status, _) = delete(app, &format!("/api/v1/payload-instances/{instance}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = delete(app, &format!("/api/v1/payloads/{payload}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
}

/// Rule 3: a background row carries its referencing solution count, and the delete
/// removes the version folder.
#[tokio::test]
async fn a_background_row_counts_its_solutions_and_its_delete_reclaims_the_folder() {
    let Some(fx) = fixture().await else { return };
    let app = &fx.app;
    let map = create(app, "/api/v1/maps", json!({ "name": name("del-bg") })).await;

    // A stand-in version folder, in the same place as `map_versions::version_dir`.
    let folder = common::map_storage_root().join("maps").join(&map);
    let hash_dir = folder.join("hash-a");
    std::fs::create_dir_all(&hash_dir).expect("mkdir");
    std::fs::write(hash_dir.join("tiles.bin"), b"x").expect("write");

    let (status, row) = send(app, "GET", &format!("/api/v1/maps/{map}"), None).await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(
        row["solution_count"],
        json!(0),
        "nothing pins it yet: {row}"
    );

    let solution = create(
        app,
        "/api/v1/solutions",
        json!({ "name": name("del-bg-sol"), "map_id": map }),
    )
    .await;
    let (_, row) = send(app, "GET", &format!("/api/v1/maps/{map}"), None).await;
    assert_eq!(
        row["solution_count"],
        json!(1),
        "the row says who pins it: {row}"
    );
    let (_, list) = send(
        app,
        "GET",
        &format!(
            "/api/v1/maps?page_size=5&filter[name]={}",
            row["name"].as_str().unwrap()
        ),
        None,
    )
    .await;
    let listed = list["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|m| m["id"] == json!(map))
        .expect("the map is listed");
    assert_eq!(
        listed["solution_count"],
        json!(1),
        "the list row too: {list}"
    );

    // While the pin remains: 409, and the folder stays.
    let (status, body) = delete(app, &format!("/api/v1/maps/{map}")).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert!(
        hash_dir.join("tiles.bin").exists(),
        "a refused delete touches nothing"
    );

    let (status, _) = delete(app, &format!("/api/v1/solutions/{solution}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = delete(app, &format!("/api/v1/maps/{map}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    assert!(!folder.exists(), "the background's version folder is gone");
}

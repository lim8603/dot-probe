//! Protocols (ADR-063): the seeded standard templates, an organization's own
//! protocol, and the version rule that keeps a live pin pointing at what it
//! pinned.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

mod common;

/// One recorded check of a gate (ADR-075 list shape), by catalogue key.
fn gate_check<'a>(gate: &'a serde_json::Value, key: &str) -> &'a serde_json::Value {
    gate["checks"]
        .as_array()
        .and_then(|items| items.iter().find(|c| c["key"] == key))
        .unwrap_or(&serde_json::Value::Null)
}
use common::{Fixture, fixture, scratch_fixture};

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
) -> (StatusCode, Value) {
    let reply = common::admin_request(app, method, uri, body, if_match).await;
    (reply.status, reply.body)
}

fn name(stem: &str) -> String {
    format!(
        "{}-{}",
        common::stable_name(stem),
        &Uuid::new_v4().to_string()[..8]
    )
}

async fn create_org(app: &Router) -> String {
    let (status, org) = send(
        app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": name("proto-org") })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {org}");
    org["id"].as_str().unwrap().to_owned()
}

async fn delete_org(app: &Router, id: &str) {
    let (status, body) = send(
        app,
        "DELETE",
        &format!("/api/v1/organizations/{id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
}

async fn system_protocol(app: &Router, name: &str) -> Value {
    let (status, page) = send(
        app,
        "GET",
        "/api/v1/protocols?filter[is_system]=true&page_size=100",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("seed row {name} missing from {page}"))
}

/// A list search also finds the seeded rows `filter[name_in]` names, though
/// their stored English name does not match the search: the console sends the
/// names whose label in the viewer's language matched. A list without seeded
/// rows refuses the key.
#[tokio::test]
async fn a_name_search_finds_the_seeded_rows_its_labels_name() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let unmatched = Uuid::new_v4().simple().to_string();
    let seeded = "%5B%22Probe%20standard%20transfer%20IR%22%5D";

    let (status, page) = send(
        app,
        "GET",
        &format!("/api/v1/protocols?filter[name]={unmatched}&filter[name_in]={seeded}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    assert_eq!(page["total"], 1, "body = {page}");
    assert_eq!(page["items"][0]["name"], "Probe standard transfer IR");
    assert_eq!(page["items"][0]["is_system"], true);

    let (status, page) = send(
        app,
        "GET",
        &format!("/api/v1/protocols?filter[name]={unmatched}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    assert_eq!(page["total"], 0, "body = {page}");

    let (status, body) = send(
        app,
        "GET",
        &format!("/api/v1/organizations?filter[name]={unmatched}&filter[name_in]={seeded}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "body = {body}");
}

/// A small but complete body: two robot signals, one equipment signal, two
/// stages.
fn custom_body() -> Value {
    json!({
        "signals": {
            "robot_to_equipment": [
                { "bit": 0, "name": "VALID", "behavior": "LEVEL_HOLD" },
                { "bit": 1, "name": "GO", "behavior": "LEVEL_HOLD" }
            ],
            "equipment_to_robot": [
                { "bit": 0, "name": "READY", "behavior": "LEVEL_HOLD" }
            ]
        },
        "stages": [
            { "name": "open", "expect": [], "output": ["VALID"], "timeout_s": 60 },
            { "name": "go", "expect": ["READY"], "output": ["VALID", "GO"], "timeout_s": 30 }
        ]
    })
}

fn upsert(name: &str, org: &str, body: &Value) -> Value {
    json!({
        "name": name,
        "organization_id": org,
        "medium": "RF",
        "template": "custom",
        "active_low": true,
        "body": body
    })
}

/// The standard bidirectional template: the robot speaks first, so the opening
/// is shared and the equipment's answer is the fork.
///
/// What this pins down is that the branches are **the one-way sequences**, not a
/// new handshake: the load branch is the standard load template's stages after its
/// two-stage opening, the transfer branch likewise. If someone re-authors one of
/// those and forgets this one, the stage names stop matching and this test says
/// so. See ADR-063.
#[tokio::test]
async fn the_bidirectional_template_forks_on_the_equipments_answer() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;

    let both = system_protocol(app, "Probe standard bidirectional RF").await;
    assert_eq!(both["direction"], "both");
    assert_eq!(both["template"], "bidirectional");

    // Shared opening: the robot raises VALID and waits. Nothing is expected
    // of the equipment yet — that is what makes the next step a fork.
    let shared = both["body"]["stages"].as_array().unwrap();
    assert_eq!(shared.len(), 2, "opening only: {shared:?}");
    assert_eq!(shared[1]["output"], json!(["VALID"]));
    assert!(shared[1]["expect"].as_array().unwrap().is_empty());

    let branches = both["body"]["branches"].as_array().unwrap();
    assert_eq!(branches.len(), 2);
    let by_key = |key: &str| {
        branches
            .iter()
            .find(|b| b["key"] == key)
            .unwrap_or_else(|| panic!("branch {key} missing from {branches:?}"))
            .clone()
    };

    // The equipment asking to be loaded goes one way; the equipment offering
    // material goes the other. Those two answers are what tells them apart.
    let load = by_key("load");
    let transfer = by_key("transfer");
    assert_eq!(load["when"], json!(["L_REQ"]));
    assert_eq!(transfer["when"], json!(["U_REQ"]));

    // Each branch is its one-way twin without the two opening stages.
    for (branch, twin) in [
        (&load, "Probe standard load RF"),
        (&transfer, "Probe standard transfer RF"),
    ] {
        let mine: Vec<&str> = branch["stages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        let one_way = system_protocol(app, twin).await;
        let theirs: Vec<&str> = one_way["body"]["stages"]
            .as_array()
            .unwrap()
            .iter()
            .skip(2)
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        assert_eq!(mine, theirs, "{twin} branch drifted from its one-way twin");
    }
}

/// Migrations seed eight standard templates (transfer, load and bidirectional in
/// both media, door and charger). They are read-only and clone-only; the clone is
/// the organization's own v1 with the same body.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn standard_templates_are_seeded_read_only_and_cloneable() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;

    let (status, page) = send(
        app,
        "GET",
        "/api/v1/protocols?filter[is_system]=true&page_size=100",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    let mut names: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "Probe standard bidirectional IR",
            "Probe standard bidirectional RF",
            "Probe standard charger",
            "Probe standard door IR",
            "Probe standard door RF",
            "Probe standard load IR",
            "Probe standard load RF",
            "Probe standard signal-less transfer",
            "Probe standard transfer IR",
            "Probe standard transfer RF",
        ]
    );
    for row in page["items"].as_array().unwrap() {
        assert_eq!(row["is_system"], true);
        // Each moved one version on for its English names. Before that the
        // handshakes the robot executes were at version 2, the charger at 3 (a
        // longer way out), and the door's radio twin and the protocol over no
        // medium at their first.
        let expected = match (row["template"].as_str(), row["medium"].as_str()) {
            (Some("door"), Some("RF")) | (_, Some("NONE")) => 2,
            (Some("charger"), _) => 4,
            _ => 3,
        };
        assert_eq!(row["version"], expected, "{}", row["name"]);
        assert_eq!(row["referenced_by_count"], 0);
        assert!(row["organization_id"].is_null());
    }

    // Transfer = equipment → robot, 11 stages, and the equipment declares
    // completion first: stage 6 drops SEND/MAT while the robot still holds RCV.
    let transfer = system_protocol(app, "Probe standard transfer RF").await;
    assert_eq!(transfer["direction"], "equipment_to_robot");
    assert_eq!(transfer["template"], "transfer");
    let stages = transfer["body"]["stages"].as_array().unwrap();
    assert_eq!(stages.len(), 11);
    assert_eq!(stages[6]["expect"], json!(["U_REQ"]));
    assert_eq!(stages[6]["output"], json!(["VALID", "TR_REQ", "RCV"]));
    assert_eq!(stages[2]["timeout_s"], 180);
    // The IR twin is the same body over the other medium.
    let transfer_ir = system_protocol(app, "Probe standard transfer IR").await;
    assert_eq!(transfer_ir["medium"], "IR");
    assert_eq!(transfer_ir["body"], transfer["body"]);
    // So is the door's, whose pass is stage 4.
    let door = system_protocol(app, "Probe standard door RF").await;
    assert_eq!(door["template"], "door");
    assert_eq!(door["body"]["stages"][4]["action"], "pass");
    let door_ir = system_protocol(app, "Probe standard door IR").await;
    assert_eq!(door_ir["body"], door["body"]);

    // Version 2 tells the executor what it needs (ADR-085): the robot's
    // actions, the payload sensor expected off once the equipment declares
    // completion, and which signals are material, pause and error.
    let actions: Vec<_> = stages.iter().map(|st| st["action"].clone()).collect();
    assert_eq!(actions[3], "dock");
    assert_eq!(actions[5], "transfer");
    assert_eq!(actions[7], "transfer_done");
    assert_eq!(actions[8], "undock");
    assert_eq!(actions.iter().filter(|a| !a.is_null()).count(), 4);
    assert_eq!(stages[6]["expect_off"], json!(["MAT"]));
    assert!(stages[5].get("expect_off").is_none());
    let roles: Vec<_> = transfer["body"]["signals"]["equipment_to_robot"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|sig| {
            sig["role"]
                .as_str()
                .map(|r| (sig["name"].clone(), r.to_owned()))
        })
        .collect();
    assert_eq!(
        roles,
        [
            (json!("MAT"), "material".to_owned()),
            (json!("PAUSE"), "pause".to_owned()),
            (json!("ERROR"), "error".to_owned()),
        ]
    );
    // Equipment that trades no signals: no map, no direction (the task says
    // which way), and stages that are the robot's own actions. See ADR-085.
    let signal_less = system_protocol(app, "Probe standard signal-less transfer").await;
    assert_eq!(signal_less["medium"], "NONE");
    assert!(signal_less["direction"].is_null());
    assert_eq!(
        signal_less["body"]["signals"],
        json!({ "robot_to_equipment": [], "equipment_to_robot": [] })
    );
    let signal_less_actions: Vec<_> = signal_less["body"]["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|st| st["action"].clone())
        .collect();
    assert_eq!(
        signal_less_actions,
        [
            json!("dock"),
            json!("transfer"),
            json!("transfer_done"),
            json!("undock")
        ]
    );

    // The bidirectional branches carry the same marks, numbered on from the
    // shared stages: the load branch expects its place empty up to stage 5.
    let both = system_protocol(app, "Probe standard bidirectional RF").await;
    let load_branch = &both["body"]["branches"][0];
    assert_eq!(load_branch["key"], "load");
    assert_eq!(load_branch["stages"][1]["action"], "dock");
    assert_eq!(load_branch["stages"][3]["expect_off"], json!(["MAT"]));
    assert!(load_branch["stages"][4].get("expect_off").is_none());

    // The charger's version 2 says when the robot docks, closes and opens its
    // charge contactor and leaves, and which signal is the charger's output.
    let charger = system_protocol(app, "Probe standard charger").await;
    let charger_actions: Vec<_> = charger["body"]["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|st| st["action"].clone())
        .collect();
    assert_eq!(
        charger_actions,
        [
            Value::Null,
            json!("dock"),
            json!("charge_connect"),
            Value::Null,
            json!("charge_disconnect"),
            Value::Null,
            json!("undock"),
        ]
    );
    // Leaving a charge dock includes the start warning and the precise slow-down
    // over the way out, so the stage allows as long as docking does.
    assert_eq!(charger["body"]["stages"][6]["timeout_s"], 60);
    assert_eq!(
        charger["body"]["signals"]["equipment_to_robot"][1],
        json!({"bit": 1, "name": "CHARGING", "behavior": "STATE_MIRROR", "role": "charging"})
    );

    // Version 1 is kept as it was, so a solution that pinned it still runs it.
    let seeded_id = transfer["id"].as_str().unwrap();
    let (status, v1) = send(
        app,
        "GET",
        &format!("/api/v1/protocols/{seeded_id}/versions/1"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {v1}");
    assert!(v1["body"]["stages"][3].get("action").is_none());
    assert!(v1["body"]["stages"][6].get("expect_off").is_none());

    let id = transfer["id"].as_str().unwrap();
    let path = format!("/api/v1/protocols/{id}");
    let (status, body) = send(
        app,
        "PUT",
        &path,
        Some(upsert(
            "renamed",
            &Uuid::new_v4().to_string(),
            &custom_body(),
        )),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    let (status, body) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // Clone into an organization: same body, template and direction; v1;
    // medium inherited unless overridden.
    let org = create_org(app).await;
    let clone_name = name("clone");
    let (status, cloned) = send(
        app,
        "POST",
        &format!("{path}/clone"),
        Some(json!({ "name": clone_name, "organization_id": org })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {cloned}");
    assert_eq!(cloned["is_system"], false);
    assert_eq!(cloned["organization_id"], org);
    assert_eq!(cloned["version"], 1);
    assert_eq!(cloned["medium"], "RF");
    assert_eq!(cloned["template"], "transfer");
    assert_eq!(cloned["direction"], "equipment_to_robot");
    assert_eq!(cloned["body"], transfer["body"]);
    let clone_id = cloned["id"].as_str().unwrap().to_owned();

    let (status, ir_clone) = send(
        app,
        "POST",
        &format!("{path}/clone"),
        Some(json!({ "name": name("clone-ir"), "organization_id": org, "medium": "IR" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {ir_clone}");
    assert_eq!(ir_clone["medium"], "IR");
    let ir_clone_id = ir_clone["id"].as_str().unwrap().to_owned();

    // The caller's stage labels name the copy's stages; an unlisted stage keeps
    // its stored name, and a blank label is refused like a blank stage name.
    let first_stage = transfer["body"]["stages"][0]["name"].as_str().unwrap();
    let (status, labelled) = send(
        app,
        "POST",
        &format!("{path}/clone"),
        Some(json!({
            "name": name("clone-labelled"),
            "organization_id": org,
            "stage_names": { first_stage: "  Labelled opening  " },
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {labelled}");
    let mut expected = transfer["body"].clone();
    expected["stages"][0]["name"] = json!("Labelled opening");
    assert_eq!(labelled["body"], expected);
    let labelled_id = labelled["id"].as_str().unwrap().to_owned();
    let (status, body) = send(
        app,
        "POST",
        &format!("{path}/clone"),
        Some(json!({
            "name": name("clone-blank"),
            "organization_id": org,
            "stage_names": { first_stage: " " },
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // Labels do not rename an organization's own protocol when it is cloned.
    let (status, fork) = send(
        app,
        "POST",
        &format!("/api/v1/protocols/{labelled_id}/clone"),
        Some(json!({
            "name": name("clone-fork"),
            "organization_id": org,
            "stage_names": { "Labelled opening": "Renamed" },
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {fork}");
    assert_eq!(fork["body"], expected);
    let fork_id = fork["id"].as_str().unwrap().to_owned();

    // The clone's v1 snapshot exists and matches.
    let (status, versions) = send(
        app,
        "GET",
        &format!("/api/v1/protocols/{clone_id}/versions"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {versions}");
    assert_eq!(versions.as_array().unwrap().len(), 1);
    assert_eq!(versions[0]["version"], 1);
    assert_eq!(versions[0]["body"], transfer["body"]);

    // `filter[organization_id]` scopes the list to the owner.
    let (status, page) = send(
        app,
        "GET",
        &format!("/api/v1/protocols?filter[organization_id]={org}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 4);

    for id in [clone_id, ir_clone_id, labelled_id, fork_id] {
        let (status, _) = send(
            app,
            "DELETE",
            &format!("/api/v1/protocols/{id}"),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    delete_org(app, &org).await;
}

/// A clone copies the body it checked. An edit that lands between the check and
/// the copy cannot carry signals into a protocol over `NONE`: the test holds the
/// table so the clone has read and checked the source and waits to insert, gives
/// the source signals and lets the clone go on.
///
/// The wait it watches for is the only proof the clone got past its check, and a
/// create's insert reads the same, so the test runs on a database of its own:
/// on the shared one a sibling test's create blocked by the same lock would let
/// the edit land before the clone has read the source.
#[tokio::test]
async fn a_clone_copies_the_body_it_checked() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let app = &fx.app;
    let org = create_org(app).await;
    let quiet = json!({
        "signals": { "robot_to_equipment": [], "equipment_to_robot": [] },
        "stages": [{ "name": "wait", "expect": [], "output": [], "timeout_s": 30 }]
    });
    let (status, source) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&name("quiet"), &org, &quiet)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {source}");
    let source_id: Uuid = source["id"].as_str().unwrap().parse().unwrap();

    // SHARE lets the clone read the source but not insert its copy.
    let mut hold = fx.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE protocols IN SHARE MODE")
        .execute(&mut *hold)
        .await
        .unwrap();
    let clone_uri = format!("/api/v1/protocols/{source_id}/clone");
    let cloning = send(
        app,
        "POST",
        &clone_uri,
        Some(json!({ "name": name("quiet-none"), "organization_id": org, "medium": "NONE" })),
        None,
    );
    let edit_while_it_waits = async {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                  WHERE datname = current_database()
                    AND wait_event_type = 'Lock' AND query LIKE 'INSERT INTO protocols%'",
            )
            .fetch_one(&fx.pool)
            .await
            .unwrap();
            if waiting > 0 {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the clone never waited to insert"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        sqlx::query("UPDATE protocols SET body = $2 WHERE id = $1")
            .bind(source_id)
            .bind(sqlx::types::Json(custom_body()))
            .execute(&mut *hold)
            .await
            .unwrap();
        hold.commit().await.unwrap();
    };
    let ((status, cloned), ()) = tokio::join!(cloning, edit_while_it_waits);
    assert_eq!(status, StatusCode::CREATED, "body = {cloned}");
    assert_eq!(cloned["medium"], "NONE");
    assert_eq!(
        cloned["body"]["signals"], quiet["signals"],
        "the clone took the edit made after its check: {cloned}"
    );

    for id in [cloned["id"].as_str().unwrap(), &source_id.to_string()] {
        let (status, body) = send(
            app,
            "DELETE",
            &format!("/api/v1/protocols/{id}"),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    }
    delete_org(app, &org).await;
}

/// An authored protocol: body validation refusals, one name per owner, and an
/// unpinned edit that lands in place (version stays 1).
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn authored_protocol_is_validated_and_edited_in_place() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let org = create_org(app).await;
    let proto_name = name("custom");

    // Refusals: bad medium; a stage naming a signal the map does not define;
    // two signals on one bit.
    let mut bad_medium = upsert(&proto_name, &org, &custom_body());
    bad_medium["medium"] = json!("WIFI");
    let (status, body) = send(app, "POST", "/api/v1/protocols", Some(bad_medium), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    let mut unknown_signal = custom_body();
    unknown_signal["stages"][1]["expect"] = json!(["NOPE"]);
    let (status, body) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&proto_name, &org, &unknown_signal)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    let mut bit_taken = custom_body();
    bit_taken["signals"]["robot_to_equipment"][1]["bit"] = json!(0);
    let (status, body) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&proto_name, &org, &bit_taken)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // Create.
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&proto_name, &org, &custom_body())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["version"], 1);
    assert_eq!(created["active_low"], true);
    assert_eq!(created["template"], "custom");
    assert!(created["direction"].is_null());
    assert_eq!(created["body"], custom_body());

    // One name per owner.
    let (status, body) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&proto_name, &org, &custom_body())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // Unpinned edit: in place, still v1, one snapshot refreshed.
    let path = format!("/api/v1/protocols/{id}");
    let reply = common::admin_request(app, "GET", &path, None, None).await;
    let etag = reply.etag().expect("etag");
    let mut edited = custom_body();
    edited["stages"][1]["timeout_s"] = json!(45);
    let (status, updated) = send(
        app,
        "PUT",
        &path,
        Some(upsert(&proto_name, &org, &edited.clone())),
        Some(&etag),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {updated}");
    assert_eq!(updated["version"], 1);
    assert_eq!(updated["body"]["stages"][1]["timeout_s"], 45);
    let (status, versions) = send(app, "GET", &format!("{path}/versions"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(versions.as_array().unwrap().len(), 1);
    assert_eq!(versions[0]["body"], edited);

    // Stale If-Match is refused.
    let (status, body) = send(
        app,
        "PUT",
        &path,
        Some(upsert(&proto_name, &org, &custom_body())),
        Some(&etag),
    )
    .await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED, "body = {body}");

    // Name search and the owner's delete guard.
    let (status, page) = send(
        app,
        "GET",
        &format!("/api/v1/protocols?filter[name]={}", &proto_name[..12]),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(page["total"].as_i64().unwrap() >= 1);
    let (status, refs) = send(
        app,
        "GET",
        &format!("/api/v1/organizations/{org}/references"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {refs}");
    let protocols_count = refs["counts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["entity"] == "protocols")
        .map(|c| c["count"].as_i64().unwrap())
        .expect("protocols counted");
    assert_eq!(protocols_count, 1);
    let (status, body) = send(
        app,
        "DELETE",
        &format!("/api/v1/organizations/{org}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    let (status, _) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    delete_org(app, &org).await;
}

/// A minimal solution the test can point a pin from: map, background version
/// and world pack seeded directly, the solution through the API.
async fn seed_solution(fx: &Fixture) -> (String, String, Uuid) {
    seed_solution_for(fx, None).await
}

async fn seed_solution_for(fx: &Fixture, org: Option<&str>) -> (String, String, Uuid) {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("pin-map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    // Promotion assembles its pack on the pinned version (ADR-067).
    common::seed_map_version(&fx.pool, map_id, 1).await;
    let hash = format!("test-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir)
         VALUES ($1, $2, '{}', '{}')",
    )
    .bind(map_id)
    .bind(&hash)
    .execute(&fx.pool)
    .await
    .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": name("pin-sol"),
            "map_id": map_id,
            "environment_profile": "SIMULATION",
            "organization_id": org,
            "robot_assignments": common::seed_roster(&fx.pool).await,
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    (sol["id"].as_str().unwrap().to_owned(), hash, map_id)
}

/// A registered unit of `org` whose single port talks `protocol_id`.
///
/// The protocol belongs to the **port** (ADR-063), so placing this unit is how a
/// solution comes to reference one. The caller deletes it in teardown: an
/// organization a unit still points at cannot be deleted.
async fn unit_talking(fx: &Fixture, org: &str, protocol_id: &str) -> String {
    let (status, types) = send(
        &fx.app,
        "GET",
        "/api/v1/equipment-types?filter[kind]=Conveyor&filter[is_system]=true",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {types}");
    let type_id = types["items"][0]["id"].as_str().unwrap().to_owned();
    let (status, unit) = send(
        &fx.app,
        "POST",
        "/api/v1/equipments",
        // The port carries a communication ID: the protocol's medium is RF, and
        // without one the promotion gate refuses (ADR-063).
        Some(
            json!({ "name": name("pin-unit"), "type_id": type_id, "organization_id": org,
                     "ports": [ { "id": "A1", "comm_id": "PIN-A1",
                         "contact_offset": { "x": 400, "y": 0, "z": 700 }, "direct_comm": {
                         "protocol_id": protocol_id, "timeout_overrides": { "1": 45 } } } ] }),
        ),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {unit}");
    unit["id"].as_str().unwrap().to_owned()
}

/// An overlay that clears the layout gate and places `unit_id` — whose port
/// carries the protocol reference.
///
/// A dock and its entry node (ADR-094) and the unit's port wired to the dock's
/// contact node: an enabled port without a contact node fails the gate, and
/// placing a registered unit stands its ports up.
fn overlay_placing(unit_id: &str) -> Value {
    json!({ "data": {
        "zones": [ { "id": "z1", "name": "work-area", "taxonomy": "work",
                     "polygon": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]] } ],
        "nodes": [ { "id": "N0", "position": { "x": -2.0, "y": 0.0, "theta": 0.0 } },
                   { "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 },
                     "constraints": ["dock", "no-rotation"] } ],
        "links": [ { "id": "in", "from": "N0", "to": "N1", "drive": { "precise": true } },
                   { "id": "out", "from": "N1", "to": "N0",
                     "drive": { "orientation": std::f64::consts::PI, "precise": true } } ],
        "ports": [ { "id": "pl-1-A1", "equip_id": "pl-1", "equipment_port_id": "A1",
                     "node_id": "N1" } ],
        "equipments": [ { "id": "pl-1", "equipment_id": unit_id,
                          "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } } ]
    } })
}

/// A unit a teardown no longer needs. Placements are gone by then (the solution
/// row went first), so the guard that keeps a placed unit does not fire.
async fn delete_unit(app: &Router, unit_id: &str) {
    let (status, body) = send(
        app,
        "DELETE",
        &format!("/api/v1/equipments/{unit_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
}

async fn teardown_solution(pool: &PgPool, solution_id: &str, hash: &str, map_id: Uuid) {
    let id = Uuid::parse_str(solution_id).unwrap();
    // Promotion leaves a gate row and audit entries that do not cascade.
    sqlx::query("DELETE FROM promotion_gates WHERE solution_id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_log WHERE target_type = 'solution' AND target_id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM world_packs WHERE world_pack_hash = $1")
        .bind(hash)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(map_id)
        .execute(pool)
        .await
        .unwrap();
}

/// A head pinned by a non-draft solution is not rewritten: the edit becomes the
/// next version, the old pin still resolves, and the protocol cannot be deleted
/// while pinned (ADR-063).
#[tokio::test]
async fn pinned_head_moves_to_a_new_version_and_refuses_delete() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let org = create_org(app).await;
    let proto_name = name("pinned");
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&proto_name, &org, &custom_body())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/protocols/{id}");

    let (solution_id, hash, map_id) = seed_solution(&fx).await;
    // A draft pin does not freeze the head …
    sqlx::query("UPDATE solutions SET protocol_pins = $2 WHERE id = $1")
        .bind(Uuid::parse_str(&solution_id).unwrap())
        .bind(json!([{ "protocol_id": id, "version": 1 }]))
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, row) = send(app, "GET", &path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(row["referenced_by_count"], 1);
    let mut edited = custom_body();
    edited["stages"][0]["timeout_s"] = json!(90);
    let (status, updated) = send(
        app,
        "PUT",
        &path,
        Some(upsert(&proto_name, &org, &edited)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {updated}");
    assert_eq!(updated["version"], 1, "a draft pin edits in place");

    // … a live pin does: the edit becomes v2 and v1 keeps what was pinned.
    sqlx::query("UPDATE solutions SET lifecycle = 'live' WHERE id = $1")
        .bind(Uuid::parse_str(&solution_id).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    let mut edited_again = custom_body();
    edited_again["stages"][0]["timeout_s"] = json!(120);
    let renamed = name("pinned-v2");
    let (status, bumped) = send(
        app,
        "PUT",
        &path,
        Some(upsert(&renamed, &org, &edited_again.clone())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {bumped}");
    assert_eq!(bumped["version"], 2);
    assert_eq!(bumped["name"], renamed);

    let (status, v1) = send(app, "GET", &format!("{path}/versions/1"), None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {v1}");
    assert_eq!(v1["name"], proto_name);
    assert_eq!(v1["body"]["stages"][0]["timeout_s"], 90);
    let (status, v2) = send(app, "GET", &format!("{path}/versions/2"), None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {v2}");
    assert_eq!(v2["body"], edited_again);
    let (status, _) = send(app, "GET", &format!("{path}/versions/3"), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // v2 is pinned by nobody: the next edit stays v2.
    let (status, again) = send(
        app,
        "PUT",
        &path,
        Some(upsert(&renamed, &org, &custom_body())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {again}");
    assert_eq!(again["version"], 2);

    // Pinned (at any version) ⇒ no delete.
    let (status, body) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    teardown_solution(&fx.pool, &solution_id, &hash, map_id).await;
    let (status, _) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    delete_org(app, &org).await;
}

/// Promotion pins the overlay's protocols at their head version (ADR-063).
///
/// The pin survives a later edit (which becomes v2), the pinned protocol cannot be
/// deleted, and a reference that no longer resolves fails the `pins_resolve` gate
/// check instead of going live.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn promotion_pins_referenced_protocols_at_head_version() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let org = create_org(app).await;
    let proto_name = name("pin-src");
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&proto_name, &org, &custom_body())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let protocol_id = created["id"].as_str().unwrap().to_owned();

    // A draft of this organization places a unit whose port talks the protocol.
    let (solution_id, hash, map_id) = seed_solution_for(&fx, Some(&org)).await;
    let unit_id = unit_talking(&fx, &org, &protocol_id).await;
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{solution_id}/overlay"),
        Some(overlay_placing(&unit_id)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let (status, draft) = send(
        app,
        "GET",
        &format!("/api/v1/solutions/{solution_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(draft["protocol_pins"], json!([]), "a draft has no pins yet");

    // Before promotion the reference is a draft's: no pin, one placement.
    let path = format!("/api/v1/protocols/{protocol_id}");
    let (status, row) = send(app, "GET", &path, None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["referenced_by_count"], 1);
    assert_eq!(row["referenced_by"], json!({ "live": 0, "draft": 1 }));
    let (status, refs) = send(app, "GET", &format!("{path}/pins"), None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {refs}");
    assert_eq!(refs.as_array().unwrap().len(), 1);
    assert_eq!(refs[0]["solution_id"], solution_id);
    assert_eq!(refs[0]["lifecycle"], "draft");
    assert!(refs[0]["version"].is_null(), "a draft pins nothing yet");
    assert_eq!(refs[0]["placements"], 1);
    assert_eq!(refs[0]["organization_id"], org);

    // Promote: the manifest pins v1.
    common::ensure_live_fleet(&fx.pool, &solution_id).await;
    let (status, outcome) = send(
        app,
        "POST",
        &format!("/api/v1/solutions/{solution_id}/promote"),
        Some(json!({})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true, "gate = {}", outcome["gate"]);
    assert_eq!(
        gate_check(&outcome["gate"], "pins_resolve")["status"],
        "passed"
    );
    assert_eq!(
        outcome["solution"]["protocol_pins"],
        json!([{ "protocol_id": protocol_id, "version": 1 }])
    );

    // Now the reference is live and pinned at v1 — what the save-time notice
    // reads ("1 live solution pins v1").
    let (status, row) = send(app, "GET", &path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(row["referenced_by"], json!({ "live": 1, "draft": 0 }));
    let (status, refs) = send(app, "GET", &format!("{path}/pins"), None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {refs}");
    assert_eq!(refs.as_array().unwrap().len(), 1);
    assert_eq!(refs[0]["lifecycle"], "live");
    assert_eq!(refs[0]["version"], 1);
    assert_eq!(refs[0]["placements"], 1);
    let (status, _) = send(
        app,
        "GET",
        &format!("/api/v1/protocols/{}/pins", Uuid::new_v4()),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The live pin freezes v1: an edit becomes v2 and the pin stays on v1.
    let mut edited = custom_body();
    edited["stages"][1]["timeout_s"] = json!(99);
    let (status, bumped) = send(
        app,
        "PUT",
        &path,
        Some(upsert(&proto_name, &org, &edited)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {bumped}");
    assert_eq!(bumped["version"], 2);
    assert_eq!(bumped["referenced_by_count"], 1);
    let (status, live) = send(
        app,
        "GET",
        &format!("/api/v1/solutions/{solution_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(live["protocol_pins"][0]["version"], 1);
    let (status, v1) = send(app, "GET", &format!("{path}/versions/1"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        v1["body"]["stages"][1]["timeout_s"], 30,
        "v1 keeps the pinned body"
    );
    let (status, body) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // A second draft references a protocol that vanishes underneath it (bypassing
    // the guard): the `pins_resolve` check fails and nothing goes live.
    let (status, doomed) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&name("pin-doomed"), &org, &custom_body())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {doomed}");
    let doomed_id = doomed["id"].as_str().unwrap().to_owned();
    let (solution2, hash2, map2) = seed_solution_for(&fx, Some(&org)).await;
    let doomed_unit = unit_talking(&fx, &org, &doomed_id).await;
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{solution2}/overlay"),
        Some(overlay_placing(&doomed_unit)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    sqlx::query("DELETE FROM protocols WHERE id = $1")
        .bind(Uuid::parse_str(&doomed_id).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    common::ensure_live_fleet(&fx.pool, &solution2).await;
    let (status, outcome) = send(
        app,
        "POST",
        &format!("/api/v1/solutions/{solution2}/promote"),
        Some(json!({})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], false);
    assert_eq!(
        gate_check(&outcome["gate"], "pins_resolve")["status"],
        "failed"
    );
    assert_eq!(outcome["solution"]["lifecycle"], "draft");

    teardown_solution(&fx.pool, &solution2, &hash2, map2).await;
    teardown_solution(&fx.pool, &solution_id, &hash, map_id).await;
    delete_unit(app, &doomed_unit).await;
    delete_unit(app, &unit_id).await;
    let (status, _) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    delete_org(app, &org).await;
}

/// A rollback judges the ports of the pack it runs, not today's unit facts, and
/// shows what the site changed since (ADR-020).
///
/// The job template drives to the port by its label. Renaming the label in master
/// data after the solution retired leaves the recorded pack resolving it, so the
/// rollback still promotes; the renamed port is listed by the advisory check.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn a_rollback_judges_the_ports_of_the_pack_it_runs() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let org = create_org(app).await;
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&name("rollback-ports"), &org, &custom_body())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let protocol_id = created["id"].as_str().unwrap().to_owned();
    let (status, types) = send(
        app,
        "GET",
        "/api/v1/equipment-types?filter[kind]=Conveyor&filter[is_system]=true",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {types}");
    let type_id = types["items"][0]["id"].as_str().unwrap().to_owned();
    let port = |label: &str| {
        json!([ { "id": "A1", "label": label, "comm_id": "RB-A1",
                  "contact_offset": { "x": 400, "y": 0, "z": 700 },
                  "direct_comm": { "protocol_id": protocol_id } } ])
    };
    let (status, unit) = send(
        app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": name("rollback-unit"), "type_id": type_id,
                     "organization_id": org, "ports": port("inbound") })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {unit}");
    let unit_id = unit["id"].as_str().unwrap().to_owned();
    let (status, template) = send(
        app,
        "POST",
        "/api/v1/job-templates",
        Some(json!({
            "name": name("rollback-jt"),
            "mission_skeleton": [{ "kind": "Primitive", "action": "move", "target": "inbound" }]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {template}");
    let template_id = template["id"].as_str().unwrap().to_owned();

    let (a, hash, map_id) = seed_solution_for(&fx, Some(&org)).await;
    sqlx::query("UPDATE solutions SET job_template_ids = $2 WHERE id = $1")
        .bind(Uuid::parse_str(&a).unwrap())
        .bind(json!([template_id]))
        .execute(&fx.pool)
        .await
        .unwrap();
    let place = |id: String| {
        let unit_id = unit_id.clone();
        async move {
            let (status, body) = send(
                app,
                "PUT",
                &format!("/api/v1/solutions/{id}/overlay"),
                Some(overlay_placing(&unit_id)),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK, "body = {body}");
        }
    };
    let pool = &fx.pool;
    let promote = |id: String| async move {
        common::ensure_live_fleet(pool, &id).await;
        let (status, outcome) = send(
            app,
            "POST",
            &format!("/api/v1/solutions/{id}/promote"),
            Some(json!({})),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "body = {outcome}");
        outcome
    };
    place(a.clone()).await;
    let first = promote(a.clone()).await;
    assert_eq!(first["promoted"], true, "gate = {}", first["gate"]);
    let ran = first["solution"]["world_pack_hash"].clone();

    // The next live on the same background retires A.
    let (status, b) = send(
        app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": name("rollback-b"),
            "map_id": map_id,
            "environment_profile": "SIMULATION",
            "organization_id": org,
            "robot_assignments": common::seed_roster(&fx.pool).await,
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {b}");
    let b = b["id"].as_str().unwrap().to_owned();
    place(b.clone()).await;
    let second = promote(b.clone()).await;
    assert_eq!(second["promoted"], true, "gate = {}", second["gate"]);

    // The site renames the port in master data.
    let (status, renamed) = send(
        app,
        "PUT",
        &format!("/api/v1/equipments/{unit_id}"),
        Some(json!({
            "name": unit["name"], "type_id": type_id, "properties": unit["properties"],
            "capabilities": unit["capabilities"], "organization_id": org,
            "ports": port("renamed"),
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {renamed}");

    let back = promote(a.clone()).await;
    assert_eq!(back["promoted"], true, "gate = {}", back["gate"]);
    assert_eq!(back["solution"]["world_pack_hash"], ran);
    assert_eq!(
        gate_check(&back["gate"], "instruction_targets_resolve")["status"],
        "passed",
        "the pack still names the port inbound"
    );
    let drift = gate_check(&back["gate"], "recorded_ports_current");
    assert_eq!(drift["status"], "failed", "{drift}");
    assert_eq!(drift["severity"], "advisory", "{drift}");
    assert_eq!(
        drift["detail_code"], "gate.recorded_ports_changed",
        "{drift}"
    );
    assert_eq!(drift["detail_params"]["count"], 1, "{drift}");
    assert_eq!(
        drift["detail_params"]["ports"],
        json!(["inbound (label)"]),
        "{drift}"
    );
    // A draft assembles from today's facts: nothing to differ.
    assert_eq!(
        gate_check(&second["gate"], "recorded_ports_current")["status"],
        "passed"
    );

    let b_id = Uuid::parse_str(&b).unwrap();
    for sql in [
        "DELETE FROM promotion_gates WHERE solution_id = $1",
        "DELETE FROM audit_log WHERE target_type = 'solution' AND target_id = $1",
        "DELETE FROM solutions WHERE id = $1",
    ] {
        sqlx::query(sql).bind(b_id).execute(&fx.pool).await.unwrap();
    }
    teardown_solution(&fx.pool, &a, &hash, map_id).await;
    delete_unit(app, &unit_id).await;
    sqlx::query("DELETE FROM job_templates WHERE id = $1")
        .bind(Uuid::parse_str(&template_id).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, _) = send(
        app,
        "DELETE",
        &format!("/api/v1/protocols/{protocol_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    delete_org(app, &org).await;
}

/// A save racing a promotion decides whether the head is pinned under the head's
/// row lock: a pin published while the save waits makes the save the next
/// version, and the pinned version keeps the body that was pinned (ADR-065).
#[tokio::test]
async fn a_save_that_waits_on_a_pin_becomes_the_next_version() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let org = create_org(app).await;
    let proto_name = name("raced-save");
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&proto_name, &org, &custom_body())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/protocols/{id}");
    let (solution_id, hash, map_id) = seed_solution(&fx).await;

    // The promotion's commit, holding the head for share while it publishes.
    let mut promotion = fx.pool.begin().await.unwrap();
    let holder = common::backend_pid(&mut promotion).await;
    sqlx::query("SELECT 1 FROM protocols WHERE id = $1::uuid FOR SHARE")
        .bind(&id)
        .execute(&mut *promotion)
        .await
        .unwrap();
    let mut edited = custom_body();
    edited["stages"][1]["timeout_s"] = json!(99);
    let save = send(
        app,
        "PUT",
        &path,
        Some(upsert(&proto_name, &org, &edited)),
        None,
    );
    let publish = async {
        common::wait_until_blocked_by(&fx.pool, holder).await;
        sqlx::query("UPDATE solutions SET lifecycle = 'live', protocol_pins = $2 WHERE id = $1")
            .bind(Uuid::parse_str(&solution_id).unwrap())
            .bind(json!([{ "protocol_id": id, "version": 1 }]))
            .execute(&mut *promotion)
            .await
            .unwrap();
        promotion.commit().await.unwrap();
    };
    let ((status, saved), ()) = tokio::join!(save, publish);
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    assert_eq!(
        saved["version"], 2,
        "the pin landed before the save decided"
    );

    let (status, v1) = send(app, "GET", &format!("{path}/versions/1"), None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {v1}");
    assert_eq!(v1["body"], custom_body(), "v1 keeps the pinned body");

    teardown_solution(&fx.pool, &solution_id, &hash, map_id).await;
    let (status, _) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    delete_org(app, &org).await;
}

/// A protocol saved in place after the gate read it, but before the promotion
/// locked it, fails the promotion: the pack would carry the body the gate read
/// under a version whose snapshot now holds another (ADR-065).
#[tokio::test]
async fn a_promotion_refuses_a_protocol_saved_in_place_under_it() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let org = create_org(app).await;
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&name("raced-pin"), &org, &custom_body())),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let protocol_id = created["id"].as_str().unwrap().to_owned();
    let (solution_id, hash, map_id) = seed_solution_for(&fx, Some(&org)).await;
    let unit_id = unit_talking(&fx, &org, &protocol_id).await;
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{solution_id}/overlay"),
        Some(overlay_placing(&unit_id)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    common::ensure_live_fleet(&fx.pool, &solution_id).await;

    // An in-place save, holding the head while the promotion runs.
    let mut save = fx.pool.begin().await.unwrap();
    let holder = common::backend_pid(&mut save).await;
    sqlx::query("SELECT 1 FROM protocols WHERE id = $1::uuid FOR UPDATE")
        .bind(&protocol_id)
        .execute(&mut *save)
        .await
        .unwrap();
    let promote_uri = format!("/api/v1/solutions/{solution_id}/promote");
    let promote = send(app, "POST", &promote_uri, Some(json!({})), None);
    let rewrite = async {
        common::wait_until_blocked_by(&fx.pool, holder).await;
        let mut changed = custom_body();
        changed["stages"][1]["timeout_s"] = json!(99);
        sqlx::query("UPDATE protocols SET body = $2, updated_at = now() WHERE id = $1::uuid")
            .bind(&protocol_id)
            .bind(&changed)
            .execute(&mut *save)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE protocol_versions SET body = $2 WHERE protocol_id = $1::uuid AND version = 1",
        )
        .bind(&protocol_id)
        .bind(&changed)
        .execute(&mut *save)
        .await
        .unwrap();
        save.commit().await.unwrap();
    };
    let ((status, outcome), ()) = tokio::join!(promote, rewrite);
    assert_eq!(status, StatusCode::CONFLICT, "body = {outcome}");
    assert!(
        outcome.to_string().contains("changed_while_promoting"),
        "body = {outcome}"
    );
    let (status, still) = send(
        app,
        "GET",
        &format!("/api/v1/solutions/{solution_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(still["lifecycle"], "draft");

    teardown_solution(&fx.pool, &solution_id, &hash, map_id).await;
    delete_unit(app, &unit_id).await;
    let (status, _) = send(
        app,
        "DELETE",
        &format!("/api/v1/protocols/{protocol_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    delete_org(app, &org).await;
}

//! A running fleet holds the job templates its solution is built on (ADR-065):
//! a live solution its pins, a draft the templates it declares, at their head.
//!
//! Skips without `TEST_DATABASE_URL` (the same gate as `crud.rs`).
// Integration-test binary: a panic in a fixture helper *is* this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{Fixture, name, scratch_fixture, send};

/// A job template whose one step drives to `target`; returns its id.
async fn template(fx: &Fixture, target: &str) -> String {
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/job-templates",
        Some(json!({
            "name": name("jt"),
            "mission_skeleton": [{ "kind": "Primitive", "action": "move", "target": target }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {body}");
    body["id"].as_str().unwrap().to_owned()
}

/// Saves template `id` again with its step driving to `target`: a new head version.
async fn retarget(fx: &Fixture, id: &str, target: &str) {
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/job-templates/{id}"),
        Some(json!({
            "name": name("jt"),
            "mission_skeleton": [{ "kind": "Primitive", "action": "move", "target": target }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
}

/// A draft on a background of its own that declares `templates`, running on a
/// stand-in fleet of its own that has taken its start.
async fn running_draft(
    fx: &Fixture,
    templates: &[&str],
) -> (String, common::stand_in_fleet::StandIn) {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("jt-map"))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    common::seed_map_version(&fx.pool, map_id, 1).await;
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": name("jt-sol"), "map_id": map_id, "job_template_ids": templates })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let install = common::seed_sw_instance(&fx.pool, "jt-fleet").await;
    sqlx::query("UPDATE sw_instances SET service_url = $2 WHERE id = $1")
        .bind(install)
        .bind(&url)
        .execute(&fx.pool)
        .await
        .expect("fleet install");
    sqlx::query(
        "UPDATE solutions SET fleet_sw_instance_id = $2, state = 'Running(Simulation)'
          WHERE id = $1::uuid",
    )
    .bind(&id)
    .bind(install)
    .execute(&fx.pool)
    .await
    .expect("running");
    // Syncs go only in a session whose start has finished (ADR-084).
    probe_solution_server::fleet_client::commission_robots(&fx.pool, id.parse().unwrap())
        .await
        .expect("the start's InitFleet");
    (id, fleet)
}

/// What the fleet last heard of `id`'s job templates.
fn last_templates(fleet: &common::stand_in_fleet::StandIn, id: &str) -> String {
    let prefix = format!("templates {id} ");
    fleet
        .heard()
        .iter()
        .rev()
        .find_map(|h| h.strip_prefix(&prefix).map(str::to_owned))
        .unwrap_or_else(|| panic!("no templates for {id} in {:?}", fleet.heard()))
}

async fn sync(fx: &Fixture, id: &str) {
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/sync-fleet"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
}

/// A draft simulates what it will run live: the templates it declares, at their
/// head, and no other.
#[tokio::test]
async fn a_draft_runs_the_templates_it_declares_at_their_head() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let declared = template(&fx, "N1").await;
    let other = template(&fx, "N7").await;
    let (id, fleet) = running_draft(&fx, &[&declared]).await;

    sync(&fx, &id).await;
    assert_eq!(last_templates(&fleet, &id), format!("{declared}=N1"));
    assert!(!last_templates(&fleet, &id).contains(&other));

    // A saved head reaches the draft at once.
    retarget(&fx, &declared, "N2").await;
    assert_eq!(last_templates(&fleet, &id), format!("{declared}=N2"));
}

/// A live solution runs the versions it pinned at promotion: a template saved
/// since does not reach it, however often the fleet is synced.
#[tokio::test]
async fn a_live_solution_runs_the_template_versions_it_pinned() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let declared = template(&fx, "N1").await;
    let (id, fleet) = running_draft(&fx, &[&declared]).await;
    sqlx::query("UPDATE solutions SET state = 'Created' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&fx.pool)
        .await
        .unwrap();
    common::make_assemblable(&fx.pool, &id).await;
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "pin runtime test" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "promote: {body}");
    assert_eq!(body["promoted"], json!(true), "promote: {body}");
    let pins: Value = body["solution"]["job_template_pins"].clone();
    assert_eq!(pins[0]["version"], json!(1), "{pins}");
    sqlx::query("UPDATE solutions SET state = 'Running(Live)' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&fx.pool)
        .await
        .unwrap();

    retarget(&fx, &declared, "N9").await;
    sync(&fx, &id).await;
    assert_eq!(
        last_templates(&fleet, &id),
        format!("{declared}=N1"),
        "the pinned version, not the head"
    );
}

/// The gate judges the template versions promotion pins, not the heads read again
/// a moment later: a template saved while the gate runs must not let it pass one
/// version and pin another.
///
/// The head's snapshot is made to drive to a node the layout lacks while the head
/// row still drives to one it has, which is what the gate would see if the head
/// moved between the pin read and the target check.
#[tokio::test]
async fn the_gate_judges_the_template_versions_it_pins() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let declared = template(&fx, "N1").await;
    let (id, _fleet) = running_draft(&fx, &[&declared]).await;
    sqlx::query("UPDATE solutions SET state = 'Created' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&fx.pool)
        .await
        .unwrap();
    common::make_assemblable(&fx.pool, &id).await;
    sqlx::query(
        "UPDATE job_template_versions
            SET mission_skeleton = '[{\"kind\":\"Primitive\",\"action\":\"move\",\"target\":\"N99\"}]'
          WHERE template_id = $1::uuid AND version = 1",
    )
    .bind(&declared)
    .execute(&fx.pool)
    .await
    .unwrap();

    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "promote: {body}");
    let check = body["gate"]["checks"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|c| c["key"] == "instruction_targets_resolve")
        })
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(check["status"], json!("failed"), "{body}");
}

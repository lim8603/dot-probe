//! Software instance integration test (ADR-046).
//!
//! Through the router on a real database: instance CRUD, the three-tier join on
//! each row (*which organization runs which package and version*), the
//! organization filter and its inheritance from the host agent, host × build
//! uniqueness, vocabulary 422s, machine binding and its host kind, the delete
//! guards with **positive controls** (the instance really blocks, and clearing it
//! unblocks), and the gates in front of operating an instance through its agent.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test sw_instances
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::json;

mod common;
use common::{Fixture, fixture, name, send};

/// Seeds a package → release → one **linux build** directly and returns the
/// **artifact id** an instance points at.
///
/// The upload path is multipart + Ed25519 signing and belongs to `ota.rs`; this
/// suite is about the three tiers standing on it.
async fn seed_release(fx: &Fixture, version: &str) -> uuid::Uuid {
    let package_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("rel"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed package");

    let release_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, $2) RETURNING id",
    )
    .bind(package_id)
    .bind(version)
    .fetch_one(&fx.pool)
    .await
    .expect("seed release");

    sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts
            (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null')
         RETURNING id",
    )
    .bind(release_id)
    // `package_hash` is UNIQUE, so builds seeded by one suite must not collide.
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("seed artifact")
}

async fn seed_org(fx: &Fixture) -> String {
    let (status, org) = send(
        &fx.app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": name("org"), "code": format!("SWI-{}", &uuid::Uuid::new_v4().to_string()[..8]) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {org}");
    org["id"].as_str().expect("org id").to_owned()
}

/// A row names *organization × package × version* by itself; that is the view's whole job.
#[tokio::test]
async fn list_row_carries_org_model_version() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let org_id = seed_org(&fx).await;
    let host = name("host");

    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "organization_id": org_id,
            "host_name": host,
            "host_address": "10.0.0.9:7000",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();

    // Registration is manual and the state comes from an agent, of which there is
    // none yet, so the default is `Unknown`. Nothing unseen is recorded as `Running`.
    assert_eq!(created["source"], "Manual");
    assert_eq!(created["state"], "Unknown");

    let (status, got) = send(&fx.app, "GET", &format!("/api/v1/sw-instances/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    // The three-tier join: without it the list screen would look up the release separately.
    assert_eq!(got["release_version"], "1.0.0");
    assert_eq!(got["target_device_type"], "server");
    assert!(
        got["package_name"].as_str().is_some_and(|n| !n.is_empty()),
        "the package name must be carried: {got}"
    );
    assert!(
        got["organization_name"].as_str().is_some(),
        "the organization name must be carried: {got}"
    );

    // The organization filter is what the organization label is for (ADR-030: the
    // user sets filters).
    let (status, page) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances?filter[organization_id]={org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 1, "body = {page}");
    assert_eq!(page["items"][0]["id"], id);
}

/// The same build cannot be installed twice on one host. A different version is a
/// different build, so a second version may stand on the same host; moving a row
/// onto a build the host already has is refused like a duplicate.
#[tokio::test]
async fn same_host_same_release_rejected_but_upgrade_allowed() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let v1 = seed_release(&fx, "1.0.0").await;
    let v2 = seed_release(&fx, "2.0.0").await;
    let host = name("host");

    let body = |release: uuid::Uuid| json!({ "artifact_id": release, "host_name": host });

    let (status, created) = send(&fx.app, "POST", "/api/v1/sw-instances", Some(body(v1))).await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();

    let (status, dup) = send(&fx.app, "POST", "/api/v1/sw-instances", Some(body(v1))).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {dup}");

    // Positive control: the constraint blocks only the *same* build. If another
    // version on the same host were blocked too, there would be no upgrade path.
    let (status, other) = send(&fx.app, "POST", "/api/v1/sw-instances", Some(body(v2))).await;
    assert_eq!(status, StatusCode::CREATED, "body = {other}");

    // Then move the existing row onto v2, as an upgrade would.
    let (status, got) = send(&fx.app, "GET", &format!("/api/v1/sw-instances/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, moved) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/sw-instances/{id}"),
        Some(json!({ "artifact_id": v2, "host_name": got["host_name"], "state": "Running" })),
    )
    .await;
    // Another row just put v2 on the same host, so the unique constraint rightly refuses.
    assert_eq!(status, StatusCode::CONFLICT, "body = {moved}");

    // Once that row is gone, the upgrade in place goes through.
    let other_id = other["id"].as_str().expect("id");
    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/sw-instances/{other_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, moved) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/sw-instances/{id}"),
        Some(json!({ "artifact_id": v2, "host_name": got["host_name"], "state": "Running" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {moved}");
    assert_eq!(moved["artifact_id"], json!(v2));
}

/// An out-of-vocabulary value is refused with a 422 naming the field before the
/// CHECK constraint is reached; a blank host name is refused too.
#[tokio::test]
async fn vocabulary_is_validated_before_the_constraint() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;

    for (field, bad) in [("state", "Alive"), ("source", "Magic")] {
        let mut body = json!({ "artifact_id": artifact_id, "host_name": name("host") });
        body[field] = json!(bad);
        let (status, err) = send(&fx.app, "POST", "/api/v1/sw-instances", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {err}");
        let detail = err.to_string();
        assert!(
            detail.contains(field),
            "the refusal must name the field: {detail}"
        );
    }

    let (status, err) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({ "artifact_id": artifact_id, "host_name": "   " })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {err}");
}

/// The organization delete guard counts instances, **with a positive control**.
///
/// A row added to the reference table is easy to miss silently, and a missing one
/// lets data be deleted behind a screen that says nothing references it. So the
/// test checks both the block and that **clearing the instance unblocks it**: the
/// first half alone cannot tell this apart from a guard that always blocks.
#[tokio::test]
async fn organization_delete_guard_counts_instances() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let org_id = seed_org(&fx).await;

    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "organization_id": org_id,
            "host_name": name("host"),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let instance_id = created["id"].as_str().expect("id").to_owned();

    // What the statistics card reads: the entity must be listed here to get a cell on screen.
    let (status, refs) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/organizations/{org_id}/references"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let counts = refs["counts"].as_array().expect("counts");
    let sw = counts
        .iter()
        .find(|c| c["entity"] == "sw_instances")
        .unwrap_or_else(|| panic!("no sw_instances row: {refs}"));
    assert_eq!(sw["count"], 1);

    let (status, blocked) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/organizations/{org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {blocked}");
    assert!(
        blocked.to_string().contains("sw_instances"),
        "the refusal must say what blocks it: {blocked}"
    );

    // Positive control: once the instance is removed the same delete passes.
    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/sw-instances/{instance_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, freed) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/organizations/{org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {freed:?}");
}

/// A build an instance holds cannot be deleted (foreign key): deleting it would
/// lose what is running there.
#[tokio::test]
async fn release_with_live_instance_cannot_be_deleted() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({ "artifact_id": artifact_id, "host_name": name("host") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");

    let result: Result<_, sqlx::Error> =
        sqlx::query("DELETE FROM sw_release_artifacts WHERE id = $1")
            .bind(artifact_id)
            .execute(&fx.pool)
            .await;
    let err = result.expect_err("deleting a build an instance holds must be refused");
    assert_eq!(
        err.as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .as_deref(),
        Some("23503"),
        "must be a foreign key violation: {err}"
    );
}

/// Seeds one robot model and one robot instance, the other side of the binding tests.
async fn seed_robot(fx: &Fixture) -> (uuid::Uuid, String) {
    let model_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO robot_models (name, robot_type) VALUES ($1, 'amr') RETURNING id",
    )
    .bind(name("model"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed model");

    let serial = name("sn");
    let robot_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model_id)
    .bind(&serial)
    .fetch_one(&fx.pool)
    .await
    .expect("seed robot");
    (robot_id, serial)
}

/// Force stop is **Developer only** and **spares machine-bound instances**.
///
/// A process bound to a machine (here a robot) cannot be force-killed without the
/// fleet's safety check. Only an unbound host process passes the binding gate and
/// reaches the agent, and the failure at the dead address is the proof that it
/// passed.
#[tokio::test]
async fn force_stop_is_developer_only_and_spares_machine_bound_instances() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let dev = common::developer_token().await;
    // A port nobody listens on, so connecting always fails. That failure proves the
    // request got past the binding gate as far as connect.
    let dead_addr = "127.0.0.1:59";

    // ── An instance bound to a robot (it doubles as that robot's host agent) ──
    let bound_artifact = seed_release(&fx, "1.0.0").await;
    let (robot_id, _serial) = seed_robot(&fx).await;
    let bound_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, host_kind, robot_instance_id, agent_id, state)
         VALUES ($1, $2, $3, 'Robot', $4, $5, 'Unresponsive') RETURNING id",
    )
    .bind(bound_artifact)
    .bind(name("robot-host"))
    .bind(dead_addr)
    .bind(robot_id)
    .bind(name("agt"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed robot-bound host agent");

    // A Developer, but bound to a robot → refused before the agent is reached.
    let reply = common::request(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{bound_id}/force-stop"),
        None,
        common::Opts {
            token: Some(&dev),
            ..common::Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "body = {}", reply.body);
    assert!(
        reply.body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("bound to a robot"),
        "the refusal must name the safety boundary: {}",
        reply.body
    );

    // ── A host process bound to no machine (server), at a dead agent address ──
    let free_artifact = seed_release(&fx, "2.0.0").await;
    let free_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, host_kind, agent_id, state)
         VALUES ($1, $2, $3, 'Server', $4, 'Unresponsive') RETURNING id",
    )
    .bind(free_artifact)
    .bind(name("server-host"))
    .bind(dead_addr)
    .bind(name("agt"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed unbound host agent");

    // Developer + unbound → past the binding gate to the agent; the dead address fails it.
    let reply = common::request(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{free_id}/force-stop"),
        None,
        common::Opts {
            token: Some(&dev),
            ..common::Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "body = {}", reply.body);
    assert!(
        reply.body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("did not answer"),
        "an unbound instance reaches connect (binding gate passed): {}",
        reply.body
    );

    // ── The action is Developer only: an Administrator, one rung below, is refused. ──
    let admin = common::auth_token().await;
    let reply = common::request(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{free_id}/force-stop"),
        None,
        common::Opts {
            token: Some(&admin),
            ..common::Opts::default()
        },
    )
    .await;
    assert_eq!(
        reply.status,
        StatusCode::FORBIDDEN,
        "an Administrator cannot force stop: {}",
        reply.body
    );
}

/// **A binding answers "which machine is it".**
///
/// The point is that the list carries the serial: people pick machines, not UUIDs.
#[tokio::test]
async fn an_instance_bound_to_a_robot_says_which_machine_it_is() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (robot_id, serial) = seed_robot(&fx).await;
    let host = name("host");

    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": host,
            "host_kind": "Robot",
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");

    let (status, listed) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances?filter[robot_instance_id]={robot_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {listed}");
    let row = &listed["items"][0];
    assert_eq!(row["host_name"], host);
    assert_eq!(
        row["robot_serial_number"], serial,
        "the list has to name the machine, not just its id: {listed}"
    );
    assert!(row["equipment_name"].is_null());

    // **The serial must be searchable too.** On a site with 200 robots there are 400+
    // instances and host names do not map to "robot 110"; with an id-only filter people
    // end up matching IPs by eye. A fragment must match as well: people type the
    // number, not the whole serial.
    let fragment = &serial[serial.len() - 4..];
    let (status, searched) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances?filter[robot_serial_number]={fragment}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {searched}");
    assert!(
        searched["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|r| r["host_name"] == host.as_str()),
        "searching by a serial fragment has to find the install: {searched}"
    );
}

/// **A binding follows the host kind.** A mismatch means one of the two is false
/// with no way to tell which, so the two fields guard each other. The reverse is
/// not enforced: a kind may be set and the machine attached later (the robot may
/// not be in the master data yet).
#[tokio::test]
async fn binding_requires_the_matching_host_kind() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (robot_id, _serial) = seed_robot(&fx).await;

    // A robot is bound but the kind is `Server`: refused.
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "Server",
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // No kind at all is refused too: there is a binding, but the record cannot say what it is.
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // Matching them passes.
    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "Robot",
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");

    // **Positive control**: a kind without a binding is fine. The robot may not be
    // in the records yet; the kind is set at approval and the binding attaches later.
    let (status, later) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "Robot",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {later}");

    // A value outside the vocabulary is refused before the CHECK constraint.
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "robot",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
}

/// **One instance holds at most one machine.** Given both, the reason comes back
/// before the DB CHECK.
#[tokio::test]
async fn an_instance_cannot_be_two_machines_at_once() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (robot_id, _) = seed_robot(&fx).await;
    let equipment_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO equipments (name, type_id)
         VALUES ($1, (SELECT id FROM equipment_types WHERE is_system AND kind = 'Conveyor'))
         RETURNING id",
    )
    .bind(name("equip"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed equipment");

    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "robot_instance_id": robot_id,
            "equipment_id": equipment_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("one machine"),
        "the reason has to say what to do: {body}"
    );
}

/// A bound robot **cannot be deleted**: where its software is installed would be lost.
#[tokio::test]
async fn a_robot_with_installed_software_cannot_be_deleted() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (robot_id, _) = seed_robot(&fx).await;
    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "Robot",
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");

    let result: Result<_, sqlx::Error> = sqlx::query("DELETE FROM robot_instances WHERE id = $1")
        .bind(robot_id)
        .execute(&fx.pool)
        .await;
    let err = result.expect_err("deleting a bound robot must be refused");
    assert_eq!(
        err.as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .as_deref(),
        Some("23503"),
        "must be a foreign key violation: {err}"
    );

    // Positive control: clearing the instance unblocks it.
    sqlx::query("DELETE FROM sw_instances WHERE robot_instance_id = $1")
        .bind(robot_id)
        .execute(&fx.pool)
        .await
        .expect("clear the binding");
    sqlx::query("DELETE FROM robot_instances WHERE id = $1")
        .bind(robot_id)
        .execute(&fx.pool)
        .await
        .expect("the robot is deletable once nothing is installed on it");
}

/// **An organization is set once per host** (ADR-030).
///
/// The supervisor (host agent) row holds it and the other instances on that host
/// inherit it. An inheriting row that holds its own organization is refused.
#[tokio::test]
async fn an_instance_inherits_its_organization_from_the_host_agent() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let agent_artifact = seed_release(&fx, "9.1.0").await;
    let other_artifact = seed_release(&fx, "9.2.0").await;
    let org_id = seed_org(&fx).await;
    let host = name("host");

    // The supervisor row holds the organization **directly**.
    let (status, agent_row) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": agent_artifact,
            "organization_id": org_id,
            "host_name": host,
            "host_kind": "Server",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {agent_row}");
    let agent_instance_id = agent_row["id"].as_str().expect("id").to_owned();

    // Another instance on the same host leaves the organization **empty** and points
    // at the supervisor.
    let (status, child) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": other_artifact,
            "host_name": host,
            "host_kind": "Server",
            "agent_instance_id": agent_instance_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {child}");
    assert!(
        child["organization_id"].is_null(),
        "the inheriting row's own field must be empty: {child}"
    );
    let child_id = child["id"].as_str().expect("id").to_owned();

    // The read (view) reports the **effective** value, and says it is inherited.
    let (status, listed) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances/{child_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        listed["organization_id"].as_str(),
        Some(org_id.as_str()),
        "the inherited value must be the supervisor's organization: {listed}"
    );
    assert_eq!(listed["organization_inherited"], true, "{listed}");

    // The organization filter brings the inherited rows along: that is what
    // "software running at a customer" means.
    let (status, page) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances?filter[organization_id]={org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|row| row["id"].as_str())
        .collect();
    assert!(
        ids.contains(&child_id.as_str()),
        "the inheriting row must show under the organization filter: {page}"
    );

    // Holding the organization in both places is refused.
    let (status, refused) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": seed_release(&fx, "9.3.0").await,
            "organization_id": org_id,
            "host_name": host,
            "host_kind": "Server",
            "agent_instance_id": agent_instance_id,
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "an inheriting row must not hold its own organization: {refused}"
    );
}

/// **Removing the supervisor requires clearing that host's instances first**; in
/// the other order the remaining instances would lose their organization.
#[tokio::test]
async fn the_host_agent_cannot_be_removed_while_software_still_points_at_it() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let agent_artifact = seed_release(&fx, "8.1.0").await;
    let other_artifact = seed_release(&fx, "8.2.0").await;
    let host = name("host");

    let (_, agent_row) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({ "artifact_id": agent_artifact, "host_name": host })),
    )
    .await;
    let agent_instance_id = agent_row["id"].as_str().expect("id").to_owned();

    let (_, child) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": other_artifact,
            "host_name": host,
            "agent_instance_id": agent_instance_id,
        })),
    )
    .await;
    let child_id = child["id"].as_str().expect("id").to_owned();

    let agent_uuid: uuid::Uuid = agent_instance_id.parse().expect("uuid");
    let result: Result<_, sqlx::Error> = sqlx::query("DELETE FROM sw_instances WHERE id = $1")
        .bind(agent_uuid)
        .execute(&fx.pool)
        .await;
    let err = result.expect_err("deleting the supervisor must be refused");
    assert_eq!(
        err.as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .as_deref(),
        Some("23503"),
        "must be a foreign key violation: {err}"
    );

    // Positive control: clearing the dependent instance unblocks it.
    let child_uuid: uuid::Uuid = child_id.parse().expect("uuid");
    sqlx::query("DELETE FROM sw_instances WHERE id = $1")
        .bind(child_uuid)
        .execute(&fx.pool)
        .await
        .expect("clear the dependant");
    sqlx::query("DELETE FROM sw_instances WHERE id = $1")
        .bind(agent_uuid)
        .execute(&fx.pool)
        .await
        .expect("the agent row is removable once nothing points at it");
}

/// **An instance with no host agent cannot be operated.**
///
/// Remote control exists only through an agent (ADR-046), so this is a fact about
/// the instance, not a defect: manual registrations on a site the discovery
/// broadcast does not reach are exactly this state.
#[tokio::test]
async fn an_instance_with_no_host_agent_cannot_be_operated() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "7.0.0").await;
    let (_, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({ "artifact_id": artifact_id, "host_name": name("host") })),
    )
    .await;
    let id = created["id"].as_str().expect("id").to_owned();

    for (path, body) in [
        (format!("/api/v1/sw-instances/{id}/observe"), None),
        (
            format!("/api/v1/sw-instances/{id}/control"),
            Some(json!({ "verb": "Stop" })),
        ),
        (
            format!("/api/v1/sw-instances/{id}/install"),
            Some(json!({ "package_id": uuid::Uuid::new_v4(), "version": "1.0.0" })),
        ),
    ] {
        let (status, refused) = send(&fx.app, "POST", &path, body).await;
        assert_eq!(
            status,
            StatusCode::CONFLICT,
            "an instance with no host agent must be a 409 ({path}): {refused}"
        );
    }

    // A missing instance is **404**: a 409 would read as "it exists but cannot be
    // done".
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{}/observe", uuid::Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // An unknown verb **returns the vocabulary**, before the gate is reached.
    let (status, err) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{id}/control"),
        Some(json!({ "verb": "Obliterate" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {err}");
    assert!(
        err.to_string().contains("Start"),
        "the refusal must list the allowed values: {err}"
    );
}

/// **An agent that does not answer marks its whole host `Unreachable`.**
///
/// Keeping the old state would leave the screen saying "running" with no way to
/// check it. The verdict reaches **the inheriting rows** too, since they share the
/// host.
#[tokio::test]
async fn an_agent_that_does_not_answer_marks_its_whole_host_unreachable() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let agent_artifact = seed_release(&fx, "7.1.0").await;
    let other_artifact = seed_release(&fx, "7.2.0").await;
    let host = name("host");
    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());

    // A port nobody listens on: this suite does not start a control surface.
    let agent_row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_id, state)
         VALUES ($1, $2, '127.0.0.1:1', $3, 'Running') RETURNING id",
    )
    .bind(agent_artifact)
    .bind(&host)
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .expect("seed agent row");

    let child: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, agent_instance_id, state)
         VALUES ($1, $2, $3, 'Running') RETURNING id",
    )
    .bind(other_artifact)
    .bind(&host)
    .bind(agent_row)
    .fetch_one(&fx.pool)
    .await
    .expect("seed supervised row");

    // Asking through an inheriting row still goes to **that host's agent**.
    let (status, observed) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{child}/observe"),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the query itself succeeds: {observed}"
    );
    assert_eq!(
        observed["state"], "Unreachable",
        "the unreachable agent must be recorded: {observed}"
    );

    let agent_state: String = sqlx::query_scalar("SELECT state FROM sw_instances WHERE id = $1")
        .bind(agent_row)
        .fetch_one(&fx.pool)
        .await
        .expect("read back");
    assert_eq!(
        agent_state, "Unreachable",
        "the supervisor row goes down too: same host"
    );

    // Operating is **409**: unlike the query, nothing was requested.
    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{child}/control"),
        Some(json!({ "verb": "Start" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("nothing was requested"),
        "the refusal must say the request never went out: {refused}"
    );
}

/// **The host OS alone decides which build to install.**
///
/// The screen picks only the package and version; the record holds the OS. If that
/// version has no build for this host's OS there is **nothing to pick**, and the
/// reason must name the OS so the operator knows to upload a Linux build.
///
/// The verdict comes **before connecting to the agent**, so it is checked without
/// a control surface.
#[tokio::test]
async fn installing_a_version_with_no_build_for_this_host_os_is_refused_by_os() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // The supervisor on the host is a **linux** build: `seed_release` seeds linux.
    let agent_artifact = seed_release(&fx, "8.0.0").await;
    let host = name("host");
    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());
    let agent_row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_id, state)
         VALUES ($1, $2, '127.0.0.1:1', $3, 'Running') RETURNING id",
    )
    .bind(agent_artifact)
    .bind(&host)
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .expect("seed agent row");

    // The package to install holds **only a windows build**.
    let package_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("winonly"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed package");
    let release_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '3.1.0') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(&fx.pool)
    .await
    .expect("seed release");
    sqlx::query(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'windows', $2, 'sig', '/dev/null')",
    )
    .bind(release_id)
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .execute(&fx.pool)
    .await
    .expect("seed windows-only artifact");

    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{agent_row}/install"),
        Some(json!({ "package_id": package_id, "version": "3.1.0" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("linux"),
        "the refusal must name the missing OS build: {refused}"
    );

    // **Positive control**: with a linux build added to the same version the OS check
    // passes and the next one (unreachable agent) refuses. The two reasons differing
    // is the point.
    sqlx::query(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null')",
    )
    .bind(release_id)
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .execute(&fx.pool)
    .await
    .expect("seed linux artifact");

    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{agent_row}/install"),
        Some(json!({ "package_id": package_id, "version": "3.1.0" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("nothing was installed"),
        "now the reason must be the unreachable agent, not the OS: {refused}"
    );
}

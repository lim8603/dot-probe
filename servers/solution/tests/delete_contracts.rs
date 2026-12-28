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
//! 4. **Robot instance**: 409 while a software update of it is unfinished, as its
//!    update records would go with it, and 409 while the assignments of a live or
//!    running solution name it, as its fleet would send others to where it stands.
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
use uuid::Uuid;

mod common;
use common::{fixture, name, send};

async fn create(app: &Router, uri: &str, body: Value) -> String {
    let (status, row) = send(app, "POST", uri, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{uri}: {row}");
    row["id"].as_str().expect("id").to_owned()
}

async fn delete(app: &Router, uri: &str) -> (StatusCode, Value) {
    send(app, "DELETE", uri, None).await
}

/// Rule 4: a robot with an update waiting, installing, failed, or settled with
/// its outcome still owed to the fleet is not deleted; once the fleet has
/// answered for a closed update, it is.
#[tokio::test]
async fn a_robot_with_an_unfinished_software_update_refuses_deletion() {
    let Some(fx) = fixture().await else { return };
    let app = &fx.app;
    let model = create(
        app,
        "/api/v1/robot-models",
        json!({ "name": name("del-upd-model"), "robot_kind": "amr" }),
    )
    .await;
    let robot = create(
        app,
        "/api/v1/robot-instances",
        json!({ "model_id": model, "serial_number": name("del-upd-robot") }),
    )
    .await;
    let update: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_update_signals (robot_serial, robot_instance_id, release_id, hold_ticket)
         VALUES ($1, $2, 'rel', $3) RETURNING id",
    )
    .bind(name("del-upd-serial"))
    .bind(Uuid::parse_str(&robot).expect("robot id"))
    .bind(Uuid::new_v4())
    .fetch_one(&fx.pool)
    .await
    .expect("seed an update record");
    let uri = format!("/api/v1/robot-instances/{robot}");

    for (status, answered) in [
        ("pending", false),
        ("installing", false),
        ("failed", false),
        // The fleet knows of the failure and keeps the robot held for a person.
        ("failed", true),
        ("installed", false),
        ("cancelled", false),
    ] {
        sqlx::query(
            "UPDATE sw_update_signals
                SET status = $2, fleet_reported_at = CASE WHEN $3 THEN now() END
              WHERE id = $1",
        )
        .bind(update)
        .bind(status)
        .bind(answered)
        .execute(&fx.pool)
        .await
        .expect("set the update's state");
        let (code, body) = delete(app, &uri).await;
        assert_eq!(
            code,
            StatusCode::CONFLICT,
            "{status}, answered={answered}: {body}"
        );
        assert_eq!(
            body["reason_code"], "robot_instance.updates_unfinished",
            "{body}"
        );
    }

    sqlx::query("UPDATE sw_update_signals SET fleet_reported_at = now() WHERE id = $1")
        .bind(update)
        .execute(&fx.pool)
        .await
        .expect("the fleet answers");
    let (code, body) = delete(app, &uri).await;
    assert_eq!(code, StatusCode::NO_CONTENT, "{body}");
    let (code, _) = delete(app, &uri).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}

/// A solution whose assignments name a robot of its own, with that robot and its
/// model.
async fn assigned(app: &Router, tag: &str) -> (String, String, String) {
    let model = create(
        app,
        "/api/v1/robot-models",
        json!({ "name": name(&format!("{tag}-model")), "robot_kind": "amr" }),
    )
    .await;
    let robot = create(
        app,
        "/api/v1/robot-instances",
        json!({ "model_id": model, "serial_number": name(&format!("{tag}-robot")) }),
    )
    .await;
    let map = create(
        app,
        "/api/v1/maps",
        json!({ "name": name(&format!("{tag}-map")) }),
    )
    .await;
    let solution = create(
        app,
        "/api/v1/solutions",
        json!({
            "name": name(&format!("{tag}-sol")),
            "map_id": map,
            "robot_assignments": [{ "model_id": model, "instances": [robot] }]
        }),
    )
    .await;
    (solution, robot, model)
}

/// Rule 4: a robot that a live or running solution's assignments name is not
/// deleted, and the answer names the solution. Taken out of the assignments it
/// goes, and so does one that only a stopped draft or a retired solution names.
#[tokio::test]
async fn a_robot_assigned_in_a_solution_in_use_refuses_deletion() {
    let Some(fx) = fixture().await else { return };
    let app = &fx.app;
    let stands = async |solution: &str, lifecycle: &str, state: &str| -> String {
        sqlx::query_scalar(
            "UPDATE solutions SET lifecycle = $2, state = $3 WHERE id = $1 RETURNING name",
        )
        .bind(Uuid::parse_str(solution).expect("solution id"))
        .bind(lifecycle)
        .bind(state)
        .fetch_one(&fx.pool)
        .await
        .expect("set how the solution stands")
    };
    for (lifecycle, state) in [
        ("live", "Stopped"),
        ("draft", "Running(Simulation)"),
        ("draft", "Stopping"),
    ] {
        let (solution, robot, _) = assigned(app, "del-asg").await;
        let called = stands(&solution, lifecycle, state).await;
        let uri = format!("/api/v1/robot-instances/{robot}");
        let (code, body) = delete(app, &uri).await;
        assert_eq!(code, StatusCode::CONFLICT, "{lifecycle} {state}: {body}");
        assert_eq!(body["reason_code"], "robot_instance.assigned", "{body}");
        assert_eq!(body["reason_params"]["count"], "1", "{body}");
        assert_eq!(body["reason_params"]["names"], json!(called), "{body}");

        let (code, body) = send(
            app,
            "PUT",
            &format!("/api/v1/solutions/{solution}/robot-assignments"),
            Some(json!({ "robot_assignments": [] })),
        )
        .await;
        assert_eq!(code, StatusCode::OK, "{body}");
        let (code, body) = delete(app, &uri).await;
        assert_eq!(code, StatusCode::NO_CONTENT, "taken out: {body}");
        stands(&solution, "retired", "Stopped").await;
    }
    for lifecycle in ["draft", "retired"] {
        let (solution, robot, _) = assigned(app, "del-free").await;
        stands(&solution, lifecycle, "Stopped").await;
        let (code, body) = delete(app, &format!("/api/v1/robot-instances/{robot}")).await;
        assert_eq!(code, StatusCode::NO_CONTENT, "{lifecycle}: {body}");
    }
}

/// A save of an assignment and a delete of its robot wait for each other:
/// whichever comes second sees what the first left, so no assignment names a robot
/// deleted meanwhile.
#[tokio::test]
async fn an_assignment_saved_while_its_robot_is_deleted_is_refused() {
    let Some(fx) = fixture().await else { return };
    let app = &fx.app;
    let (solution, robot, model) = assigned(app, "del-race").await;
    let uri = format!("/api/v1/solutions/{solution}/robot-assignments");
    let (code, body) = send(app, "PUT", &uri, Some(json!({ "robot_assignments": [] }))).await;
    assert_eq!(code, StatusCode::OK, "{body}");

    // A delete as far as its lock on the robot.
    let mut deleting = fx.pool.begin().await.expect("a transaction");
    let holder = common::backend_pid(&mut deleting).await;
    let id = Uuid::parse_str(&robot).expect("robot id");
    sqlx::query("SELECT id FROM robot_instances WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *deleting)
        .await
        .expect("lock the robot");
    let rows = json!({ "robot_assignments": [{ "model_id": model, "instances": [robot] }] });
    let saving = send(app, "PUT", &uri, Some(rows));
    let rest_of_delete = async {
        common::wait_until_blocked_by(&fx.pool, holder).await;
        sqlx::query("DELETE FROM robot_instances WHERE id = $1")
            .bind(id)
            .execute(&mut *deleting)
            .await
            .expect("delete the robot");
        deleting.commit().await.expect("commit");
    };
    let ((code, body), ()) = tokio::join!(saving, rest_of_delete);
    assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(
        body["reason_code"], "solution.assignment_not_instance",
        "{body}"
    );
}

/// A solution being started or promoted as its robot is deleted is waited for, and the
/// delete then sees how it stands.
#[tokio::test]
async fn a_robot_of_a_solution_that_is_just_being_started_is_not_deleted() {
    let Some(fx) = fixture().await else { return };
    for (lifecycle, state) in [("draft", "Running(Simulation)"), ("live", "Stopped")] {
        let (solution, robot, _) = assigned(&fx.app, "del-start").await;
        let mut starting = fx.pool.begin().await.expect("a transaction");
        let holder = common::backend_pid(&mut starting).await;
        sqlx::query("UPDATE solutions SET lifecycle = $2, state = $3 WHERE id = $1")
            .bind(Uuid::parse_str(&solution).expect("solution id"))
            .bind(lifecycle)
            .bind(state)
            .execute(&mut *starting)
            .await
            .expect("start");
        let uri = format!("/api/v1/robot-instances/{robot}");
        let rest_of_start = async {
            tokio::time::timeout(
                std::time::Duration::from_secs(5),
                common::wait_until_blocked_by(&fx.pool, holder),
            )
            .await
            .ok();
            starting.commit().await.expect("commit");
        };
        let ((code, body), ()) = tokio::join!(delete(&fx.app, &uri), rest_of_start);
        assert_eq!(code, StatusCode::CONFLICT, "{lifecycle} {state}: {body}");
        assert_eq!(body["reason_code"], "robot_instance.assigned", "{body}");
        sqlx::query("UPDATE solutions SET lifecycle = 'retired', state = 'Stopped' WHERE id = $1")
            .bind(Uuid::parse_str(&solution).expect("solution id"))
            .execute(&fx.pool)
            .await
            .expect("put away");
    }
}

/// A promotion holds the live solution it displaces and then writes the draft; a delete of a
/// robot both name holds the two in the order of their ids. Neither ends in a deadlock.
#[tokio::test]
async fn a_robot_deleted_while_a_solution_is_promoted_waits_for_it() {
    let Some(fx) = fixture().await else { return };
    let (one, robot, model) = assigned(&fx.app, "del-promo").await;
    let map = create(
        &fx.app,
        "/api/v1/maps",
        json!({ "name": name("del-promo-map2") }),
    )
    .await;
    let two = create(
        &fx.app,
        "/api/v1/solutions",
        json!({
            "name": name("del-promo-sol2"),
            "map_id": map,
            "robot_assignments": [{ "model_id": model, "instances": [robot] }]
        }),
    )
    .await;
    let mut both = [one, two].map(|id| Uuid::parse_str(&id).expect("solution id"));
    both.sort_unstable();
    let [draft, live] = both;
    let stands = async |lifecycle: &str| {
        sqlx::query("UPDATE solutions SET lifecycle = $2 WHERE id = $1")
            .bind(live)
            .bind(lifecycle)
            .execute(&fx.pool)
            .await
            .expect("set how the solution stands");
    };
    stands("live").await;

    let mut promoting = fx.pool.begin().await.expect("a transaction");
    let holder = common::backend_pid(&mut promoting).await;
    probe_solution_server::solution_fleets::lock(&mut promoting)
        .await
        .expect("as every promotion does");
    sqlx::query("SELECT state FROM solutions WHERE id = $1 FOR UPDATE")
        .bind(live)
        .execute(&mut *promoting)
        .await
        .expect("the displaced one");
    let rest_of_promotion = async {
        common::wait_until_blocked_by(&fx.pool, holder).await;
        let wrote = sqlx::query("UPDATE solutions SET updated_at = now() WHERE id = $1")
            .bind(draft)
            .execute(&mut *promoting)
            .await;
        if wrote.is_ok() {
            promoting.commit().await.expect("commit");
        }
        wrote
    };
    let uri = format!("/api/v1/robot-instances/{robot}");
    let ((code, body), wrote) = tokio::join!(delete(&fx.app, &uri), rest_of_promotion);
    stands("retired").await;
    assert!(wrote.is_ok(), "the promotion: {wrote:?}");
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["reason_code"], "robot_instance.assigned", "{body}");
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
    assert_eq!(body["reason_code"], "robot_model.in_use", "{body}");
    assert_eq!(
        body["reason_params"]["count"], "1",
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
    assert_eq!(body["reason_code"], "robot_model.assigned", "{body}");
    assert_eq!(
        body["reason_params"]["count"], "1",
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

/// A delete the database itself refuses, because another row still holds the one
/// being deleted, names what holds it rather than a constraint.
#[tokio::test]
async fn a_delete_the_database_refuses_names_what_holds_the_row() {
    let Some(fx) = fixture().await else { return };
    let developer = common::developer_token().await;
    let (release, artifact) = common::seed_release(&fx.pool, "linux", "1.0.0").await;
    let package: Uuid = sqlx::query_scalar("SELECT package_id FROM sw_releases WHERE id = $1")
        .bind(release)
        .fetch_one(&fx.pool)
        .await
        .expect("package");
    let (robot, _) = common::seed_robot(&fx.pool).await;
    let install: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, robot_instance_id, state)
         VALUES ($1, $2, 'Robot', $3, 'Running') RETURNING id",
    )
    .bind(artifact)
    .bind(name("held-host"))
    .bind(robot)
    .fetch_one(&fx.pool)
    .await
    .expect("seed install");

    for (uri, code) in [
        (
            format!("/api/v1/sw-releases/{release}"),
            "release.installed",
        ),
        (
            format!("/api/v1/sw-packages/{package}"),
            "sw_package.has_releases",
        ),
        (
            format!("/api/v1/robot-instances/{robot}"),
            "robot_instance.has_install",
        ),
    ] {
        let reply = common::request(
            &fx.app,
            "DELETE",
            &uri,
            None,
            common::Opts {
                token: Some(&developer),
                ..common::Opts::default()
            },
        )
        .await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{uri}: {}",
            reply.body
        );
        assert_eq!(reply.body["reason_code"], code, "{uri}: {}", reply.body);
    }
    sqlx::query("DELETE FROM sw_instances WHERE id = $1")
        .bind(install)
        .execute(&fx.pool)
        .await
        .expect("drop install");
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
    assert_eq!(body["reason_code"], "payload.in_use_by_units", "{body}");
    assert_eq!(
        body["reason_params"]["count"], "1",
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

//! Design reply #187: robot assignment rows name master-data robot instances
//! (④ — validated on write), and a login leaves an audit row (⑤ — the
//! 「로그인」 lane of a user's history).
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::fixture;

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let reply = common::admin_request(app, method, uri, body, None).await;
    (reply.status, reply.body)
}

async fn create_model(app: &Router, tag: &str) -> String {
    let (status, model) = send(
        app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": common::name(tag),
            "robot_type": "AMR",
            "capabilities": [],
            "capability_params": {},
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {model}");
    model["id"].as_str().unwrap().to_owned()
}

async fn create_instance(app: &Router, model_id: &str, tag: &str) -> String {
    let (status, row) = send(
        app,
        "POST",
        "/api/v1/robot-instances",
        Some(json!({ "model_id": model_id, "serial_number": common::name(tag) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {row}");
    row["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn assignment_rows_must_name_existing_instances_of_their_model() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let model = create_model(app, "asg-model").await;
    let other_model = create_model(app, "asg-other").await;
    let mine = create_instance(app, &model, "asg-inst").await;
    let theirs = create_instance(app, &other_model, "asg-inst-other").await;

    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(common::name("asg-map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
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
        app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": common::name("asg-sol"), "map_id": map_id, "world_pack_hash": hash })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let sol_id = sol["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/solutions/{sol_id}/robot-assignments");
    let put = |rows: Value| {
        send(
            app,
            "PUT",
            &path,
            Some(json!({ "robot_assignments": rows })),
        )
    };

    // A model with a count, and a model with one of its own instances: fine.
    let (status, row) = put(json!([
        { "model_id": model, "count": 3 },
        { "model_id": model, "instances": [mine] },
    ]))
    .await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["robot_assignments"][1]["instances"][0], mine);

    // Refused: an instance that does not exist, one of another model, a
    // model that does not exist, a non-positive count.
    for (rows, why) in [
        (
            json!([{ "model_id": model, "instances": [Uuid::new_v4()] }]),
            "unknown instance",
        ),
        (
            json!([{ "model_id": model, "instances": [theirs] }]),
            "instance of another model",
        ),
        (
            json!([{ "model_id": Uuid::new_v4(), "count": 1 }]),
            "unknown model",
        ),
        (json!([{ "model_id": model, "count": 0 }]), "zero count"),
        (
            json!([{ "model": "AMR-L200", "instances": ["R-1"] }]),
            "free-form row",
        ),
    ] {
        let (status, body) = put(rows).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{why}: body = {body}"
        );
    }

    for sql in ["DELETE FROM solutions WHERE id = $1"] {
        sqlx::query(sql)
            .bind(Uuid::parse_str(&sol_id).unwrap())
            .execute(&fx.pool)
            .await
            .unwrap();
    }
    sqlx::query("DELETE FROM world_packs WHERE world_pack_hash = $1")
        .bind(&hash)
        .execute(&fx.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(map_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    for id in [mine, theirs] {
        let (status, _) = send(
            app,
            "DELETE",
            &format!("/api/v1/robot-instances/{id}"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    for id in [model, other_model] {
        let (status, _) = send(app, "DELETE", &format!("/api/v1/robot-models/{id}"), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
}

/// ⑤ — a login (and a failed one against a real account) is audited on the
/// user, so a user's history has a 「로그인」 lane.
#[tokio::test]
async fn login_success_and_failure_are_audited_on_the_user() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let username = common::name("audit-login");
    let (status, user) = send(
        app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": username, "password": "s3cret-pw", "role": "Operator" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {user}");
    let user_id = Uuid::parse_str(user["id"].as_str().unwrap()).unwrap();

    let login = |password: &str| {
        common::request(
            app,
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "username": username, "password": password })),
            common::Opts::default(),
        )
    };
    assert_eq!(login("wrong").await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(login("s3cret-pw").await.status, StatusCode::OK);

    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_log WHERE user_id = $1 AND target_type = 'user' ORDER BY id",
    )
    .bind(user_id)
    .fetch_all(&fx.pool)
    .await
    .unwrap();
    assert_eq!(actions, ["auth.login_failed", "auth.login"]);
    let reason: Value = sqlx::query_scalar(
        "SELECT detail->'reason' FROM audit_log WHERE user_id = $1 AND action = 'auth.login_failed'",
    )
    .bind(user_id)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    assert_eq!(reason, json!("invalid_password"));
}

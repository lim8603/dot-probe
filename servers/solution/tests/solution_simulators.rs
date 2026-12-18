//! A solution owns its simulators (ADR-070).
//!
//! The three rules it guards:
//!
//! 1. **A LIVE profile has no simulators**: 409 on both create and update.
//! 2. **Switching to LIVE makes the server clear them**: the two fields need not
//!    be cleared first.
//! 3. **Starting in simulation mode needs both**: otherwise the refusal says
//!    which is missing.
//!
//! Skips without `TEST_DATABASE_URL` (the same gate as `crud.rs`).
//!
//! ```bash
//! cargo test -p probe-solution-server --test solution_simulators
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

mod common;
use common::{Fixture, fixture, name, send};

/// One installed-software row; the seed lives in `common`.
async fn seed_sw_instance(fx: &Fixture, label: &str) -> Uuid {
    common::seed_sw_instance(&fx.pool, label).await
}

/// One background with one published version, for the solution to pin.
async fn seed_map(fx: &Fixture) -> Uuid {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("sim-owner-map"))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    common::seed_map_version(&fx.pool, map_id, 1).await;
    map_id
}

/// The create body; the caller fills in the two simulators.
fn create_body(
    map_id: Uuid,
    profile: &str,
    order_sw: Option<Uuid>,
    robot_sw: Option<Uuid>,
) -> serde_json::Value {
    json!({
        "name": name("sim-owner"),
        "map_id": map_id,
        "environment_profile": profile,
        "sim_order_sw_instance_id": order_sw,
        "sim_robot_sw_instance_id": robot_sw,
    })
}

/// Rule 1: **LIVE has no simulators.**
///
/// Refused on both create and update. Live is not "forbidden by a flag" but **a
/// state without that path**, so both doors a value could come through must be
/// closed (ADR-070).
#[tokio::test]
async fn a_live_solution_owns_no_simulators() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let order_sw = seed_sw_instance(&fx, "ordersim").await;

    // 1. Create: LIVE with a simulator is a 409.
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(map_id, "LIVE", Some(order_sw), None)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // 2. Update: first create a LIVE solution without simulators,
    let (status, live) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(map_id, "LIVE", None, None)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {live}");
    let live_id = live["id"].as_str().unwrap().to_owned();
    assert!(live["sim_order_sw_instance_id"].is_null(), "created empty");

    // then attaching a simulator later gets the same answer.
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{live_id}"),
        Some(json!({
            "name": name("renamed"),
            "sim_order_sw_instance_id": order_sw,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    cleanup(&fx, &live_id).await;
}

/// Rule 2: **switching to LIVE makes the server clear them.**
///
/// Clearing rather than refusing because the operator's instruction ("this is
/// live now") is unambiguous. Making them clear two other fields first would be
/// procedure for its own sake; only the opposite direction (rule 1) needs to be
/// explicit.
#[tokio::test]
async fn going_live_clears_the_simulators() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let order_sw = seed_sw_instance(&fx, "ordersim").await;
    let robot_sw = seed_sw_instance(&fx, "robotsim").await;

    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(
            map_id,
            "SIMULATION",
            Some(order_sw),
            Some(robot_sw),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();
    assert_eq!(sol["sim_order_sw_instance_id"], json!(order_sw));
    assert_eq!(sol["sim_robot_sw_instance_id"], json!(robot_sw));

    let (status, after) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/environment-profile"),
        Some(json!({ "profile": "LIVE" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {after}");
    assert_eq!(after["environment_profile"], "LIVE");
    assert!(
        after["sim_order_sw_instance_id"].is_null(),
        "cleared: {after}"
    );
    assert!(
        after["sim_robot_sw_instance_id"].is_null(),
        "cleared: {after}"
    );

    cleanup(&fx, &id).await;
}

/// Rule 3: **starting a simulation means starting the two simulators**, so
/// without both named there is nothing to start.
///
/// The message must also say **which one is missing**: saying "name both" when
/// only one is missing makes the operator fix it twice.
#[tokio::test]
async fn a_simulation_start_needs_both_simulators() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let order_sw = seed_sw_instance(&fx, "ordersim").await;
    let robot_sw = seed_sw_instance(&fx, "robotsim").await;

    // 1. Starting without either is refused, and both are named.
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(map_id, "SIMULATION", None, None)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, &id).await;
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let message = body.to_string();
    assert!(message.contains("주문 시뮬레이터"), "names both: {message}");
    assert!(message.contains("로봇 시뮬레이터"), "names both: {message}");

    // 2. With one filled in, **only the missing one** is named.
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": name("half"), "sim_order_sw_instance_id": order_sw })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, &id).await;
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let message = body.to_string();
    assert!(
        !message.contains("주문 시뮬레이터"),
        "only the missing one: {message}"
    );
    assert!(
        message.contains("로봇 시뮬레이터"),
        "only the missing one: {message}"
    );

    // 3. With both filled in, this check passes. Later steps (commissioning,
    //    scenario push) need a real Fleet and order-sim, so this only confirms that
    //    **missing simulators are no longer the refusal**; the same 422 again would
    //    mean rule 3 blocks the pass path.
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({
            "name": name("both"),
            "sim_order_sw_instance_id": order_sw,
            "sim_robot_sw_instance_id": robot_sw,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, &id).await;
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    let message = body.to_string();
    assert!(
        !message.contains("시뮬레이터"),
        "simulator absence is no longer the refusal ({status}): {message}"
    );

    cleanup(&fx, &id).await;
}

/// A clone does not inherit the simulators (ADR-070, ADR-043: one simulator
/// belongs to one solution). Inheriting would make the copy look ready to start
/// while naming **software that already has an owner**.
#[tokio::test]
async fn a_clone_does_not_inherit_the_simulators() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let order_sw = seed_sw_instance(&fx, "ordersim").await;
    let robot_sw = seed_sw_instance(&fx, "robotsim").await;

    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(
            map_id,
            "SIMULATION",
            Some(order_sw),
            Some(robot_sw),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    let (status, copy) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/clone"),
        Some(json!({ "name": name("copy") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {copy}");
    let copy_id = copy["id"].as_str().unwrap().to_owned();
    assert!(
        copy["sim_order_sw_instance_id"].is_null(),
        "not inherited: {copy}"
    );
    assert!(
        copy["sim_robot_sw_instance_id"].is_null(),
        "not inherited: {copy}"
    );

    cleanup(&fx, &copy_id).await;
    cleanup(&fx, &id).await;
}

/// The console reaches a solution's order simulator at the install's
/// `console_url`, else at its host on the console port; a solution that chose
/// no install, or one with no address, gets none (the console's own order
/// simulator address). A socket address is a fleet's form and is refused.
#[tokio::test]
async fn the_console_reaches_the_solutions_order_simulator_at_its_install() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let order_sw = seed_sw_instance(&fx, "ordersim").await;
    let robot_sw = seed_sw_instance(&fx, "robotsim").await;
    let set = |host: Option<&'static str>, console: Option<&'static str>| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query(
                "UPDATE sw_instances SET host_address = $2, console_url = $3 WHERE id = $1",
            )
            .bind(order_sw)
            .bind(host)
            .bind(console)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    let console = |id: String| {
        let app = fx.app.clone();
        async move {
            send(
                &app,
                "GET",
                &format!("/api/v1/solutions/{id}/order-sim-console"),
                None,
            )
            .await
        }
    };
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(
            map_id,
            "SIMULATION",
            Some(order_sw),
            Some(robot_sw),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();
    let (status, none_chosen) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(map_id, "SIMULATION", None, None)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {none_chosen}");
    let none_id = none_chosen["id"].as_str().unwrap().to_owned();

    set(Some("10.1.2.4"), Some("https://sim-1.local:9443")).await;
    let (status, body) = console(id.clone()).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["url"], "https://sim-1.local:9443");

    set(Some("10.1.2.4"), None).await;
    let (_, body) = console(id.clone()).await;
    assert_eq!(
        body["url"], "http://10.1.2.4:21071",
        "its host at the console port"
    );

    set(None, None).await;
    let (_, body) = console(id.clone()).await;
    assert!(
        body["url"].is_null(),
        "no address: the console's own: {body}"
    );
    let (_, body) = console(none_id.clone()).await;
    assert!(body["url"].is_null(), "no install chosen: {body}");

    set(None, Some("ws://sim-1.local/ws")).await;
    let (status, body) = console(id.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    cleanup(&fx, &none_id).await;
    cleanup(&fx, &id).await;
}

/// Deletes only the solution row. The seeded installs and backgrounds are left
/// to the namespace reclaim, like in the other suites.
async fn cleanup(fx: &Fixture, id: &str) {
    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(Uuid::parse_str(id).unwrap())
        .execute(&fx.pool)
        .await
        .expect("cleanup solution");
}

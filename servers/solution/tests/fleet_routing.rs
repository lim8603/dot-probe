//! Each solution reaches its own fleet: two stand-in fleets on real sockets, one
//! per floor, each chosen by a solution through its install's `service_url`.
//! Starting, stopping and the handover of a booted fleet go to the fleet the
//! solution chose and nowhere else. See ADR-082.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@127.0.0.1:5432/probe_solution_test
//! cargo test -p probe-solution-server --test fleet_routing
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use probe_solution_server::fleet_handover::{Handover, choose, hand_over};
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::stand_in_fleet::spawn_fleet;
use common::{Fixture, fixture, name, send};

/// A fleet install reached at `url`, and its host name.
async fn fleet_install(fx: &Fixture, url: &str) -> (Uuid, String) {
    let id = common::seed_sw_instance(&fx.pool, "fleet").await;
    let host: String = sqlx::query_scalar(
        "UPDATE sw_instances SET service_url = $2 WHERE id = $1 RETURNING host_name",
    )
    .bind(id)
    .bind(url)
    .fetch_one(&fx.pool)
    .await
    .expect("fleet install");
    // The stand-in at `url` was just bound: an earlier test's install still
    // naming it is stale.
    common::claim_address(&fx.pool, id).await;
    (id, host)
}

/// A simulation solution that runs on `fleet`.
async fn solution_on(fx: &Fixture, fleet: Uuid) -> Value {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("floor"))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    common::seed_map_version(&fx.pool, map_id, 1).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": name("floor-sol"),
            "map_id": map_id,
            "environment_profile": "SIMULATION",
            "sim_order_sw_instance_id": sims.0,
            "sim_robot_sw_instance_id": sims.1,
            "fleet_sw_instance_id": fleet,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{sol}");
    sol
}

async fn act(fx: &Fixture, sol: &Value, verb: &str) {
    let id = sol["id"].as_str().unwrap();
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/{verb}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{verb}: {body}");
}

#[tokio::test]
async fn each_solution_reaches_the_fleet_it_chose() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let (first_floor, first_url) = spawn_fleet().await;
    let (second_floor, second_url) = spawn_fleet().await;
    let (first_install, first_host) = fleet_install(&fx, &first_url).await;
    let (second_install, second_host) = fleet_install(&fx, &second_url).await;
    let first = solution_on(&fx, first_install).await;
    let second = solution_on(&fx, second_install).await;
    let (first_id, second_id) = (
        first["id"].as_str().unwrap().to_owned(),
        second["id"].as_str().unwrap().to_owned(),
    );

    act(&fx, &first, "start").await;
    act(&fx, &second, "start").await;
    assert!(
        first_floor.heard().contains(&format!("init {first_id}")),
        "{:?}",
        first_floor.heard()
    );
    assert!(
        second_floor.heard().contains(&format!("init {second_id}")),
        "{:?}",
        second_floor.heard()
    );
    assert!(
        !first_floor.heard().iter().any(|h| h.ends_with(&second_id)),
        "the second floor's solution never reached the first floor: {:?}",
        first_floor.heard()
    );

    // A booted fleet names its host: it is handed the solution that chose it.
    let second_uuid = Uuid::parse_str(&second_id).unwrap();
    let handover = choose(&fx.pool, &second_host, None, None).await.unwrap();
    assert_eq!(handover, Handover::Serve(second_uuid));
    let before = first_floor.heard().len();
    hand_over(&fx.pool, handover).await.unwrap();
    assert_eq!(
        second_floor
            .heard()
            .iter()
            .filter(|h| **h == format!("init {second_id}"))
            .count(),
        2,
        "the handover's InitFleet went to the fleet that asked"
    );
    assert_eq!(first_floor.heard().len(), before, "and not to the other");

    act(&fx, &first, "stop").await;
    assert!(
        first_floor
            .heard()
            .contains(&format!("shutdown {first_id}")),
        "{:?}",
        first_floor.heard()
    );
    assert!(
        !second_floor
            .heard()
            .iter()
            .any(|h| h.starts_with("shutdown")),
        "the second floor keeps running: {:?}",
        second_floor.heard()
    );
    assert_eq!(
        choose(&fx.pool, &first_host, None, None).await.unwrap(),
        Handover::Nothing,
        "the first floor's solution stopped: its fleet stands released"
    );
    act(&fx, &second, "stop").await;
}

/// Two fleet installs on one host, told apart by port only: a fleet that names its
/// install is handed that install's solution; one that names none is refused
/// rather than handed the other fleet's solution.
#[tokio::test]
async fn a_fleet_on_a_shared_host_is_known_by_its_install() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let (_first_floor, first_url) = spawn_fleet().await;
    let (second_floor, second_url) = spawn_fleet().await;
    let (first_install, host) = fleet_install(&fx, &first_url).await;
    let (second_install, _) = fleet_install(&fx, &second_url).await;
    sqlx::query("UPDATE sw_instances SET host_name = $2 WHERE id = $1")
        .bind(second_install)
        .bind(&host)
        .execute(&fx.pool)
        .await
        .unwrap();
    let first = solution_on(&fx, first_install).await;
    let second = solution_on(&fx, second_install).await;
    act(&fx, &first, "start").await;
    act(&fx, &second, "start").await;
    let (first_id, second_id) = (
        Uuid::parse_str(first["id"].as_str().unwrap()).unwrap(),
        Uuid::parse_str(second["id"].as_str().unwrap()).unwrap(),
    );

    assert_eq!(
        choose(&fx.pool, &host, Some(first_install), None)
            .await
            .unwrap(),
        Handover::Serve(first_id)
    );
    assert_eq!(
        choose(&fx.pool, &host, Some(second_install), Some(second_id))
            .await
            .unwrap(),
        Handover::Serve(second_id)
    );
    let refused = choose(&fx.pool, &host, None, None).await;
    assert!(
        matches!(
            refused,
            Err(probe_solution_server::fleet_handover::ChooseError::Ambiguous { installs: 2, .. })
        ),
        "{refused:?}"
    );
    let unknown = Uuid::new_v4();
    let refused = choose(&fx.pool, &host, Some(unknown), None).await;
    assert!(
        matches!(
            refused,
            Err(probe_solution_server::fleet_handover::ChooseError::UnknownInstall { install })
                if install == unknown
        ),
        "an install the server does not have is refused, not answered with no solution: {refused:?}"
    );
    assert!(
        second_floor
            .heard()
            .iter()
            .all(|h| !h.ends_with(&first_id.to_string())),
        "{:?}",
        second_floor.heard()
    );
    act(&fx, &first, "stop").await;
    act(&fx, &second, "stop").await;
}

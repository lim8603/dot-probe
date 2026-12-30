//! A solution names the fleet installs it runs on (ADR-082).
//!
//! The rules it guards:
//!
//! 1. **One pair record per two installs**: saving a solution with redundancy on
//!    finds or makes the {main, backup} pair, and another solution on the same two
//!    shares it. A clone names no fleet: it chooses its own, as it does its
//!    simulators.
//! 2. **An install in a pair is used only as that pair**, with the pair's main as
//!    the main; an install belongs to one pair; a pair is not made from an install
//!    another solution runs on alone.
//! 3. **A pair nobody names goes away**, unless a fleet holds its lease.
//! 4. **One fleet serves one running solution**; solutions on different fleets
//!    run together.
//! 5. **An install's addresses** are written through the install API.
//! 6. **The detail names the install that is active now**: the one whose host
//!    holds the pair's lease, which after a failover is the backup.
//! 7. **The live fleet belongs to the background**: no other solution chooses or
//!    starts on a live solution's installs, a promotion takes the fleet of the
//!    live solution it displaces, and a retired solution's installs bind nothing.
//!
//! Skips without `TEST_DATABASE_URL` (the same gate as `crud.rs`).
//!
//! ```bash
//! cargo test -p probe-solution-server --test solution_fleet_installs
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{Fixture, Opts, fixture, name, request, role_token, scratch_fixture, send};
use probe_solution_server::error::ApiError;
use probe_solution_server::solution_fleets::{serving_elsewhere, start_refusal};

/// A server fleet address no seeded install reaches.
const SERVER_FLEET: &str = "https://fleet.invalid:21061";

/// One background with one published version, for the solution to pin.
async fn seed_map(fx: &Fixture) -> Uuid {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("fleet-map"))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    common::seed_map_version(&fx.pool, map_id, 1).await;
    map_id
}

/// A fleet install and its host name, reached at a stand-in fleet so a start
/// can commission it.
async fn seed_fleet(fx: &Fixture, label: &str) -> (Uuid, String) {
    let id = common::seed_sw_instance(&fx.pool, label).await;
    let (_, url) = common::stand_in_fleet::spawn_fleet().await;
    let host: String = sqlx::query_scalar(
        "UPDATE sw_instances SET service_url = $2 WHERE id = $1 RETURNING host_name",
    )
    .bind(id)
    .bind(url)
    .fetch_one(&fx.pool)
    .await
    .expect("host name");
    // The stand-in just bound this address: an earlier test's install still
    // naming it is stale.
    common::claim_address(&fx.pool, id).await;
    (id, host)
}

/// A simulation solution on `main` (and `backup`) with its two simulators, so it
/// can start.
fn body(map_id: Uuid, sims: (Uuid, Uuid), main: Option<Uuid>, backup: Option<Uuid>) -> Value {
    json!({
        "name": name("fleet-sol"),
        "map_id": map_id,
        "environment_profile": "SIMULATION",
        "sim_order_sw_instance_id": sims.0,
        "sim_robot_sw_instance_id": sims.1,
        "fleet_sw_instance_id": main,
        "fleet_backup_sw_instance_id": backup,
    })
}

async fn create(fx: &Fixture, body: Value) -> (StatusCode, Value) {
    send(&fx.app, "POST", "/api/v1/solutions", Some(body)).await
}

/// Creates and returns the solution, failing the test on anything but 201.
async fn created(fx: &Fixture, body: Value) -> Value {
    let (status, sol) = create(fx, body).await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    sol
}

fn id_of(sol: &Value) -> String {
    sol["id"].as_str().unwrap().to_owned()
}

fn message(body: &Value) -> String {
    body.to_string()
}

/// `(reason_code, field)` of a refusal: the rule and the choice that breaks it.
fn refusal(body: &Value) -> (&str, &str) {
    (
        body["reason_code"].as_str().unwrap_or_default(),
        body["reason_params"]["field"].as_str().unwrap_or_default(),
    )
}

/// Re-saves `sol` with other fleet installs; the simulators are kept.
async fn refleet(
    fx: &Fixture,
    sol: &Value,
    main: Option<Uuid>,
    backup: Option<Uuid>,
) -> (StatusCode, Value) {
    send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{}", id_of(sol)),
        Some(json!({
            "name": sol["name"],
            "sim_order_sw_instance_id": sol["sim_order_sw_instance_id"],
            "sim_robot_sw_instance_id": sol["sim_robot_sw_instance_id"],
            "fleet_sw_instance_id": main,
            "fleet_backup_sw_instance_id": backup,
        })),
    )
    .await
}

/// `(id, backup_install_id, main_host, backup_host, name)` of the pair whose main is `main`.
async fn pair_of(fx: &Fixture, main: Uuid) -> Option<(Uuid, Uuid, String, String, String)> {
    sqlx::query_as(
        "SELECT id, backup_install_id, main_host, backup_host, name
           FROM fleet_pairs WHERE main_install_id = $1",
    )
    .bind(main)
    .fetch_optional(&fx.pool)
    .await
    .expect("read pair")
}

async fn pairs_with(fx: &Fixture, install: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM fleet_pairs WHERE main_install_id = $1 OR backup_install_id = $1",
    )
    .bind(install)
    .fetch_one(&fx.pool)
    .await
    .expect("count pairs")
}

async fn start(fx: &Fixture, sol: &Value) -> (StatusCode, Value) {
    send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{}/start", id_of(sol)),
        None,
    )
    .await
}

/// `POST /solutions/{id}/clone`, failing the test on anything but 201.
async fn clone(fx: &Fixture, sol: &Value) -> Value {
    let (status, copy) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{}/clone", id_of(sol)),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {copy}");
    copy
}

/// Promotes `sol` past the gate by force — these tests are about its fleet, not its
/// drawing — and returns the promoted solution.
async fn promote(fx: &Fixture, sol: &Value) -> Value {
    common::make_assemblable(&fx.pool, &id_of(sol)).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{}/promote", id_of(sol)),
        Some(json!({ "force_approved": true, "force_reason": "fleet rules under test" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true, "body = {outcome}");
    outcome["solution"].clone()
}

/// `(main, backup)` a solution names now.
async fn fleet_of(fx: &Fixture, sol: &Value) -> (Option<Uuid>, Option<Uuid>) {
    sqlx::query_as(
        "SELECT fleet_sw_instance_id, fleet_backup_sw_instance_id FROM solutions WHERE id = $1::uuid",
    )
    .bind(id_of(sol))
    .fetch_one(&fx.pool)
    .await
    .expect("read fleet")
}

async fn stop(fx: &Fixture, sol: &Value) {
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{}/stop", id_of(sol)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
}

/// Rule 1: saving with redundancy on makes one pair record — host A is the main
/// and takes the first lease — and another solution on the same two uses the same
/// record. A clone names no fleet.
#[tokio::test]
async fn redundancy_makes_one_pair_record_that_another_solution_shares() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, main_host) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, backup_host) = seed_fleet(&fx, "fleet-b").await;

    let sol = created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;
    assert_eq!(sol["fleet_sw_instance_id"], json!(first_fleet));
    assert_eq!(sol["fleet_backup_sw_instance_id"], json!(second_fleet));
    let (pair, backup_install_id, pair_main_host, pair_backup_host, pair_name) =
        pair_of(&fx, first_fleet)
            .await
            .expect("the save made the pair");
    assert_eq!(backup_install_id, second_fleet);
    assert_eq!(
        (pair_main_host.as_str(), pair_backup_host.as_str()),
        (main_host.as_str(), backup_host.as_str())
    );
    assert_eq!(pair_name, format!("{main_host}/{backup_host}"));

    let copy = clone(&fx, &sol).await;
    assert!(
        copy["fleet_sw_instance_id"].is_null() && copy["fleet_backup_sw_instance_id"].is_null(),
        "a clone chooses its own fleet: {copy}"
    );
    created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;
    assert_eq!(
        pairs_with(&fx, first_fleet).await,
        1,
        "one record for the two installs"
    );
    assert_eq!(
        pair_of(&fx, first_fleet).await.unwrap().0,
        pair,
        "the same record"
    );

    let (status, read) = send(&fx.app, "GET", &format!("/api/v1/fleet-pairs/{pair}"), None).await;
    assert_eq!(status, StatusCode::OK, "body = {read}");
    assert_eq!(read["main_install_id"], json!(first_fleet));
    assert_eq!(read["backup_install_id"], json!(second_fleet));

    // The list rows carry the installs too.
    let (status, list) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions?filter[map_id]={map_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {list}");
    let row = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == sol["id"])
        .expect("listed");
    assert_eq!(row["fleet_backup_sw_instance_id"], json!(second_fleet));

    // A pair a solution runs on is not removed by hand.
    let (status, body) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/fleet-pairs/{pair}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
}

/// A pair names the solutions that run on it, by name, in its read and its list
/// row: the same solutions that keep it from being removed. A retired solution
/// no longer counts, and a pair made by hand names none.
#[tokio::test]
async fn a_pair_names_the_solutions_that_run_on_it() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main, main_host) = seed_fleet(&fx, "fleet-a").await;
    let (backup, backup_host) = seed_fleet(&fx, "fleet-b").await;
    let first = created(&fx, body(map_id, sims, Some(main), Some(backup))).await;
    let second = created(&fx, body(map_id, sims, Some(main), Some(backup))).await;
    let (pair, ..) = pair_of(&fx, main).await.expect("the save made the pair");

    let users = |pair: &Value| -> Vec<Value> {
        pair["used_by"]
            .as_array()
            .unwrap_or_else(|| panic!("used_by is a list: {pair}"))
            .clone()
    };
    let mut both = [&first, &second]
        .map(|s| json!({ "id": s["id"], "name": s["name"] }))
        .to_vec();
    both.sort_by_key(|u| u["name"].as_str().unwrap().to_owned());

    let (status, read) = send(&fx.app, "GET", &format!("/api/v1/fleet-pairs/{pair}"), None).await;
    assert_eq!(status, StatusCode::OK, "body = {read}");
    assert_eq!(users(&read), both);
    let (status, list) = send(&fx.app, "GET", "/api/v1/fleet-pairs", None).await;
    assert_eq!(status, StatusCode::OK, "body = {list}");
    let row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == json!(pair))
        .expect("listed");
    assert_eq!(users(row), both);

    sqlx::query("UPDATE solutions SET lifecycle = 'retired' WHERE id = $1::uuid")
        .bind(first["id"].as_str().unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    let (_, read) = send(&fx.app, "GET", &format!("/api/v1/fleet-pairs/{pair}"), None).await;
    assert_eq!(
        users(&read),
        [json!({ "id": second["id"], "name": second["name"] })]
    );

    let (status, by_hand) = send(
        &fx.app,
        "POST",
        "/api/v1/fleet-pairs",
        Some(json!({
            "name": name("by-hand"),
            "main_host": format!("{main_host}-x"),
            "backup_host": format!("{backup_host}-x"),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {by_hand}");
    assert_eq!(users(&by_hand), Vec::<Value>::new());
}

/// A backup without a main, or the main as its own backup, is a malformed choice.
#[tokio::test]
async fn a_backup_needs_a_different_main() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let (status, body1) = create(&fx, body(map_id, sims, None, Some(first_fleet))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body1}");
    let (status, body2) = create(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(first_fleet)),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body2}");
}

/// Rule 2: the two installs of a pair chosen the other way round are refused —
/// the main is the pair's.
#[tokio::test]
async fn the_pair_is_refused_with_the_other_main() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, main_host) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-b").await;
    created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;

    let (status, refused) = create(
        &fx,
        body(map_id, sims, Some(second_fleet), Some(first_fleet)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        message(&refused).contains(&format!("the pair's main is {main_host}")),
        "body = {refused}"
    );
    assert_eq!(refusal(&refused), ("fleet_pair_main", "main"));
    assert_eq!(refused["reason_params"]["install"], json!(first_fleet));
}

/// Rule 2: an install in a pair is refused alone, as main or backup.
#[tokio::test]
async fn an_install_in_a_pair_is_refused_alone() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, main_host) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, backup_host) = seed_fleet(&fx, "fleet-b").await;
    created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;

    let (status, refused) = create(&fx, body(map_id, sims, Some(second_fleet), None)).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        message(&refused).contains(&format!("{backup_host} is the redundancy backup of pair")),
        "body = {refused}"
    );
    assert_eq!(refusal(&refused), ("fleet_in_pair_alone", "main"));
    assert_eq!(refused["reason_params"]["role"], "backup");
    assert!(
        !refused["reason_params"]["solution"]
            .as_str()
            .unwrap()
            .is_empty(),
        "the solution that runs the pair is named: {refused}"
    );
    let (status, refused) = create(&fx, body(map_id, sims, Some(first_fleet), None)).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        message(&refused).contains(&format!("{main_host} is the redundancy main of pair")),
        "body = {refused}"
    );
}

/// Rule 2: an install belongs to one pair.
#[tokio::test]
async fn an_install_of_another_pair_is_refused() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, backup_host) = seed_fleet(&fx, "fleet-b").await;
    let (third_fleet, _) = seed_fleet(&fx, "fleet-c").await;
    created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;

    for (main, backup) in [(first_fleet, third_fleet), (third_fleet, second_fleet)] {
        let (status, refused) = create(&fx, body(map_id, sims, Some(main), Some(backup))).await;
        assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
        assert!(
            message(&refused).contains("belongs to one pair"),
            "body = {refused}"
        );
        let field = if main == first_fleet {
            "main"
        } else {
            "backup"
        };
        assert_eq!(refusal(&refused), ("fleet_in_other_pair", field));
    }
    let (_, refused) = create(
        &fx,
        body(map_id, sims, Some(third_fleet), Some(second_fleet)),
    )
    .await;
    assert!(
        message(&refused).contains(&format!("{backup_host} is the redundancy backup of pair")),
        "body = {refused}"
    );
    assert_eq!(pairs_with(&fx, third_fleet).await, 0, "nothing was made");
}

/// Rule 2: the two installs of a pair are on two hosts.
#[tokio::test]
async fn two_installs_on_one_host_are_refused_as_a_pair() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, host) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-b").await;
    sqlx::query("UPDATE sw_instances SET host_name = $2 WHERE id = $1")
        .bind(second_fleet)
        .bind(&host)
        .execute(&fx.pool)
        .await
        .unwrap();

    let (status, refused) = create(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_same_host", "backup"));
    assert_eq!(refused["reason_params"]["host"], host.as_str());
    assert_eq!(pairs_with(&fx, first_fleet).await, 0, "nothing was made");
}

/// Rule 2: a pair is not made from an install another solution runs on alone;
/// the solution itself may turn its redundancy on.
#[tokio::test]
async fn a_pair_is_not_made_from_an_install_another_solution_runs_alone() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, main_host) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-b").await;
    let alone = created(&fx, body(map_id, sims, Some(first_fleet), None)).await;
    let other = created(&fx, body(map_id, sims, Some(first_fleet), None)).await;

    let (status, refused) = create(
        &fx,
        body(map_id, sims, Some(second_fleet), Some(first_fleet)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        message(&refused).contains(&format!("{main_host} is the fleet of solution")),
        "body = {refused}"
    );
    assert_eq!(refusal(&refused), ("fleet_used_alone", "backup"));
    assert_eq!(refused["reason_params"]["install"], json!(first_fleet));

    // Still two solutions on A alone: turning one on is refused for the other.
    let (status, refused) = refleet(&fx, &alone, Some(first_fleet), Some(second_fleet)).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    // Once the other has gone, the last one turns its own redundancy on.
    let (status, body) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/solutions/{}", id_of(&other)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    let (status, saved) = refleet(&fx, &alone, Some(first_fleet), Some(second_fleet)).await;
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    assert_eq!(pairs_with(&fx, first_fleet).await, 1);
}

/// Rule 3: turning redundancy off removes a pair nobody names; a pair whose lease
/// is held stays, and the installs cannot be used alone until its fleet stops.
#[tokio::test]
async fn turning_redundancy_off_removes_the_pair_unless_its_lease_is_held() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-b").await;
    let sol = created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;

    let (status, saved) = refleet(&fx, &sol, Some(first_fleet), None).await;
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    assert!(saved["fleet_backup_sw_instance_id"].is_null());
    assert_eq!(
        pairs_with(&fx, first_fleet).await,
        0,
        "nobody names the pair"
    );

    let (status, saved) = refleet(&fx, &sol, Some(first_fleet), Some(second_fleet)).await;
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    let pair = pair_of(&fx, first_fleet).await.expect("made again").0;
    sqlx::query("UPDATE fleet_pairs SET holder_epoch = $2, holder_host = main_host WHERE id = $1")
        .bind(pair)
        .bind(Uuid::new_v4())
        .execute(&fx.pool)
        .await
        .unwrap();

    let (status, refused) = refleet(&fx, &sol, Some(first_fleet), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        message(&refused).contains("its fleet still holds the pair's lease — stop it first"),
        "body = {refused}"
    );
    let (_, kept) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{}", id_of(&sol)),
        None,
    )
    .await;
    assert_eq!(
        kept["fleet_backup_sw_instance_id"],
        json!(second_fleet),
        "the refusal wrote nothing"
    );

    // Moving to another fleet leaves the held pair in place.
    let (third_fleet, _) = seed_fleet(&fx, "fleet-c").await;
    let (status, saved) = refleet(&fx, &sol, Some(third_fleet), None).await;
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    assert_eq!(pairs_with(&fx, first_fleet).await, 1, "a held pair stays");

    // Let go: the next save removes it.
    sqlx::query("UPDATE fleet_pairs SET holder_epoch = NULL WHERE id = $1")
        .bind(pair)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, saved) = refleet(&fx, &sol, Some(first_fleet), None).await;
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    assert_eq!(pairs_with(&fx, first_fleet).await, 0);
}

/// Rule 6: the detail names the install whose host holds the lease — the backup
/// after a failover — and none with the lease let go or redundancy off.
#[tokio::test]
async fn the_detail_names_the_install_that_holds_the_lease() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main, _) = seed_fleet(&fx, "fleet-a").await;
    let (backup, _) = seed_fleet(&fx, "fleet-b").await;
    let sol = created(&fx, body(map_id, sims, Some(main), Some(backup))).await;
    let pair = pair_of(&fx, main).await.expect("pair").0;
    let active = || async {
        let (status, detail) = send(
            &fx.app,
            "GET",
            &format!("/api/v1/solutions/{}", id_of(&sol)),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "body = {detail}");
        detail["fleet_active_sw_instance_id"].clone()
    };
    assert!(active().await.is_null(), "no lease taken yet");

    let hold = |host_column: &'static str| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query(&format!(
                "UPDATE fleet_pairs SET holder_epoch = $2, holder_host = upper({host_column}) \
                 WHERE id = $1"
            ))
            .bind(pair)
            .bind(Uuid::new_v4())
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    hold("main_host").await;
    assert_eq!(active().await, json!(main));
    hold("backup_host").await;
    assert_eq!(
        active().await,
        json!(backup),
        "after a failover, the backup"
    );

    sqlx::query("UPDATE fleet_pairs SET holder_epoch = NULL WHERE id = $1")
        .bind(pair)
        .execute(&fx.pool)
        .await
        .unwrap();
    assert!(active().await.is_null(), "a lease let go has no holder");
}

/// Rule 5: the console reaches a solution's fleet at each install's console
/// address, else at its host; a solution with no install gets none (the
/// console's own fleet address).
#[tokio::test]
async fn the_console_reaches_the_solutions_fleet_at_its_installs() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main, _) = seed_fleet(&fx, "fleet-a").await;
    let (backup, _) = seed_fleet(&fx, "fleet-b").await;
    sqlx::query("UPDATE sw_instances SET console_url = 'wss://floor-1a.local/ws' WHERE id = $1")
        .bind(main)
        .execute(&fx.pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE sw_instances SET host_address = '10.1.2.3', console_url = NULL WHERE id = $1",
    )
    .bind(backup)
    .execute(&fx.pool)
    .await
    .unwrap();
    let redundant = created(&fx, body(map_id, sims, Some(main), Some(backup))).await;
    let default = created(&fx, body(map_id, sims, None, None)).await;

    let console = |sol: Value| {
        let app = fx.app.clone();
        async move {
            let (status, body) = send(
                &app,
                "GET",
                &format!("/api/v1/solutions/{}/fleet-console", id_of(&sol)),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK, "body = {body}");
            body["urls"].clone()
        }
    };
    assert_eq!(
        console(redundant.clone()).await,
        json!(["wss://floor-1a.local/ws", "ws://10.1.2.3:8081/ws"]),
        "main first"
    );
    assert_eq!(console(default).await, json!([]));

    // A page address is an order simulator's console form; a fleet's is a socket.
    sqlx::query("UPDATE sw_instances SET console_url = 'https://floor-1a.local' WHERE id = $1")
        .bind(main)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, body) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{}/fleet-console", id_of(&redundant)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
}

/// Deleting the last solution on a pair removes the pair.
#[tokio::test]
async fn deleting_the_last_solution_on_a_pair_removes_it() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-b").await;
    let sol = created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;
    let (status, body) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/solutions/{}", id_of(&sol)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    assert_eq!(pairs_with(&fx, first_fleet).await, 0);
}

/// Rule 2 on host names: they compare without case, so `HOST-X` and `host-x` are
/// one PC and cannot be a pair — through a solution save, the pair API or the
/// table itself.
#[tokio::test]
async fn host_names_that_differ_only_in_case_are_one_host() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, host) = seed_fleet(&fx, "fleet-case").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-case-2").await;
    sqlx::query("UPDATE sw_instances SET host_name = upper($2) WHERE id = $1")
        .bind(second_fleet)
        .bind(&host)
        .execute(&fx.pool)
        .await
        .unwrap();

    let (status, refused) = create(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_same_host", "backup"));

    let (status, refused) = send(
        &fx.app,
        "POST",
        "/api/v1/fleet-pairs",
        Some(json!({
            "name": name("case-pair"),
            "main_host": host,
            "backup_host": host.to_uppercase(),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {refused}");

    let inserted = sqlx::query(
        "INSERT INTO fleet_pairs (name, main_host, backup_host) VALUES ($1, $2, upper($2))",
    )
    .bind(name("case-pair"))
    .bind(&host)
    .execute(&fx.pool)
    .await;
    assert!(inserted.is_err(), "the table refuses one host twice");
}

/// Rule 4: a second solution does not start on a fleet that serves one, by its
/// main or its backup, nor while the one before is still stopping.
#[tokio::test]
async fn a_second_solution_on_the_same_fleet_does_not_start() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, main_host) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, backup_host) = seed_fleet(&fx, "fleet-b").await;
    let first = created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;
    let second = created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;

    let (status, started) = start(&fx, &first).await;
    assert_eq!(status, StatusCode::OK, "body = {started}");
    let (status, refused) = start(&fx, &second).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    let first_name = first["name"].as_str().unwrap();
    let text = message(&refused);
    assert!(
        text.contains(&format!(
            "fleet {main_host} is serving solution {first_name}"
        )) || text.contains(&format!(
            "fleet {backup_host} is serving solution {first_name}"
        )),
        "body = {refused}"
    );

    sqlx::query("UPDATE solutions SET state = 'Stopping' WHERE id = $1::uuid")
        .bind(id_of(&first))
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, refused) = start(&fx, &second).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        message(&refused).contains("still stopping"),
        "body = {refused}"
    );
    assert_eq!(refused["reason_code"], "fleet_serving");
    assert_eq!(refused["reason_params"]["stopping"], "true");
    assert_eq!(refused["reason_params"]["solution"], first["name"]);

    stop(&fx, &first).await;
    let (status, started) = start(&fx, &second).await;
    assert_eq!(status, StatusCode::OK, "body = {started}");
    stop(&fx, &second).await;
}

/// Rule 4 by address: two installs written for one fleet process are one fleet.
/// A second solution does not start on an install at the same host and port as
/// the one a running solution is on, nor on an install the server's fleet
/// address reaches while a solution that names no install runs there.
///
/// Runs on a database of its own: a running solution that names no install is
/// served by the server's fleet address, so one left in the shared database
/// answers every other test's refusal.
#[tokio::test]
async fn two_installs_at_one_address_are_one_fleet() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-x").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-y").await;
    let url: String = sqlx::query_scalar(
        "UPDATE sw_instances SET service_url = (SELECT service_url FROM sw_instances WHERE id = $1)
          WHERE id = $2 RETURNING service_url",
    )
    .bind(first_fleet)
    .bind(second_fleet)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let on_x = created(&fx, body(map_id, sims, Some(first_fleet), None)).await;
    let on_y = created(&fx, body(map_id, sims, Some(second_fleet), None)).await;

    let (status, started) = start(&fx, &on_x).await;
    assert_eq!(status, StatusCode::OK, "body = {started}");
    let (status, refused) = start(&fx, &on_y).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refused["reason_code"], "fleet_serving");
    assert_eq!(refused["reason_params"]["solution"], on_x["name"]);
    stop(&fx, &on_x).await;

    let without = created(&fx, body(map_id, sims, None, None)).await;
    sqlx::query("UPDATE solutions SET state = 'Running(Simulation)' WHERE id = $1::uuid")
        .bind(id_of(&without))
        .execute(&fx.pool)
        .await
        .unwrap();
    let on_y_id: Uuid = id_of(&on_y).parse().unwrap();
    let server_fleet = url.replacen("http://", "https://", 1);
    let mut conn = fx.pool.acquire().await.unwrap();
    let reason = serving_elsewhere(
        &mut conn,
        on_y_id,
        Some(second_fleet),
        None,
        Some(&server_fleet),
    )
    .await
    .unwrap();
    let Some(ApiError::Refused(refusal)) = &reason else {
        panic!("a refusal: {reason:?}");
    };
    assert_eq!(refusal.code, "fleet_serving", "{refusal:?}");
    assert_eq!(
        refusal.params["install"], "",
        "the fleet at the server's address"
    );
    let list = format!("{SERVER_FLEET},{server_fleet}");
    let reason = serving_elsewhere(&mut conn, on_y_id, Some(second_fleet), None, Some(&list))
        .await
        .unwrap();
    let Some(ApiError::Refused(refusal)) = &reason else {
        panic!("{list}: a refusal: {reason:?}");
    };
    assert_eq!(refusal.code, "fleet_serving", "{list}: {refusal:?}");
    assert_eq!(refusal.params["install"], "", "{list}");
    drop(conn);
    sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE id = $1::uuid")
        .bind(id_of(&without))
        .execute(&fx.pool)
        .await
        .unwrap();
}

/// A live fleet reached through another install at its address is reserved
/// from a solution that is not live: it would simulate where real robots
/// connect. A live solution of another background may take that process in
/// turn, as one development fleet stands in for several sites' live fleets.
#[tokio::test]
async fn a_live_fleet_is_reserved_by_address_from_a_draft_only() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (live_install, _) = seed_fleet(&fx, "fleet-live-x").await;
    let (other_install, _) = seed_fleet(&fx, "fleet-live-y").await;
    let (draft_install, _) = seed_fleet(&fx, "fleet-draft-z").await;
    // An address no other test reaches: stand-in fleets free their ports.
    let one_process = format!("http://fleet-{}.invalid:21061", Uuid::new_v4().simple());
    sqlx::query("UPDATE sw_instances SET service_url = $1 WHERE id = ANY($2)")
        .bind(&one_process)
        .bind(vec![live_install, other_install, draft_install])
        .execute(&fx.pool)
        .await
        .unwrap();
    let live = created(&fx, body(map_id, sims, Some(live_install), None)).await;
    let draft = created(&fx, body(map_id, sims, Some(draft_install), None)).await;
    let other_map = seed_map(&fx).await;
    let other_live = created(&fx, body(other_map, sims, Some(other_install), None)).await;
    for sol in [&live, &other_live] {
        sqlx::query("UPDATE solutions SET lifecycle = 'live' WHERE id = $1::uuid")
            .bind(id_of(sol))
            .execute(&fx.pool)
            .await
            .unwrap();
    }
    let mut conn = fx.pool.acquire().await.unwrap();

    let draft_id: Uuid = id_of(&draft).parse().unwrap();
    let reason = start_refusal(&mut conn, draft_id, Some(draft_install), None, None)
        .await
        .unwrap();
    let Some(ApiError::Refused(refusal)) = &reason else {
        panic!("a refusal: {reason:?}");
    };
    assert_eq!(refusal.code, "fleet_live_reserved", "{refusal:?}");

    let other_id: Uuid = id_of(&other_live).parse().unwrap();
    let reason = start_refusal(&mut conn, other_id, Some(other_install), None, None)
        .await
        .unwrap();
    assert!(
        !matches!(&reason, Some(ApiError::Refused(r)) if r.code == "fleet_live_reserved"),
        "a live solution takes the process in turn: {reason:?}"
    );
}

/// Rule 4: solutions on different fleets run together; the server's fleet address is not
/// shared with a solution that names a fleet install.
#[tokio::test]
async fn solutions_on_different_fleets_start_together() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let (third_fleet, _) = seed_fleet(&fx, "fleet-c").await;
    let on_a = created(&fx, body(map_id, sims, Some(first_fleet), None)).await;
    let on_c = created(&fx, body(map_id, sims, Some(third_fleet), None)).await;
    for sol in [&on_a, &on_c] {
        let (status, started) = start(&fx, sol).await;
        assert_eq!(status, StatusCode::OK, "body = {started}");
    }
    for sol in [&on_a, &on_c] {
        stop(&fx, sol).await;
    }
}

/// Rule 4 on the server's fleet address: solutions that name no install share the
/// fleet there when it is configured, and share nothing when it is not.
///
/// Runs on a database of its own: a running solution that names no install is
/// served by the server's fleet address, so one left in the shared database
/// answers every other test's refusal.
#[tokio::test]
async fn solutions_without_a_fleet_install_share_the_servers_fleet_address() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let running = created(&fx, body(map_id, sims, None, None)).await;
    let other = created(&fx, body(map_id, sims, None, None)).await;
    sqlx::query("UPDATE solutions SET state = 'Running(Simulation)' WHERE id = $1::uuid")
        .bind(id_of(&running))
        .execute(&fx.pool)
        .await
        .unwrap();
    let other_id: Uuid = id_of(&other).parse().unwrap();
    let mut conn = fx.pool.acquire().await.unwrap();
    let reason = serving_elsewhere(&mut conn, other_id, None, None, Some(SERVER_FLEET))
        .await
        .unwrap();
    let Some(ApiError::Refused(refusal)) = &reason else {
        panic!("a refusal: {reason:?}");
    };
    assert!(
        refusal
            .message
            .starts_with("the fleet at the server's address is serving solution"),
        "{refusal:?}"
    );
    assert_eq!(refusal.code, "fleet_serving");
    assert_eq!(
        refusal.params["install"], "",
        "the fleet at the server's address names no install"
    );
    assert_eq!(
        refusal.params["solution"],
        running["name"].as_str().unwrap()
    );
    assert!(
        serving_elsewhere(&mut conn, other_id, None, None, None)
            .await
            .unwrap()
            .is_none(),
        "no fleet address configured on the server"
    );
    assert!(
        serving_elsewhere(
            &mut conn,
            other_id,
            Some(first_fleet),
            None,
            Some(SERVER_FLEET)
        )
        .await
        .unwrap()
        .is_none(),
        "a solution on its own install does not share the server's fleet address"
    );
    sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE id = $1::uuid")
        .bind(id_of(&running))
        .execute(&fx.pool)
        .await
        .unwrap();
}

/// The server's fleet address may reach an install's fleet. A draft that names
/// no install does not start there when that install is a live solution's fleet,
/// whether or not the live solution runs: a simulation would run where real
/// robots connect. Nor does it start while another solution runs on that install.
/// The address is matched by host and port, whatever its scheme.
///
/// Runs on a database of its own: a running solution that names no install is
/// served by the server's fleet address, so one left in the shared database
/// answers every other test's refusal.
#[tokio::test]
async fn a_draft_does_not_take_a_live_fleet_through_the_servers_address() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (fleet, host) = seed_fleet(&fx, "fleet-live").await;
    let url: String = sqlx::query_scalar("SELECT service_url FROM sw_instances WHERE id = $1")
        .bind(fleet)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let server_fleet = url.replacen("http://", "https://", 1);
    let live = created(&fx, body(map_id, sims, Some(fleet), None)).await;
    let draft = created(&fx, body(map_id, sims, None, None)).await;
    let draft_id: Uuid = id_of(&draft).parse().unwrap();
    sqlx::query("UPDATE solutions SET lifecycle = 'live' WHERE id = $1::uuid")
        .bind(id_of(&live))
        .execute(&fx.pool)
        .await
        .unwrap();
    let mut conn = fx.pool.acquire().await.unwrap();

    let reason = start_refusal(&mut conn, draft_id, None, None, Some(&server_fleet))
        .await
        .unwrap();
    let Some(ApiError::Refused(refusal)) = &reason else {
        panic!("a refusal: {reason:?}");
    };
    assert_eq!(refusal.code, "fleet_live_reserved", "{refusal:?}");
    assert_eq!(refusal.params["install"], fleet.to_string());
    assert_eq!(refusal.params["host"], host);
    // The database is this test's own, so no other solution runs on the server's
    // address: only the live reservation is judged here.
    let elsewhere = start_refusal(&mut conn, draft_id, None, None, Some(SERVER_FLEET))
        .await
        .unwrap();
    assert!(
        !matches!(&elsewhere, Some(ApiError::Refused(r)) if r.code == "fleet_live_reserved"),
        "an address that reaches no live fleet: {elsewhere:?}"
    );
    // A redundant pair's address list reaches the live fleet when any of its
    // addresses does, read as a connection splits it.
    let lists = [
        format!("{server_fleet},{SERVER_FLEET}"),
        format!("{SERVER_FLEET}, ,{server_fleet} "),
    ];
    for list in &lists {
        let reason = start_refusal(&mut conn, draft_id, None, None, Some(list))
            .await
            .unwrap();
        let Some(ApiError::Refused(refusal)) = &reason else {
            panic!("{list}: a refusal: {reason:?}");
        };
        assert_eq!(refusal.code, "fleet_live_reserved", "{list}: {refusal:?}");
        assert_eq!(refusal.params["install"], fleet.to_string());
    }

    sqlx::query(
        "UPDATE solutions SET lifecycle = 'draft', state = 'Running(Simulation)'
          WHERE id = $1::uuid",
    )
    .bind(id_of(&live))
    .execute(&fx.pool)
    .await
    .unwrap();
    let reason = start_refusal(&mut conn, draft_id, None, None, Some(&server_fleet))
        .await
        .unwrap();
    let Some(ApiError::Refused(refusal)) = &reason else {
        panic!("a refusal: {reason:?}");
    };
    assert_eq!(refusal.code, "fleet_serving", "{refusal:?}");
    assert_eq!(refusal.params["solution"], live["name"].as_str().unwrap());
    for list in &lists {
        let reason = start_refusal(&mut conn, draft_id, None, None, Some(list))
            .await
            .unwrap();
        let Some(ApiError::Refused(refusal)) = &reason else {
            panic!("{list}: a refusal: {reason:?}");
        };
        assert_eq!(refusal.code, "fleet_serving", "{list}: {refusal:?}");
        assert_eq!(refusal.params["solution"], live["name"].as_str().unwrap());
    }
    sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE id = $1::uuid")
        .bind(id_of(&live))
        .execute(&fx.pool)
        .await
        .unwrap();
}

/// A test that leaves a solution running on a stand-in fleet must not turn away a
/// later start once the OS hands that port to another stand-in: the suite's
/// entry moves a dead address off the install, a running solution's as well as
/// a live one's, and leaves an address that still answers.
#[tokio::test]
async fn a_running_test_solution_does_not_hold_a_dead_address() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (left_install, _) = seed_fleet(&fx, "fleet-left").await;
    let (answering_install, _) = seed_fleet(&fx, "fleet-answering").await;
    let answering_url: String =
        sqlx::query_scalar("SELECT service_url FROM sw_instances WHERE id = $1")
            .bind(answering_install)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    // The near end of a held connection: nobody listens there, and no test beside this
    // one is given it. A socket only bound would not do: macOS drops the SYN to one.
    let far = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let near = std::net::TcpStream::connect(far.local_addr().unwrap()).unwrap();
    let dead_url = format!("http://127.0.0.1:{}", near.local_addr().unwrap().port());
    sqlx::query("UPDATE sw_instances SET service_url = $2 WHERE id = $1")
        .bind(left_install)
        .bind(&dead_url)
        .execute(&fx.pool)
        .await
        .unwrap();
    let left = created(&fx, body(map_id, sims, Some(left_install), None)).await;
    let kept = created(&fx, body(map_id, sims, Some(answering_install), None)).await;
    for sol in [&left, &kept] {
        sqlx::query("UPDATE solutions SET state = 'Running(Simulation)' WHERE id = $1::uuid")
            .bind(id_of(sol))
            .execute(&fx.pool)
            .await
            .unwrap();
    }

    common::retire_dead_live_addresses(&fx.pool).await;

    let url_of = |id: Uuid| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT service_url FROM sw_instances WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    assert!(
        url_of(left_install).await.contains(".invalid"),
        "the dead address moved off the running solution's install"
    );
    assert_eq!(
        url_of(answering_install).await,
        answering_url,
        "a stand-in that still answers keeps its install"
    );
    for sol in [&left, &kept] {
        sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE id = $1::uuid")
            .bind(id_of(sol))
            .execute(&fx.pool)
            .await
            .unwrap();
    }
}

/// An earlier test's install at the address a new stand-in fleet now answers on
/// is a stale owner, not a live one: a TCP probe keeps it, so only the claim by
/// the test that bound the stand-in lets its solution start.
#[tokio::test]
async fn claiming_an_address_retires_a_stale_install_that_still_answers() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (own_install, _) = seed_fleet(&fx, "fleet-own").await;
    let (stale_install, _) = seed_fleet(&fx, "fleet-stale").await;
    let own_url: String = sqlx::query_scalar("SELECT service_url FROM sw_instances WHERE id = $1")
        .bind(own_install)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE sw_instances SET service_url = $2 WHERE id = $1")
        .bind(stale_install)
        .bind(&own_url)
        .execute(&fx.pool)
        .await
        .unwrap();
    let stale = created(&fx, body(map_id, sims, Some(stale_install), None)).await;
    sqlx::query("UPDATE solutions SET state = 'Running(Live)' WHERE id = $1::uuid")
        .bind(id_of(&stale))
        .execute(&fx.pool)
        .await
        .unwrap();
    let own = created(&fx, body(map_id, sims, Some(own_install), None)).await;

    common::retire_dead_live_addresses(&fx.pool).await;
    let (status, refused) = start(&fx, &own).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "an answering address keeps the stale install: {refused}"
    );

    common::claim_address(&fx.pool, own_install).await;
    let (status, started) = start(&fx, &own).await;
    assert_eq!(status, StatusCode::OK, "body = {started}");
    let url_of = |id: Uuid| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT service_url FROM sw_instances WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    assert_eq!(
        url_of(own_install).await,
        own_url,
        "the claimant keeps its address"
    );
    assert!(
        url_of(stale_install).await.contains(".invalid"),
        "the stale install moved off the claimed address"
    );
    stop(&fx, &own).await;
    sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE id = $1::uuid")
        .bind(id_of(&stale))
        .execute(&fx.pool)
        .await
        .unwrap();
}

/// Choosing fleet installs is a solution write (Administrator and above); a
/// Manager, who may start a solution, may not.
#[tokio::test]
async fn choosing_fleet_installs_takes_the_solution_write_role() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-b").await;
    let manager = role_token(&fx, "fleet-manager", "Manager").await;
    let reply = request(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(body(map_id, sims, Some(first_fleet), Some(second_fleet))),
        Opts {
            token: Some(&manager),
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "body = {}", reply.body);
    assert_eq!(pairs_with(&fx, first_fleet).await, 0, "nothing was made");

    let reply = request(
        &fx.app,
        "PUT",
        &format!("/api/v1/sw-instances/{first_fleet}"),
        Some(json!({
            "artifact_id": Uuid::new_v4(),
            "host_name": "x",
            "service_url": "http://x:21061",
        })),
        Opts {
            token: Some(&manager),
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "body = {}", reply.body);
}

/// Rule 5: an install's service and console addresses are written through the
/// install API, checked for their scheme, kept when a write leaves them out and
/// cleared by `null`.
#[tokio::test]
async fn an_install_carries_its_service_and_console_addresses() {
    let Some(fx) = fixture().await else { return };
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let (_, current) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances/{first_fleet}"),
        None,
    )
    .await;
    let base = json!({
        "artifact_id": current["artifact_id"],
        "host_name": current["host_name"],
        "host_address": current["host_address"],
    });
    let with = |extra: Value| {
        let mut second_fleet = base.clone();
        second_fleet
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        second_fleet
    };
    let url = format!("/api/v1/sw-instances/{first_fleet}");
    let put = |second_fleet: Value| send(&fx.app, "PUT", &url, Some(second_fleet));

    let (status, row) = put(with(json!({
        "service_url": "https://floor1:21061",
        "console_url": "wss://floor1.example:8443/ws",
    })))
    .await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["service_url"], "https://floor1:21061");
    assert_eq!(row["console_url"], "wss://floor1.example:8443/ws");
    let (_, read) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances/{first_fleet}"),
        None,
    )
    .await;
    assert_eq!(read["service_url"], "https://floor1:21061");
    assert_eq!(read["console_url"], "wss://floor1.example:8443/ws");

    let (status, row) = put(base.clone()).await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(
        row["service_url"], "https://floor1:21061",
        "left out = kept"
    );

    for bad in [
        json!({ "service_url": "ws://floor1:21061" }),
        json!({ "service_url": "floor1:21061" }),
        json!({ "console_url": "floor1:8080/ws" }),
        json!({ "console_url": "wss://" }),
    ] {
        let (status, body) = put(with(bad.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad} -> {body}");
    }

    let (status, row) = put(with(json!({ "service_url": null, "console_url": "" }))).await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert!(
        row["service_url"].is_null() && row["console_url"].is_null(),
        "{row}"
    );
}

/// An editor that does not know the fleet fields must not drop the fleet: a key
/// left out keeps it (and its pair), `null` clears it.
#[tokio::test]
async fn a_save_without_the_fleet_keys_keeps_the_fleet() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-b").await;
    let sol = created(
        &fx,
        body(map_id, sims, Some(first_fleet), Some(second_fleet)),
    )
    .await;

    let (status, saved) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{}", id_of(&sol)),
        Some(json!({
            "name": sol["name"],
            "sim_order_sw_instance_id": sol["sim_order_sw_instance_id"],
            "sim_robot_sw_instance_id": sol["sim_robot_sw_instance_id"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["fleet_sw_instance_id"], json!(first_fleet));
    assert_eq!(saved["fleet_backup_sw_instance_id"], json!(second_fleet));
    assert!(pair_of(&fx, first_fleet).await.is_some(), "the pair stays");

    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{}", id_of(&saved)),
        Some(json!({
            "name": saved["name"],
            "sim_order_sw_instance_id": saved["sim_order_sw_instance_id"],
            "sim_robot_sw_instance_id": saved["sim_robot_sw_instance_id"],
            "fleet_sw_instance_id": null,
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "a backup kept without its main: {body}"
    );

    let (status, cleared) = refleet(&fx, &saved, None, None).await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert!(cleared["fleet_sw_instance_id"].is_null());
    assert!(
        pair_of(&fx, first_fleet).await.is_none(),
        "nothing uses the pair now"
    );
}

/// `PUT /solutions/{id}/fleet` with `main` and `backup`.
async fn set_fleet(
    fx: &Fixture,
    sol: &Value,
    main: Uuid,
    backup: Option<Uuid>,
) -> (StatusCode, Value) {
    send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{}/fleet", id_of(sol)),
        Some(json!({
            "fleet_sw_instance_id": main,
            "fleet_backup_sw_instance_id": backup,
        })),
    )
    .await
}

/// Which machines run a solution is site setup, not its pinned definition: a live
/// solution takes a backup (or drops it) while stopped, never while it runs.
#[tokio::test]
async fn a_live_solution_changes_its_fleet_only_while_stopped() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, _) = seed_fleet(&fx, "fleet-main").await;
    let (backup_fleet, _) = seed_fleet(&fx, "fleet-backup").await;
    let sol = created(&fx, body(map_id, sims, Some(main_fleet), None)).await;
    let (status, body) = start(&fx, &sol).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = set_fleet(&fx, &sol, main_fleet, Some(backup_fleet)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(message(&body).contains("stop the solution first"), "{body}");
    stop(&fx, &sol).await;

    sqlx::query("UPDATE solutions SET lifecycle = 'live' WHERE id = $1::uuid")
        .bind(id_of(&sol))
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, body) = set_fleet(&fx, &sol, main_fleet, Some(backup_fleet)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["fleet_backup_sw_instance_id"], json!(backup_fleet));
    assert!(pair_of(&fx, main_fleet).await.is_some(), "the pair is made");

    let (status, body) = set_fleet(&fx, &sol, main_fleet, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(pair_of(&fx, main_fleet).await.is_none(), "redundancy off");
}

/// Rule 4 through the plain save: a running draft keeps the installs it started on,
/// so two running solutions never name one fleet. A save that leaves the fleet as
/// it is still goes through.
#[tokio::test]
async fn a_running_draft_keeps_its_fleet_through_a_plain_save() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-a").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-b").await;
    let (third_fleet, _) = seed_fleet(&fx, "fleet-c").await;
    let on_a = created(&fx, body(map_id, sims, Some(first_fleet), None)).await;
    let on_b = created(&fx, body(map_id, sims, Some(second_fleet), None)).await;
    for sol in [&on_a, &on_b] {
        let (status, started) = start(&fx, sol).await;
        assert_eq!(status, StatusCode::OK, "body = {started}");
    }

    let (status, body) = refleet(&fx, &on_a, Some(second_fleet), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(message(&body).contains("stop the solution first"), "{body}");
    let (status, body) = refleet(&fx, &on_a, None, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "clearing is a change: {body}");
    let (status, body) = refleet(&fx, &on_a, Some(first_fleet), Some(third_fleet)).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a new backup is a change: {body}"
    );
    assert_eq!(fleet_of(&fx, &on_a).await, (Some(first_fleet), None));

    let (status, body) = refleet(&fx, &on_a, Some(first_fleet), None).await;
    assert_eq!(status, StatusCode::OK, "the same installs: {body}");

    stop(&fx, &on_a).await;
    let (status, body) = refleet(&fx, &on_a, Some(third_fleet), None).await;
    assert_eq!(status, StatusCode::OK, "stopped: {body}");
    stop(&fx, &on_b).await;
}

/// Rule 7: a live solution's installs are the background's live fleet. Its first
/// promotion keeps the fleet its draft chose; after that no draft — on this
/// background or another — chooses or starts on either install, even while the
/// live solution is stopped: a simulation there would run where real robots
/// connect.
#[tokio::test]
async fn a_draft_cannot_choose_or_start_on_a_live_fleet() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let other_map = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, main_host) = seed_fleet(&fx, "fleet-main").await;
    let (backup_fleet, backup_host) = seed_fleet(&fx, "fleet-backup").await;
    let (sim_fleet, _) = seed_fleet(&fx, "fleet-sim").await;
    let live = created(
        &fx,
        body(map_id, sims, Some(main_fleet), Some(backup_fleet)),
    )
    .await;
    let live = promote(&fx, &live).await;
    assert_eq!(
        fleet_of(&fx, &live).await,
        (Some(main_fleet), Some(backup_fleet)),
        "the first live solution keeps its draft's fleet"
    );

    let (status, refused) = create(&fx, body(other_map, sims, Some(main_fleet), None)).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_live_reserved", "main"));
    assert_eq!(refused["reason_params"]["host"], json!(main_host));
    assert_eq!(refused["reason_params"]["solution"], live["name"]);
    let (status, refused) =
        create(&fx, body(map_id, sims, Some(sim_fleet), Some(backup_fleet))).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_live_reserved", "backup"));
    assert_eq!(refused["reason_params"]["host"], json!(backup_host));

    let draft = created(&fx, body(map_id, sims, Some(sim_fleet), None)).await;
    let (status, refused) = refleet(&fx, &draft, Some(main_fleet), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_live_reserved", "main"));
    let (status, refused) = set_fleet(&fx, &draft, main_fleet, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_live_reserved", "main"));

    // A draft that names it from before the rule does not start on it.
    sqlx::query("UPDATE solutions SET fleet_sw_instance_id = $2 WHERE id = $1::uuid")
        .bind(id_of(&draft))
        .bind(backup_fleet)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, refused) = start(&fx, &draft).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refused["reason_code"], "fleet_live_reserved");
}

/// A clone chooses its own organization, simulators and fleet in the same request,
/// under the create's rules: the copy of a live solution that names the live fleet
/// is refused, and the refusal leaves no copy behind.
#[tokio::test]
async fn a_clone_chooses_its_own_fleet_or_is_not_made() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, _) = seed_fleet(&fx, "fleet-main").await;
    let (sim_fleet, _) = seed_fleet(&fx, "fleet-sim").await;
    let (sim_backup, _) = seed_fleet(&fx, "fleet-sim-backup").await;
    let live = created(&fx, body(map_id, sims, Some(main_fleet), None)).await;
    let live = promote(&fx, &live).await;
    let org: Uuid = sqlx::query_scalar("INSERT INTO organizations (name) VALUES ($1) RETURNING id")
        .bind(format!("org-{}", Uuid::new_v4()))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let copies = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM solutions WHERE map_id = $1")
            .bind(map_id)
            .fetch_one(&fx.pool)
            .await
            .unwrap()
    };
    let clone_path = format!("/api/v1/solutions/{}/clone", id_of(&live));
    let clone_with = |choice: Value| send(&fx.app, "POST", &clone_path, Some(choice));

    let before = copies().await;
    let (status, refused) = clone_with(json!({ "fleet_sw_instance_id": main_fleet })).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_live_reserved", "main"));
    assert_eq!(copies().await, before, "a refused clone leaves no copy");

    let (status, copy) = clone_with(json!({
        "organization_id": org,
        "sim_order_sw_instance_id": sims.0,
        "sim_robot_sw_instance_id": sims.1,
        "fleet_sw_instance_id": sim_fleet,
        "fleet_backup_sw_instance_id": sim_backup,
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {copy}");
    assert_eq!(copy["organization_id"], json!(org));
    assert_eq!(copy["sim_order_sw_instance_id"], json!(sims.0));
    assert_eq!(copy["sim_robot_sw_instance_id"], json!(sims.1));
    assert_eq!(
        fleet_of(&fx, &copy).await,
        (Some(sim_fleet), Some(sim_backup))
    );
    assert!(pair_of(&fx, sim_fleet).await.is_some(), "the pair is made");
}

/// Rule 7: promoting a new version takes the fleet of the live solution it
/// displaces, so the new version runs where the old one did and the pair record —
/// lease, generation, standby database — carries over. The install the draft
/// simulated on is let go, and the retired solution's installs bind nothing: the
/// new live solution turns its redundancy off and on again.
#[tokio::test]
async fn promotion_takes_the_displaced_live_fleet() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, _) = seed_fleet(&fx, "fleet-main").await;
    let (backup_fleet, _) = seed_fleet(&fx, "fleet-backup").await;
    let (sim_fleet, _) = seed_fleet(&fx, "fleet-sim").await;
    let live = created(
        &fx,
        body(map_id, sims, Some(main_fleet), Some(backup_fleet)),
    )
    .await;
    let live = promote(&fx, &live).await;
    let (pair, ..) = pair_of(&fx, main_fleet).await.expect("the pair");

    let draft = clone(&fx, &live).await;
    let (status, saved) = refleet(&fx, &draft, Some(sim_fleet), None).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let promoted = promote(&fx, &draft).await;
    assert_eq!(promoted["fleet_sw_instance_id"], json!(main_fleet));
    assert_eq!(promoted["fleet_backup_sw_instance_id"], json!(backup_fleet));
    assert_eq!(
        pair_of(&fx, main_fleet).await.expect("the pair").0,
        pair,
        "the same pair record"
    );
    let (_, retired) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{}", id_of(&live)),
        None,
    )
    .await;
    assert_eq!(retired["lifecycle"], "retired");

    // The install the draft simulated on is free for the next draft.
    let (status, next) = create(&fx, body(map_id, sims, Some(sim_fleet), None)).await;
    assert_eq!(status, StatusCode::CREATED, "{next}");

    let (status, saved) = set_fleet(&fx, &promoted, main_fleet, None).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert!(
        pair_of(&fx, main_fleet).await.is_none(),
        "the retired solution does not keep the pair"
    );
    let (status, saved) = set_fleet(&fx, &promoted, main_fleet, Some(backup_fleet)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
}

/// A promotion waits for the fleet-install lock before it locks the live row it
/// displaces: a fleet save holds that lock and then writes the live row, so the
/// other order deadlocks the two and one of them fails.
#[tokio::test]
async fn a_promotion_and_a_fleet_save_on_the_displaced_live_do_not_deadlock() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, _) = seed_fleet(&fx, "fleet-main").await;
    let (sim_fleet, _) = seed_fleet(&fx, "fleet-sim").await;
    let live = created(&fx, body(map_id, sims, Some(main_fleet), None)).await;
    let live = promote(&fx, &live).await;
    let draft = clone(&fx, &live).await;
    let (status, saved) = refleet(&fx, &draft, Some(sim_fleet), None).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    common::make_assemblable(&fx.pool, &id_of(&draft)).await;

    // The save's first half: the lock, held while the promotion starts.
    let mut save = fx.pool.begin().await.expect("begin");
    let holder: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *save)
        .await
        .expect("pid");
    probe_solution_server::solution_fleets::lock(&mut save)
        .await
        .expect("lock");
    let uri = format!("/api/v1/solutions/{}/promote", id_of(&draft));
    let promotion = send(
        &fx.app,
        "POST",
        &uri,
        Some(json!({ "force_approved": true, "force_reason": "fleet rules under test" })),
    );
    let rest_of_save = async {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE wait_event_type = 'Lock' AND wait_event = 'advisory'
                       AND $1 = ANY(pg_blocking_pids(pid))",
                )
                .bind(holder)
                .fetch_one(&fx.pool)
                .await
                .expect("read waiters");
                if waiting > 0 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the promotion waits for the lock");

        // The save's second half: the live row.
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *save)
            .await
            .expect("lock timeout");
        sqlx::query("UPDATE solutions SET updated_at = now() WHERE id = $1::uuid")
            .bind(id_of(&live))
            .execute(&mut *save)
            .await
            .expect("the save writes the live row while the promotion waits");
        save.commit().await.expect("commit");
    };

    let ((status, outcome), ()) = tokio::join!(promotion, rest_of_save);
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true, "body = {outcome}");
}

/// Rule 7: restoring a retired solution is a promotion like any other — it takes
/// the fleet the live solution runs on now, not the one on its own record.
#[tokio::test]
async fn restoring_a_retired_solution_takes_the_live_fleet() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, _) = seed_fleet(&fx, "fleet-main").await;
    let (backup_fleet, _) = seed_fleet(&fx, "fleet-backup").await;
    let first = created(&fx, body(map_id, sims, Some(main_fleet), None)).await;
    let first = promote(&fx, &first).await;
    let second = promote(&fx, &clone(&fx, &first).await).await;
    assert_eq!(fleet_of(&fx, &second).await, (Some(main_fleet), None));
    let (status, saved) = set_fleet(&fx, &second, main_fleet, Some(backup_fleet)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");

    let restored = promote(&fx, &first).await;
    assert_eq!(restored["fleet_sw_instance_id"], json!(main_fleet));
    assert_eq!(restored["fleet_backup_sw_instance_id"], json!(backup_fleet));
}

/// A solution's history lists its records in the order they were written, not by the
/// database's wall clock: after the clock steps back, a rollback's promotion still comes
/// before the first one, which the console's fleet origin reads as the newest.
#[tokio::test]
async fn history_is_in_record_order_when_the_clock_steps_back() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, _) = seed_fleet(&fx, "fleet-main").await;
    let first = created(&fx, body(map_id, sims, Some(main_fleet), None)).await;
    let first = promote(&fx, &first).await;
    let second = promote(&fx, &clone(&fx, &first).await).await;
    promote(&fx, &first).await;

    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM audit_log WHERE target_id = $1::uuid AND action = 'solution.promote'
          ORDER BY id",
    )
    .bind(id_of(&first))
    .fetch_all(&fx.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    for (id, at) in [
        (rows[0], "2026-10-06T12:00:00Z"),
        (rows[1], "2026-10-06T11:00:00Z"),
    ] {
        sqlx::query("UPDATE audit_log SET created_at = $2::timestamptz WHERE id = $1")
            .bind(id)
            .bind(at)
            .execute(&fx.pool)
            .await
            .unwrap();
    }

    let (status, history) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{}/history", id_of(&first)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    let newest = history
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["action"] == "solution.promote")
        .expect("a promotion");
    assert_eq!(newest["id"], json!(rows[1]), "{history}");
    assert_eq!(newest["detail"]["displaced"], second["id"], "{newest}");
}

/// Rule 7 on a live solution changing its fleet: another background's live fleet
/// is not one to take, by the main or the backup.
#[tokio::test]
async fn a_live_solution_cannot_take_another_backgrounds_live_fleet() {
    let Some(fx) = fixture().await else { return };
    let sims = common::seed_simulators(&fx.pool).await;
    let (first_fleet, _) = seed_fleet(&fx, "fleet-first").await;
    let (second_fleet, _) = seed_fleet(&fx, "fleet-second").await;
    let first_map = seed_map(&fx).await;
    let second_map = seed_map(&fx).await;
    promote(
        &fx,
        &created(&fx, body(first_map, sims, Some(first_fleet), None)).await,
    )
    .await;
    let second = promote(
        &fx,
        &created(&fx, body(second_map, sims, Some(second_fleet), None)).await,
    )
    .await;

    let (status, refused) = set_fleet(&fx, &second, first_fleet, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_live_reserved", "main"));
    let (status, refused) = set_fleet(&fx, &second, second_fleet, Some(first_fleet)).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_live_reserved", "backup"));
}

/// `POST /solutions/{id}/promote`, forced or not, as the server answers it.
async fn try_promote(fx: &Fixture, sol: &Value, force: bool) -> (StatusCode, Value) {
    common::make_assemblable(&fx.pool, &id_of(sol)).await;
    let body = if force {
        json!({ "force_approved": true, "force_reason": "fleet rules under test" })
    } else {
        json!({})
    };
    send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{}/promote", id_of(sol)),
        Some(body),
    )
    .await
}

/// The `live_fleet` check of a promotion outcome.
fn live_fleet(outcome: &Value) -> Value {
    outcome["gate"]["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .find(|c| c["key"] == "live_fleet")
        .cloned()
        .unwrap_or_else(|| panic!("no live_fleet check: {outcome}"))
}

/// Rule 7 at the gate: `live_fleet` says which fleet a promotion leaves the
/// background on — the displaced live solution's, or the draft's own choice for a
/// first live solution — and fails a first live solution whose draft names no
/// main install or another background's live fleet, which no force gets past.
#[tokio::test]
async fn the_gate_names_the_fleet_a_promotion_leaves_live() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let other_map = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, main_host) = seed_fleet(&fx, "fleet-main").await;
    let (sim_fleet, _) = seed_fleet(&fx, "fleet-sim").await;

    let first = created(&fx, body(map_id, sims, Some(main_fleet), None)).await;
    let (status, outcome) = try_promote(&fx, &first, false).await;
    assert_eq!(status, StatusCode::OK, "{outcome}");
    let check = live_fleet(&outcome);
    assert_eq!(check["status"], "passed", "{check}");
    assert!(check.get("detail_code").is_none(), "{check}");
    let live = promote(&fx, &first).await;

    let (_, outcome) = try_promote(&fx, &clone(&fx, &live).await, false).await;
    let check = live_fleet(&outcome);
    assert_eq!(check["status"], "passed", "{check}");
    assert_eq!(check["detail_code"], "gate.live_fleet_inherited");
    assert_eq!(check["detail_params"]["solution"], live["name"]);
    assert_eq!(check["detail_params"]["fleet"], json!(main_host));

    let unfleeted = created(&fx, body(other_map, sims, None, None)).await;
    let (status, outcome) = try_promote(&fx, &unfleeted, false).await;
    assert_eq!(status, StatusCode::OK, "{outcome}");
    assert_eq!(outcome["promoted"], false);
    let check = live_fleet(&outcome);
    assert_eq!(check["status"], "failed", "{check}");
    assert_eq!(check["detail_code"], "gate.live_fleet_missing");
    let (status, refused) = try_promote(&fx, &unfleeted, true).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refusal(&refused), ("fleet_missing", "main"));

    let on_live_fleet = created(&fx, body(other_map, sims, Some(sim_fleet), None)).await;
    sqlx::query("UPDATE solutions SET fleet_sw_instance_id = $2 WHERE id = $1::uuid")
        .bind(id_of(&on_live_fleet))
        .bind(main_fleet)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, outcome) = try_promote(&fx, &on_live_fleet, false).await;
    assert_eq!(status, StatusCode::OK, "{outcome}");
    assert_eq!(outcome["promoted"], false);
    let check = live_fleet(&outcome);
    assert_eq!(check["status"], "failed", "{check}");
    assert_eq!(check["detail_code"], "gate.live_fleet_reserved");
    assert_eq!(check["detail_params"]["host"], json!(main_host));
    let (status, refused) = try_promote(&fx, &on_live_fleet, true).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refused["reason_code"], "fleet_live_reserved");
    let (_, row) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{}", id_of(&on_live_fleet)),
        None,
    )
    .await;
    assert_eq!(row["lifecycle"], "draft");
}

/// A live solution needs a main fleet install (ADR-082): its main is not
/// cleared, one that has none (promoted before the rule) does not start, and a
/// new version cannot take a fleet the live solution never had — not by force
/// either.
#[tokio::test]
async fn a_live_solution_needs_a_main_fleet_install() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, _) = seed_fleet(&fx, "fleet-main").await;
    let (sim_fleet, _) = seed_fleet(&fx, "fleet-sim").await;
    let live = promote(
        &fx,
        &created(&fx, body(map_id, sims, Some(main_fleet), None)).await,
    )
    .await;

    let (status, refused) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{}/fleet", id_of(&live)),
        Some(json!({ "fleet_sw_instance_id": null, "fleet_backup_sw_instance_id": null })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_missing", "main"));
    assert_eq!(fleet_of(&fx, &live).await, (Some(main_fleet), None));

    sqlx::query("UPDATE solutions SET fleet_sw_instance_id = NULL WHERE id = $1::uuid")
        .bind(id_of(&live))
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, refused) = start(&fx, &live).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert_eq!(refusal(&refused), ("fleet_missing", "main"));
    let (_, row) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{}", id_of(&live)),
        None,
    )
    .await;
    assert!(
        !row["state"]
            .as_str()
            .unwrap_or_default()
            .starts_with("Running"),
        "{row}"
    );

    let draft = clone(&fx, &live).await;
    let (status, saved) = refleet(&fx, &draft, Some(sim_fleet), None).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, outcome) = try_promote(&fx, &draft, false).await;
    assert_eq!(status, StatusCode::OK, "{outcome}");
    assert_eq!(outcome["promoted"], false);
    let check = live_fleet(&outcome);
    assert_eq!(check["status"], "failed", "{check}");
    assert_eq!(check["detail_code"], "gate.live_fleet_missing_inherited");
    assert_eq!(check["detail_params"]["solution"], live["name"]);
    let (status, refused) = try_promote(&fx, &draft, true).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refusal(&refused), ("fleet_missing", "main"));
    assert_eq!(refused["reason_params"]["solution"], live["name"]);
    let (_, row) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{}", id_of(&live)),
        None,
    )
    .await;
    assert_eq!(row["lifecycle"], "live", "the live solution stays live");
}

/// A live solution says when its fleet install runs another release than the one
/// it pinned at promotion; a draft pins nothing, so it says nothing.
#[tokio::test]
async fn a_live_fleet_install_off_its_pinned_release_is_reported() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let sims = common::seed_simulators(&fx.pool).await;
    let (main_fleet, host) = seed_fleet(&fx, "fleet-pinned").await;
    let package: Uuid = sqlx::query_scalar(
        "SELECT r.package_id FROM sw_instances i
           JOIN sw_release_artifacts a ON a.id = i.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
          WHERE i.id = $1",
    )
    .bind(main_fleet)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let mut draft = body(map_id, sims, Some(main_fleet), None);
    draft["sw_package_ids"] = json!([package]);
    let sol = created(&fx, draft).await;
    let detail = |id: String| {
        let fx = &fx;
        async move {
            send(&fx.app, "GET", &format!("/api/v1/solutions/{id}"), None)
                .await
                .1
        }
    };
    assert_eq!(detail(id_of(&sol)).await["fleet_sw_drift"], json!([]));
    let live = promote(&fx, &sol).await;
    assert_eq!(
        live["sw_release_pins"][0]["version"],
        json!("1.0.0"),
        "{live}"
    );
    assert_eq!(detail(id_of(&live)).await["fleet_sw_drift"], json!([]));

    // The install is updated to a newer release of the same package.
    let newer: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.1.0') RETURNING id",
    )
    .bind(package)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    sqlx::query(
        "WITH a AS (
           INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
           VALUES ($1, 'linux', $2, 'sig', '/dev/null') RETURNING id)
         UPDATE sw_instances SET artifact_id = (SELECT id FROM a) WHERE id = $3",
    )
    .bind(newer)
    .bind(format!("hash-{}", Uuid::new_v4().simple()))
    .bind(main_fleet)
    .execute(&fx.pool)
    .await
    .unwrap();
    let reported = detail(id_of(&live)).await["fleet_sw_drift"].clone();
    let package_name: String = sqlx::query_scalar("SELECT name FROM sw_packages WHERE id = $1")
        .bind(package)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(
        reported,
        json!([{ "host": host, "package": package_name, "pinned": "1.0.0", "installed": "1.1.0" }])
    );
}

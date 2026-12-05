//! Each host's ledger database of a fleet pair, set and read over the REST API.
//! See ADR-081 D9.
//!
//! The witness reads these URLs when it has an old primary rejoined; how a host's
//! database is stopped and rewound is that host's own configuration, so only URLs are
//! kept, and reads never show a password.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@127.0.0.1:5432/probe_solution_test
//! cargo test -p probe-solution-server --test fleet_pair_databases
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{Opts, fixture, name, request, role_token, send};

async fn new_pair(app: &axum::Router, main_host: &str, backup_host: &str) -> String {
    let (status, pair) = send(
        app,
        "POST",
        "/api/v1/fleet-pairs",
        Some(json!({ "name": name("pair"), "main_host": main_host, "backup_host": backup_host })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{pair}");
    pair["id"].as_str().unwrap().to_owned()
}

/// The URL stored in `column` of pair `id`, if one is set.
async fn stored(fx: &common::Fixture, id: &str, column: &str) -> Option<String> {
    let value: Option<Value> = sqlx::query_scalar(&format!(
        "SELECT {column} FROM fleet_pairs WHERE id = $1::uuid"
    ))
    .bind(id)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    value.and_then(|v| v["url"].as_str().map(str::to_owned))
}

const MAIN_URL: &str = "postgres://probe:secret-a@db-a:5432/fleet";
const BACKUP_URL: &str = "postgresql://probe:secret-b@db-b:5432/fleet";

fn both() -> Value {
    json!({ "main": { "url": MAIN_URL }, "backup": { "url": BACKUP_URL } })
}

#[tokio::test]
async fn the_databases_are_kept_and_read_back_without_passwords() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let id = new_pair(&fx.app, &name("db-host-a"), &name("db-host-b")).await;
    let uri = format!("/api/v1/fleet-pairs/{id}/databases");

    // Commands sent the way an older console sent them are not kept.
    let (status, pair) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({
            "main": { "url": MAIN_URL, "control": { "stop": ["docker", "stop", "db-a"] } },
            "backup": { "url": BACKUP_URL },
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{pair}");
    assert!(!pair.to_string().contains("secret"), "{pair}");
    assert_eq!(
        pair["main_db"]["url"],
        "postgres://probe:***@db-a:5432/fleet"
    );
    assert_eq!(
        pair["backup_db"]["url"],
        "postgresql://probe:***@db-b:5432/fleet"
    );
    let stored: Value = sqlx::query_scalar("SELECT main_db FROM fleet_pairs WHERE id = $1::uuid")
        .bind(&id)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(stored, json!({ "url": MAIN_URL }), "only the URL is kept");

    let (_, list) = send(&fx.app, "GET", "/api/v1/fleet-pairs", None).await;
    assert!(!list.to_string().contains("secret"), "the list masks too");

    // A URL sent back as a read shows it keeps the stored password.
    let (status, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "main": { "url": pair["main_db"]["url"] }, "backup": { "url": BACKUP_URL } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let stored: Value = sqlx::query_scalar("SELECT main_db FROM fleet_pairs WHERE id = $1::uuid")
        .bind(&id)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(stored["url"], MAIN_URL);
}

/// A save names the hosts it changes: one left out keeps what is stored, as
/// set by another since the page was read, and `null` clears one.
#[tokio::test]
async fn a_host_left_out_of_a_save_keeps_its_database() {
    let Some(fx) = fixture().await else {
        return;
    };
    let id = new_pair(&fx.app, &name("keep-a"), &name("keep-b")).await;
    let uri = format!("/api/v1/fleet-pairs/{id}/databases");
    let put = |body: Value| send(&fx.app, "PUT", &uri, Some(body));

    let (status, _) = put(json!({ "backup": { "url": BACKUP_URL } })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, pair) = put(json!({ "main": { "url": MAIN_URL } })).await;
    assert_eq!(status, StatusCode::OK, "{pair}");
    assert_eq!(
        stored(&fx, &id, "backup_db").await,
        Some(BACKUP_URL.to_owned())
    );
    assert_eq!(stored(&fx, &id, "main_db").await, Some(MAIN_URL.to_owned()));

    let (status, cleared) = put(json!({ "backup": null })).await;
    assert_eq!(status, StatusCode::OK);
    assert!(cleared["backup_db"].is_null(), "{cleared}");
    assert_eq!(stored(&fx, &id, "main_db").await, Some(MAIN_URL.to_owned()));
}

/// A URL that shows a password as a read does, but not as what is stored now
/// reads, would store the mask as the password: it is refused.
#[tokio::test]
async fn a_masked_password_that_matches_nothing_stored_is_refused() {
    let Some(fx) = fixture().await else {
        return;
    };
    let id = new_pair(&fx.app, &name("mask-a"), &name("mask-b")).await;
    let uri = format!("/api/v1/fleet-pairs/{id}/databases");
    let put = |body: Value| send(&fx.app, "PUT", &uri, Some(body));
    let (status, read) = put(both()).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    let moved = "postgres://probe:secret-c@db-c:5432/fleet";
    let (status, _) = put(json!({ "main": { "url": moved } })).await;
    assert_eq!(status, StatusCode::OK);

    for url in [
        read["main_db"]["url"].as_str().unwrap(),
        "postgres://db-a/fleet?user=probe&password=***",
    ] {
        let (status, reply) = put(json!({ "main": { "url": url } })).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{url}: {reply}");
        assert_eq!(stored(&fx, &id, "main_db").await, Some(moved.to_owned()));
    }
}

/// A masked URL saved back keeps the stored password only while the host still
/// holds what the save read: a setting changed between the read and the write
/// is not put back to the old password, and the save is told to load again.
#[tokio::test]
async fn a_masked_save_does_not_put_back_a_setting_changed_meanwhile() {
    let Some(fx) = fixture().await else {
        return;
    };
    let id = new_pair(&fx.app, &name("race-a"), &name("race-b")).await;
    let uri = format!("/api/v1/fleet-pairs/{id}/databases");
    let (status, read) = send(&fx.app, "PUT", &uri, Some(both())).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    let masked = read["main_db"]["url"].as_str().unwrap().to_owned();

    // Another save changes the password and holds the row until it commits.
    let changed = "postgres://probe:secret-z@db-a:5432/fleet";
    let mut other = fx.pool.begin().await.unwrap();
    sqlx::query("UPDATE fleet_pairs SET main_db = $2 WHERE id = $1::uuid")
        .bind(&id)
        .bind(json!({ "url": changed }))
        .execute(&mut *other)
        .await
        .unwrap();
    let saving = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "main": { "url": masked } })),
    );
    let committing = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        other.commit().await.unwrap();
    };
    let ((status, reply), ()) = tokio::join!(saving, committing);
    assert_eq!(status, StatusCode::CONFLICT, "{reply}");
    assert_eq!(stored(&fx, &id, "main_db").await, Some(changed.to_owned()));
}

#[tokio::test]
async fn only_postgres_urls_and_administrators_may_set_the_databases() {
    let Some(fx) = fixture().await else {
        return;
    };
    let id = new_pair(&fx.app, &name("gate-a"), &name("gate-b")).await;
    let uri = format!("/api/v1/fleet-pairs/{id}/databases");

    let (status, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(
            json!({ "main": { "url": "host=db-a dbname=fleet" }, "backup": { "url": BACKUP_URL } }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/fleet-pairs/{}/databases", Uuid::new_v4()),
        Some(both()),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let manager = role_token(&fx, "pair-db-manager", "Manager").await;
    let reply = request(
        &fx.app,
        "PUT",
        &uri,
        Some(both()),
        Opts {
            token: Some(&manager),
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let stored: Option<Value> =
        sqlx::query_scalar("SELECT main_db FROM fleet_pairs WHERE id = $1::uuid")
            .bind(&id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!(stored, None, "a refused request stores nothing");
}

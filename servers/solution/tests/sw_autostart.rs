//! The start options of managed programs: a package-wide value, an install's overrides field by
//! field, and what the host agent gets.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test sw_autostart
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use axum::http::StatusCode;
use common::{fixture, seed_sw_instance, send};
use serde_json::json;

/// The package-wide value reaches the install; an override wins only for its own fields, and
/// clearing it goes back to the package value. Nothing set means nothing starts.
#[tokio::test]
async fn an_install_follows_its_package_except_where_it_overrides() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let install = seed_sw_instance(&fx.pool, "autostart").await;
    let package: uuid::Uuid = sqlx::query_scalar(
        "SELECT r.package_id FROM sw_instances si
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
          WHERE si.id = $1",
    )
    .bind(install)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let install_uri = format!("/api/v1/sw-instances/{install}/autostart");
    let package_uri = format!("/api/v1/sw-packages/{package}/autostart");
    let off = json!({
        "enabled": false, "start_delay_secs": 0, "start_order": 0, "after_agent_restart": false
    });

    let (status, body) = send(&fx.app, "GET", &install_uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["effective"], off, "nothing recorded starts nothing");

    let wide = json!({
        "enabled": true, "start_delay_secs": 5, "start_order": 10, "after_agent_restart": false
    });
    let (status, body) = send(&fx.app, "PUT", &package_uri, Some(wide.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, body) = send(&fx.app, "GET", &package_uri, None).await;
    assert_eq!(body, wide);
    let (_, body) = send(&fx.app, "GET", &install_uri, None).await;
    assert_eq!(body["effective"], wide);

    let (status, body) = send(
        &fx.app,
        "PUT",
        &install_uri,
        Some(json!({ "start_delay_secs": 30, "after_agent_restart": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["effective"],
        json!({
            "enabled": true, "start_delay_secs": 30, "start_order": 10, "after_agent_restart": true
        })
    );
    assert_eq!(body["overrides"]["start_order"], serde_json::Value::Null);

    let (_, body) = send(&fx.app, "PUT", &install_uri, Some(json!({}))).await;
    assert_eq!(
        body["effective"], wide,
        "cleared overrides go back to the package value"
    );

    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log
          WHERE target_id = ANY($1) AND action LIKE '%autostart_set'",
    )
    .bind(vec![install, package])
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    assert_eq!(audited, 3);
}

/// A delay or an order out of range is refused with the field and its range named, and nothing
/// is written. The table's own check would refuse it too, but only by its constraint name.
#[tokio::test]
async fn a_value_out_of_range_or_a_missing_target_is_refused() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let install = seed_sw_instance(&fx.pool, "autostart-range").await;
    let uri = format!("/api/v1/sw-instances/{install}/autostart");
    for (body, field) in [
        (
            json!({ "start_delay_secs": 3601 }),
            "start_delay_secs must be 0 to 3600",
        ),
        (
            json!({ "start_order": 10_000 }),
            "start_order must be 0 to 9999",
        ),
    ] {
        let (status, reply) = send(&fx.app, "PUT", &uri, Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reply}");
        assert!(
            reply["error"].as_str().is_some_and(|e| e.contains(field)),
            "{reply}"
        );
    }
    let (_, body) = send(&fx.app, "GET", &uri, None).await;
    assert_eq!(
        body["overrides"]["start_delay_secs"],
        serde_json::Value::Null
    );

    let missing = uuid::Uuid::new_v4();
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/sw-packages/{missing}/autostart"),
        Some(json!({
            "enabled": true, "start_delay_secs": 0, "start_order": 0, "after_agent_restart": false
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances/{missing}/autostart"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

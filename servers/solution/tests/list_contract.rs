//! List-contract integration test: pagination, sort, filter and the `ETag` /
//! `If-Match` optimistic-locking flow, exercised end-to-end on `equipments` (the
//! reference entity; all others share the same helper).
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::router;

/// Send a request and return status + response headers + parsed JSON body.
async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
) -> (StatusCode, HeaderMap, Value) {
    let reply = common::admin_request(app, method, uri, body, if_match).await;
    (reply.status, reply.headers, reply.body)
}

/// The seeded generic type of `kind`: every instance needs a type.
async fn system_type_id(app: &Router, kind: &str) -> String {
    let uri = format!("/api/v1/equipment-types?filter[kind]={kind}&filter[is_system]=true");
    let (status, _, page) = send(app, "GET", &uri, None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    page["items"][0]["id"]
        .as_str()
        .expect("system type")
        .to_owned()
}

async fn create_equipment(app: &Router, name: &str) -> String {
    let type_id = system_type_id(app, "Charger").await;
    let (status, _, created) = send(
        app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": name, "type_id": type_id })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    created["id"].as_str().unwrap().to_owned()
}

/// Names sort by the value of their digits across pages, as people read them:
/// 2, 9, 10, not 10, 2, 9.
#[tokio::test]
async fn names_sort_by_their_numbers_across_pages() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let prefix = format!("ns-{}", &Uuid::new_v4().to_string()[..8]);
    for n in ["10", "2", "9"] {
        create_equipment(&app, &format!("{prefix}-{n}")).await;
    }
    let mut names = Vec::new();
    for page in 0..3 {
        let uri = format!(
            "/api/v1/equipments?page={page}&page_size=1&sort=name:asc&filter[name]={prefix}"
        );
        let (status, _, body) = send(&app, "GET", &uri, None, None).await;
        assert_eq!(status, StatusCode::OK, "body = {body}");
        names.push(body["items"][0]["name"].as_str().unwrap().to_owned());
    }
    assert_eq!(
        names,
        [
            format!("{prefix}-2"),
            format!("{prefix}-9"),
            format!("{prefix}-10")
        ]
    );

    let uri = format!("/api/v1/equipments?page_size=100&sort=name:desc&filter[name]={prefix}");
    let (_, _, desc) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(desc["items"][0]["name"], format!("{prefix}-10"));
}

#[tokio::test]
async fn pagination_sort_and_filter() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    // A unique name prefix isolates this test from pre-existing rows.
    let prefix = format!("lc-{}", &Uuid::new_v4().to_string()[..8]);
    let mut ids = Vec::new();
    for suffix in ["a", "b", "c"] {
        ids.push(create_equipment(&app, &format!("{prefix}-{suffix}")).await);
    }

    // Page 0 of 2, name-filtered, ascending.
    let uri = format!("/api/v1/equipments?page=0&page_size=2&sort=name:asc&filter[name]={prefix}");
    let (status, _, page0) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {page0}");
    assert_eq!(page0["total"], 3);
    assert_eq!(page0["page"], 0);
    assert_eq!(page0["page_size"], 2);
    let names0: Vec<&str> = page0["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names0, [format!("{prefix}-a"), format!("{prefix}-b")]);

    // Page 1 holds the remainder.
    let uri = format!("/api/v1/equipments?page=1&page_size=2&sort=name:asc&filter[name]={prefix}");
    let (_, _, page1) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(page1["items"].as_array().unwrap().len(), 1);
    assert_eq!(page1["items"][0]["name"], format!("{prefix}-c"));

    // Descending flips the order.
    let uri = format!("/api/v1/equipments?page_size=100&sort=name:desc&filter[name]={prefix}");
    let (_, _, desc) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(desc["items"][0]["name"], format!("{prefix}-c"));

    // Exact filter on equipment_type also matches.
    let uri = format!("/api/v1/equipments?filter[equipment_type]=Charger&filter[name]={prefix}");
    let (_, _, typed) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(typed["total"], 3);

    // Unknown sort/filter fields are a 400, not silently ignored.
    let (status, _, _) = send(&app, "GET", "/api/v1/equipments?sort=evil:asc", None, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = send(&app, "GET", "/api/v1/equipments?filter[evil]=x", None, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A page value that would overflow the OFFSET multiplication is a 400,
    // not a 500 (92233720368547759 * 100 > i64::MAX).
    let (status, _, _) = send(
        &app,
        "GET",
        "/api/v1/equipments?page=92233720368547759&page_size=100",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    for id in ids {
        send(
            &app,
            "DELETE",
            &format!("/api/v1/equipments/{id}"),
            None,
            None,
        )
        .await;
    }
}

const UUID: &str = "550e8400-e29b-41d4-a716-446655440000";

/// One whitelist-sweep row: endpoint, sortable columns, `filter[key]=value` pairs.
type SweepRow = (
    &'static str,
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
);

/// Every whitelisted sort/filter column per top-level list endpoint — must
/// mirror the entity `ListSpec` constants.
const SWEEP: &[SweepRow] = &[
    (
        "/api/v1/users",
        &["username", "role", "state", "created_at", "updated_at"],
        &[
            ("role", "Administrator"),
            ("state", "Active"),
            ("username", "x"),
        ],
    ),
    (
        "/api/v1/organizations",
        &["name", "code", "created_at", "updated_at"],
        &[("name", "x"), ("code", "x")],
    ),
    (
        "/api/v1/robot-models",
        &["name", "robot_type", "created_at", "updated_at"],
        // The manufacturer is an organization reference, so it is an exact uuid
        // filter (ADR-030), not a text search.
        &[
            ("robot_type", "AMR"),
            ("name", "x"),
            ("manufacturer_id", UUID),
        ],
    ),
    (
        "/api/v1/robot-instances",
        &["serial_number", "created_at", "updated_at"],
        &[("model_id", UUID), ("serial_number", "x")],
    ),
    (
        "/api/v1/equipments",
        &[
            "name",
            "type_name",
            "equipment_type",
            "created_at",
            "updated_at",
        ],
        &[
            ("type_id", UUID),
            ("equipment_type", "Charger"),
            ("organization_id", UUID),
            ("manufacturer_id", UUID),
            ("placed", "false"),
            ("name", "x"),
            ("type_name", "x"),
        ],
    ),
    (
        "/api/v1/payloads",
        &["name", "material", "created_at", "updated_at"],
        &[
            ("instance_tracking", "true"),
            ("material", "x"),
            ("name", "x"),
        ],
    ),
    (
        "/api/v1/payload-instances",
        &[
            "serial_number",
            "state",
            "usage_count",
            "created_at",
            "updated_at",
        ],
        &[
            ("payload_id", UUID),
            ("state", "Active"),
            ("serial_number", "x"),
        ],
    ),
    (
        "/api/v1/maps",
        &["name", "version", "created_at", "updated_at"],
        &[("cad_source_type", "DXF"), ("name", "x")],
    ),
    (
        "/api/v1/solutions",
        &[
            "name",
            "state",
            "environment_profile",
            "created_at",
            "updated_at",
        ],
        &[
            ("state", "Created"),
            ("environment_profile", "SIMULATION"),
            ("map_id", UUID),
            ("name", "x"),
        ],
    ),
    (
        "/api/v1/sw-packages",
        &[
            "name",
            "target_device_type",
            "release_count",
            "instance_count",
            "created_at",
            "updated_at",
        ],
        &[
            ("target_device_type", "robot"),
            ("name", "x"),
            ("description", "x"),
            ("os_list", "x"),
        ],
    ),
    (
        "/api/v1/sw-releases",
        &["package_name", "version", "created_at"],
        &[
            ("package_id", UUID),
            ("target_device_type", "robot"),
            ("package_name", "x"),
            ("version", "x"),
            ("os_list", "x"),
        ],
    ),
    (
        "/api/v1/world-packs",
        &["world_pack_hash", "created_at"],
        &[("map_id", UUID), ("world_pack_hash", "x")],
    ),
    (
        "/api/v1/work-instructions",
        &["name", "version", "created_at", "updated_at"],
        &[("name", "x")],
    ),
];

/// Every whitelisted sort/filter column of every top-level list endpoint must
/// survive a live query — a typo'd column name in a `ListSpec` would otherwise
/// compile, pass CI, and 500 at the first click on that column header.
/// (Scoped lists — promotion gates, per-map world packs — share the same
/// helper and specs, so the top-level sweep covers their whitelists too.)
#[tokio::test]
async fn every_whitelisted_sort_and_filter_column_works() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    for (endpoint, sortable, filters) in SWEEP {
        for col in *sortable {
            let (status, _, body) = send(
                &app,
                "GET",
                &format!("{endpoint}?sort={col}:desc"),
                None,
                None,
            )
            .await;
            assert_eq!(
                status,
                StatusCode::OK,
                "sort {endpoint}?sort={col} -> {body}"
            );
        }
        for (key, value) in *filters {
            let uri = format!("{endpoint}?filter[{key}]={value}");
            let (status, _, body) = send(&app, "GET", &uri, None, None).await;
            assert_eq!(status, StatusCode::OK, "filter {uri} -> {body}");
        }
    }

    // Typed exact filters: uuid values match case-insensitively (bound as
    // uuid, not text), malformed values are 400s instead of silent misses.
    let upper = format!("/api/v1/world-packs?filter[map_id]={}", UUID.to_uppercase());
    let (status, _, _) = send(&app, "GET", &upper, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(
        &app,
        "GET",
        "/api/v1/world-packs?filter[map_id]=not-a-uuid",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = send(
        &app,
        "GET",
        "/api/v1/payloads?filter[instance_tracking]=TRUE",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(
        &app,
        "GET",
        "/api/v1/payloads?filter[instance_tracking]=yes",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// Uppercase-UUID exact filter must match rows: comparing as text
/// (`col::text = $v`) would be case-sensitive and silently return zero rows.
#[tokio::test]
async fn uuid_filter_matches_case_insensitively() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    // A robot model + instance give us a real uuid FK to filter on.
    let (status, _, model) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(
            json!({ "name": format!("lc-uuid-{}", &Uuid::new_v4().to_string()[..8]),
                     "robot_type": "AMR" }),
        ),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let model_id = model["id"].as_str().unwrap().to_owned();
    let (status, _, instance) = send(
        &app,
        "POST",
        "/api/v1/robot-instances",
        Some(json!({ "model_id": model_id, "serial_number": format!("lc-sn-{}", &Uuid::new_v4().to_string()[..8]) })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {instance}");

    let uri = format!(
        "/api/v1/robot-instances?filter[model_id]={}",
        model_id.to_uppercase()
    );
    let (status, _, list) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 1, "uppercase uuid filter must match: {list}");

    // Cleanup.
    let instance_id = instance["id"].as_str().unwrap();
    send(
        &app,
        "DELETE",
        &format!("/api/v1/robot-instances/{instance_id}"),
        None,
        None,
    )
    .await;
    send(
        &app,
        "DELETE",
        &format!("/api/v1/robot-models/{model_id}"),
        None,
        None,
    )
    .await;
}

#[tokio::test]
async fn etag_if_match_optimistic_locking() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let name = format!("lc-etag-{}", &Uuid::new_v4().to_string()[..8]);
    let id = create_equipment(&app, &name).await;
    let path = format!("/api/v1/equipments/{id}");

    // GET carries an ETag.
    let (status, headers, _) = send(&app, "GET", &path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let etag = headers
        .get("etag")
        .expect("ETag header")
        .to_str()
        .unwrap()
        .to_owned();

    // Conditional update with the fresh ETag succeeds and returns a new one.
    // Same (generic Charger) type — a swap onto another kind is its own rule
    // (409, ADR-069) and not what this test is about.
    let body = json!({ "name": name, "type_id": system_type_id(&app, "Charger").await });
    let (status, headers, _) = send(&app, "PUT", &path, Some(body.clone()), Some(&etag)).await;
    assert_eq!(status, StatusCode::OK);
    let etag2 = headers
        .get("etag")
        .expect("ETag header")
        .to_str()
        .unwrap()
        .to_owned();
    assert_ne!(etag, etag2, "update must rotate the ETag");

    // Replaying with the stale ETag is a 412 — for update and delete alike.
    let (status, _, _) = send(&app, "PUT", &path, Some(body), Some(&etag)).await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED);
    let (status, _, _) = send(&app, "DELETE", &path, None, Some(&etag)).await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED);

    // Unconditional requests (no If-Match) stay backwards compatible.
    let (status, _, _) = send(&app, "DELETE", &path, None, Some(&etag2)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

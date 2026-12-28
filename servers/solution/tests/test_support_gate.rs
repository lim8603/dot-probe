//! The `test-support` feature boundary.
//!
//! Two halves that never compile together. The default-feature half is the one
//! that matters for shipping: it asserts the forced-delete route is **not
//! reachable** in an ordinary build. A comment saying "test only" cannot fail;
//! this can.
//!
//! The feature-on half proves the route actually removes what the public API
//! refuses to remove — a promoted `live` solution (ADR-020/022) — because a
//! cleanup back door that quietly does nothing would let test rows accumulate
//! again.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test test_support_gate                      # absence
//! cargo test -p probe-solution-server --test test_support_gate --features test-support
//! ```

// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use axum::http::StatusCode;
use common::admin_request;
use uuid::Uuid;

/// Absent from a normal build: the path must not route at all.
#[cfg(not(feature = "test-support"))]
#[tokio::test]
async fn force_delete_route_is_absent_without_the_feature() {
    let Some(fx) = common::fixture().await else {
        return;
    };
    let reply = admin_request(
        &fx.app,
        "DELETE",
        &format!("/api/v1/test-support/solutions/{}", Uuid::new_v4()),
        None,
        None,
    )
    .await;
    assert_eq!(
        reply.status,
        StatusCode::NOT_FOUND,
        "forced-delete routes must not exist without the `test-support` feature"
    );
}

#[cfg(feature = "test-support")]
mod enabled {
    use super::{StatusCode, Uuid, admin_request};
    use crate::common::{self, Fixture, Opts, fixture, request, send};
    use serde_json::json;

    /// A map seeded directly (map CRUD belongs to other suites); solution
    /// creation needs nothing else.
    async fn seed_map(fx: &Fixture, label: &str) -> Uuid {
        sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
            .bind(common::name(label))
            .fetch_one(&fx.pool)
            .await
            .expect("seed map")
    }

    async fn create_solution(fx: &Fixture, name: &str, map_id: Uuid) -> String {
        let (status, body) = send(
            &fx.app,
            "POST",
            "/api/v1/solutions",
            Some(json!({ "name": name, "map_id": map_id })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "solution create: {body}");
        body["id"].as_str().expect("solution id").to_owned()
    }

    async fn force_delete(fx: &Fixture, entity: &str, id: &str) -> common::Reply {
        admin_request(
            &fx.app,
            "DELETE",
            &format!("/api/v1/test-support/{entity}/{id}"),
            None,
            None,
        )
        .await
    }

    /// The bypass does what the public path refuses to do.
    #[tokio::test]
    async fn force_delete_removes_a_promoted_solution() {
        let Some(fx) = fixture().await else {
            return;
        };
        let map_id = seed_map(&fx, "live").await;
        let name = common::name("sol");
        let solution_id = create_solution(&fx, &name, map_id).await;
        let solution_uuid = Uuid::parse_str(&solution_id).expect("uuid");

        // Straight to the column: promotion has its own gate suite, and this
        // test is about the delete bypass, not about how a bundle earns `live`.
        sqlx::query("UPDATE solutions SET lifecycle = 'live' WHERE id = $1")
            .bind(solution_uuid)
            .execute(&fx.pool)
            .await
            .expect("promote directly");

        // The public path must still refuse — if it ever stops refusing, this
        // whole feature is solving a problem that no longer exists and we want
        // the test to say so.
        let reply = admin_request(
            &fx.app,
            "DELETE",
            &format!("/api/v1/solutions/{solution_id}"),
            None,
            None,
        )
        .await;
        assert_eq!(
            reply.status,
            StatusCode::CONFLICT,
            "a live solution should not be deletable through the public API"
        );

        let reply = force_delete(&fx, "solutions", &solution_id).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{:?}", reply.body);

        let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM solutions WHERE id = $1")
            .bind(solution_uuid)
            .fetch_one(&fx.pool)
            .await
            .expect("count");
        assert_eq!(remaining, 0, "forced delete left the live solution behind");

        // The background it pinned comes away next, which is exactly the
        // teardown order a spec will use.
        let reply = force_delete(&fx, "maps", &map_id.to_string()).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{:?}", reply.body);
    }

    /// A hard-deleted user leaves no row — the logical delete is bypassed.
    #[tokio::test]
    async fn force_delete_removes_a_user_row_entirely() {
        let Some(fx) = fixture().await else {
            return;
        };
        let username = common::name("user");
        let (status, body) = send(
            &fx.app,
            "POST",
            "/api/v1/users",
            Some(
                json!({ "username": username, "password": "test-support-pw", "role": "Operator" }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "user create: {body}");
        let user_id = body["id"].as_str().expect("user id").to_owned();

        // Public delete is logical: the row survives as `Deleted`, which is the
        // accumulation this bypass exists to stop.
        let reply = admin_request(
            &fx.app,
            "DELETE",
            &format!("/api/v1/users/{user_id}"),
            None,
            None,
        )
        .await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let still_there: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE id = $1")
            .bind(Uuid::parse_str(&user_id).expect("uuid"))
            .fetch_one(&fx.pool)
            .await
            .expect("count");
        assert_eq!(still_there, 1, "logical delete should leave the row");

        let reply = force_delete(&fx, "users", &user_id).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{:?}", reply.body);
        let gone: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE id = $1")
            .bind(Uuid::parse_str(&user_id).expect("uuid"))
            .fetch_one(&fx.pool)
            .await
            .expect("count");
        assert_eq!(gone, 0, "forced delete left the user row behind");
    }

    /// A user who left an authorship stamp on a surviving row is still
    /// removable, and the row they stamped survives unstamped.
    ///
    /// Without the detach, a user who once stamped a row could not be deleted at
    /// all, a dead end in a tool whose whole job is not to have one.
    #[tokio::test]
    async fn force_delete_user_detaches_authorship_stamps() {
        let Some(fx) = fixture().await else {
            return;
        };
        let username = common::name("author");
        let (status, body) = send(
            &fx.app,
            "POST",
            "/api/v1/users",
            Some(json!({ "username": username, "password": "test-support-pw", "role": "Manager" })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "user create: {body}");
        let user_id = Uuid::parse_str(body["id"].as_str().expect("user id")).expect("uuid");

        // A surviving row stamped with that user.
        let map_id: Uuid =
            sqlx::query_scalar("INSERT INTO maps (name, created_by) VALUES ($1, $2) RETURNING id")
                .bind(common::name("stamped"))
                .bind(user_id)
                .fetch_one(&fx.pool)
                .await
                .expect("seed stamped map");

        let reply = force_delete(&fx, "users", &user_id.to_string()).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{:?}", reply.body);

        let stamp: Option<Uuid> = sqlx::query_scalar("SELECT created_by FROM maps WHERE id = $1")
            .bind(map_id)
            .fetch_one(&fx.pool)
            .await
            .expect("read stamp");
        assert_eq!(stamp, None, "the stamp should be detached, not cascaded");

        let reply = force_delete(&fx, "maps", &map_id.to_string()).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
    }

    /// The organization label detaches rather than taking labelled rows with it
    /// (ADR-030 — the label is not an owner).
    #[tokio::test]
    async fn force_delete_organization_detaches_instead_of_cascading() {
        let Some(fx) = fixture().await else {
            return;
        };
        let org_name = common::name("org");
        let (status, org) = send(
            &fx.app,
            "POST",
            "/api/v1/organizations",
            Some(json!({ "name": org_name })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "org create: {org}");
        let org_id = org["id"].as_str().expect("org id").to_owned();
        let org_uuid = Uuid::parse_str(&org_id).expect("uuid");

        let map_id: Uuid = sqlx::query_scalar(
            "INSERT INTO maps (name, organization_id) VALUES ($1, $2) RETURNING id",
        )
        .bind(common::name("labelled"))
        .bind(org_uuid)
        .fetch_one(&fx.pool)
        .await
        .expect("seed labelled map");

        // The public path refuses while the label is referenced (RESTRICT).
        let reply = admin_request(
            &fx.app,
            "DELETE",
            &format!("/api/v1/organizations/{org_id}"),
            None,
            None,
        )
        .await;
        assert_eq!(reply.status, StatusCode::CONFLICT);

        let reply = force_delete(&fx, "organizations", &org_id).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{:?}", reply.body);

        // The labelled row survives, unlabelled — deleting a label must not
        // delete the data wearing it.
        let label: Option<Uuid> =
            sqlx::query_scalar("SELECT organization_id FROM maps WHERE id = $1")
                .bind(map_id)
                .fetch_one(&fx.pool)
                .await
                .expect("read label");
        assert_eq!(label, None, "the label should be detached, not cascaded");

        let reply = force_delete(&fx, "maps", &map_id.to_string()).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
    }

    /// A background still pinned reports what blocks it rather than taking the
    /// solution with it — the ownership boundary in the module docs.
    #[tokio::test]
    async fn force_delete_map_refuses_while_a_solution_pins_it() {
        let Some(fx) = fixture().await else {
            return;
        };
        let map_id = seed_map(&fx, "pinned").await;
        let name = common::name("pin-sol");
        let solution_id = create_solution(&fx, &name, map_id).await;

        let reply = force_delete(&fx, "maps", &map_id.to_string()).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        let message = reply.body.to_string();
        assert!(
            message.contains(&name),
            "the refusal must name what blocks it, got: {message}"
        );

        // Teardown in the order the message asks for.
        for (entity, id) in [("solutions", solution_id), ("maps", map_id.to_string())] {
            let reply = force_delete(&fx, entity, &id).await;
            assert_eq!(reply.status, StatusCode::NO_CONTENT, "{entity}/{id}");
        }
    }

    /// Re-running a teardown must not fail on its own previous success.
    #[tokio::test]
    async fn force_delete_is_idempotent_on_a_missing_row() {
        let Some(fx) = fixture().await else {
            return;
        };
        let reply = force_delete(&fx, "solutions", &Uuid::new_v4().to_string()).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
    }

    /// An unknown entity is a caller mistake, not a silent no-op — otherwise a
    /// typo'd teardown reports success while leaving everything behind.
    #[tokio::test]
    async fn force_delete_rejects_an_unknown_entity() {
        let Some(fx) = fixture().await else {
            return;
        };
        let reply = force_delete(&fx, "nonesuch", &Uuid::new_v4().to_string()).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    }

    const STAND_IN_INSTALLS: &str = "/api/v1/test-support/stand-in-fleet-installs";

    /// The same host name gets the stand-in's same install back.
    #[tokio::test]
    async fn a_stand_in_install_is_reused_by_host_name() {
        let Some((fx, _db)) = common::scratch_fixture().await else {
            return;
        };
        let body = json!({ "host_name": "stand-in-host" });
        let (status, first) = send(&fx.app, "POST", STAND_IN_INSTALLS, Some(body.clone())).await;
        assert_eq!(status, StatusCode::CREATED, "{first}");
        let (status, again) = send(&fx.app, "POST", STAND_IN_INSTALLS, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{again}");
        assert_eq!(again["id"], first["id"]);
        assert_eq!(again["service_url"], first["service_url"]);
    }

    /// Two host names get two stand-in fleets: the server counts installs at one
    /// address as one fleet, so a shared address would let only one of their
    /// solutions run.
    #[tokio::test]
    async fn stand_in_installs_of_two_host_names_reach_two_fleets() {
        let Some((fx, _db)) = common::scratch_fixture().await else {
            return;
        };
        let (status, one) = send(
            &fx.app,
            "POST",
            STAND_IN_INSTALLS,
            Some(json!({ "host_name": "stand-in-one" })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{one}");
        let (status, two) = send(
            &fx.app,
            "POST",
            STAND_IN_INSTALLS,
            Some(json!({ "host_name": "stand-in-two" })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{two}");
        assert_ne!(one["id"], two["id"]);
        assert_ne!(one["service_url"], two["service_url"]);
    }

    /// An ordinary artifact that happens to sit on the stand-in's package, release
    /// and OS keeps its installs' addresses: the stand-in refuses instead of
    /// redirecting them. On a database of its own, since the keys are fixed.
    #[tokio::test]
    async fn a_stand_in_does_not_redirect_an_ordinary_install() {
        let Some((fx, _db)) = common::scratch_fixture().await else {
            return;
        };
        let install: Uuid = sqlx::query_scalar(
            "WITH p AS (INSERT INTO sw_packages (name, target_device_type)
                        VALUES ('e2e-stand-in-fleet', 'server') RETURNING id),
                  r AS (INSERT INTO sw_releases (package_id, version)
                        SELECT id, '1.0.0' FROM p RETURNING id),
                  a AS (INSERT INTO sw_release_artifacts
                            (release_id, os, package_hash, signature, storage_path)
                        SELECT id, 'linux', 'h', 'signed', '/srv/fleet' FROM r RETURNING id)
             INSERT INTO sw_instances
                 (artifact_id, host_name, host_address, state, service_url, console_url)
             SELECT id, 'H', '10.0.0.5', 'Running', 'http://10.0.0.5:7000', 'ws://10.0.0.5:7001'
             FROM a RETURNING id",
        )
        .fetch_one(&fx.pool)
        .await
        .expect("seed an ordinary install");

        let (status, body) = send(
            &fx.app,
            "POST",
            STAND_IN_INSTALLS,
            Some(json!({ "host_name": "H", "console_url": "ws://127.0.0.1:8081/ws" })),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        let after: (Option<String>, Option<String>) =
            sqlx::query_as("SELECT service_url, console_url FROM sw_instances WHERE id = $1")
                .bind(install)
                .fetch_one(&fx.pool)
                .await
                .expect("read install");
        assert_eq!(
            after,
            (
                Some("http://10.0.0.5:7000".to_owned()),
                Some("ws://10.0.0.5:7001".to_owned())
            )
        );
    }

    /// The routes sit behind the auth gate: the feature is the barrier that
    /// matters, but an unauthenticated caller still gets nothing.
    #[tokio::test]
    async fn force_delete_still_requires_a_token() {
        let Some(fx) = fixture().await else {
            return;
        };
        let reply = request(
            &fx.app,
            "DELETE",
            &format!("/api/v1/test-support/solutions/{}", Uuid::new_v4()),
            None,
            Opts::default(),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }
}

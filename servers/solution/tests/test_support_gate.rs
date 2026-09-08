//! The `test-support` feature boundary (#113, 이월 A3).
//!
//! Two halves that never compile together. The default-feature half is the one
//! that matters for shipping: it asserts the forced-delete route is **not
//! reachable** in an ordinary build. A comment saying "test only" cannot fail;
//! this can.
//!
//! The feature-on half proves the route actually removes what the public API
//! refuses to remove — a promoted `live` solution (ADR-020/022) — because a
//! cleanup back door that quietly does nothing would put us straight back into
//! the accumulation this work exists to stop.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test test_support_gate                      # absence
//! cargo test -p probe-solution-server --test test_support_gate --features test-support
//! ```

// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call (RSK-014 (3) / TASK-140).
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

    /// A map + its immutable world pack, seeded directly (those paths belong to
    /// other suites) so a solution has something valid to reference.
    async fn seed_map_and_pack(fx: &Fixture, label: &str) -> (Uuid, String) {
        let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
            .bind(format!("test-support-{label}-{}", Uuid::new_v4().simple()))
            .fetch_one(&fx.pool)
            .await
            .expect("seed map");
        let hash = format!("test-support-{}", Uuid::new_v4().simple());
        sqlx::query(
            "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir)
             VALUES ($1, $2, '{}', '{}')",
        )
        .bind(map_id)
        .bind(&hash)
        .execute(&fx.pool)
        .await
        .expect("seed world pack");
        (map_id, hash)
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
        let (map_id, _hash) = seed_map_and_pack(&fx, "live").await;
        let name = format!("test-support-sol-{}", Uuid::new_v4().simple());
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
        let username = format!("test-support-user-{}", Uuid::new_v4().simple());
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
    /// Found by running the cleanup over the accumulated backlog (#113): the
    /// seeded `test-admin` had approved a work-instruction pack and could not be
    /// deleted at all — a dead end in a tool whose whole job is not to have one.
    #[tokio::test]
    async fn force_delete_user_detaches_authorship_stamps() {
        let Some(fx) = fixture().await else {
            return;
        };
        let username = format!("test-support-author-{}", Uuid::new_v4().simple());
        let (status, body) = send(
            &fx.app,
            "POST",
            "/api/v1/users",
            Some(json!({ "username": username, "password": "test-support-pw", "role": "Manager" })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "user create: {body}");
        let user_id = Uuid::parse_str(body["id"].as_str().expect("user id")).expect("uuid");

        // A surviving row stamped with that user (the shape the real cleanup hit).
        let map_id: Uuid =
            sqlx::query_scalar("INSERT INTO maps (name, created_by) VALUES ($1, $2) RETURNING id")
                .bind(format!("test-support-stamped-{}", Uuid::new_v4().simple()))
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
        let org_name = format!("test-support-org-{}", Uuid::new_v4().simple());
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
        .bind(format!("test-support-labelled-{}", Uuid::new_v4().simple()))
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
        let (map_id, _hash) = seed_map_and_pack(&fx, "pinned").await;
        let name = format!("test-support-pin-sol-{}", Uuid::new_v4().simple());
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

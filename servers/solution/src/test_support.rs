//! Test-only forced deletion, plus a direct World Pack producer and a stand-in
//! fleet with its installs.
//!
//! **This module is compiled only under the `test-support` cargo feature and
//! must never ship.** It removes rows the public API deliberately refuses to
//! remove, so a build that includes it has no single-live protection, no
//! deletion audit trail, and no reference guard on the paths below.
//!
//! # Why it exists
//!
//! The dev database rots because three delete rules — all correct in
//! operation — leave rows behind no matter how carefully a test cleans up:
//!
//! | Rule | Entity | Residue |
//! |------|--------|---------|
//! | logical delete (BR-SOL-05) | users | row stays as `state = 'Deleted'` |
//! | single-live protection (ADR-020) | promoted solutions | API refuses outright |
//! | `RESTRICT` label references (ADR-030) | organizations, maps | refused while referenced |
//!
//! A test cannot opt out of these through the public API, so accumulation is
//! structural rather than sloppiness. This module gives the suite a back door
//! that bypasses exactly those three rules. The one non-delete route is the
//! World Pack producer: a pack is a promotion output (ADR-067), so suites that
//! need a pack row without a promotion get it here. The stand-in fleet lets the
//! browser suite start a live solution, which needs a fleet install (ADR-082),
//! without a real fleet.
//!
//! # Blast radius
//!
//! Force-delete removes the target row plus **only what the target owns**
//! (a solution's overlays and gates, a background's versions/jobs/world packs,
//! a pack's steps, a software series' releases and files, an organization's
//! protocols). Label references to an organization are detached, not deleted.
//! It never deletes a sibling row that merely points at the target: on a shared
//! dev database that would let one spec's cleanup destroy data it did not
//! create. When something outside that ownership boundary still blocks the
//! delete, the handler answers 409 naming it, and the caller fixes its teardown
//! order instead.

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, post};
use axum::{Json, Router};
use probe_world::{WorldModel, WorldPack, WorldPackManifest};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::entities::world_packs::WorldPackRow;
use crate::error::{ApiError, ApiResult};

pub mod stand_in_fleet;

/// Tables carrying an `organization_id` label (ADR-030). Detached rather
/// than deleted: the label is not an owner, so dropping it must not take the
/// labelled data with it.
const ORGANIZATION_LABEL_TABLES: [&str; 9] = [
    "users",
    "maps",
    "robot_instances",
    "payload_instances",
    "equipments",
    "work_instruction_packs",
    "job_templates",
    "solutions",
    // Installations — the only software tier that carries an organization (ADR-046).
    "sw_instances",
];

/// Test-only routes, mounted behind the normal auth gate: forced deletion, the
/// direct World Pack producer and the stand-in fleet's installs.
///
/// Path segments mirror the public API (`/solutions`, `/work-instructions`, …)
/// so callers do not have to learn a second vocabulary for the same entities.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/test-support/{entity}/{id}", delete(force_delete))
        .route(
            "/test-support/stand-in-fleet-installs",
            post(stand_in_fleet_install),
        )
        // A pack is a promotion output (ADR-067), so the direct producer is
        // test-only — for suites that need a pack row without a promotion.
        .route("/maps/{map_id}/world-packs", post(generate_world_pack))
}

/// Request body of the stand-in fleet install producer.
#[derive(Debug, Deserialize, ToSchema)]
pub struct StandInFleetInstall {
    /// The install's host name; the same name gets the same install back.
    pub host_name: String,
    /// Where the console reaches this fleet, so the browser suite's socket stub
    /// answers for it.
    #[serde(default)]
    pub console_url: Option<String>,
}

/// Package the stand-in fleet's installs are recorded under.
const STAND_IN_PACKAGE: &str = "e2e-stand-in-fleet";

/// Signature the stand-in's artifact carries, which marks it as this route's own.
const STAND_IN_SIGNATURE: &str = "stand-in";

/// Each host name's stand-in fleet address, each started by the first call that
/// names that host. One install is one fleet process, so two host names get two
/// fleets: the server counts installs at one address as one fleet, and would
/// refuse a second live solution on it.
static STAND_INS: std::sync::LazyLock<tokio::sync::Mutex<HashMap<String, String>>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(HashMap::new()));

/// Ports the stand-in fleets listen on, below those Windows and Linux hand out by
/// themselves (from 49152 and from 32768).
const STAND_IN_PORTS: std::ops::Range<u16> = 28_000..32_000;

/// A listener for `host_name`'s stand-in fleet, on the same port in every run unless another
/// program has it. Solutions an earlier run left running name the port that run had: on one
/// the system hands out, a program that takes the connection and never answers holds every
/// master-data save until the call to the fleet is given up on.
async fn stand_in_listener(host_name: &str) -> tokio::net::TcpListener {
    let digest = Sha256::digest(host_name.as_bytes());
    let count = STAND_IN_PORTS.end - STAND_IN_PORTS.start;
    let first = u16::from_be_bytes([digest[0], digest[1]]) % count;
    for step in 0..count {
        let port = STAND_IN_PORTS.start + (first + step) % count;
        if let Ok(listener) = tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            return listener;
        }
    }
    panic!("no port in {STAND_IN_PORTS:?} is free for a stand-in fleet");
}

/// The address of `host_name`'s stand-in fleet, started if it is not yet.
async fn stand_in_address(host_name: &str) -> String {
    let mut fleets = STAND_INS.lock().await;
    if let Some(url) = fleets.get(host_name) {
        return url.clone();
    }
    let url = stand_in_fleet::serve_fleet(stand_in_listener(host_name).await).1;
    fleets.insert(host_name.to_owned(), url.clone());
    url
}

/// A fleet install reached at a [`stand_in_fleet`] of its own, which answers
/// every call a solution makes. A live solution needs a main install (ADR-082),
/// and the browser suite runs without a real fleet: its live solutions name one
/// of these. The same host name gets the same install and fleet, so a suite that
/// runs again does not pile up rows. An ordinary artifact already on the
/// stand-in's package, release and OS is refused (409) rather than having its
/// installs redirected.
async fn stand_in_fleet_install(
    State(state): State<AppState>,
    Json(body): Json<StandInFleetInstall>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    if body.host_name.trim().is_empty() {
        return Err(ApiError::Validation("host_name is required".to_owned()));
    }
    let url = stand_in_address(body.host_name.trim()).await;
    let mut tx = state.pool.begin().await?;
    let package: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server')
         ON CONFLICT (name) DO UPDATE SET name = EXCLUDED.name
         RETURNING id",
    )
    .bind(STAND_IN_PACKAGE)
    .fetch_one(&mut *tx)
    .await?;
    let release: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.0.0')
         ON CONFLICT (package_id, version) DO UPDATE SET version = EXCLUDED.version
         RETURNING id",
    )
    .bind(package)
    .fetch_one(&mut *tx)
    .await?;
    // Only an artifact this route made is reused: its installs are the stand-in's,
    // so their addresses may follow a restarted stand-in. An ordinary artifact
    // under the same package, release and OS keeps its installs' addresses.
    let artifact: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, $3, '/dev/null')
         ON CONFLICT (release_id, os) DO UPDATE SET os = EXCLUDED.os
         WHERE sw_release_artifacts.signature = EXCLUDED.signature
         RETURNING id",
    )
    .bind(release)
    .bind(STAND_IN_PACKAGE)
    .bind(STAND_IN_SIGNATURE)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(artifact) = artifact else {
        return Err(ApiError::Conflict(format!(
            "an artifact not made for the stand-in fleet already uses package \
             {STAND_IN_PACKAGE} 1.0.0 on linux"
        )));
    };
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, state, service_url, console_url)
         VALUES ($1, $2, '127.0.0.1', 'Running', $3, $4)
         ON CONFLICT (host_name, artifact_id) DO UPDATE SET
            service_url = EXCLUDED.service_url, console_url = EXCLUDED.console_url
         RETURNING id",
    )
    .bind(artifact)
    .bind(body.host_name.trim())
    .bind(&url)
    .bind(&body.console_url)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": id, "service_url": url })),
    ))
}

/// Request body of the test-only pack producer. The public API has no direct
/// producer: a pack is a promotion output (ADR-067).
#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateWorldPack {
    /// The world IR (a `probe_world::WorldModel` shape).
    pub world_ir: Value,
    /// Optional `meta_mapping.json` content.
    #[serde(default)]
    pub meta_mapping: Option<Value>,
    /// Pack format version recorded in the manifest (defaults to `1.0`).
    pub version: Option<String>,
    pub description: Option<String>,
}

/// Generate a World Pack from a hand-written world IR. Validates the IR,
/// computes the reproducible content hash, and stores the immutable pack —
/// identical content conflicts (409, BR-SOL-07) so a suite can prove the hash
/// is content-keyed.
async fn generate_world_pack(
    State(state): State<AppState>,
    Path(map_id): Path<Uuid>,
    Json(body): Json<GenerateWorldPack>,
) -> ApiResult<(StatusCode, Json<WorldPackRow>)> {
    let map_exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM maps WHERE id = $1)")
        .bind(map_id)
        .fetch_one(&state.pool)
        .await?;
    if !map_exists {
        return Err(ApiError::NotFound);
    }
    // `serde_json::Value` objects are sorted-key maps: `to_string` is the
    // canonical form (same rule as `world_ir::assemble`).
    let world_ir_json = body.world_ir.to_string();
    WorldModel::from_json(&world_ir_json)
        .map_err(|e| ApiError::Validation(format!("invalid world IR: {e}")))?;
    let meta_mapping_json = body.meta_mapping.as_ref().map(Value::to_string);
    let manifest = WorldPackManifest {
        version: body.version.clone().unwrap_or_else(|| "1.0".to_owned()),
        layout_id: map_id.to_string(),
        created_at: String::new(),
        description: body.description.clone(),
    };
    let manifest_value = serde_json::to_value(&manifest)
        .map_err(|e| ApiError::Internal(format!("manifest serialization: {e}")))?;
    let pack = WorldPack {
        manifest,
        world_ir_json,
        meta_mapping_json,
    };
    let hash = pack.compute_hash().0;
    let row = sqlx::query_as::<_, WorldPackRow>(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir, meta_mapping)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING *",
    )
    .bind(map_id)
    .bind(&hash)
    .bind(&manifest_value)
    .bind(&body.world_ir)
    .bind(&body.meta_mapping)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn force_delete(
    State(state): State<AppState>,
    Path((entity, id)): Path<(String, Uuid)>,
) -> ApiResult<StatusCode> {
    let removed = match entity.as_str() {
        "organizations" => force_delete_organization(&state, id).await?,
        "users" => force_delete_user(&state, id).await?,
        "solutions" => force_delete_solution(&state, id).await?,
        "maps" => force_delete_map(&state, id).await?,
        "work-instructions" => force_delete_wi_pack(&state, id).await?,
        "robot-models" => force_delete_plain(&state, "robot_models", id).await?,
        "robot-instances" => force_delete_plain(&state, "robot_instances", id).await?,
        // An install points at a build and (optionally) a robot — the sibling that
        // blocks both `sw-packages` and `robot-instances` until it goes first.
        "sw-instances" => force_delete_plain(&state, "sw_instances", id).await?,
        "payloads" => force_delete_plain(&state, "payloads", id).await?,
        // A tag a payload still carries is refused; the payloads go first.
        "payload-tags" => force_delete_plain(&state, "payload_tags", id).await?,
        "payload-instances" => force_delete_plain(&state, "payload_instances", id).await?,
        "equipments" => force_delete_plain(&state, "equipments", id).await?,
        "protocols" => force_delete_plain(&state, "protocols", id).await?,
        "equipment-types" => force_delete_plain(&state, "equipment_types", id).await?,
        "job-templates" => force_delete_plain(&state, "job_templates", id).await?,
        "sw-packages" => force_delete_sw_package(&state, id).await?,
        other => {
            return Err(ApiError::BadRequest(format!(
                "unknown test-support entity `{other}`"
            )));
        }
    };
    // A cleanup helper runs against rows it may have already removed, so a
    // missing row is success, not 404 — otherwise every re-run of a teardown
    // fails on its own previous success.
    let _ = removed;
    Ok(StatusCode::NO_CONTENT)
}

/// Detach the label from every table in [`ORGANIZATION_LABEL_TABLES`], delete
/// the organization's own protocols, then drop the organization.
///
/// The `RESTRICT` FKs exist so an operator cannot silently orphan labels
/// (ADR-030); here the caller *is* the operator and has already decided.
async fn force_delete_organization(state: &AppState, id: Uuid) -> ApiResult<bool> {
    let mut tx = state.pool.begin().await?;
    for table in ORGANIZATION_LABEL_TABLES {
        // Table names come from the const array above, never from the request.
        let sql = format!("UPDATE {table} SET organization_id = NULL WHERE organization_id = $1");
        sqlx::query(&sql).bind(id).execute(&mut *tx).await?;
    }
    // Protocols are **owned**, not labelled (ADR-063 — no ownerless user
    // protocol exists, the CHECK forbids it), so they go with the organization.
    sqlx::query("DELETE FROM protocols WHERE organization_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query("DELETE FROM organizations WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(result.rows_affected() > 0)
}

/// Rows stamped with *who did this* — all nullable, all on rows that outlive the
/// actor. Detached rather than deleted, for the same reason organization labels
/// are: an authorship stamp is not ownership, so dropping the user must not take
/// the background or the approved pack with it.
const USER_AUTHORSHIP_STAMPS: [(&str, &str); 7] = [
    ("maps", "created_by"),
    ("map_versions", "created_by"),
    ("map_version_jobs", "created_by"),
    // Who saved each version of the three head + snapshot domains (protocols,
    // work instructions, job templates).
    ("protocol_versions", "created_by"),
    ("work_instruction_versions", "created_by"),
    ("job_template_versions", "created_by"),
    ("promotion_gates", "approved_by"),
];

/// Hard-delete a user, bypassing the logical delete (BR-SOL-05).
///
/// Two different treatments, and the difference matters:
/// - **Audit rows are about the user**, so they go with them — the account never
///   existed outside a test run and its trail is noise.
/// - **Authorship stamps are about other rows** ([`USER_AUTHORSHIP_STAMPS`]) and
///   those rows survive, so the stamp is nulled. Without this a user who once
///   approved a pack could not be removed at all, which is exactly the kind of
///   quiet dead end this module exists to remove.
async fn force_delete_user(state: &AppState, id: Uuid) -> ApiResult<bool> {
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM audit_log WHERE user_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for (table, column) in USER_AUTHORSHIP_STAMPS {
        // Table/column names come from the const array above, never the request.
        let sql = format!("UPDATE {table} SET {column} = NULL WHERE {column} = $1");
        sqlx::query(&sql).bind(id).execute(&mut *tx).await?;
    }
    let result = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(result.rows_affected() > 0)
}

/// Drop a solution regardless of promotion state, with the rows it owns.
///
/// This is the single-live protection bypass (ADR-020): a promoted `Live`
/// bundle is frozen and the public API has no path that removes it.
async fn force_delete_solution(state: &AppState, id: Uuid) -> ApiResult<bool> {
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM overlays WHERE solution_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM promotion_gates WHERE solution_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    // A pair made from fleet installs lives as long as a solution names it; left
    // behind, it would hold those installs against their own forced deletion.
    crate::solution_fleets::prune(&mut tx).await?;
    tx.commit().await?;
    Ok(result.rows_affected() > 0)
}

/// Drop a background with its versions, render jobs and world packs, and
/// reclaim the on-disk assets.
///
/// Solutions pinning the map are **not** removed — they are outside the map's
/// ownership boundary, and on a shared dev database they may not be ours. The
/// caller tears down its solutions first.
async fn force_delete_map(state: &AppState, id: Uuid) -> ApiResult<bool> {
    let pinned: Vec<String> =
        sqlx::query_scalar("SELECT name FROM solutions WHERE map_id = $1 ORDER BY name")
            .bind(id)
            .fetch_all(&state.pool)
            .await?;
    if !pinned.is_empty() {
        return Err(ApiError::Conflict(format!(
            "background is still pinned by {} solution(s): {} — force-delete those first",
            pinned.len(),
            pinned.join(", ")
        )));
    }

    // Collect asset paths before the rows go: once deleted there is nothing
    // left pointing at the directories.
    let storage_paths: Vec<String> =
        sqlx::query_scalar("SELECT storage_path FROM map_versions WHERE map_id = $1")
            .bind(id)
            .fetch_all(&state.pool)
            .await?;

    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM map_version_jobs WHERE map_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM map_versions WHERE map_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM world_packs WHERE map_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    // Assets go after the rows, same ordering rationale as the published
    // version delete (`map_versions::delete_version`): a leftover directory is
    // reclaimable, a row pointing at deleted tiles renders blank.
    for path in storage_paths {
        if let Err(err) = tokio::fs::remove_dir_all(&path).await
            && err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%path, %err, "could not reclaim version assets");
        }
    }
    Ok(result.rows_affected() > 0)
}

/// Drop a work-instruction pack with its steps.
async fn force_delete_wi_pack(state: &AppState, id: Uuid) -> ApiResult<bool> {
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM instruction_steps WHERE pack_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query("DELETE FROM work_instruction_packs WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(result.rows_affected() > 0)
}

/// Drop a **series** and everything under it, reclaiming the uploaded files.
///
/// Software has three tiers, so the ownership boundary has three levels:
/// series → release → OS build. Artifacts follow their release by `CASCADE`,
/// but **the files do not**, so their paths are collected first. An
/// installation still holding a build is rightly blocked by its FK; the caller
/// deletes the installation first.
async fn force_delete_sw_package(state: &AppState, id: Uuid) -> ApiResult<bool> {
    let storage_paths: Vec<String> = sqlx::query_scalar(
        "SELECT a.storage_path
           FROM sw_release_artifacts a
           JOIN sw_releases r ON r.id = a.release_id
          WHERE r.package_id = $1",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;

    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM sw_releases WHERE package_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query("DELETE FROM sw_packages WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    for path in storage_paths {
        let _ = tokio::fs::remove_file(&path).await;
    }
    Ok(result.rows_affected() > 0)
}

/// Single-table delete for entities nothing else owns.
///
/// `table` is always a literal from the dispatch above, never request input.
async fn force_delete_plain(state: &AppState, table: &str, id: Uuid) -> ApiResult<bool> {
    let sql = format!("DELETE FROM {table} WHERE id = $1");
    let result = sqlx::query(&sql)
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(|err| match &err {
            sqlx::Error::Database(db) if db.code().as_deref() == Some("23503") => {
                ApiError::Conflict(format!(
                    "{table} row is still referenced by data outside its ownership boundary — \
                     force-delete the referencing rows first"
                ))
            }
            _ => ApiError::from(err),
        })?;
    Ok(result.rows_affected() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The address a stand-in had is its own again in the next run, and another stand-in's
    /// or another program's is not taken from it.
    #[tokio::test]
    async fn a_stand_in_fleet_listens_where_it_did() {
        let port = |l: &tokio::net::TcpListener| l.local_addr().expect("addr").port();
        let first = stand_in_listener("stand-in-port-test").await;
        let had = port(&first);
        assert!(STAND_IN_PORTS.contains(&had));
        let beside = stand_in_listener("stand-in-port-test").await;
        assert_ne!(port(&beside), had);
        drop((first, beside));
        assert_eq!(port(&stand_in_listener("stand-in-port-test").await), had);
    }
}

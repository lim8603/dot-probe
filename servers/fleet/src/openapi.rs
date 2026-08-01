//! `OpenAPI` component-schema export for the realtime channel (ADR-025,
//! TASK-153).
//!
//! Schemas-only, like the Solution server's `openapi` module: the WebSocket
//! channel has no REST paths to annotate, but its payload shapes belong in a
//! contract the client codegen consumes (`servers/fleet/openapi.json` →
//! `npm run gen:api:fleet` → `client/src/api/generatedFleet.ts`). The drift
//! guard below makes a payload change that skipped regeneration fail CI —
//! the hand-maintained `fleetTypes.ts` mirror this replaces cannot recur.

use utoipa::OpenApi;

use crate::wire;

/// `GET /rewind` — the Live-Rewind window read (ADR-003 layer 2).
///
/// A documentation stub: the real handler lives behind the `serve` feature
/// (`crate::serve`), while the contract must export from the default build.
/// Takes the same access token as `/ws`, as a plain `Authorization: Bearer`
/// header (REST can set one; the subprotocol detour is WebSocket-only).
#[utoipa::path(
    get,
    path = "/rewind",
    params(
        ("from_ms" = u64, Query, description = "Window start (sim ms, inclusive)"),
        ("to_ms" = u64, Query, description = "Window end (sim ms, inclusive)"),
        (
            "limit" = Option<u64>,
            Query,
            description = "Entry cap; clamped server-side, `0`/absent = server default"
        )
    ),
    responses(
        (
            status = 200,
            description = "Entries whose sim time falls in the window, oldest first. \
                           `kind` `Frame` carries a `FleetUpdate` JSON in `payload`; \
                           other kinds are domain-event discriminants.",
            body = wire::RewindResponse
        ),
        (status = 401, description = "Missing, invalid, or non-access bearer token"),
        (status = 503, description = "No event stream configured (`REDIS_URL` unset)")
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn rewind_doc() {}

/// Aggregated contract for the realtime channel: the WebSocket fanout payloads
/// plus the Live-Rewind REST read.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Probe Fleet Server Realtime API",
        description = "WebSocket fanout payloads (`/ws`): the server broadcasts one `FleetUpdate` JSON text frame per tick. Transport stays WS JSON (ADR-025); this document pins the payload contract. `GET /rewind` reads the recent Live-Rewind window back out of the bounded event stream (ADR-003).",
        version = "0.1.0"
    ),
    paths(rewind_doc),
    components(schemas(
        wire::FleetUpdate,
        wire::RobotLive,
        wire::RobotStatus,
        wire::FleetEvent,
        wire::EventCategory,
        wire::MissionLive,
        wire::OrderLive,
        wire::ZoneLive,
        wire::ChargerLive,
        wire::RewindEntry,
        wire::RewindResponse
    ))
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every wire schema must be present in the exported document.
    #[test]
    fn all_wire_schemas_are_registered() {
        let doc = ApiDoc::openapi();
        let schemas = doc.components.expect("components").schemas;
        for name in [
            "FleetUpdate",
            "RobotLive",
            "RobotStatus",
            "FleetEvent",
            "EventCategory",
            "MissionLive",
            "OrderLive",
            "ZoneLive",
            "ChargerLive",
            "RewindEntry",
            "RewindResponse",
        ] {
            assert!(schemas.contains_key(name), "schema {name} missing");
        }
    }

    /// The rewind read is part of the exported contract.
    #[test]
    fn the_rewind_path_is_documented() {
        let doc = ApiDoc::openapi();
        assert!(doc.paths.paths.contains_key("/rewind"), "/rewind missing");
    }

    /// The committed `openapi.json` must match the live `ApiDoc` — otherwise a
    /// payload change that skipped regeneration silently reintroduces the
    /// hand-sync drift ADR-025 closed.
    #[test]
    fn committed_openapi_json_is_current() {
        let committed: serde_json::Value = serde_json::from_str(include_str!("../openapi.json"))
            .expect("parse committed openapi.json");
        let current =
            serde_json::to_value(ApiDoc::openapi()).expect("serialize live OpenAPI document");
        assert_eq!(
            committed, current,
            "openapi.json is stale — regenerate: cargo run -p probe-fleet-server --bin fleet-openapi > servers/fleet/openapi.json && cd client && npm run gen:api:fleet"
        );
    }
}

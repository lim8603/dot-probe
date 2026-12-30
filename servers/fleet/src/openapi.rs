//! `OpenAPI` export for the realtime channel and the Fleet REST reads (ADR-025).
//!
//! The WebSocket channel has no REST paths to annotate, but its payload shapes
//! belong in a contract the client codegen consumes (`servers/fleet/openapi.json`
//! → `npm run gen:api:fleet` → `client/src/api/generatedFleet.ts`). The drift
//! guard below makes a payload change that skipped regeneration fail CI.
//!
//! The paths are documentation stubs: the real handlers live behind the `serve`
//! feature (`crate::serve`), while the contract must export from the default
//! build. Their doc comments become the operation descriptions.

use probe_rest::ErrorBody;
use utoipa::OpenApi;

use crate::message_codes::MessageCode;
use crate::wire;

/// `GET /rewind/manifest` — the recording's shape (ADR-042).
///
/// Takes the same access token as `/ws`, as a plain `Authorization: Bearer`
/// header (REST can set one; the subprotocol detour is WebSocket-only).
/// The timeline bar's material: closed-segment ranges and counts, no frames.
#[utoipa::path(
    get,
    path = "/rewind/manifest",
    responses(
        (
            status = 200,
            description = "Closed segments (wall order) plus whether a live \
                           tail exists past the last one.",
            body = wire::RewindManifest
        ),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 500, description = "The recording could not be read", body = ErrorBody),
        (status = 503, description = "Rewind recording not configured", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn rewind_manifest_doc() {}

/// `GET /rewind/window` — the frames covering one playback head (ADR-042).
///
/// The server seeks: the segment's summary chunk index picks the chunks that
/// cover `at_ms`, only those are decompressed, and the transfer scales with
/// the span watched — never with recording length. Same bearer credential as
/// the manifest.
#[utoipa::path(
    get,
    path = "/rewind/window",
    params(
        (
            "at_ms" = Option<u64>,
            Query,
            description = "Playback head as sim ms (inclusive window start); one of this and `at_wall_ms`"
        ),
        (
            "at_wall_ms" = Option<u64>,
            Query,
            description = "Playback head as frame wall-clock ms: names the run recording then; one of this and `at_ms`"
        ),
        (
            "span_secs" = Option<u32>,
            Query,
            description = "Window length in seconds; absent = the manifest's `default_span_secs`, clamped to 1..=`max_span_secs`"
        )
    ),
    responses(
        (
            status = 200,
            description = "Entries in `[at_ms, at_ms + span]`, oldest first. \
                           `truncated` = the byte budget cut the window short. \
                           A wall-clock request no run was recording at is empty.",
            body = wire::RewindWindow
        ),
        (status = 400, description = "Neither or both of `at_ms` and `at_wall_ms`", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 500, description = "The recording could not be read", body = ErrorBody),
        (status = 503, description = "Rewind recording not configured", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn rewind_window_doc() {}

/// `GET /rewind/marks` — the events along a wall-clock track, in buckets
/// (ADR-042).
///
/// Read from the ops-history index, so it spans every run on the track and
/// stays the same size however long the track. Same bearer credential as the
/// manifest.
#[utoipa::path(
    get,
    path = "/rewind/marks",
    params(
        ("from_wall_ms" = u64, Query, description = "Track start (frame wall-clock ms, inclusive)"),
        ("to_wall_ms" = u64, Query, description = "Track end (frame wall-clock ms, exclusive)"),
        (
            "buckets" = Option<u32>,
            Query,
            description = "Buckets across the track; absent = 500, clamped to 1..=2000"
        )
    ),
    responses(
        (
            status = 200,
            description = "Buckets holding events, oldest first: count, highest alarm grade, \
                           and the event that stands for each.",
            body = wire::RewindMarks
        ),
        (status = 400, description = "`to_wall_ms` is not after `from_wall_ms`", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 500, description = "The index could not be read", body = ErrorBody),
        (status = 503, description = "Ops-history indexing not configured", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn rewind_marks_doc() {}

/// `GET /timeline/summary` — the day's counts by category/grade (ADR-056).
///
/// The window is a **server-local calendar day** (`day=YYYY-MM-DD`; absent or
/// malformed = today). Counts and the list read one index, so a chip's number
/// matches the list it opens. Same bearer credential as the rewind reads.
#[utoipa::path(
    get,
    path = "/timeline/summary",
    params(
        ("day" = Option<String>, Query, description = "Calendar day `YYYY-MM-DD` (server local TZ); absent or malformed = today")
    ),
    responses(
        (status = 200, description = "Per-(category, grade) counts within the day window.", body = wire::TimelineSummary),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 500, description = "The ops-history query failed", body = ErrorBody),
        (status = 503, description = "Ops-history indexing not configured", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn timeline_summary_doc() {}

/// `GET /timeline/list` — a page of the day's events, newest first (ADR-056).
///
/// Pages the same index the summary counts. `cursor` (a prior response's
/// `next_cursor`) reads older; `limit` caps the page (default 100, clamped to
/// 1..=500).
#[utoipa::path(
    get,
    path = "/timeline/list",
    params(
        ("day" = Option<String>, Query, description = "Calendar day `YYYY-MM-DD` (server local TZ); absent or malformed = today"),
        ("cursor" = Option<i64>, Query, description = "Page cursor from a prior response's `next_cursor`"),
        ("limit" = Option<u32>, Query, description = "Max rows (default 100, clamped to 1..=500)")
    ),
    responses(
        (status = 200, description = "A page of events newest-first plus `next_cursor` (null on the last page).", body = wire::TimelineList),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 500, description = "The ops-history query failed", body = ErrorBody),
        (status = 503, description = "Ops-history indexing not configured", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn timeline_list_doc() {}

/// `GET /timeline/throughput` — the day's completion counts.
///
/// A time-axis KPI: how many orders/missions/tasks finished in the server-local
/// calendar day. Live-only — it does not follow a rewind scrub.
#[utoipa::path(
    get,
    path = "/timeline/throughput",
    params(
        ("day" = Option<String>, Query, description = "Calendar day `YYYY-MM-DD` (server local TZ); absent or malformed = today"),
        ("window_minutes" = Option<u32>, Query, description = "Count the last this many minutes up to now instead of the day; clamped to 10 - 1440")
    ),
    responses(
        (status = 200, description = "The window's received orders and completed order/mission/task counts plus the window.", body = wire::TimelineThroughput),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 500, description = "The ops-history query failed", body = ErrorBody),
        (status = 503, description = "Ops-history indexing not configured", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn timeline_throughput_doc() {}

/// `GET /config/retention` — the two retention windows, the order retention with
/// its range, and the fixed boundary
/// (ADR-056). Any access token reads; the settings page renders it read-only
/// below Administrator.
#[utoipa::path(
    get,
    path = "/config/retention",
    responses(
        (status = 200, description = "The two retention axes, the order retention and its range, and the read-only calendar-day boundary.", body = wire::RetentionSettings),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 503, description = "No retention is configured", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_retention_get_doc() {}

/// `PUT /config/retention` — set both windows (ADR-056) and the order retention.
/// Administrator and above only; the windows apply to the running prune threads
/// at once and persist for the next restart, and the order retention applies
/// once saved.
#[utoipa::path(
    put,
    path = "/config/retention",
    request_body = wire::RetentionUpdate,
    responses(
        (status = 200, description = "Updated settings (same shape as the GET).", body = wire::RetentionSettings),
        (status = 400, description = "A window below 1 of its unit, an order retention outside its range, or a malformed body", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Authenticated but below Administrator", body = ErrorBody),
        (status = 500, description = "Applied for this run but could not be persisted", body = ErrorBody),
        (status = 503, description = "No retention is configured, or an order retention is given and the fleet database, which keeps it, is not reached; nothing applied", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_retention_put_doc() {}

/// `GET /config/comms` — how long a robot may stay silent before it reads as
/// offline or its alarm turns Danger, the restart claim window, the new-place
/// wait and what is noted of a robot's wireless link, with the accepted ranges.
/// Any access token reads.
#[utoipa::path(
    get,
    path = "/config/comms",
    responses(
        (status = 200, description = "The comms settings and their ranges.", body = wire::CommsSettings),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_comms_get_doc() {}

/// `GET /config/sw-update` — how long a robot held for a software update may
/// wait for an outcome before the fleet raises an alarm, with the accepted
/// range. Any access token reads.
#[utoipa::path(
    get,
    path = "/config/sw-update",
    responses(
        (status = 200, description = "The software-update time limit and its range, in minutes.", body = wire::SwUpdateSettings),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_sw_update_get_doc() {}

/// `GET /policy/applied` — the site's policy as the fleet acts on it now (every
/// key filled in, the defaults before any hand-over), the solution that brought
/// it and when, the keys it left unread, what a graceful stop does with
/// unstarted work, and the deployment's route-cost values. Any access token
/// reads.
#[utoipa::path(
    get,
    path = "/policy/applied",
    responses(
        (status = 200, description = "The policy applied now and where it came from.", body = wire::AppliedPolicyBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn policy_applied_doc() {}

/// `PUT /config/sw-update` — set the software-update time limit. Administrator
/// and above only; saved to the fleet database first, then applied on the next
/// tick.
#[utoipa::path(
    put,
    path = "/config/sw-update",
    request_body = wire::SwUpdateSettingsUpdate,
    responses(
        (status = 200, description = "Updated settings (same shape as the GET).", body = wire::SwUpdateSettings),
        (status = 400, description = "A value outside the range, or a malformed body", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Authenticated but below Administrator", body = ErrorBody),
        (status = 500, description = "Not saved; nothing changed", body = ErrorBody),
        (status = 503, description = "The fleet database is configured but not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_sw_update_put_doc() {}

/// `GET /config/drive-stall` — how long a robot holding a move may make no
/// progress before the fleet raises an alarm, with the accepted range. Any
/// access token reads.
#[utoipa::path(
    get,
    path = "/config/drive-stall",
    responses(
        (status = 200, description = "The drive-stall limits and their ranges, in seconds.", body = wire::DriveStallSettings),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_drive_stall_get_doc() {}

/// `PUT /config/drive-stall` — set the drive-stall limit. Administrator and
/// above only; saved to the fleet database first, then applied on the next
/// tick.
#[utoipa::path(
    put,
    path = "/config/drive-stall",
    request_body = wire::DriveStallSettingsUpdate,
    responses(
        (status = 200, description = "Updated settings (same shape as the GET).", body = wire::DriveStallSettings),
        (status = 400, description = "A value outside the range, or a malformed body", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Authenticated but below Administrator", body = ErrorBody),
        (status = 500, description = "Not saved; nothing changed", body = ErrorBody),
        (status = 503, description = "The fleet database is configured but not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_drive_stall_put_doc() {}

/// `GET /config/clock-tolerance` — how far a robot's clock may stand from the
/// fleet's before it is reported and before it is given no new work, with the
/// accepted range. Any access token reads.
#[utoipa::path(
    get,
    path = "/config/clock-tolerance",
    responses(
        (status = 200, description = "The clock thresholds and their range.", body = wire::ClockToleranceSettings),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_clock_tolerance_get_doc() {}

/// `PUT /config/clock-tolerance` — set the robot clock thresholds. Administrator
/// and above only; saved to the fleet database first, then applied on the next
/// tick.
#[utoipa::path(
    put,
    path = "/config/clock-tolerance",
    request_body = wire::ClockToleranceSettingsUpdate,
    responses(
        (status = 200, description = "Updated settings (same shape as the GET).", body = wire::ClockToleranceSettings),
        (status = 400, description = "A threshold outside the range, the warning one past the error one, or a malformed body", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Authenticated but below Administrator", body = ErrorBody),
        (status = 500, description = "Not saved; nothing changed", body = ErrorBody),
        (status = 503, description = "The fleet database is configured but not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_clock_tolerance_put_doc() {}

/// `GET /config/layout-rollout` — how the robots fetch a reserved world's
/// layout: how many at once, and how long the swap waits for them, with the
/// accepted ranges. Any access token reads.
#[utoipa::path(
    get,
    path = "/config/layout-rollout",
    responses(
        (status = 200, description = "The layout rollout and its ranges.", body = wire::LayoutRolloutSettings),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_layout_rollout_get_doc() {}

/// `PUT /config/layout-rollout` — set how the robots fetch a reserved layout.
/// Administrator and above only; saved to the fleet database first, then
/// applied on the next tick.
#[utoipa::path(
    put,
    path = "/config/layout-rollout",
    request_body = wire::LayoutRolloutSettingsUpdate,
    responses(
        (status = 200, description = "Updated settings (same shape as the GET).", body = wire::LayoutRolloutSettings),
        (status = 400, description = "A value outside its range, or a malformed body", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Authenticated but below Administrator", body = ErrorBody),
        (status = 500, description = "Not saved; nothing changed", body = ErrorBody),
        (status = 503, description = "The fleet database is configured but not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_layout_rollout_put_doc() {}

/// `PUT /config/comms` — set the offline threshold, the danger threshold, the
/// restart claim window, the new-place wait and what is noted of a robot's
/// wireless link. Administrator and above only; saved to the fleet database
/// first, then applied on the next poll.
#[utoipa::path(
    put,
    path = "/config/comms",
    request_body = wire::CommsUpdate,
    responses(
        (status = 200, description = "Updated settings (same shape as the GET).", body = wire::CommsSettings),
        (status = 400, description = "A value outside the range, or a malformed body", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Authenticated but below Administrator", body = ErrorBody),
        (status = 500, description = "Not saved; nothing changed", body = ErrorBody),
        (status = 503, description = "The fleet database is configured but not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_comms_put_doc() {}

/// `GET /config/intake` — how many live orders the fleet holds before it refuses
/// new ones, with the accepted range. Any access token reads.
#[utoipa::path(
    get,
    path = "/config/intake",
    responses(
        (status = 200, description = "The live-order guard and its range.", body = wire::IntakeSettings),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_intake_get_doc() {}

/// `PUT /config/intake` — set the live-order guard, or `null` to have it follow
/// the robots. Administrator and above only; saved to the fleet database first,
/// then applied on the next tick. Orders the fleet holds are never let go for it.
#[utoipa::path(
    put,
    path = "/config/intake",
    request_body = wire::IntakeSettingsUpdate,
    responses(
        (status = 200, description = "Updated settings (same shape as the GET).", body = wire::IntakeSettings),
        (status = 400, description = "A number outside the range, or a malformed body", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Authenticated but below Administrator", body = ErrorBody),
        (status = 500, description = "Not saved; nothing changed", body = ErrorBody),
        (status = 503, description = "The fleet database is configured but not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_intake_put_doc() {}

/// `GET /config/network` — how far a robot may stand from the route network, and
/// how far an idle one may be moved before a world swap, with the accepted
/// ranges. Any access token reads.
#[utoipa::path(
    get,
    path = "/config/network",
    responses(
        (status = 200, description = "The network limits and their ranges.", body = wire::NetworkSettings),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_network_get_doc() {}

/// `PUT /config/network` — set any of the network limits. Administrator and above
/// only; saved to the fleet database first, then applied on the next tick.
#[utoipa::path(
    put,
    path = "/config/network",
    request_body = wire::NetworkSettingsUpdate,
    responses(
        (status = 200, description = "Updated settings (same shape as the GET).", body = wire::NetworkSettings),
        (status = 400, description = "A value outside its range, or a malformed body", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Authenticated but below Administrator", body = ErrorBody),
        (status = 500, description = "Not saved; nothing changed", body = ErrorBody),
        (status = 503, description = "The fleet database is configured but not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn config_network_put_doc() {}

/// `GET /world` — the world the fleet runs on, the one reserved to replace it,
/// and what the swap waits for (ADR-039 Amendment 4). Any access token reads.
#[utoipa::path(
    get,
    path = "/world",
    responses(
        (status = 200, description = "Current and reserved world, and the missions and charge cycles the swap waits for.", body = wire::WorldSwapStatus),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn world_get_doc() {}

/// `POST /world/withdraw` — call a reserved world swap off and keep the current
/// world (ADR-039 Amendment 4). Administrator and above.
#[utoipa::path(
    post,
    path = "/world/withdraw",
    responses(
        (status = 200, description = "Withdrawn; the status after (same shape as the GET).", body = wire::WorldSwapStatus),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Authenticated but below Administrator", body = ErrorBody),
        (status = 409, description = "No world swap is reserved", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn world_withdraw_doc() {}

/// `GET /missions/held` — the orders held because their robot may carry the
/// payload (TASK-169). Any access token reads.
#[utoipa::path(
    get,
    path = "/missions/held",
    responses(
        (status = 200, description = "Every held mission.", body = Vec<wire::HeldMission>),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn held_missions_doc() {}

/// `POST /missions/{id}/hold` — a person has work held whose payload is, or may be, aboard a
/// robot that is not at it, or is not heard. It does not go on by itself then: it is resumed,
/// sent elsewhere or settled. Where a robot not heard meanwhile comes back with the drop done,
/// the order ends all the same as failed (`held_by_person`), its payload at the destination.
/// Any access token.
#[utoipa::path(
    post,
    path = "/missions/{id}/hold",
    params(("id" = String, Path, description = "Mission id")),
    responses(
        (status = 200, description = "Held.", body = wire::MissionPutOnHold),
        (status = 202, description = "Carried out, but the ledger has not recorded it yet; the record follows once it does"),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "No unfinished mission of an order has that id", body = ErrorBody),
        (status = 409, description = "Held already, being cancelled, with no payload aboard a robot (the order is withdrawn instead), or its robot is heard and at the work", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn hold_mission_doc() {}

/// `POST /missions/{id}/resume` — the payload is still aboard: the same robot
/// carries on and its circuit breaker is cleared (TASK-169). Any access token.
#[utoipa::path(
    post,
    path = "/missions/{id}/resume",
    request_body = Option<wire::ResumeHeldMission>,
    params(("id" = String, Path, description = "Held mission id")),
    responses(
        (status = 200, description = "Resumed.", body = wire::HeldMissionResumed),
        (status = 202, description = "Carried out, but the ledger has not recorded it yet; the record follows once it does"),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "The mission is not held", body = ErrorBody),
        (status = 400, description = "Not a place a payload can be found at", body = ErrorBody),
        (status = 409, description = "Withdrawn or overdue, with no word of where its payload goes, or found off the robot by work that carries it: settle it instead. Or the payload of a drop that was taken for done is aboard and cannot be put down there again, or is said to be put down while the robot reads it aboard, or nobody says where it is while the robot is not heard", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn resume_held_doc() {}

/// `POST /missions/{id}/payload-id` — which payload a person found aboard, where
/// reading it failed. Any access token.
#[utoipa::path(
    post,
    path = "/missions/{id}/payload-id",
    params(("id" = String, Path, description = "Held mission id")),
    request_body = wire::EnterPayloadId,
    responses(
        (status = 200, description = "Taken: the order's own identifier has the work go on, another holds it as a mismatch. The same entered again answers the same.", body = wire::HeldMissionResumed),
        (status = 202, description = "Carried out, but the ledger has not recorded it yet; the record follows once it does"),
        (status = 400, description = "No identifier, or one an order could not name", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "The mission is not held", body = ErrorBody),
        (status = 409, description = "The mission awaits no identifier", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn enter_payload_id_doc() {}

/// `POST /missions/{id}/settle` — a person says where the payload went; the order
/// ends and the robot is free (TASK-169). Any access token.
#[utoipa::path(
    post,
    path = "/missions/{id}/settle",
    params(("id" = String, Path, description = "Held mission id")),
    request_body = wire::SettleHeldMission,
    responses(
        (status = 200, description = "Settled; where the payload is.", body = wire::HeldMissionSettled),
        (status = 202, description = "Carried out, but the ledger has not recorded it yet; the record follows once it does"),
        (status = 400, description = "Unknown outcome, or `elsewhere` without a place", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "The mission is not held", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn settle_held_doc() {}

/// `POST /robots/{id}/payload` — a person says whether a payload is aboard the
/// robot, or in one of its slots; the fleet remembers it between orders (ADR-035
/// Amendment 2). Any access token.
#[utoipa::path(
    post,
    path = "/robots/{id}/payload",
    params(("id" = String, Path, description = "Robot id")),
    request_body = wire::SettleRobotPayload,
    responses(
        (status = 200, description = "Settled; what the fleet now remembers.", body = wire::RobotPayloadSettled),
        (status = 202, description = "Carried out, but the ledger has not recorded it yet; the record follows once it does, or stays in the fleet's log alone where a later change of the same robot is recorded first"),
        (status = 400, description = "Malformed body, or the robot has no such slot", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "No such robot in this fleet", body = ErrorBody),
        (status = 409, description = "The robot has work under way or held, in that slot where one is named: settle that work instead", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn settle_payload_doc() {}

/// `POST /doors/{id}/closed` — a person saw a door a robot left open closed on
/// site; its `door_left_open` alarm clears (ADR-102). Any access token.
#[utoipa::path(
    post,
    path = "/doors/{id}/closed",
    params(("id" = String, Path, description = "The door's placement id")),
    responses(
        (status = 200, description = "Cleared and recorded.", body = wire::DoorClosed),
        (status = 202, description = "Cleared, but the fleet database has not recorded who did it", body = wire::DoorClosed),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 409, description = "No door_left_open alarm stands against the door", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn confirm_door_closed_doc() {}

/// `POST /robots/{id}/breaker/release` — a person who has seen to the robot lets
/// it go from whichever of these holds it: a tripped circuit breaker
/// (`robot_circuit_breaker_tripped`), a place that is not believed until a person
/// has seen to it (`robot_position_implausible` at `Danger`), a stop for moving
/// with no order (`robot_task_mismatch` with `moved_m`). It is offered work again
/// and the alarm clears. A robot that still reports work that is not its own
/// stays stopped until it no longer does. Any access token.
#[utoipa::path(
    post,
    path = "/robots/{id}/breaker/release",
    params(("id" = Uuid, Path, description = "The robot's fleet id")),
    responses(
        (status = 200, description = "Released and recorded.", body = wire::BreakerReleased),
        (status = 202, description = "Released, but the fleet database has not recorded who did it", body = wire::BreakerReleased),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "No such robot in this fleet", body = ErrorBody),
        (status = 409, description = "Nothing a person releases holds the robot: no tripped breaker, no place in doubt until a person has seen to it, no stop for moving with no order", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running, or the robot's session did not take the release: nothing changed", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn release_breaker_doc() {}

/// `POST /robots/{id}/pose` — a person says where the robot stands, on the map of the
/// layout in force. The fleet passes it on and answers at once; whether to take it is the
/// robot's to decide (ADR-011). What the robot says rides its frame (`pose_request`) and
/// goes into the operations history (`RobotPoseSent`, `RobotPoseAnswered`). A robot is sent
/// one place at a time: another takes the place of the one before. A robot that takes none,
/// or is not heard, is sent nothing, and its frame says so at once (`refused` with
/// `pose_not_supported`, or `no_answer`). Any access token.
#[utoipa::path(
    post,
    path = "/robots/{id}/pose",
    params(("id" = Uuid, Path, description = "The robot's fleet id")),
    request_body = wire::SendRobotPose,
    responses(
        (status = 202, description = "On its way to the robot.", body = wire::RobotPoseSent),
        (status = 400, description = "Malformed body: x, y and theta are all needed, as numbers", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "No such robot in this fleet", body = ErrorBody),
        (status = 409, description = "The fleet has no layout yet, so there is no map the place would be in", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn send_pose_doc() {}

/// `GET /robots/{id}/drive-limits` — the limits the robot drives by now, each
/// axis with what set it, as the robot reports them (ADR-099). Any access
/// token.
#[utoipa::path(
    get,
    path = "/robots/{id}/drive-limits",
    params(("id" = String, Path, description = "Robot id")),
    responses(
        (status = 200, description = "What the robot last reported; `reported` is null from a robot that does not report them.", body = wire::RobotDriveLimits),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "No such robot in this fleet", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn drive_limits_doc() {}

/// `GET /robots/{id}/settings` — what the fleet hands the robot of the settings its
/// model sets, what the robot runs by, what it refuses and why, and what it waits with
/// (ADR-088). A robot not heard answers as it last said. Any access token.
#[utoipa::path(
    get,
    path = "/robots/{id}/settings",
    params(("id" = String, Path, description = "Robot id")),
    responses(
        (status = 200, description = "The settings sent and what the robot last said of them.", body = crate::robot_settings::RobotSettingsLive),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "No such robot in this fleet", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn robot_settings_doc() {}

/// `POST /missions/{id}/redirect` — the payload is still aboard and goes to
/// another place: the same robot drives there and its circuit breaker is
/// cleared; on arrival the order ends as a settlement there would end it
/// (TASK-169). Any access token.
#[utoipa::path(
    post,
    path = "/missions/{id}/redirect",
    params(("id" = String, Path, description = "Held mission id")),
    request_body = wire::RedirectHeldMission,
    responses(
        (status = 200, description = "Sent on.", body = wire::HeldMissionResumed),
        (status = 202, description = "Carried out, but the ledger has not recorded it yet; the record follows once it does"),
        (status = 400, description = "No place, or one the running world does not have", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "The mission is not held", body = ErrorBody),
        (status = 409, description = "More is left than one place to go to, the payload is not known to be aboard, or the robot cannot put it down there", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn redirect_held_doc() {}

/// `GET /orders/unreadable` — unfinished orders the ledger holds whose record
/// this fleet version cannot read, so nobody drives them. Any
/// access token.
#[utoipa::path(
    get,
    path = "/orders/unreadable",
    responses(
        (status = 200, description = "Oldest first; empty without a ledger.", body = [wire::UnreadableOrder]),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn unreadable_orders_doc() {}

/// `POST /orders/{id}/settle-unreadable` — a person says where the payload of
/// an order this fleet cannot read went; `delivered` completes it, anything
/// else fails it as `unreadable_record`, and the upstream is told. Any
/// access token.
#[utoipa::path(
    post,
    path = "/orders/{id}/settle-unreadable",
    params(("id" = String, Path, description = "Order id from `/orders/unreadable`")),
    request_body = wire::SettleHeldMission,
    responses(
        (status = 200, description = "Settled; where the payload is.", body = wire::HeldMissionSettled),
        (status = 202, description = "Carried out, but the ledger has not recorded it yet; the record follows once it does"),
        (status = 400, description = "Unknown outcome, or `elsewhere` without a place", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "Not an unfinished order this fleet cannot read", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn settle_unreadable_doc() {}

/// `POST /orders/{id}/priority` — changes how urgent an order waiting for a robot
/// is. The priority the order already has is answered as carried out. Manager and
/// above.
#[utoipa::path(
    post,
    path = "/orders/{id}/priority",
    params(("id" = String, Path, description = "Probe order id")),
    request_body = wire::ChangeOrderPriorityBody,
    responses(
        (status = 200, description = "In effect.", body = wire::OrderPriorityChanged),
        (status = 202, description = "In effect, and not yet confirmed in the ledger. The record follows; a fleet that stops before it is written comes back with the old priority", body = wire::OrderPriorityChanged),
        (status = 400, description = "Not one of the four levels, or the body is not JSON", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "Below Manager", body = ErrorBody),
        (status = 404, description = "This fleet holds no such order", body = ErrorBody),
        (status = 409, description = "The order has ended, is already assigned to a robot, or is not taken in yet", body = ErrorBody),
        (status = 500, description = "The order ledger could not be read", body = ErrorBody),
        (status = 503, description = "The fleet loop is not running", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn change_order_priority_doc() {}

/// `GET /orders/endings` — how orders ended over the last `days` (final state
/// × end reason × cancel stage × payload place) and people's acts on held
/// orders by what held them, from the order ledger (TASK-169). Any access token.
#[utoipa::path(
    get,
    path = "/orders/endings",
    params(("days" = Option<u32>, Query, description = "Days back from now; 7 when absent, at most 90")),
    responses(
        (status = 200, description = "The tally.", body = wire::OrderEndingTally),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 503, description = "The order ledger is off or not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn order_endings_doc() {}

/// `GET /signal/cells` — how good the robots' wireless is over the floor the fleet runs on, cell
/// by cell and medium: a map to look at, by which nothing is decided (ADR-110). Any access token.
///
/// Added to every few minutes, and read anew at most once a minute.
#[utoipa::path(
    get,
    path = "/signal/cells",
    params(
        ("days" = Option<u32>, Query, description = "UTC days up to today, today counted; 7 when absent, at most as many as are kept (90 unless the host set another)"),
        ("medium" = Option<crate::signal_map::SignalMedium>, Query, description = "Only what was gathered over this medium; every one when absent")
    ),
    responses(
        (status = 200, description = "The cells, the worst first, at most 20000.", body = wire::SignalCells),
        (status = 400, description = "A parameter that does not parse", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 500, description = "The query failed or took too long", body = ErrorBody),
        (status = 503, description = "The order ledger is off or not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn signal_cells_doc() {}

/// `GET /signal/zones` — the dead zones: cells that touch where the robots' reports break off or
/// the signal is too weak for a link to hold (ADR-110). Any access token.
#[utoipa::path(
    get,
    path = "/signal/zones",
    params(
        ("days" = Option<u32>, Query, description = "UTC days up to today, today counted; 7 when absent, at most as many as are kept (90 unless the host set another)"),
        ("medium" = Option<crate::signal_map::SignalMedium>, Query, description = "Only what was gathered over this medium; every one when absent")
    ),
    responses(
        (status = 200, description = "The zones, the one with the most drops first, at most 200.", body = wire::SignalZones),
        (status = 400, description = "A parameter that does not parse", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 500, description = "The query failed or took too long", body = ErrorBody),
        (status = 503, description = "The order ledger is off or not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn signal_zones_doc() {}

/// `GET /signal/drops` — where and when robots' reports broke off, the newest first (ADR-110).
/// Any access token.
#[utoipa::path(
    get,
    path = "/signal/drops",
    params(
        ("days" = Option<u32>, Query, description = "UTC days up to today, today counted; 7 when absent, at most as many as are kept (90 unless the host set another)"),
        ("medium" = Option<crate::signal_map::SignalMedium>, Query, description = "Only what was gathered over this medium; every one when absent"),
        ("limit" = Option<u32>, Query, description = "Max drops (default 500, clamped to 1..=2000)")
    ),
    responses(
        (status = 200, description = "The link drops, the newest first.", body = wire::SignalDrops),
        (status = 400, description = "A parameter that does not parse", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 500, description = "The query failed or took too long", body = ErrorBody),
        (status = 503, description = "The order ledger is off or not reached", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn signal_drops_doc() {}

/// `GET /status` — where this fleet run stands in its boot sequence
/// (TASK-193). Any access token reads.
#[utoipa::path(
    get,
    path = "/status",
    responses(
        (status = 200, description = "Boot phase, epoch, host and the solution served.", body = wire::FleetRunStatus),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn status_doc() {}

/// `POST /estop/release` — releases one emergency stop, or every one where the body names
/// none (an empty body too). Its robots let go of it and stand on: nobody moves, and nothing
/// is dispatched to them, before `POST /estop/resume`. One that something else keeps stopped
/// stays stopped, and the frame's `estop.standing` says why. Administrator. See ADR-088.
#[utoipa::path(
    post,
    path = "/estop/release",
    request_body = crate::estop_live::ReleaseEstop,
    responses(
        (status = 200, description = "Released. The robots stand until the resume."),
        (status = 400, description = "Malformed body", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "The role is below Administrator", body = ErrorBody),
        (status = 409, description = "No emergency stop is in force, or not the one named", body = ErrorBody),
        (status = 503, description = "None is known to be, and the stored emergency stops are not read yet", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn estop_release_doc() {}

/// `POST /estop/resume` — lets the robots of every released emergency stop go on. Each sets
/// off when it finds it safe; one a person has, paused or stopped at the robot goes on once
/// that is over, and `estop.standing` says so. One the fleet does not know yet, as just after
/// it started, goes on once it comes. Administrator. See ADR-088.
#[utoipa::path(
    post,
    path = "/estop/resume",
    responses(
        (status = 200, description = "Resumed"),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "The role is below Administrator", body = ErrorBody),
        (status = 409, description = "An emergency stop of the whole fleet is still in force, or none was released", body = ErrorBody),
        (status = 503, description = "The stored emergency stops are not read yet", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn estop_resume_doc() {}

/// `POST /robots/{id}/estop` — stops one robot at once, until it is released and resumed; the
/// others go on. A robot not heard is stopped once it is. Asked again, it answers the stop
/// already in force on it. Any access token. See ADR-088.
#[utoipa::path(
    post,
    path = "/robots/{id}/estop",
    params(("id" = Uuid, Path, description = "The robot's fleet id")),
    responses(
        (status = 200, description = "The stop in force on the robot.", body = crate::estop_live::RobotStopped),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 404, description = "No such robot in this fleet", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn stop_robot_doc() {}

/// `POST /orders` — an order the console operator submits: a transport, a move,
/// a job template or a software update, one body shape for all four. A refusal
/// is a `200` with `accepted: false` and the reason: the request was well formed
/// and the fleet judged it (ADR-034). A software update takes Administrator.
#[utoipa::path(
    post,
    path = "/orders",
    request_body = wire::SubmitOrderBody,
    responses(
        (status = 200, description = "Judged: accepted with its order id, or refused with the reason.", body = wire::SubmitOrderReceipt),
        (status = 400, description = "Malformed: a field its kind needs is missing, or the body is not JSON", body = ErrorBody),
        (status = 401, description = "Missing, invalid, or non-access bearer token", body = ErrorBody),
        (status = 403, description = "A software update below Administrator", body = ErrorBody),
        (status = 503, description = "The fleet is on standby, starting, stopping or shutting down", body = ErrorBody)
    )
)]
#[allow(dead_code, clippy::unused_unit)]
fn submit_order_doc() {}

/// Aggregated contract for the realtime channel: the WebSocket fanout payloads
/// plus the Live-Rewind replay reads.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Probe Fleet Server Realtime API",
        description = "WebSocket fanout payloads (`/ws`): the server broadcasts one `FleetUpdate` JSON text frame per tick; this document pins the payload contract (ADR-025). `GET /rewind/manifest` and `GET /rewind/window` are the segment-recording replay surface (ADR-042); `/timeline/*` reads the ops history and `/config/retention` its retention windows (ADR-056); `/config/comms` is how long a robot may stay silent before it reads as offline; `/world` shows a reserved world swap and `/world/withdraw` calls it off (ADR-039 Amendment 4); `/missions/held` lists the missions held because their robot may carry the payload, `/missions/{id}/hold` has one held whose robot is not at it, and `/missions/{id}/resume` · `/missions/{id}/settle` · `/missions/{id}/redirect` release them, `/missions/{id}/payload-id` says which payload one of them has and `/orders/endings` counts how orders ended (TASK-169); `/signal/*` maps the robots' wireless signal and where it breaks off (ADR-110); `/robots/{id}/payload` is a person saying whether a payload is aboard a robot between orders (ADR-035 Amendment 2), `/robots/{id}/drive-limits` the limits a robot reports it drives by (ADR-099), `/robots/{id}/settings` what it makes of the settings its model sets (ADR-088) and `/robots/{id}/pose` a person saying where a robot stands (ADR-011); `/status` is where the run stands in its boot sequence (TASK-193), and `/robots/{id}/estop` stops one robot, `/estop/release` releases an emergency stop and `/estop/resume` lets the robots go on (ADR-088). `POST /orders` is an order the console operator submits and `/orders/{id}/priority` changes how urgent a waiting one is. Every REST path takes the access token as an `Authorization: Bearer` header, and every error answers with `ErrorBody` (ADR-076).",
        version = env!("CARGO_PKG_VERSION")
    ),
    paths(
        rewind_manifest_doc,
        rewind_window_doc,
        rewind_marks_doc,
        timeline_summary_doc,
        timeline_list_doc,
        timeline_throughput_doc,
        config_retention_get_doc,
        config_retention_put_doc,
        config_comms_get_doc,
        config_comms_put_doc,
        config_sw_update_get_doc,
        policy_applied_doc,
        config_sw_update_put_doc,
        config_drive_stall_get_doc,
        config_drive_stall_put_doc,
        config_layout_rollout_get_doc,
        config_layout_rollout_put_doc,
        config_clock_tolerance_get_doc,
        config_clock_tolerance_put_doc,
        config_intake_get_doc,
        config_intake_put_doc,
        config_network_get_doc,
        config_network_put_doc,
        world_get_doc,
        world_withdraw_doc,
        held_missions_doc,
        hold_mission_doc,
        resume_held_doc,
        enter_payload_id_doc,
        settle_held_doc,
        settle_payload_doc,
        confirm_door_closed_doc,
        release_breaker_doc,
        send_pose_doc,
        drive_limits_doc,
        robot_settings_doc,
        redirect_held_doc,
        order_endings_doc,
        signal_cells_doc,
        signal_zones_doc,
        signal_drops_doc,
        unreadable_orders_doc,
        settle_unreadable_doc,
        change_order_priority_doc,
        status_doc,
        estop_release_doc,
        estop_resume_doc,
        stop_robot_doc,
        submit_order_doc
    ),
    components(schemas(
        wire::FleetUpdate,
        wire::RobotLive,
        wire::SlotLive,
        wire::SelfCheckLive,
        wire::CheckStepLive,
        wire::LinkLive,
        wire::IntakeLive,
        wire::RobotDriveLimits,
        crate::robot_settings::RobotSettingsLive,
        probe_fleet_interface::ModelSettings,
        probe_fleet_interface::robot_settings::StartWarningSettings,
        probe_fleet_interface::robot_settings::StartUpSettings,
        probe_fleet_interface::robot_settings::AfterChargeSettings,
        probe_fleet_interface::robot_settings::DockingSettings,
        probe_fleet_interface::robot_settings::ForkSettings,
        probe_fleet_interface::robot_settings::ForkLeave,
        probe_fleet_interface::robot_settings::PanelSettings,
        probe_fleet_interface::robot_settings::BatteryTemperature,
        probe_fleet_interface::robot_settings::AlarmSettings,
        probe_fleet_interface::robot_settings::AlarmSetting,
        probe_fleet_interface::robot_settings::AlarmStop,
        probe_fleet_interface::robot_settings::Faces,
        probe_fleet_interface::robot_settings::BrakingSettings,
        probe_fleet_interface::robot_settings::PreciseDriveSettings,
        probe_fleet_interface::robot_settings::names::NamedRefusal,
        probe_fleet_interface::robot_settings::names::NamedWait,
        probe_fleet_interface::robot_settings::names::SettingPath,
        probe_fleet_interface::robot_settings::names::SettingRefusalReason,
        probe_fleet_interface::SettingWait,
        probe_fleet_interface::AlarmGrade,
        wire::RedirectLive,
        wire::PoseRequestLive,
        crate::estop_live::EstopLive,
        crate::estop_live::EstopPhase,
        crate::estop_live::EstopStop,
        crate::estop_live::EstopActor,
        crate::estop_latch::StopActorKind,
        crate::estop_live::EstopStanding,
        crate::estop_live::StandReason,
        crate::estop_live::ReleaseEstop,
        crate::estop_live::RobotStopped,
        crate::fleet_core::PoseRequestState,
        crate::snapshot::PoseBlock,
        wire::SendRobotPose,
        wire::RobotPoseSent,
        wire::AxisCeilingLive,
        wire::DriveLimitsLive,
        wire::AxisLimitLive,
        wire::LoadMassLive,
        wire::RobotStatus,
        wire::FleetEvent,
        wire::EventCategory,
        wire::MissionLive,
        wire::OrderLive,
        wire::GivenAgain,
        wire::CancelWaitsFor,
        crate::order::CancelRefused,
        crate::order::CancelRefusalReason,
        wire::ConsoleOrderKind,
        wire::SubmitOrderBody,
        wire::ChangeOrderPriorityBody,
        wire::OrderPriorityChanged,
        wire::SubmitOrderReceipt,
        wire::ZoneLive,
        wire::ChargerLive,
        wire::RewindEntry,
        wire::RewindSegment,
        wire::RewindRun,
        wire::RewindManifest,
        wire::RewindWindow,
        wire::RewindMarks,
        wire::RewindMarkBucket,
        wire::TimelineCount,
        wire::TimelineSummary,
        wire::TimelineThroughput,
        wire::TimelineRow,
        wire::TimelineList,
        wire::RetentionSettings,
        wire::RetentionUpdate,
        wire::CommsSettings,
        wire::CommsUpdate,
        wire::SwUpdateSettings,
        wire::AppliedPolicyBody,
        wire::BootQuarantineBody,
        wire::QuarantineFrom,
        wire::RouteCostBody,
        wire::DriveTimesBody,
        wire::BusyWeightsBody,
        probe_fleet_interface::policy::PolicyDocument,
        probe_fleet_interface::policy::PayloadHold,
        probe_fleet_interface::policy::Charge,
        probe_fleet_interface::policy::Work,
        probe_fleet_interface::policy::Traffic,
        probe_fleet_interface::policy::Stop,
        probe_fleet_interface::policy::Restart,
        probe_fleet_interface::policy::EvidenceGrade,
        probe_fleet_interface::policy::ExceptionReport,
        probe_fleet_interface::policy::HeldOnStop,
        probe_fleet_interface::policy::LadenCancel,
        probe_fleet_interface::policy::TargetNaming,
        probe_fleet_interface::policy::ChargeDone,
        probe_fleet_interface::policy::WorkDone,
        probe_fleet_interface::policy::LadenYield,
        probe_fleet_interface::policy::GiveWayTo,
        probe_fleet_interface::policy::SpeedCapMode,
        probe_fleet_interface::policy::UnstartedOnStop,
        probe_fleet_interface::policy::Quarantine,
        wire::SwUpdateSettingsUpdate,
        wire::DriveStallSettings,
        wire::DriveStallSettingsUpdate,
        wire::LayoutRolloutSettings,
        wire::LayoutRolloutSettingsUpdate,
        wire::ClockToleranceSettings,
        wire::ClockToleranceSettingsUpdate,
        wire::IntakeSettings,
        wire::IntakeSettingsUpdate,
        wire::NetworkSettings,
        wire::NetworkSettingsUpdate,
        wire::WorldSwapStatus,
        wire::PayloadPlaceWire,
        wire::HeldMission,
        wire::SettleHeldMission,
        wire::ResumeHeldMission,
        wire::EnterPayloadId,
        wire::HeldPayloadIdentity,
        crate::payload_hold::PayloadFound,
        wire::SettleRobotPayload,
        wire::RedirectHeldMission,
        wire::SignalWindow,
        wire::SignalCells,
        wire::SignalCell,
        wire::SignalZones,
        wire::SignalZone,
        wire::SignalDrops,
        wire::SignalDrop,
        crate::signal_map::SignalMedium,
        crate::signal_map::SignalGrade,
        wire::OrderEndingTally,
        wire::OrderEndingCount,
        wire::HeldActCount,
        wire::HeldMissionSettled,
        wire::RobotPayloadSettled,
        ErrorBody,
        MessageCode,
        wire::DoorClosed,
        wire::BreakerReleased,
        wire::HeldMissionResumed,
        wire::MissionPutOnHold,
        wire::UnreadableOrder,
        wire::BootPhase,
        wire::FleetRunStatus
    ))
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every wire schema must be present in the exported document.
    #[test]
    #[allow(clippy::too_many_lines, reason = "one flat list of names")]
    fn all_wire_schemas_are_registered() {
        let doc = ApiDoc::openapi();
        let schemas = doc.components.expect("components").schemas;
        for name in [
            "FleetUpdate",
            "RobotLive",
            "SlotLive",
            "SelfCheckLive",
            "CheckStepLive",
            "LinkLive",
            "RobotDriveLimits",
            "RobotSettingsLive",
            "ModelSettings",
            "SettingPath",
            "SettingRefusalReason",
            "RedirectLive",
            "PoseRequestLive",
            "EstopLive",
            "EstopPhase",
            "EstopStop",
            "EstopActor",
            "StopActorKind",
            "EstopStanding",
            "StandReason",
            "ReleaseEstop",
            "RobotStopped",
            "PoseRequestState",
            "PoseBlock",
            "SendRobotPose",
            "RobotPoseSent",
            "AxisCeilingLive",
            "DriveLimitsLive",
            "AxisLimitLive",
            "LoadMassLive",
            "RobotStatus",
            "FleetEvent",
            "EventCategory",
            "MissionLive",
            "OrderLive",
            "CancelWaitsFor",
            "CancelRefused",
            "CancelRefusalReason",
            "ConsoleOrderKind",
            "SubmitOrderBody",
            "SubmitOrderReceipt",
            "ZoneLive",
            "ChargerLive",
            "RewindEntry",
            "RewindSegment",
            "RewindRun",
            "RewindManifest",
            "RewindWindow",
            "RewindMarks",
            "RewindMarkBucket",
            "TimelineCount",
            "TimelineSummary",
            "TimelineThroughput",
            "TimelineRow",
            "TimelineList",
            "RetentionSettings",
            "RetentionUpdate",
            "CommsSettings",
            "CommsUpdate",
            "SwUpdateSettings",
            "SwUpdateSettingsUpdate",
            "DriveStallSettings",
            "DriveStallSettingsUpdate",
            "LayoutRolloutSettings",
            "LayoutRolloutSettingsUpdate",
            "ClockToleranceSettings",
            "ClockToleranceSettingsUpdate",
            "IntakeSettings",
            "IntakeSettingsUpdate",
            "NetworkSettings",
            "NetworkSettingsUpdate",
            "WorldSwapStatus",
            "PayloadPlaceWire",
            "HeldMission",
            "SettleHeldMission",
            "SettleRobotPayload",
            "RedirectHeldMission",
            "SignalWindow",
            "SignalCells",
            "SignalCell",
            "SignalZones",
            "SignalZone",
            "SignalDrops",
            "SignalDrop",
            "SignalMedium",
            "SignalGrade",
            "OrderEndingTally",
            "OrderEndingCount",
            "HeldActCount",
            "HeldMissionSettled",
            "RobotPayloadSettled",
            "ErrorBody",
            "MessageCode",
            "DoorClosed",
            "HeldMissionResumed",
            "MissionPutOnHold",
            "UnreadableOrder",
            "BootPhase",
            "FleetRunStatus",
        ] {
            assert!(schemas.contains_key(name), "schema {name} missing");
        }
    }

    /// Every error the contract names answers with the error body.
    #[test]
    fn every_documented_error_answers_the_error_body() {
        let doc = serde_json::to_value(ApiDoc::openapi()).expect("json");
        for (path, operations) in doc["paths"].as_object().expect("paths") {
            for (method, operation) in operations.as_object().expect("operations") {
                for (status, answer) in operation["responses"].as_object().expect("responses") {
                    if status.starts_with('4') || status.starts_with('5') {
                        assert_eq!(
                            answer["content"]["application/json"]["schema"]["$ref"],
                            "#/components/schemas/ErrorBody",
                            "{method} {path} {status}"
                        );
                    }
                }
            }
        }
    }

    /// The replay reads are part of the exported contract — and the whole-history
    /// read is not (ADR-042: a request that hauls the entire recording must be
    /// inexpressible, not discouraged).
    #[test]
    fn the_rewind_path_is_documented() {
        let doc = ApiDoc::openapi();
        for path in [
            "/rewind/manifest",
            "/rewind/window",
            "/rewind/marks",
            "/timeline/summary",
            "/timeline/list",
            "/timeline/throughput",
            "/config/retention",
            "/config/comms",
            "/config/intake",
            "/config/network",
            "/world",
            "/world/withdraw",
            "/missions/held",
            "/missions/{id}/hold",
            "/missions/{id}/resume",
            "/missions/{id}/payload-id",
            "/missions/{id}/settle",
            "/robots/{id}/payload",
            "/robots/{id}/drive-limits",
            "/robots/{id}/settings",
            "/robots/{id}/pose",
            "/robots/{id}/estop",
            "/estop/release",
            "/estop/resume",
            "/missions/{id}/redirect",
            "/orders/endings",
            "/signal/cells",
            "/signal/zones",
            "/signal/drops",
            "/orders/unreadable",
            "/orders/{id}/settle-unreadable",
            "/orders/{id}/priority",
            "/status",
        ] {
            assert!(doc.paths.paths.contains_key(path), "{path} missing");
        }
        assert!(
            !doc.paths.paths.contains_key("/rewind"),
            "/rewind is retired"
        );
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

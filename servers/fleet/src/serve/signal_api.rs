//! The signal map over REST: the graded cells, the dead zones and the link drops of the map
//! the fleet runs on.
//!
//! None of it waits for the fleet loop, and the cells are read from the database at most once
//! a minute however many consoles ask. Any access token reads. See ADR-110.

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};

use super::{WsState, read_failed, refuse, token_refused, with_cors};
use crate::clock;
use crate::ledger::{Intake, Ledger};
use crate::message_codes as codes;
use crate::signal_map::store::{Asked, DropRow, SignalMap, in_time};
use crate::signal_map::{GradedCell, SignalMedium, Zone, ZoneShape, day_start_ms, graded, zones};
use crate::wire::{
    SignalCell, SignalCells, SignalDrop, SignalDrops, SignalWindow, SignalZone, SignalZones,
};
use probe_rest::ErrorBody;

/// The most cells in one answer: 80 000 m² of driven floor at a cell of 2 m. The best ones are
/// left out first.
const CELLS_LIMIT: usize = 20_000;

/// The most zones in one answer.
const ZONES_LIMIT: usize = 200;

/// Link drops in one answer unless asked otherwise, and the most.
const DROPS_DEFAULT_LIMIT: u32 = 500;
const DROPS_MAX_LIMIT: u32 = 2_000;

/// The shortest time a rate per hour is taken over, h: a map a few minutes old would otherwise
/// make one drop many an hour.
const RATE_OVER_AT_LEAST_H: f64 = 1.0;

/// What of the map is asked for.
#[derive(Debug, serde::Deserialize)]
pub(super) struct SignalQuery {
    /// UTC days up to today, today counted; 7 when absent, at most as many as are kept.
    days: Option<u32>,
    /// Only this medium; every one when absent.
    medium: Option<SignalMedium>,
    /// `/signal/drops` only: the most drops wanted.
    limit: Option<u32>,
}

/// A request let in, with where its answer is read from.
struct Reading {
    ledger: Ledger,
    map: Arc<SignalMap>,
    days: u32,
    /// `None` while the fleet has no layout, and so no map to show.
    asked: Option<Asked>,
}

impl Reading {
    /// The request with these `headers` and this `query`, or the refusal to answer with.
    fn begin(state: &WsState, headers: &HeaderMap, query: &SignalQuery) -> Result<Self, Response> {
        let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
        if let Err(e) = state.auth.authenticate_bearer(authorization) {
            return Err(token_refused(e));
        }
        let Intake::Ledger(ledger) = state.intake.current() else {
            return Err(refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody::coded(codes::LEDGER_NOT_REACHED, "the order ledger is not reached"),
            ));
        };
        let map = Arc::clone(&state.run.signal_map);
        let days = query
            .days
            .unwrap_or(crate::signal_map::keeper::JUDGED_DAYS)
            .clamp(1, map.settings.keep_days);
        let asked = map
            .map_id()
            .map(|map| SignalMap::last_days(map, days, clock::wall_ms()));
        Ok(Self {
            ledger,
            map,
            days,
            asked,
        })
    }

    /// The cells, those of `medium` where one is named, graded by the site's thresholds, with
    /// what the answer says of its window.
    async fn graded(
        &self,
        state: &WsState,
        medium: Option<SignalMedium>,
    ) -> Result<(SignalWindow, Vec<GradedCell>), Response> {
        let cells = match &self.asked {
            None => Arc::default(),
            Some(asked) => self
                .map
                .cells(&self.ledger, asked)
                .await
                .map_err(|e| failed(&e))?,
        };
        let notes = state.run.comms.link_notes();
        // A large site has cells enough to hold up the tick's worker.
        let graded: Vec<GradedCell> = tokio::task::spawn_blocking(move || {
            cells
                .iter()
                .filter(|cell| medium.is_none_or(|medium| cell.medium == medium))
                .map(|cell| graded(cell.clone(), &notes))
                .collect()
        })
        .await
        .map_err(|e| {
            tracing::warn!("/signal: the cells were not graded: {e}");
            read_failed("query failed")
        })?;
        Ok((self.window(&graded), graded))
    }

    fn window(&self, cells: &[GradedCell]) -> SignalWindow {
        let asked = self.asked.as_ref();
        let since = cells.iter().map(|cell| cell.sum.first_ms).min();
        let last = cells.iter().map(|cell| cell.sum.last_ms).max();
        SignalWindow {
            days: self.days,
            from_ms: asked.map_or(0, |asked| unsigned(day_start_ms(asked.from_day))),
            observed_since_ms: since.map(unsigned),
            last_ms: last.map(unsigned),
            map_id: asked.map(|asked| asked.map.to_string()),
            cell_m: self.cell_m(),
            every_secs: self.map.settings.every.as_secs(),
        }
    }

    fn cell_m(&self) -> f64 {
        f64::from(self.map.settings.cell_mm) / 1_000.0
    }
}

fn unsigned(ms: i64) -> u64 {
    u64::try_from(ms).unwrap_or(0)
}

/// `value` in whole dB: the steps it was counted in are no finer.
#[allow(
    clippy::cast_possible_truncation,
    reason = "within the histogram's range, a few hundred dB at most"
)]
fn whole_db(value: Option<f64>) -> Option<i32> {
    value.map(|value| value.round() as i32)
}

fn failed(error: &sqlx::Error) -> Response {
    tracing::warn!("/signal query failed: {error}");
    read_failed("query failed")
}

/// `GET /signal/cells` — the graded cells, the worst first.
pub(super) async fn cells_handler(
    State(state): State<WsState>,
    Query(query): Query<SignalQuery>,
    headers: HeaderMap,
) -> Response {
    let reading = match Reading::begin(&state, &headers, &query) {
        Ok(reading) => reading,
        Err(refused) => return refused,
    };
    let (window, mut cells) = match reading.graded(&state, query.medium).await {
        Ok(read) => read,
        Err(refused) => return refused,
    };
    let total_cells = cells.len();
    cells.sort_by_key(|cell| {
        let sum = &cell.sum;
        (
            cell.grade,
            std::cmp::Reverse(sum.drops),
            sum.medium,
            sum.cell,
        )
    });
    cells.truncate(CELLS_LIMIT);
    let side = reading.cell_m();
    let body = SignalCells {
        window,
        total_cells,
        cells: cells
            .into_iter()
            .map(|cell| SignalCell {
                x: (f64::from(cell.sum.cell.0) + 0.5) * side,
                y: (f64::from(cell.sum.cell.1) + 0.5) * side,
                medium: cell.sum.medium,
                grade: cell.grade,
                samples: cell.sum.samples,
                median_dbm: whole_db(cell.median_dbm),
                low_dbm: whole_db(cell.low_dbm),
                median_quality_db: whole_db(cell.median_quality_db),
                drops: cell.sum.drops,
                drop_ms: cell.sum.drop_ms,
                last_ms: unsigned(cell.sum.last_ms),
            })
            .collect(),
    };
    with_cors(axum::Json(body).into_response())
}

/// `GET /signal/zones` — the dead cells joined into zones, the one with the most drops first.
pub(super) async fn zones_handler(
    State(state): State<WsState>,
    Query(query): Query<SignalQuery>,
    headers: HeaderMap,
) -> Response {
    let reading = match Reading::begin(&state, &headers, &query) {
        Ok(reading) => reading,
        Err(refused) => return refused,
    };
    let (window, cells) = match reading.graded(&state, query.medium).await {
        Ok(read) => read,
        Err(refused) => return refused,
    };
    let mut zones = zones(&cells);
    let total_zones = zones.len();
    zones.truncate(ZONES_LIMIT);
    let robots = match &reading.asked {
        Some(asked) if !zones.is_empty() => {
            let cell_mm = reading.map.settings.cell_mm;
            match in_time(reading.ledger.zone_robots(asked, cell_mm, &zones)).await {
                Ok(robots) => robots,
                Err(e) => return failed(&e),
            }
        }
        _ => vec![0; zones.len()],
    };
    let now_ms = clock::wall_ms();
    let body = SignalZones {
        window,
        total_zones,
        zones: zones
            .iter()
            .zip(robots)
            .map(|(zone, robots)| {
                zone_body(
                    zone,
                    reading.map.settings.cell_mm,
                    hours_heard(&cells, zone.medium, now_ms),
                    robots,
                )
            })
            .collect(),
    };
    with_cors(axum::Json(body).into_response())
}

/// The hours up to `now_ms` since `medium` was first heard in one of `cells`, over which a
/// rate of its drops is taken. A robot on another medium that ran there before says nothing
/// of how often this one drops.
fn hours_heard(cells: &[GradedCell], medium: SignalMedium, now_ms: i64) -> f64 {
    let over_it = cells.iter().filter(|cell| cell.sum.medium == medium);
    let since = over_it.map(|cell| cell.sum.first_ms).min();
    let heard_ms = unsigned(now_ms.saturating_sub(since.unwrap_or(now_ms)));
    let hours = std::time::Duration::from_millis(heard_ms).as_secs_f64() / 3_600.0;
    hours.max(RATE_OVER_AT_LEAST_H)
}

fn zone_body(zone: &Zone, cell_mm: i32, hours: f64, robots: u64) -> SignalZone {
    let shape = ZoneShape::of(zone, cell_mm);
    #[allow(clippy::cast_precision_loss, reason = "a count of drops")]
    let drops_per_hour = zone.drops as f64 / hours;
    SignalZone {
        medium: zone.medium,
        x: shape.center.0,
        y: shape.center.1,
        min_x: shape.min.0,
        min_y: shape.min.1,
        max_x: shape.max.0,
        max_y: shape.max.1,
        area_m2: shape.area_m2,
        drops: zone.drops,
        drop_ms: zone.drop_ms,
        drops_per_hour,
        robots,
        low_dbm: whole_db(zone.low_dbm),
    }
}

/// `GET /signal/drops` — the link drops, the newest first.
pub(super) async fn drops_handler(
    State(state): State<WsState>,
    Query(query): Query<SignalQuery>,
    headers: HeaderMap,
) -> Response {
    let reading = match Reading::begin(&state, &headers, &query) {
        Ok(reading) => reading,
        Err(refused) => return refused,
    };
    let limit = query
        .limit
        .unwrap_or(DROPS_DEFAULT_LIMIT)
        .clamp(1, DROPS_MAX_LIMIT);
    // One more than wanted, which tells whether there are more.
    let mut drops: Vec<DropRow> = match &reading.asked {
        None => Vec::new(),
        Some(asked) => {
            let read = reading.ledger.signal_drops(asked, query.medium, limit + 1);
            match in_time(read).await {
                Ok(drops) => drops,
                Err(e) => return failed(&e),
            }
        }
    };
    let wanted = usize::try_from(limit).unwrap_or(usize::MAX);
    let more = drops.len() > wanted;
    drops.truncate(wanted);
    let asked = reading.asked.as_ref();
    let body = SignalDrops {
        days: reading.days,
        from_ms: asked.map_or(0, |asked| unsigned(day_start_ms(asked.from_day))),
        more,
        drops: drops
            .into_iter()
            .map(|drop| SignalDrop {
                robot_id: drop.robot_id.to_string(),
                started_ms: unsigned(drop.started_ms),
                duration_ms: unsigned(drop.duration_ms),
                from_x: drop.from_x,
                from_y: drop.from_y,
                to_x: drop.to_x,
                to_y: drop.to_y,
                medium: SignalMedium::named(&drop.medium),
                signal_dbm: drop.signal_dbm,
            })
            .collect(),
    };
    with_cors(axum::Json(body).into_response())
}

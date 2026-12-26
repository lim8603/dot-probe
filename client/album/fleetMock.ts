import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Page } from '@playwright/test';
import { FLEET_WS_URL, fleetRoute } from '../e2e/helpers';

/**
 * A fleet the album can photograph without starting one: the console socket is answered with
 * one frame shaped like the live contract (`FleetUpdate`), and the fleet REST reads the console
 * makes alongside get small fixed answers.
 *
 * The frame is busy on purpose (several robots in different states, a running mission, standing
 * alarms), because an empty monitor hides the clutter the album is meant to show.
 *
 * When the reference site's seed is in the e2e database (`seed_reference.py` against the e2e
 * server, which rewrites the roster with that database's robot ids), the frame carries that site's
 * fifty robots instead of the four below, so the fleet screens show the floor an operator sees.
 */

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-headers': '*',
  'access-control-allow-methods': 'GET,POST,PUT,DELETE,OPTIONS',
};

export interface MockRobot {
  id: string;
  serial: string;
  x: number;
  y: number;
  theta: number;
  status: 'Working' | 'Fault' | 'Charging' | 'Ready';
  battery: number;
  /** The fleet's flow cap the robot holds (m/s); `0` stands it, absent = none. */
  speedCapMps?: number;
  /** Why the fleet gives the robot no new work; absent = nothing holds it back. */
  intake?: { refused: string[]; missing_capabilities: string[]; not_judged?: string[] };
  /** The robot's frames come from a fleet that does not yet list what it left unjudged. */
  oldFleet?: true;
}

/** The contract version every mock robot announces. */
const CONTRACT_VERSION = 3;

/** The first robot is working with a Wi-Fi link; the second is the faulted one with the E-stop. */
export const ROBOTS: MockRobot[] = [
  { id: '11111111-1111-1111-1111-111111111111', serial: 'E2E-AMR-001', x: 10, y: 20, theta: 0, status: 'Working', battery: 0.82 },
  { id: '22222222-2222-2222-2222-222222222222', serial: 'E2E-AMR-002', x: -5, y: 4, theta: 1.57, status: 'Fault', battery: 0.31 },
  { id: '33333333-3333-3333-3333-333333333333', serial: 'E2E-AMR-003', x: 22, y: 8, theta: 3.14, status: 'Charging', battery: 0.45 },
  {
    id: '44444444-4444-4444-4444-444444444444',
    serial: 'E2E-AMR-004',
    x: 4,
    y: 28,
    theta: -1.2,
    status: 'Ready',
    battery: 0.93,
    intake: { refused: ['layout_mismatch'], missing_capabilities: ['lift'] },
  },
];

/** The reference site the fleet screens show when its seed is in the e2e database. */
export const SITE_SOLUTION = 'BATT-50';
const SITE_ROSTER = resolve(import.meta.dirname, '..', '..', 'storages', 'e2e', 'seeds', SITE_SOLUTION, 'roster.toml');

/**
 * The site's robots from the roster `seed_reference.py` writes (`# <serial> at <place>` above each
 * `[[robots]]` entry), standing where they start, or null when the seed is not there. States follow
 * the robot's place in the roster so every run draws the same floor: mostly working, some idle, a
 * few charging, and the second robot faulted. Some working robots hold the fleet's flow cap, one
 * in three of them a cap of zero, as robots following another do. The first idle robot is kept
 * from new work by a layout it has not taken and lacks a fitted capability the roster gives it; a
 * later idle one by a reason this console does not know, and another reads from an older fleet.
 */
export function siteRobots(): MockRobot[] | null {
  if (!existsSync(SITE_ROSTER)) return null;
  const entry =
    /#\s*(\S+)\s+at\s+\S+\s*\r?\n\[\[robots\]\]\s*\r?\nid\s*=\s*"([^"]+)"[\s\S]*?start\s*=\s*\{\s*x\s*=\s*([-\d.e]+),\s*y\s*=\s*([-\d.e]+),\s*theta\s*=\s*([-\d.e]+)\s*\}/g;
  const robots = [...readFileSync(SITE_ROSTER, 'utf8').matchAll(entry)].map(([, serial, id, x, y, theta], i): MockRobot => {
    const status: MockRobot['status'] =
      i === 1 ? 'Fault' : i % 10 === 3 ? 'Charging' : i % 7 === 5 ? 'Ready' : 'Working';
    const cap = status !== 'Working' ? undefined : i % 6 === 2 ? 0.6 : i % 6 === 4 ? 0 : undefined;
    return {
      id,
      serial,
      x: Number(x),
      y: Number(y),
      theta: Number(theta),
      status,
      battery: 0.3 + ((i * 37) % 65) / 100,
      ...(cap === undefined ? {} : { speedCapMps: cap }),
      ...(i === 5 ? { intake: { refused: ['layout_mismatch'], missing_capabilities: ['lift'] } } : {}),
      ...(i === 19 ? { intake: { refused: ['battery_low'], missing_capabilities: [] } } : {}),
      ...(i === 26 ? { oldFleet: true as const } : {}),
    };
  });
  return robots.length > 1 ? robots : null;
}

function frame(robots: MockRobot[]): string {
  const working = robots.filter((r) => r.status === 'Working');
  return JSON.stringify({
    sim_time_ms: 4200,
    wall_time_ms: Date.now(),
    robots: robots.map((r) => ({
      robot_id: r.id,
      serial_number: r.serial,
      x: r.x,
      y: r.y,
      theta: r.theta,
      velocity: r.status === 'Working' ? Math.min(0.8, r.speedCapMps ?? 0.8) : 0,
      // The frame as the fleet sends it now: the operating mode and what the robot is doing are
      // separate axes, and `run_state` being there says the mode can be trusted.
      mode: 'Automatic',
      run_state: r.status === 'Working' ? 'Navigating' : 'Idle',
      health: r.status === 'Fault' ? 'Critical' : 'Nominal',
      battery: r.battery,
      localized: true,
      current_task: r.status === 'Working' ? `m-${working.indexOf(r) + 1}` : null,
      status: r.status,
      route: [] as string[],
      speed_cap_mps: r.speedCapMps ?? null,
      // The faulted robot is refused by its E-stop; the rest take work unless their own intake says not.
      // A robot with work under way has its payload not judged, as the fleet reads no load sensor then.
      intake: {
        refused: r.status === 'Fault' ? ['emergency_stop'] : [],
        missing_capabilities: [],
        ...(r.oldFleet ? {} : { not_judged: r.status === 'Working' ? ['payload'] : [] }),
        ...r.intake,
        contract_version: CONTRACT_VERSION,
      },
      // The first robot reports its Wi-Fi link, so the popup's details name it; the rest report none.
      link:
        r === robots[0]
          ? { medium: 'wifi', signal_dbm: -62, quality_db: 28, band: 'ch36', retries: 3, failures: 0, attach_changes: 1 }
          : null,
    })),
    events: [
      { sim_time_ms: 4100, kind: 'MissionStarted', category: 'Mission', robot_id: robots[0].id, mission_id: 'm-1', order_id: null, severity: null, detail: null },
      { sim_time_ms: 4150, kind: 'AlarmRaised', category: 'Alarm', robot_id: robots[1].id, mission_id: null, order_id: null, severity: 'Critical', detail: 'E-STOP: operator button' },
    ],
    missions: working.map((_, i) => ({ mission_id: `m-${i + 1}`, state: 'Running', total_tasks: 4, completed_tasks: i % 4 })),
    zones: [],
    chargers: [],
    alarms: [
      { code: 'motor_overheat', grade: 'Warning', message: 'Motor temperature high on drive unit', raised_at_ms: 4100, recovery: 'Auto', source: robots[0].id },
      { code: 'estop_activated', grade: 'Emergency', message: 'Emergency stop latched', raised_at_ms: 4000, recovery: 'Manual', source: robots[1].id },
    ],
  });
}

/**
 * Answers every robot's drive-limits read with the limits a robot reports while an alarm other
 * than its battery's holds its speed down (source `alarm_grade`), beside the sources a robot always
 * reports, so the popup shows that source among the usual ones.
 */
export async function mockDriveLimits(page: Page): Promise<void> {
  await page.route(fleetRoute('robots/[^/]+/drive-limits$'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const robotId = decodeURIComponent(new URL(route.request().url()).pathname.split('/').at(-2) ?? '');
    return route.fulfill({
      status: 200,
      headers: CORS,
      contentType: 'application/json',
      body: JSON.stringify({
        robot_id: robotId,
        reported: {
          without_settings: false,
          axes: [
            { axis: 'speed_mps', value: 0.6, source: 'alarm_grade' },
            { axis: 'accel_mps2', value: 0.8, source: 'hardware' },
            { axis: 'decel_mps2', value: 1.2, source: 'site_tuning' },
            { axis: 'lateral_accel_mps2', value: 0.9, source: 'battery' },
          ],
        },
      }),
    });
  });
}

/**
 * Answers as a standby fleet does: its status read names the standby `phase`, and no console socket
 * opens, as a standby serves `/status` alone.
 */
export async function mockStandbyFleet(
  page: Page,
  phase: 'standby' | 'standby_incompatible' | 'standby_manual',
): Promise<void> {
  await page.route(fleetRoute('status$'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    return route.fulfill({
      status: 200,
      headers: CORS,
      contentType: 'application/json',
      body: JSON.stringify({
        epoch: 'e',
        handover_overdue: false,
        host: 'h',
        phase,
        version: '0',
        active_alarms: 0,
        ledger_stalled: false,
        estop_latched: false,
        serving_solution: null,
      }),
    });
  });
}

/**
 * Answers the console socket as a serving fleet does, a frame every tick, and the fleet's status
 * read with a serving run. A socket that went quiet after one frame would put the fleet's
 * no-answer line on every shot. The events ride the first frame only, so the timeline does not
 * repeat them. `robots` are the site's robots when the album shows the reference site, else the
 * four above.
 */
export async function mockFleet(page: Page, robots: MockRobot[] = ROBOTS): Promise<void> {
  const first = frame(robots);
  const next = { ...(JSON.parse(first) as object), events: [] };
  await page.routeWebSocket(FLEET_WS_URL, (ws) => {
    ws.send(first);
    const timer = setInterval(() => ws.send(JSON.stringify({ ...next, wall_time_ms: Date.now() })), 1_000);
    ws.onClose(() => clearInterval(timer));
  });
  await page.route(fleetRoute('status$'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    return route.fulfill({
      status: 200,
      headers: CORS,
      contentType: 'application/json',
      body: JSON.stringify({
        epoch: 'e',
        handover_overdue: false,
        host: 'h',
        phase: 'serving',
        version: '0',
        active_alarms: 2,
        ledger_stalled: false,
        estop_latched: false,
      }),
    });
  });
  // The fleet settings the gear on the rewind bar opens, at the fleet's defaults.
  const settings: Record<string, unknown> = {
    retention: {
      ops_history_retention_days: 30,
      rewind_retention_hours: 24,
      order_retention_days: 90,
      min_order_retention_days: 7,
      max_order_retention_days: 3650,
      default_order_retention_days: 90,
      boundary_kind: 'calendar-day',
      boundary_utc_offset_minutes: 540,
    },
    intake: {
      max_live_orders: null,
      applied_max_live_orders: 200,
      default_max_live_orders: 200,
      min_max_live_orders: 10,
      max_max_live_orders: 5000,
    },
    network: {
      off_graph_size_factor: 1.5,
      min_off_graph_size_factor: 0.5,
      max_off_graph_size_factor: 3,
      default_off_graph_size_factor: 1.5,
      off_graph_tolerance_m: 1,
      min_off_graph_tolerance_m: 0.3,
      max_off_graph_tolerance_m: 3,
      default_off_graph_tolerance_m: 1,
      world_swap_park_limit_m: 10,
      min_world_swap_park_limit_m: 1,
      max_world_swap_park_limit_m: 100,
      default_world_swap_park_limit_m: 10,
    },
    comms: {
      offline_after_secs: 10,
      min_offline_after_secs: 3,
      max_offline_after_secs: 300,
      default_offline_after_secs: 10,
      restart_claim_secs: 120,
      min_restart_claim_secs: 30,
      max_restart_claim_secs: 1800,
      default_restart_claim_secs: 120,
      danger_after_mins: 5,
      min_danger_after_mins: 1,
      max_danger_after_mins: 60,
      default_danger_after_mins: 5,
      new_place_wait_secs: 60,
      min_new_place_wait_secs: 30,
      max_new_place_wait_secs: 600,
      default_new_place_wait_secs: 60,
      weak_wifi_dbm: -75,
      min_weak_wifi_dbm: -90,
      max_weak_wifi_dbm: -50,
      default_weak_wifi_dbm: -75,
      weak_cellular_dbm: -110,
      min_weak_cellular_dbm: -130,
      max_weak_cellular_dbm: -80,
      default_weak_cellular_dbm: -110,
      weak_after_secs: 10,
      min_weak_after_secs: 3,
      max_weak_after_secs: 300,
      default_weak_after_secs: 10,
      link_drop_gap_secs: 3,
      min_link_drop_gap_secs: 2,
      max_link_drop_gap_secs: 300,
      default_link_drop_gap_secs: 3,
    },
    'sw-update': { timeout_mins: 20, min_timeout_mins: 5, max_timeout_mins: 240, default_timeout_mins: 20 },
    'drive-stall': { timeout_s: 30, min_timeout_s: 10, max_timeout_s: 600, default_timeout_s: 30 },
    'clock-tolerance': { warn_ms: 1000, error_ms: 5000, min_ms: 100, max_ms: 3_600_000, default_warn_ms: 1000, default_error_ms: 5000 },
    'layout-rollout': {
      take_limit_s: 120,
      min_take_limit_s: 30,
      max_take_limit_s: 900,
      default_take_limit_s: 120,
      fetches_at_once: 8,
      min_fetches_at_once: 1,
      max_fetches_at_once: 32,
      default_fetches_at_once: 8,
    },
  };
  await page.route(fleetRoute('config/(retention|intake|network|comms|sw-update|drive-stall|layout-rollout|clock-tolerance)$'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const name = new URL(route.request().url()).pathname.split('/').pop()!;
    return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(settings[name]) });
  });
  // The order record the analysis screen counts: a busy week, and the doubled window that holds the
  // week before, so every row has its change.
  await page.route(fleetRoute('orders/endings'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const days = Number(new URL(route.request().url()).searchParams.get('days')) || 7;
    return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(endings(days)) });
  });
}

/**
 * Answers `GET /orders/endings` as {@link mockFleet} does, but with the record reaching back only
 * `days`, so a window longer than that is no whole period. Routed after it, so it answers first.
 */
export async function mockEndingsHeldFor(page: Page, days: number): Promise<void> {
  const heldSince = Date.now() - days * 86_400_000;
  await page.route(fleetRoute('orders/endings'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const window = Number(new URL(route.request().url()).searchParams.get('days')) || 7;
    const body = { ...endings(window), held_since_ms: heldSince };
    return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(body) });
  });
}

/**
 * A tally shaped like `GET /orders/endings`, scaled by the window so a period and the doubled window
 * give a period before that differs from it.
 */
function endings(days: number) {
  const n = (weekly: number, growth: number) => Math.round(weekly * (days / 7) * (1 + growth * Math.log2(days / 7 + 1)));
  return {
    days,
    // The record reaches back past every window asked.
    held_since_ms: 0,
    acts: [
      { act: 'resumed', cause: 'task_failed', count: n(12, -0.2) },
      { act: 'settled', cause: 'task_failed', count: n(3, 0) },
      { act: 'redirected', cause: 'task_failed', count: n(1, 0) },
      { act: 'resumed', cause: 'emergency_stop', count: n(7, 0.3) },
      { act: 'settled', cause: 'circuit_breaker', count: n(2, 0.5) },
      { act: 'settled', cause: 'deadline_exceeded', count: n(1, -0.4) },
    ],
    endings: [
      { state: 'completed', orders: n(860, 0) },
      { state: 'failed', end_reason: 'task_failed', orders: n(11, 0.2) },
      { state: 'partially_completed', end_reason: 'task_failed', orders: n(3, 0) },
      { state: 'partially_completed', end_reason: 'settled_by_person', orders: n(5, -0.3) },
      { state: 'cancelled', end_reason: 'settled_by_person', orders: n(4, 0) },
      { state: 'failed', end_reason: 'emergency_stop', orders: n(2, 0.5) },
      { state: 'cancelled', end_reason: 'upstream_cancel', cancel_kind: 'before_start', orders: n(6, 0) },
      { state: 'deadline_exceeded', end_reason: 'deadline_exceeded', orders: n(1, 0) },
    ],
  };
}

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
  mode: string;
  battery: number;
}

/** The first robot is working with a Wi-Fi link; the second is the faulted one with the E-stop. */
const ROBOTS: MockRobot[] = [
  { id: '11111111-1111-1111-1111-111111111111', serial: 'E2E-AMR-001', x: 10, y: 20, theta: 0, status: 'Working', mode: 'Navigating', battery: 0.82 },
  { id: '22222222-2222-2222-2222-222222222222', serial: 'E2E-AMR-002', x: -5, y: 4, theta: 1.57, status: 'Fault', mode: 'Fault', battery: 0.31 },
  { id: '33333333-3333-3333-3333-333333333333', serial: 'E2E-AMR-003', x: 22, y: 8, theta: 3.14, status: 'Charging', mode: 'Charging', battery: 0.45 },
  { id: '44444444-4444-4444-4444-444444444444', serial: 'E2E-AMR-004', x: 4, y: 28, theta: -1.2, status: 'Ready', mode: 'Idle', battery: 0.93 },
];

/** The reference site the fleet screens show when its seed is in the e2e database. */
export const SITE_SOLUTION = 'secondary_battery_050';
const SITE_ROSTER = resolve(import.meta.dirname, '..', '..', 'storages', 'e2e', 'seeds', SITE_SOLUTION, 'roster.toml');

/**
 * The site's robots from the roster `seed_reference.py` writes (`# <serial> at <place>` above each
 * `[[robots]]` entry), standing where they start, or null when the seed is not there. States follow
 * the robot's place in the roster so every run draws the same floor: mostly working, some idle, a
 * few charging, and the second robot faulted.
 */
export function siteRobots(): MockRobot[] | null {
  if (!existsSync(SITE_ROSTER)) return null;
  const entry =
    /#\s*(\S+)\s+at\s+\S+\s*\r?\n\[\[robots\]\]\s*\r?\nid\s*=\s*"([^"]+)"[\s\S]*?start\s*=\s*\{\s*x\s*=\s*([-\d.e]+),\s*y\s*=\s*([-\d.e]+),\s*theta\s*=\s*([-\d.e]+)\s*\}/g;
  const robots = [...readFileSync(SITE_ROSTER, 'utf8').matchAll(entry)].map(([, serial, id, x, y, theta], i): MockRobot => {
    const state: Pick<MockRobot, 'status' | 'mode'> =
      i === 1
        ? { status: 'Fault', mode: 'Fault' }
        : i % 10 === 3
          ? { status: 'Charging', mode: 'Charging' }
          : i % 7 === 5
            ? { status: 'Ready', mode: 'Idle' }
            : { status: 'Working', mode: 'Navigating' };
    return { id, serial, x: Number(x), y: Number(y), theta: Number(theta), ...state, battery: 0.3 + ((i * 37) % 65) / 100 };
  });
  return robots.length > 1 ? robots : null;
}

function frame(robots: MockRobot[]): string {
  const working = robots.filter((r) => r.status === 'Working');
  return JSON.stringify({
    sim_time_ms: 4200,
    robots: robots.map((r) => ({
      robot_id: r.id,
      serial_number: r.serial,
      x: r.x,
      y: r.y,
      theta: r.theta,
      velocity: r.status === 'Working' ? 0.8 : 0,
      mode: r.mode,
      health: r.status === 'Fault' ? 'Critical' : 'Nominal',
      battery: r.battery,
      localized: true,
      current_task: r.status === 'Working' ? `m-${working.indexOf(r) + 1}` : null,
      status: r.status,
      route: [] as string[],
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
 * Answers the console socket with one frame and the fleet's status read with a serving run.
 * `robots` are the site's robots when the album shows the reference site, else the four above.
 */
export async function mockFleet(page: Page, robots: MockRobot[] = ROBOTS): Promise<void> {
  await page.routeWebSocket(FLEET_WS_URL, (ws) => {
    ws.send(frame(robots));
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
      boundary_kind: 'calendar-day',
      boundary_utc_offset_minutes: 540,
    },
    comms: {
      offline_after_secs: 10,
      min_offline_after_secs: 3,
      max_offline_after_secs: 300,
      default_offline_after_secs: 10,
      danger_after_mins: 5,
      min_danger_after_mins: 1,
      max_danger_after_mins: 60,
      default_danger_after_mins: 5,
    },
    'sw-update': { timeout_mins: 20, min_timeout_mins: 5, max_timeout_mins: 240, default_timeout_mins: 20 },
    'drive-stall': { timeout_s: 30, min_timeout_s: 10, max_timeout_s: 600, default_timeout_s: 30 },
  };
  await page.route(fleetRoute('config/(retention|comms|sw-update|drive-stall)$'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const name = new URL(route.request().url()).pathname.split('/').pop()!;
    return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(settings[name]) });
  });
}

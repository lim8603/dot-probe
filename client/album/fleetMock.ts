import type { Page } from '@playwright/test';
import { FLEET_WS_URL, fleetRoute } from '../e2e/helpers';

/**
 * A fleet the album can photograph without starting one: the console socket is answered with
 * one frame shaped like the live contract (`FleetUpdate`), and the fleet REST reads the console
 * makes alongside get small fixed answers.
 *
 * The frame is busy on purpose (several robots in different states, a running mission, standing
 * alarms), because an empty monitor hides the clutter the album is meant to show.
 */

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-headers': '*',
  'access-control-allow-methods': 'GET,POST,PUT,DELETE,OPTIONS',
};

const ROBOTS = [
  { id: '11111111-1111-1111-1111-111111111111', serial: 'E2E-AMR-001', x: 10, y: 20, theta: 0, status: 'Working', mode: 'Navigating', battery: 0.82 },
  { id: '22222222-2222-2222-2222-222222222222', serial: 'E2E-AMR-002', x: -5, y: 4, theta: 1.57, status: 'Fault', mode: 'Fault', battery: 0.31 },
  { id: '33333333-3333-3333-3333-333333333333', serial: 'E2E-AMR-003', x: 22, y: 8, theta: 3.14, status: 'Charging', mode: 'Charging', battery: 0.45 },
  { id: '44444444-4444-4444-4444-444444444444', serial: 'E2E-AMR-004', x: 4, y: 28, theta: -1.2, status: 'Ready', mode: 'Idle', battery: 0.93 },
];

function frame(): string {
  return JSON.stringify({
    sim_time_ms: 4200,
    robots: ROBOTS.map((r) => ({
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
      current_task: r.status === 'Working' ? 'm-1' : null,
      status: r.status,
      route: [] as string[],
      // The first robot reports its Wi-Fi link, so the popup's details name it; the rest report none.
      link:
        r === ROBOTS[0]
          ? { medium: 'wifi', signal_dbm: -62, quality_db: 28, band: 'ch36', retries: 3, failures: 0, attach_changes: 1 }
          : null,
    })),
    events: [
      { sim_time_ms: 4100, kind: 'MissionStarted', category: 'Mission', robot_id: ROBOTS[0].id, mission_id: 'm-1', order_id: null, severity: null, detail: null },
      { sim_time_ms: 4150, kind: 'AlarmRaised', category: 'Alarm', robot_id: ROBOTS[1].id, mission_id: null, order_id: null, severity: 'Critical', detail: 'E-STOP: operator button' },
    ],
    missions: [{ mission_id: 'm-1', state: 'Running', total_tasks: 4, completed_tasks: 1 }],
    zones: [],
    chargers: [],
    alarms: [
      { code: 'motor_overheat', grade: 'Warning', message: 'Motor temperature high on drive unit', raised_at_ms: 4100, recovery: 'Auto', source: ROBOTS[0].id },
      { code: 'estop_activated', grade: 'Emergency', message: 'Emergency stop latched', raised_at_ms: 4000, recovery: 'Manual', source: ROBOTS[1].id },
    ],
  });
}

/** Answers the console socket with one frame and the fleet's status read with a serving run. */
export async function mockFleet(page: Page): Promise<void> {
  await page.routeWebSocket(FLEET_WS_URL, (ws) => {
    ws.send(frame());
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

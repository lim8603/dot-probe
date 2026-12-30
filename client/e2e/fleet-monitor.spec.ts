import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { type APIRequestContext, type Locator, type Page } from '@playwright/test';
import {
  isKernelFile,
  apiToken,
  DOWN_FLEET_WS_URL,
  FLEET_WS_URL,
  fleetRoute,
  refuseDownFleet,
  showAsOperator,
  standInFleetInstall,
} from './helpers';
import { expect, forceDeletePath, test, type Cleanup } from './fixtures';
import { SEED } from './seed-data';
// UI copy is read from the bundle: hard-coding it would break the tests on every
// translation edit, which is not a regression. What is pinned instead is **keys and
// structure** (data-chip/data-stat/role). Locale parity itself is guarded by
// src/locales/locales.test.ts. Playwright's ESM loader requires attributes on JSON
// imports, so the files are read at runtime.
import { readFileSync } from 'node:fs';

const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/fleet.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/fleet.json');

const common = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/common.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/common.json');

const solutionKo = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/solution.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/solution.json');

/**
 * Monitor view E2E against the real server.
 *
 * This suite does not start a Fleet server (none runs at the e2e fleet address). It **intercepts the WS** and streams
 * frames shaped like the real contract (`FleetUpdate` in `servers/fleet/openapi.json`), so
 * the whole "server contract -> runtime guard -> store -> roster, timeline, map" path runs
 * in the browser without starting two servers.
 *
 * A frame that drifts from the server shape is dropped whole by the runtime guard
 * (`parseFleetUpdate`), so these tests also pin **that the frames pass the guard**.
 */

const WS_URL = FLEET_WS_URL;

const READY_ROBOT = {
  robot_id: '11111111-1111-1111-1111-111111111111',
  serial_number: 'E2E-AMR-001',
  x: 10,
  y: 20,
  theta: 0,
  velocity: 0.5,
  mode: 'Navigating',
  health: 'Nominal',
  battery: 0.82,
  localized: true,
  current_task: null,
  status: 'Ready',
  route: [] as string[],
};

const FAULT_ROBOT = {
  robot_id: '22222222-2222-2222-2222-222222222222',
  serial_number: 'E2E-AMR-002',
  x: -5,
  y: 4,
  theta: 1.57,
  velocity: 0,
  mode: 'Fault',
  health: 'Critical',
  battery: 0.31,
  localized: true,
  current_task: null,
  status: 'Fault',
  route: [] as string[],
};

function frame(overrides: Record<string, unknown> = {}) {
  return JSON.stringify({
    sim_time_ms: 4200,
    robots: [READY_ROBOT, FAULT_ROBOT],
    events: [
      {
        sim_time_ms: 4100,
        kind: 'MissionStarted',
        category: 'Mission',
        robot_id: null,
        mission_id: 'm-1',
        order_id: null,
        severity: null,
        detail: null,
      },
      {
        sim_time_ms: 4150,
        kind: 'AlarmRaised',
        category: 'Alarm',
        robot_id: FAULT_ROBOT.robot_id,
        mission_id: null,
        order_id: null,
        severity: 'Critical',
        detail: 'E-STOP: operator button',
      },
    ],
    missions: [{ mission_id: 'm-1', state: 'Running', total_tasks: 4, completed_tasks: 1 }],
    // Required by the contract: a rewind frame's orders are read as they are.
    orders: [],
    // Keep the server contract shape (zone occupancy and charger state lanes).
    zones: [],
    chargers: [],
    // Standing active alarm set (required by the contract). Empty by default; the
    // "active" filter tests fill it through overrides.
    alarms: [],
    ...overrides,
  });
}

/**
 * Two standing active alarms (ADR-054), shaped like `FleetUpdate.alarms`.
 * Different grades check the ordering (highest first); different recovery values check
 * the emphasis (Manual pill).
 */
const ACTIVE_ALARMS = [
  {
    code: 'motor_overheat',
    grade: 'Warning',
    message: 'Motor temperature high on drive unit',
    raised_at_ms: 4100,
    recovery: 'Auto',
    source: READY_ROBOT.robot_id,
  },
  {
    code: 'estop_activated',
    grade: 'Emergency',
    message: 'Emergency stop latched — operator button',
    raised_at_ms: 4000,
    recovery: 'Manual',
    source: FAULT_ROBOT.robot_id,
  },
];

/**
 * A robot's entry in the operations panel roster.
 *
 * Scoped to the panel because the KPI strip names robots too (lowest battery, stalls): a page-wide
 * text match picks the strip cell, which selects nothing.
 */
function rosterRow(page: Page, serial: string) {
  return page.getByRole('region', { name: ko.ops.title }).getByText(serial, { exact: true }).first();
}

/** Intercepts the WS and sends one frame on the first connection. */
async function mockFleetSocket(page: Page, payload: string | null) {
  await page.routeWebSocket(WS_URL, (ws) => {
    if (payload !== null) ws.send(payload);
  });
}

/**
 * Intercepts the WS and sends a frame every 200 ms, as a serving fleet does, while `speaking` says
 * so. A test that waits longer than the console's silence threshold needs this: a socket left quiet
 * reads as a fleet that stopped answering.
 */
async function tickingFleetSocket(page: Page, speaking: () => boolean = () => true) {
  await page.routeWebSocket(WS_URL, (ws) => {
    const timer = setInterval(() => {
      if (speaking()) ws.send(frame({ wall_time_ms: Date.now() }));
    }, 200);
    ws.onClose(() => clearInterval(timer));
  });
}

test('monitor view - a WS frame splits into roster, timeline and stats', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  await expect(page.getByRole('heading', { name: ko.title })).toBeVisible();
  // If the frame passed the guard the robot count shows (a dropped frame shows 0). The
  // status bar is the only place that shows the robot count.
  await expect(
    page.getByText(
      common.status.robots.replace('{{online}}', '2').replace('{{charging}}', '0'),
    ),
  ).toBeVisible();

  // The default filter (all) is the unified timeline; the client i18n builds the text from
  // kind. Scoped to the panel because the header strip states the same alarm: both are
  // correct, and a global selector could not tell which one passed.
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await expect(opsPanel.getByText(ko.event.MissionStarted)).toBeVisible();
  await expect(opsPanel.getByText(ko.event.AlarmRaised)).toBeVisible();
  await expect(opsPanel.getByText('E-STOP: operator button')).toBeVisible();

  // One unread alarm badge (only the alarm lane counts; mission events are not badged).
  // The app bar bell also uses a badge, so the selector stays scoped to the panel.
  await expect(opsPanel.locator('.MuiBadge-badge')).toHaveText('1');

  // Robot chip -> roster ("robots are state, not events").
  await page.locator('[data-chip="robot"]').click();
  const roster = page.getByRole('listbox', { name: ko.filter.robot });
  await expect(roster.getByRole('option')).toHaveCount(2);
  await expect(roster.getByText('E2E-AMR-001')).toBeVisible();
  await expect(roster.getByText(ko.status.Fault)).toBeVisible();

  // The stats row is rebuilt per filter; check with an item only the robot filter shows
  // (ready/fault overlap with roster chip text and would blur the check).
  await expect(page.getByText(ko.stats.charging, { exact: true })).toBeVisible();
});

test('monitor view - critical/warning/info count the alarms standing now, and open them', async ({ page }) => {
  // One Emergency and one Warning stand; the frame's events also carry a Critical raised earlier,
  // which is history, not a standing alarm.
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(frame({ alarms: ACTIVE_ALARMS }));
  });
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await page.locator('[data-chip="alarm"]').click();
  await expect(opsPanel.locator('[data-stat="active"]')).toContainText('2');
  await expect(opsPanel.locator('[data-stat="critical"]')).toContainText('1');
  await expect(opsPanel.locator('[data-stat="warning"]')).toContainText('1');
  await expect(opsPanel.locator('[data-stat="info"]')).toContainText('0');

  // A severity cell opens the standing alarms of that severity, as "active" opens all of them.
  await opsPanel.locator('[data-stat="warning"]').click();
  await expect(opsPanel.getByText(ACTIVE_ALARMS[0].message)).toBeVisible();
  await expect(opsPanel.getByText(ACTIVE_ALARMS[1].message)).toHaveCount(0);

  // Once they clear, the counts go back to zero: nothing accumulates.
  socket!.send(frame({ alarms: [] }));
  await expect(opsPanel.locator('[data-stat="critical"]')).toContainText('0');
  await expect(opsPanel.locator('[data-stat="warning"]')).toContainText('0');
});

test('monitor view - alarms from before connecting, or from while the connection was down, are on the list', async ({ page }) => {
  const start = Date.now();
  // The fleet's list as it stands at each read, newest first; the frames carry none of these.
  const row = (id: number, kind: string, detail: string) => ({
    id,
    wall_ms: start + id * 1000,
    sim_ms: 4200 + id * 1000,
    kind,
    category: 'Alarm',
    grade: 'Critical',
    robot_id: null,
    detail,
  });
  const before = [row(-50, 'AlarmCleared', 'BEFORE cleared'), row(-60, 'AlarmRaised', 'BEFORE raised')];
  let rows = before;
  await page.route('**/timeline/list**', (route) => {
    const headers = {
      'access-control-allow-origin': '*',
      'access-control-allow-headers': 'authorization',
      'access-control-allow-methods': 'GET, OPTIONS',
    };
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers });
    return route.fulfill({
      status: 200,
      headers,
      contentType: 'application/json',
      body: JSON.stringify({ window_from_ms: 0, window_to_ms: 1, rows, next_cursor: null }),
    });
  });
  // Frames of a recording are large, and connecting needs none.
  const windows: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes('/rewind/window')) windows.push(request.url());
  });
  let sockets = 0;
  let drop: (() => void) | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    sockets += 1;
    ws.send(frame({ wall_time_ms: start, events: [], alarms: ACTIVE_ALARMS }));
    drop = () => void ws.close();
  });
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await expect(opsPanel.getByText('BEFORE raised')).toBeVisible();
  await expect(opsPanel.getByText('BEFORE cleared')).toBeVisible();

  // One comes and goes while nothing is connected; what was read before stays.
  rows = [row(3, 'AlarmCleared', 'AWAY cleared'), row(2, 'AlarmRaised', 'AWAY raised'), ...before];
  drop!();
  await expect.poll(() => sockets, { timeout: 20_000 }).toBeGreaterThan(1);
  await expect(opsPanel.getByText('AWAY raised')).toBeVisible();
  await expect(opsPanel.getByText('AWAY cleared')).toBeVisible();
  await expect(opsPanel.getByText('BEFORE raised')).toHaveCount(1);

  // The ones still standing need no list: every frame carries them.
  await page.locator('[data-chip="alarm"]').click();
  await expect(opsPanel.locator('[data-stat="active"]')).toContainText('2');
  expect(windows).toEqual([]);
});

test('monitor view - the history says in words why an order or a mission ended, and keeps the line of one without a code', async ({
  page,
}) => {
  const now = Date.now();
  const row = (id: number, kind: string, detail: string, more: Record<string, unknown> = {}) => ({
    id,
    wall_ms: now - id * 60_000,
    sim_ms: 1_000_000 - id * 1000,
    kind,
    category: kind.startsWith('Order') ? 'Order' : 'Mission',
    grade: null,
    robot_id: null,
    detail,
    ...more,
  });
  const rows = [
    row(1, 'OrderFailed', 'all missions failed', { end_reason: 'payload_mismatch' }),
    row(2, 'OrderCancelled', 'InFlight', { end_reason: 'upstream_cancel' }),
    row(3, 'MissionFailed', 'Move R-1 → P-4 — settled by a person', {
      code: 'move_robot',
      params: { robot: 'R-1', destination: 'P-4', error: 'settled by a person' },
      end_reason: 'emergency_stop',
    }),
    row(4, 'OrderFailed', 'recorded before the codes'),
    row(5, 'OrderFailed', 'a reason of next year', { end_reason: 'next_year' }),
  ];
  await page.route('**/timeline/list**', (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill({ status: 204, headers: CORS })
      : route.fulfill({
          status: 200,
          headers: CORS,
          contentType: 'application/json',
          body: JSON.stringify({ window_from_ms: 0, window_to_ms: 1, rows, next_cursor: null }),
        }),
  );
  await mockFleetSocket(page, frame({ wall_time_ms: now, events: [], alarms: [] }));
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  const causes = ko.held.causes;
  const said = ops.getByText(causes.payload_mismatch, { exact: true });
  await expect(said).toBeVisible();
  // The server's own line stays within reach.
  await expect(said).toHaveAttribute('title', `${causes.payload_mismatch}\nall missions failed`);
  await expect(ops.getByText(`${causes.upstream_cancel} · ${ko.cancelReached.InFlight}`)).toBeVisible();
  await expect(ops.getByText(`이동 R-1 → P-4 — ${causes.emergency_stop}`)).toBeVisible();
  await expect(ops.getByText('recorded before the codes')).toBeVisible();
  await expect(ops.getByText('a reason of next year')).toBeVisible();
});

test('monitor view - "load more" pulls earlier records from the server', async ({ page }) => {
  const row = (detail: string, sim: number) => ({
    id: sim,
    wall_ms: sim,
    sim_ms: sim,
    kind: 'AlarmRaised',
    category: 'Alarm',
    grade: 'Warning',
    robot_id: null,
    detail,
  });
  await page.route('**/timeline/list**', (route) => {
    if (route.request().method() === 'OPTIONS') {
      return route.fulfill({
        status: 204,
        headers: {
          'access-control-allow-origin': '*',
          'access-control-allow-headers': 'authorization',
          'access-control-allow-methods': 'GET, OPTIONS',
        },
      });
    }
    const cursor = new URL(route.request().url()).searchParams.get('cursor');
    // First page (automatic on connect) leaves a cursor; the second page (load more) exhausts it.
    const body = cursor
      ? { window_from_ms: 0, window_to_ms: 1, rows: [row('OLDER page two', 1000)], next_cursor: null }
      : { window_from_ms: 0, window_to_ms: 1, rows: [row('OLDER page one', 3000)], next_cursor: 55 };
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify(body),
    });
  });
  await mockFleetSocket(page, frame({ events: [] })); // no live events — feed is server-only
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  // The first page is loaded automatically on connect.
  await expect(opsPanel.getByText('OLDER page one')).toBeVisible();
  // "Load more" continues into earlier records: the second page is appended and the button disappears (exhausted).
  const more = opsPanel.locator('[data-ops-load-more]');
  await expect(more).toBeVisible();
  await more.click();
  await expect(opsPanel.getByText('OLDER page two')).toBeVisible();
  await expect(more).toHaveCount(0);
});

test('monitor view - a connection with more events than the list holds leaves none out of reach', async ({ page }) => {
  const start = Date.now();
  const COUNT = 1000;
  const at = (n: number) => ({ sim_ms: 10_000 + n, wall_ms: start + n });
  // The fleet's own list, by row id: one record of before, then every event of the connection.
  let ids = 1;
  const row = (id: number) => ({
    id,
    ...at(id),
    kind: 'AlarmRaised',
    category: 'Alarm',
    grade: 'Warning',
    robot_id: null,
    detail: `EVENT ${id}.`,
  });
  const asked: string[] = [];
  await page.route('**/timeline/list**', (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const query = new URL(route.request().url()).searchParams;
    asked.push(query.get('cursor') ?? 'newest');
    const limit = Number(query.get('limit'));
    const top = query.has('cursor') ? Number(query.get('cursor')) - 1 : ids;
    const rows = Array.from({ length: Math.min(limit, top) }, (_, i) => row(top - i));
    const body = { window_from_ms: 0, window_to_ms: 1, rows, next_cursor: rows.length === limit ? rows[limit - 1].id : null };
    return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(body) });
  });
  let say: ((text: string) => void) | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    say = (text) => ws.send(text);
    ws.send(frame({ wall_time_ms: start, events: [] }));
  });
  await page.goto('/fleet');
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await expect(opsPanel.getByText('EVENT 1.')).toBeVisible();
  const more = opsPanel.locator('[data-ops-load-more]');
  await expect(more).toHaveCount(0);

  ids = COUNT;
  for (let from = 2; from <= COUNT; from += 100) {
    const events = Array.from({ length: Math.min(100, COUNT - from + 1) }, (_, i) => {
      const e = row(from + i);
      return { ...e, sim_time_ms: e.sim_ms, severity: e.grade, mission_id: null, order_id: null };
    });
    say!(frame({ wall_time_ms: start + from, events }));
  }
  await expect(opsPanel.getByText(`EVENT ${COUNT}.`)).toBeVisible();
  // The oldest were let go of, and the list says there is more.
  await expect(more).toBeVisible();
  await expect(opsPanel.getByText('EVENT 1.')).toHaveCount(0);
  asked.length = 0;

  // One press reads past what is held; pressed on to the end, every event is there once.
  await more.click();
  await expect(more).toHaveText(ko.control.loadMore);
  expect(asked[0]).toBe('newest');
  expect(asked.length).toBeGreaterThan(1);
  while ((await more.count()) > 0) {
    const reads = asked.length;
    await more.click();
    await expect.poll(() => asked.length).toBeGreaterThan(reads);
    await expect(opsPanel.getByText(ko.control.loadingMore)).toHaveCount(0);
  }
  const shown = await opsPanel.getByText(/EVENT \d+\./).allTextContents();
  const listed = shown.map((text) => Number(/EVENT (\d+)\./.exec(text)![1]));
  expect(listed).toEqual(Array.from({ length: COUNT }, (_, i) => COUNT - i));
});

test("monitor view - today's records from an earlier fleet run stay below this run's events", async ({ page }) => {
  // This run started at 20:22 and is 4.2 s in; an earlier run went on for five hours and ended at
  // 17:42, so its row's sim time is far larger than anything this run has.
  const start = Date.UTC(2026, 10, 21, 11, 22);
  const earlier = {
    id: 1,
    wall_ms: Date.UTC(2026, 10, 21, 8, 42),
    sim_ms: 5 * 3_600_000,
    kind: 'AlarmRaised',
    category: 'Alarm',
    grade: 'Warning',
    robot_id: null,
    detail: 'EARLIER RUN alarm',
  };
  await page.route('**/timeline/list**', (route) => {
    if (route.request().method() === 'OPTIONS') {
      return route.fulfill({
        status: 204,
        headers: {
          'access-control-allow-origin': '*',
          'access-control-allow-headers': 'authorization',
          'access-control-allow-methods': 'GET, OPTIONS',
        },
      });
    }
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify({ window_from_ms: 0, window_to_ms: 1, rows: [earlier], next_cursor: null }),
    });
  });
  await mockFleetSocket(page, frame({ wall_time_ms: start + 4200 }));
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  const live = opsPanel.getByText('E-STOP: operator button');
  const old = opsPanel.getByText('EARLIER RUN alarm');
  await expect(live).toBeVisible();
  await expect(old).toBeVisible();
  const [liveBox, oldBox] = await Promise.all([live.boundingBox(), old.boundingBox()]);
  expect(liveBox!.y).toBeLessThan(oldBox!.y);
});

test('monitor view - the alarm tab "active" shows the standing active set', async ({ page }) => {
  await mockFleetSocket(page, frame({ alarms: ACTIVE_ALARMS }));
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  // Switching to the alarm tab rebuilds stats and filters as active, critical, warning and info.
  await page.locator('[data-chip="alarm"]').click();
  const activeStat = opsPanel.locator('[data-stat="active"]');
  await expect(activeStat).toContainText(ko.stats.active);
  await expect(activeStat).toContainText('2'); // two standing active alarms

  // Choosing "active" lists the standing active set, not timeline events.
  await activeStat.click();
  const list = opsPanel.getByRole('list', { name: ko.stats.active });
  const rows = list.getByRole('listitem');
  await expect(rows).toHaveCount(2);

  // Ordered by grade, highest first: Emergency, then Warning.
  await expect(rows.nth(0)).toContainText(ko.alarm.grade.Emergency);
  await expect(rows.nth(0)).toContainText('E2E-AMR-002');
  await expect(rows.nth(0)).toContainText('Emergency stop latched — operator button');
  await expect(rows.nth(1)).toContainText(ko.alarm.grade.Warning);

  // Recovery calls for action, so it is drawn differently: Manual pill vs grey Auto text.
  await expect(rows.nth(0)).toContainText(ko.alarm.recovery.Manual);
  await expect(rows.nth(1)).toContainText(ko.alarm.recovery.Auto);

  // Clicking a row selects that robot (map and roster follow).
  await rows.nth(0).click();
  await page.locator('[data-chip="robot"]').click();
  const selected = page.getByRole('option', { selected: true });
  await expect(selected).toContainText('E2E-AMR-002');
});

test('monitor view - robots stopped behind one another are one alarm row, which names whom they wait behind', async ({ page }) => {
  const robot = (n: number, status = 'Working') => ({
    ...WORKING_ROBOT,
    robot_id: `${n}0000000-0000-4000-8000-000000000000`,
    serial_number: `E2E-Q-${n}`,
    status,
  });
  const [front, second, third, fourth, alone, stopped] = [1, 2, 3, 4, 5, 6].map((n) => robot(n));
  const stalled = (who: { robot_id: string }, holder: { serial_number: string }, raised: number) => ({
    ...ACTIVE_ALARMS[0],
    code: 'robot_drive_stalled',
    source: who.robot_id,
    raised_at_ms: raised,
    params: { variant: 'traffic_node', limit_s: '30', nodes: 'n1', holders: holder.serial_number },
  });
  await mockFleetSocket(
    page,
    frame({
      robots: [front, second, third, fourth, alone, stopped],
      events: [],
      alarms: [
        { ...ACTIVE_ALARMS[0], source: alone.robot_id, raised_at_ms: 100 },
        // Two stand in its way, and the second named is the one with an alarm of its own.
        stalled(second, { serial_number: `${front.serial_number}, ${stopped.serial_number}` }, 1000),
        stalled(third, second, 2000),
        stalled(fourth, third, 3000),
        { ...ACTIVE_ALARMS[1], source: stopped.robot_id, raised_at_ms: 500 },
      ],
    }),
  );
  await page.goto('/fleet');
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await page.locator('[data-chip="alarm"]').click();
  const activeStat = opsPanel.locator('[data-stat="active"]');
  await activeStat.click();

  // Five alarms on three rows; the count stays the alarms'.
  await expect(activeStat).toContainText('5');
  const rows = opsPanel.getByRole('list', { name: ko.stats.active }).getByRole('listitem');
  await expect(rows).toHaveCount(3);
  const queue = opsPanel.locator('[data-alarm-queue]');
  await expect(queue).toContainText(ko.alarm.queue.behind.replace('{{count}}', '3'));
  // Both are named, the one with the alarm first, and why they wait is said in the row itself.
  const fronts = queue.locator('[data-alarm-queue-front]');
  await expect(fronts).toHaveCount(2);
  await expect(fronts.nth(0)).toContainText(stopped.serial_number);
  await expect(fronts.nth(0)).toContainText(ko.alarm.grade.Emergency);
  await expect(fronts.nth(1)).toContainText(ko.alarm.queue.frontNoAlarm);
  await expect(queue).toContainText('허가받았습니다');
  for (const waiting of [second, third, fourth]) {
    await expect(queue.getByRole('button', { name: waiting.serial_number, exact: true })).toBeVisible();
  }

  // A name goes to that robot, the row itself to the one at the front.
  await queue.getByRole('button', { name: third.serial_number, exact: true }).click();
  await expect(queue.getByRole('button', { name: third.serial_number, exact: true })).toHaveAttribute('aria-pressed', 'true');
  await queue.getByText(ko.alarm.queue.frontNoAlarm).click();
  await page.locator('[data-chip="robot"]').click();
  await expect(page.getByRole('option', { selected: true })).toContainText(stopped.serial_number);
});

test('monitor view - a one-off fact reads as noted and stands as no alarm', async ({ page }) => {
  const base = JSON.parse(frame({
    alarms: [
      {
        code: 'order_payload_held',
        grade: 'Warning',
        message: 'The robot of order MES-7 stopped while it may carry the payload',
        params: { order: 'MES-7' },
        raised_at_ms: 4100,
        recovery: 'Auto',
        origin: 'Control',
        source: '3f2a9c1e-0000-4000-8000-000000000007',
      },
    ],
  }));
  // The server files a fact nothing would clear outside the alarm lane, with no grade.
  base.events.push({
    sim_time_ms: 4180,
    kind: 'AlarmRaised',
    category: 'System',
    robot_id: 'fleet',
    mission_id: null,
    order_id: null,
    severity: null,
    origin: 'Control',
    detail: 'fleet_unclean_stop: the run before ended unclean',
    code: 'fleet_unclean_stop',
    params: { host: 'srv-a', started_at: '08:00' },
  });
  await mockFleetSocket(page, JSON.stringify(base));
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await expect(opsPanel.getByText(ko.event.AlarmNoted)).toBeVisible();
  // Still the one alarm of the base frame: the noted fact is not badged.
  await expect(opsPanel.locator('.MuiBadge-badge')).toHaveText('1');

  // The standing set names an order by the upstream's id, not a robot.
  await page.locator('[data-chip="alarm"]').click();
  await opsPanel.locator('[data-stat="active"]').click();
  const rows = opsPanel.getByRole('list', { name: ko.stats.active }).getByRole('listitem');
  await expect(rows).toHaveCount(1);
  await expect(rows.nth(0)).toContainText(ko.alarm.subject.order.replace('{{order}}', 'MES-7'));
});

test('monitor view - an alarm names a robot that is off the roster by its record, not by its id', async ({ page, request, cleanup }) => {
  // The records are read for a live solution.
  const { auth } = await seedLiveSolution(request, cleanup);
  const found = await request.get(`/api/v1/robot-instances?filter[serial_number]=${encodeURIComponent(SEED.robotSerial)}`, auth);
  const [absent] = ((await found.json()) as { items: Array<{ id: string }> }).items;
  const alarm = (code: string, n: number, params: Record<string, string>) => ({
    ...ACTIVE_ALARMS[0],
    code,
    grade: 'Warning',
    message: 'server words',
    params: { order: `MES-${n}`, robot: absent.id, ...params },
    source: `3f2a9c1e-0000-4000-8000-00000000000${n}`,
  });
  await mockFleetSocket(
    page,
    frame({
      events: [],
      alarms: [
        alarm('order_robot_absent', 1, {}),
        alarm('order_keeps_breaking_off', 2, { times: '3', reason: 'restored_unclaimed' }),
      ],
    }),
  );
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await page.locator('[data-chip="alarm"]').click();
  await ops.locator('[data-stat="active"]').click();
  const rows = ops.getByRole('list', { name: ko.stats.active }).getByRole('listitem');
  await expect(rows).toHaveCount(2);
  const said = (code: 'order_robot_absent' | 'order_keeps_breaking_off', order: string) =>
    ko.alarm.message[code]
      .replace('{{order}}', order)
      .replace('{{robot}}', SEED.robotSerial)
      .replace('{{times}}', '3')
      .replace('{{reason}}', ko.held.causes.restored_unclaimed);
  await expect(rows.filter({ hasText: said('order_robot_absent', 'MES-1') })).toHaveCount(1);
  await expect(rows.filter({ hasText: said('order_keeps_breaking_off', 'MES-2') })).toHaveCount(1);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/robot-absent.png` });
});

test('monitor view - no active alarms reads as "all clear"', async ({ page }) => {
  await mockFleetSocket(page, frame()); // alarms: [] by default
  await page.goto('/fleet');

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await page.locator('[data-chip="alarm"]').click();
  await expect(opsPanel.locator('[data-stat="active"]')).toContainText('0');
  await opsPanel.locator('[data-stat="active"]').click();
  // An empty list must read as "all clear", not "no data".
  await expect(opsPanel.getByText(ko.alarm.empty.title)).toBeVisible();
});

test('monitor view - a deep link selects the robot by id, and a later pick stands', async ({ page }) => {
  // The linked robot drives, so every frame changes it.
  let linkedPresent = true;
  await page.routeWebSocket(WS_URL, (ws) => {
    let tick = 0;
    const timer = setInterval(() => {
      tick += 1;
      const driving = { ...READY_ROBOT, x: READY_ROBOT.x + tick * 0.1 };
      const robots = linkedPresent ? [driving, FAULT_ROBOT] : [FAULT_ROBOT];
      ws.send(frame({ sim_time_ms: 4200 + tick * 200, wall_time_ms: Date.now(), robots }));
    }, 200);
    ws.onClose(() => clearInterval(timer));
  });
  await page.goto(`/fleet?robot=${READY_ROBOT.robot_id}`);

  await page.locator('[data-chip="robot"]').click();
  const selected = page.getByRole('option', { selected: true });
  await expect(selected).toHaveCount(1);
  await expect(selected).toContainText(READY_ROBOT.serial_number);

  // Frames keep coming; the link must not take the selection back.
  await page.getByRole('option').filter({ hasText: FAULT_ROBOT.serial_number }).click();
  await page.waitForTimeout(1_000);
  await expect(selected).toContainText(FAULT_ROBOT.serial_number);

  // Nor when the linked robot drops out of the frame and comes back.
  const linked = page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number });
  linkedPresent = false;
  await expect(linked).toHaveCount(0);
  linkedPresent = true;
  await expect(linked).toHaveCount(1);
  await page.waitForTimeout(500);
  await expect(selected).toContainText(FAULT_ROBOT.serial_number);
});

/**
 * Creates a live (promoted and running) solution over the API. The monitor map takes the
 * canvas path only with a live solution, so checking only the empty state would never run
 * the canvas render.
 */
async function seedLiveSolution(
  request: APIRequestContext,
  cleanup: Cleanup,
  equipments: unknown[] = [],
) {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };

  // This seed ends as a **promoted, running live solution**, which the public API cannot
  // delete. Register the names up front so the cleanup fixture reclaims them even if a
  // middle step fails.
  const mapName = 'e2e-live-bg';
  const name = 'e2e-live';
  cleanup.track('solutions', name);
  cleanup.track('maps', mapName);
  // Fixed names, so rows left by an earlier crashed run are reclaimed first.
  await cleanup.reclaim();

  const map = (await (
    await request.post('/api/v1/maps', { ...auth, data: { name: mapName } })
  ).json()) as { id: string };

  const dxf = await readFile(fileURLToPath(new URL('fixtures/site-plan.dxf', import.meta.url)));
  const staged = (await (
    await request.post('/api/v1/map-imports', {
      ...auth,
      multipart: { file: { name: 'site-plan.dxf', mimeType: 'application/dxf', buffer: dxf } },
    })
  ).json()) as { import_id: string; layers: Array<{ name: string }>; detected_unit_scale?: number };

  const job = (await (
    await request.post(`/api/v1/maps/${map.id}/versions`, {
      ...auth,
      data: {
        import_id: staged.import_id,
        source_filename: 'site-plan.dxf',
        layer_mapping: staged.layers.map((l) => ({ layer: l.name, semantic: 'drawing' })),
        crs: {
          unit_scale: staged.detected_unit_scale ?? 0.001,
          origin_x: 0,
          origin_y: 0,
          y_axis_down: false,
        },
      },
    })
  ).json()) as { id: string };

  // Publishing is 202 plus job polling (ADR-028).
  for (let i = 0; i < 60; i += 1) {
    const state = (await (
      await request.get(`/api/v1/maps/${map.id}/version-jobs/${job.id}`, auth)
    ).json()) as { status: string; map_version_id?: string };
    if (state.status === 'failed') throw new Error('background publish failed');
    if (state.map_version_id) break;
    await new Promise((resolve) => setTimeout(resolve, 500));
  }

  // Promotion builds the world pack (ADR-067); creation only pins the version just published.
  // A live solution needs a main fleet install of its own (ADR-082): one of the stand-in's,
  // not the demo solution's, which is another background's live fleet.
  const fleet = await standInFleetInstall(request, auth, 'e2e-stand-in-live');
  const solution = (await (
    await request.post('/api/v1/solutions', {
      ...auth,
      data: {
        name,
        map_id: map.id,
        environment_profile: 'LIVE',
        fleet_sw_instance_id: fleet,
      },
    })
  ).json()) as { id: string };

  // Layout Integrity checks the route graph is strongly connected: a two-way loop.
  await request.put(`/api/v1/solutions/${solution.id}/overlay`, {
    ...auth,
    data: {
      data: {
        zones: [
          { id: 'z1', name: '작업', taxonomy: 'work', polygon: [[1, 1], [5, 1], [5, 3], [1, 3]] },
        ],
        nodes: [
          { id: 'n1', label: 'P1', position: { x: 1.5, y: 1.5, theta: 0 }, constraints: [] },
          { id: 'n2', label: 'P2', position: { x: 8.5, y: 1.5, theta: 0 }, constraints: [] },
        ],
        links: [
          { id: 'l1', from: 'n1', to: 'n2' },
          { id: 'l1~r', from: 'n2', to: 'n1' },
        ],
        ports: [],
        equipments,
      },
    },
  });

  // The promotion gate blocks a solution with no robots; assign the one seeded demo robot.
  const units = (await (
    await request.get(
      `/api/v1/robot-instances?filter[serial_number]=${encodeURIComponent(SEED.robotSerial)}`,
      auth,
    )
  ).json()) as { items: Array<{ id: string; model_id: string }> };
  expect(units.items.length, 'seed demo robot').toBe(1);
  await request.put(`/api/v1/solutions/${solution.id}/robot-assignments`, {
    ...auth,
    data: { robot_assignments: [{ model_id: units.items[0].model_id, instances: [units.items[0].id] }] },
  });

  const promoted = (await (
    await request.post(`/api/v1/solutions/${solution.id}/promote`, {
      ...auth,
      data: { force_approved: false },
    })
  ).json()) as { promoted: boolean; gate?: { checks?: Array<{ key: string; status: string; detail?: string | null }> } };
  // Name the failing check when blocked; otherwise the solution silently stays a draft and the selectors come up empty.
  const failed = (promoted.gate?.checks ?? [])
    .filter((c) => c.status === 'failed')
    .map((c) => `${c.key}: ${c.detail ?? ''}`)
    .join(' / ');
  expect(promoted.promoted, `promotion gate failed: ${failed}`).toBe(true);
  // A start refused (another solution on its fleet, say) would leave a live solution that is
  // not running, which the selector does not offer.
  const started = await request.post(`/api/v1/solutions/${solution.id}/start`, auth);
  expect(started.ok(), `start: ${await started.text()}`).toBeTruthy();

  return { name, solutionId: solution.id, mapId: map.id, auth };
}

// ── Operations overrides (ADR-068) ─────────────────────────────────────
//
// "Enabled" is **the only property that changes in real time on a live solution**. The four tests below pin:
// (1) the screen states what is off (in text; shapes are inside the canvas, not the DOM)
// (2) only managers and above toggle it; an operator sees it disabled with a reason
// (3) clearing returns to the design value (no separate verb)
// (4) the "off now" badge is quiet normally and counts when something is off

/** Picks the live solution in the selector so the map shows it. */
async function pickLive(page: Page, name: string) {
  const selector = page.getByRole('combobox');
  await expect(selector).not.toHaveValue('');
  await selector.click();
  await page.getByRole('option', { name }).click();
  await expect(selector).toHaveValue(name);
}

test('monitor - the selector says live or simulation to assistive technology too', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await pickLive(page, live.name);

  // The pill is drawn for the eye; the closed field and each row still say the lifecycle in words.
  const selector = page.getByRole('combobox');
  await expect(selector).toHaveAccessibleDescription('라이브');
  await selector.click();
  await expect(page.getByRole('option', { name: new RegExp(`${live.name}.*라이브`) })).toBeVisible();
});

test('monitor - the "off now" badge stays quiet normally and counts once something is off', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await pickLive(page, live.name);

  // With nothing off the badge stays quiet as "design values". It is not removed because
  // that state is itself a fact the user needs.
  const badge = page.locator('[data-off-badge]');
  await expect(badge).toHaveAttribute('data-off-badge', '0');
  await expect(badge).toContainText(ko.override.offListEmpty);

  // One override set on the server is counted on screen.
  await request.put(`/api/v1/solutions/${live.solutionId}/overrides/link/l1`, {
    ...live.auth,
    data: { enabled: false, reason: '레일 교체' },
  });
  await page.reload();
  await pickLive(page, live.name);
  await expect(badge).toHaveAttribute('data-off-badge', '1');

  // The list states kind, name, reason, who and when; this is where "temporary" is said.
  await badge.click();
  const row = page.getByRole('listitem').filter({ hasText: '레일 교체' });
  await expect(row).toBeVisible();
  await expect(row).toContainText(ko.override.kind.link);

  // A switched-off link says what happens to robots already sent over it. The row's name opens it.
  await row.getByRole('button', { name: 'P1 → P2' }).click();
  const popup = page.locator('[data-object-popup="link"]');
  await expect(popup.locator('[data-link-off-note]')).toHaveText(ko.override.linkNote);
});

test('monitor - the "off now" badge says when Fleet has not applied the saved overrides yet', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  // The server's delivery state, flipped by the test: Fleet out of reach, then caught up.
  let delivery: Record<string, unknown> = {
    pending: true,
    failure: 'unreachable',
    attempted_at: '2026-10-03T00:00:00Z',
  };
  // One read can be made to fail, as a server that stumbles once while Fleet is behind.
  let failNextRead = false;
  let deliveryReads = 0;
  await page.route('**/overrides/delivery', (route) => {
    deliveryReads += 1;
    if (failNextRead) {
      failNextRead = false;
      return route.fulfill({ status: 500, json: { error: 'internal', message: 'stumbled' } });
    }
    return route.fulfill({ json: delivery });
  });
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await pickLive(page, live.name);

  // Behind is said in words on the badge, not by colour alone.
  const badge = page.locator('[data-off-badge]');
  await expect(badge).toHaveAttribute('data-off-behind', '');
  await expect(badge).toContainText(ko.override.delivery.pill);

  // The list names why and that it is sent again.
  await badge.click();
  const notice = page.locator('[data-off-delivery]');
  await expect(notice).toContainText(ko.override.delivery.title);
  await expect(notice).toContainText(ko.override.delivery.unreachable);
  await page.keyboard.press('Escape');

  // A failed read never looks applied: the badge says delivery is unknown and keeps reading, and
  // the next answer brings the reason back.
  const readsBefore = deliveryReads;
  failNextRead = true;
  await expect(badge).toHaveAttribute('data-off-delivery-unknown', '', { timeout: 10_000 });
  await expect(badge).toHaveAttribute('data-off-behind', '');
  await expect(badge).toContainText(ko.override.delivery.unknownPill);
  await expect(badge).not.toHaveAttribute('data-off-delivery-unknown', '', { timeout: 10_000 });
  await expect(badge).toHaveAttribute('data-off-behind', '');
  await expect(badge).toContainText(ko.override.delivery.pill);
  expect(deliveryReads).toBeGreaterThanOrEqual(readsBefore + 2);

  // Fleet catches up: the badge re-reads while behind and goes quiet without a reload.
  delivery = { pending: false, failure: null, attempted_at: '2026-10-03T00:00:05Z' };
  await expect(badge).not.toHaveAttribute('data-off-behind', '', { timeout: 10_000 });
  await expect(badge).not.toContainText(ko.override.delivery.pill);
});

test('monitor - selecting an object shows the "enabled" card and clearing returns to the design value', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  // Set it on the server first and pick from the list instead of hitting canvas pixels (this
  // also checks that the list is read paired with the object on the map).
  await request.put(`/api/v1/solutions/${live.solutionId}/overrides/zone/z1`, {
    ...live.auth,
    data: { enabled: false, reason: '바닥 공사' },
  });
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-off-badge]').click();
  await page.getByRole('listitem').filter({ hasText: '바닥 공사' }).getByText('작업').click();

  // The popup belongs to that zone and its header states it is off (not by colour alone).
  const popup = page.locator('[data-object-popup="zone"]');
  await expect(popup).toBeVisible();
  await expect(popup.locator('[data-object-off]')).toHaveText(ko.map.disabledTag);
  await expect(popup).toContainText(ko.override.off);
  // Who and when appear.
  await expect(popup.locator('[data-override-who]')).toBeVisible();

  // "Revert to design value" = delete the override, which is why there is no separate revert verb.
  await popup.locator('[data-override-revert]').click();
  await expect(popup.locator('[data-object-off]')).toHaveCount(0);
  await expect(page.locator('[data-off-badge]')).toHaveAttribute('data-off-badge', '0');
});

/**
 * Operator seat: **reads** what is off but cannot toggle it (ADR-068; the same boundary
 * as the server's `require_override_write`).
 *
 * User delete is a soft delete, so the public path never removes the row; the id is kept
 * and the user is force-deleted.
 */
test.describe('monitor - override RBAC', () => {
  // Inheriting the admin storageState makes `/login` redirect as an already signed-in session,
  // so the form never appears. The `request` fixture gets its own token regardless, so seeding
  // still runs as admin.
  test.use({ storageState: { cookies: [], origins: [] } });

  const pendingUsers: string[] = [];

  test.afterEach(async ({ request }) => {
    if (pendingUsers.length === 0) return;
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };
    while (pendingUsers.length > 0) {
      const id = pendingUsers.pop()!;
      const res = await request.delete(forceDeletePath('users', id), auth);
      expect(res.ok(), `teardown user (${res.status()})`).toBeTruthy();
    }
  });

  test('an operator reads what is off but cannot toggle it', async ({ page, request, cleanup }) => {
    const live = await seedLiveSolution(request, cleanup);
    await request.put(`/api/v1/solutions/${live.solutionId}/overrides/zone/z1`, {
      ...live.auth,
      data: { enabled: false, reason: '바닥 공사' },
    });

    // An `e2e-` prefix per suite avoids clashing with reserved usernames.
    const seat = { username: 'e2e-fleet-op', password: 'e2e-fleet-op-pw-1' };
    const userRes = await request.post('/api/v1/users', {
      ...live.auth,
      data: { username: seat.username, password: seat.password, role: 'Operator' },
    });
    expect(userRes.ok(), `operator seed (${userRes.status()})`).toBeTruthy();
    pendingUsers.push(((await userRes.json()) as { id: string }).id);

    await page.goto('/login');
    await page.getByLabel('아이디').fill(seat.username);
    await page.getByLabel('비밀번호', { exact: true }).fill(seat.password);
    await page.getByRole('button', { name: '로그인', exact: true }).click();
    // Wait until login **finishes**; a `goto` right away navigates before the redirect and
    // stays on the login form.
    await page.waitForURL('**/fleet');

    await mockFleetSocket(page, frame());
    await page.goto('/fleet');
    await pickLive(page, live.name);

    // Reading is not restricted: an operator also needs to know what is off.
    const badge = page.locator('[data-off-badge]');
    await expect(badge).toHaveAttribute('data-off-badge', '1');
    await badge.click();
    const row = page.getByRole('listitem').filter({ hasText: '바닥 공사' });
    await expect(row).toBeVisible();
    // The row has no "revert"; what is blocked is the action.
    await expect(row.getByRole('button', { name: ko.override.revert })).toHaveCount(0);

    await row.getByText('작업').click();
    const popup = page.locator('[data-object-popup="zone"]');
    await expect(popup).toBeVisible();
    // **Visible but disabled, with the reason in text**; a tooltip alone is only read on hover.
    await expect(popup.getByRole('switch')).toBeDisabled();
    await expect(popup.locator('[data-override-blocked]')).toHaveText(ko.override.needManager);
    await expect(popup.locator('[data-override-revert]')).toHaveCount(0);

    // The server enforces the same boundary.
    const login = await request.post('/api/v1/auth/login', {
      data: { username: seat.username, password: seat.password },
    });
    const token = ((await login.json()) as { access_token: string }).access_token;
    const denied = await request.put(
      `/api/v1/solutions/${live.solutionId}/overrides/zone/z1`,
      { headers: { authorization: `Bearer ${token}` }, data: { enabled: true } },
    );
    expect(denied.status()).toBe(403);
  });
});

test('monitor - a robot renamed while selected keeps its popup, and its switch still turns that robot off', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const units = (await (
    await request.get(`/api/v1/robot-instances?filter[serial_number]=${encodeURIComponent(SEED.robotSerial)}`, live.auth)
  ).json()) as { items: Array<{ id: string }> };
  const placed = { ...READY_ROBOT, ...BELOW_MIDDLE, robot_id: units.items[0].id, serial_number: SEED.robotSerial };
  let send: ((payload: string) => void) | undefined;
  await page.routeWebSocket(WS_URL, (ws) => {
    send = (payload) => ws.send(payload);
    ws.send(frame({ robots: [placed] }));
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: placed.serial_number }).click();
  const head = page.locator('[data-popup-head]');
  await expect(head).toContainText(placed.serial_number);

  // Only the frame carries the new name: the records on screen were read before the rename.
  send?.(frame({ sim_time_ms: 4400, robots: [{ ...placed, serial_number: 'E2E-RENAMED' }] }));
  await expect(head).toContainText('E2E-RENAMED');

  await page.locator('[data-popup-details]').click();
  await page.getByRole('switch', { name: ko.override.use }).click();
  const badge = page.locator('[data-off-badge]');
  await expect(badge).toHaveAttribute('data-off-badge', '1');
  const rows = (await (
    await request.get(`/api/v1/solutions/${live.solutionId}/overrides`, live.auth)
  ).json()) as Array<{ kind: string; object_id: string; enabled: boolean }>;
  expect(rows).toMatchObject([{ kind: 'robot', object_id: placed.robot_id, enabled: false }]);

  // The list names the robot as the screen does now, and picking it opens its popup again.
  await page.getByRole('button', { name: ko.popup.close }).click();
  await expect(head).toHaveCount(0);
  await badge.click();
  await page.getByRole('listitem').getByRole('button', { name: 'E2E-RENAMED' }).click();
  await expect(head).toContainText('E2E-RENAMED');
});

test('monitor - switching off a robot that is not in master data says why it was refused', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...BELOW_MIDDLE, serial_number: null }] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  // Without a serial the robot goes by the head of its id.
  await page.getByRole('option').filter({ hasText: READY_ROBOT.robot_id.slice(0, 8) }).click();
  await page.locator('[data-popup-details]').click();

  await page.getByRole('switch', { name: ko.override.use }).click();
  await expect(page.getByText(ko.override.robotNotRegistered)).toBeVisible();
  await expect(page.getByRole('switch', { name: ko.override.use })).toBeChecked();
});

test('monitor - a disabled robot stays listed with an "unavailable" chip beside its status', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(
    page,
    // The frame carries the effective value: the server decides and the screen reads it.
    // `frame()` returns a JSON **string**, so the robot is built by hand.
    frame({
      robots: [{ ...READY_ROBOT, status: 'Working', current_task: 't-1', enabled: false }],
    }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();

  // It does **not replace** the status: a robot disabled mid-task still carries what it holds,
  // so `Working` and unavailable are true at the same time.
  await expect(page.locator('[data-robot-unavailable]')).toHaveText(ko.override.unavailable);
  await expect(page.getByText(ko.status.Working).first()).toBeVisible();
  // It is also stated in text beside the switch, in the popup's folded details, so disabled is not
  // read as stopped.
  await page.locator('[data-popup-details]').click();
  await expect(page.locator('[data-robot-off-note]')).toHaveText(ko.override.robotNote);
});

/**
 * A pose at the middle of the seeded site: the view keeps to the site, so a popup anchored on a robot
 * off the site could never be panned into view.
 */
const INSIDE_SITE = { x: 5, y: 3 };
/**
 * A pose below the middle of the seeded site: the popup then attaches above the robot, and it is
 * taller than the room there, so its head is in view only once the map pans for it.
 */
const BELOW_MIDDLE = { x: 5, y: 2 };

/** The fleet's standing mismatch on a robot whose sensor reads none where it remembers a payload. */
const PAYLOAD_MISSING_ALARM = {
  code: 'robot_payload_mismatch',
  grade: 'Warning',
  message: 'payload mismatch',
  raised_at_ms: 4100,
  recovery: 'None',
  source: READY_ROBOT.robot_id,
  params: { variant: 'missing' },
};

/**
 * Answers `POST /robots/{id}/payload` with `status` and returns the bodies the popup sent. A 409 names
 * the robot's work as `reason`, as the fleet does.
 */
async function stubPayloadSettle(page: Page, status: number, reason = 'under_way'): Promise<unknown[]> {
  const posts: unknown[] = [];
  await page.route(`**/robots/${READY_ROBOT.robot_id}/payload`, async (route) => {
    const cors = {
      'access-control-allow-origin': '*',
      'access-control-allow-methods': 'POST, OPTIONS',
      'access-control-allow-headers': 'authorization, content-type',
    };
    if (route.request().method() === 'OPTIONS') {
      await route.fulfill({ status: 204, headers: cors });
      return;
    }
    posts.push(route.request().postDataJSON());
    await route.fulfill({
      status,
      headers: { ...cors, 'content-type': 'application/json' },
      body: JSON.stringify(status === 200 ? { aboard: false } : { error: 'busy', reason_code: reason }),
    });
  });
  return posts;
}

test('monitor - a payload mismatch shows memory and sensor, and a refused settlement points to the work', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const posts = await stubPayloadSettle(page, 409);
  await mockFleetSocket(
    page,
    frame({
      robots: [{ ...READY_ROBOT, ...INSIDE_SITE, payload_aboard: true, load: false }],
      alarms: [PAYLOAD_MISSING_ALARM],
    }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-chip="robot"]').click();
  const row = page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number });
  await expect(row.locator('[data-payload-chip="mismatch"]')).toHaveText(ko.payload.mismatchChip);
  await row.click();

  const section = page.locator('[data-popup-payload="missing"]');
  await expect(section.locator('[data-payload-memory]')).toHaveText(ko.payload.aboard);
  await expect(section.locator('[data-payload-sensor]')).toHaveText(ko.payload.empty);
  await expect(section).toContainText(ko.payload.missingLine);

  await section.locator('[data-payload-confirm="empty"]').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.locator('[data-payload-change]')).toHaveText(`${ko.payload.aboard} → ${ko.payload.empty}`);
  await expect(dialog.locator('[data-payload-sensor-line]')).toHaveText(ko.payload.sensorClears);
  await dialog.getByRole('button', { name: ko.payload.confirm }).click();

  // A refusal is not a failure: the robot's own work says where its payload is.
  await expect(dialog.locator('[data-payload-busy]')).toHaveText(ko.payload.busyWork);
  await expect(dialog.getByRole('button', { name: ko.payload.goOrders })).toBeVisible();
  expect(posts).toEqual([{ aboard: false }]);
});

// The held list is polled and may be behind the fleet: a refusal follows the work the fleet names.
test('monitor - a refused settlement points to the hold the fleet names, ahead of the held list', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await stubPayloadSettle(page, 409, 'held');
  await mockFleetSocket(
    page,
    frame({
      robots: [{ ...READY_ROBOT, ...INSIDE_SITE, payload_aboard: true, load: false }],
      alarms: [PAYLOAD_MISSING_ALARM],
    }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  await page.locator('[data-popup-payload="missing"] [data-payload-confirm="empty"]').click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: ko.payload.confirm }).click();

  await expect(dialog.locator('[data-payload-busy]')).toHaveText(ko.payload.busyHeld);
  await expect(dialog.getByRole('button', { name: ko.payload.goHeld })).toBeVisible();
});

test('monitor - the popup details show the wireless link a robot reports, and none for a robot that reports none', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const link = { medium: 'cellular', signal_dbm: -95, quality_db: 12, rsrq_db: null, band: 'n78', retries: 4, failures: 1, attach_changes: 2 };
  const silent = { ...FAULT_ROBOT, x: 7, y: 2.5 };
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...BELOW_MIDDLE, link }, silent] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  await expect(page.locator('[data-popup-details]')).toContainText(ko.link.title);
  await page.locator('[data-popup-details]').click();
  const section = page.locator('[data-popup-link="cellular"]');
  await expect(section).toContainText(`${ko.link.medium.cellular} · -95 dBm`);
  await expect(section.locator('[data-link-row="quality"]')).toContainText('12 dB');
  // A value the robot could not read says so rather than leaving the row out.
  await expect(section.locator('[data-link-row="rsrq"]')).toContainText('—');
  await expect(section.locator('[data-link-row="band"]')).toContainText('n78');
  await expect(section.locator('[data-link-row="errors"]')).toContainText('4 · 1');
  await expect(section.locator('[data-link-row="moves"]')).toContainText('2');

  // With every section open the popup's content is taller than the map at this size. The popup is
  // held to the map and its middle scrolls, so its actions and its head, with the close button on
  // it, stay on the map where a press reaches them.
  const scroll = page.locator('[data-popup-scroll]');
  await expect
    .poll(() => scroll.evaluate((el) => el.scrollHeight > el.clientHeight))
    .toBe(true);
  await page.locator('[data-popup-follow]').click({ trial: true });
  await page.getByRole('button', { name: ko.popup.close }).click();
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: silent.serial_number }).click();
  await expect(page.locator('[data-popup-details]')).not.toContainText(ko.link.title);
  await expect(page.locator('[data-popup-link]')).toHaveCount(0);
});

test('monitor - a robot popup says the flow cap the fleet holds it to, a cap of zero as standing, and nothing without one', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const slowed = { ...READY_ROBOT, ...BELOW_MIDDLE, speed_cap_mps: 0.6 };
  const stood = { ...FAULT_ROBOT, x: 7, y: 2.5, speed_cap_mps: 0 };
  const free = { ...READY_ROBOT, robot_id: 'c0ffee00-0000-4000-8000-000000000003', serial_number: 'AMR-FREE', x: 3, y: 2.5, speed_cap_mps: null };
  await mockFleetSocket(page, frame({ robots: [slowed, stood, free] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);

  const pick = async (serial: string) => {
    await page.locator('[data-chip="robot"]').click();
    await page.getByRole('option').filter({ hasText: serial }).click();
  };
  const row = page.locator('[data-popup-speed-cap]');
  await pick(slowed.serial_number);
  await expect(row).toContainText(ko.popup.speedCap);
  await expect(row).toContainText('0.60 m/s');
  await page.getByRole('button', { name: ko.popup.close }).click();
  await pick(stood.serial_number);
  await expect(row).toContainText(ko.popup.speedCapStood);
  await page.getByRole('button', { name: ko.popup.close }).click();
  await pick(free.serial_number);
  await expect(page.locator('[data-popup-details]')).toBeVisible();
  await expect(row).toHaveCount(0);
});

test('monitor - a robot popup says item by item why the fleet gives it no new work and what it could not judge, folds an intake met where judged, confirms nothing an unknown reason leaves open and shows none without one', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const held = {
    ...READY_ROBOT,
    ...BELOW_MIDDLE,
    intake: {
      refused: ['emergency_stop', 'layout_mismatch'],
      missing_capabilities: ['lift'],
      not_judged: ['clock'],
      contract_version: 3,
    },
  };
  const clear = {
    ...READY_ROBOT,
    robot_id: 'c0ffee00-0000-4000-8000-000000000004',
    serial_number: 'AMR-CLEAR',
    x: 7,
    y: 2.5,
    intake: { refused: [], missing_capabilities: [], not_judged: [], contract_version: 3 },
  };
  const before = { ...READY_ROBOT, robot_id: 'c0ffee00-0000-4000-8000-000000000005', serial_number: 'AMR-OLD', x: 3, y: 2.5, intake: null };
  const working = {
    ...READY_ROBOT,
    robot_id: 'c0ffee00-0000-4000-8000-000000000006',
    serial_number: 'AMR-BUSY',
    x: 3,
    y: 3.5,
    intake: { refused: [], missing_capabilities: [], not_judged: ['payload'], contract_version: 3 },
  };
  const odd = {
    ...READY_ROBOT,
    robot_id: 'c0ffee00-0000-4000-8000-000000000008',
    serial_number: 'AMR-ODD',
    x: 5,
    y: 2.5,
    intake: { refused: ['battery_low'], missing_capabilities: [], not_judged: ['payload'], contract_version: 3 },
  };
  await mockFleetSocket(page, frame({ robots: [held, clear, before, working, odd] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);

  const pick = async (serial: string) => {
    await page.locator('[data-chip="robot"]').click();
    await page.getByRole('option').filter({ hasText: serial }).click();
  };

  // Held back: in view, every item listed, each unmet one with its reason.
  await pick(held.serial_number);
  const refused = page.locator('[data-popup-intake="refused"]');
  await expect(refused).toContainText(ko.intake.headline.refused);
  await expect(refused.locator('[data-intake-item]')).toHaveCount(6);
  await expect(refused.locator('[data-intake-item="robot"][data-intake-state="unmet"]')).toContainText(
    ko.intake.reason.emergency_stop,
  );
  await expect(refused.locator('[data-intake-item="layout"][data-intake-state="unmet"]')).toContainText(
    ko.intake.reason.layout_mismatch,
  );
  await expect(refused.locator('[data-intake-item="capabilities"][data-intake-state="unmet"]')).toContainText('lift');
  await expect(refused.locator('[data-intake-item="clock"][data-intake-state="notJudged"]')).toContainText(
    ko.intake.notJudgedWhy.clock,
  );
  await expect(refused.locator('[data-intake-item="payload"][data-intake-state="met"]')).toBeVisible();
  await expect(refused.locator('[data-intake-item="contract"]')).toContainText('판 3');
  await expect(page.locator('[data-popup-details]')).not.toContainText(ko.intake.title);
  await page.getByRole('button', { name: ko.popup.close }).click();

  // All met is a detail: folded in the details and behind its own header.
  await pick(clear.serial_number);
  await expect(page.locator('[data-popup-details]')).toContainText(ko.intake.title);
  await page.locator('[data-popup-details]').click();
  const met = page.locator('[data-popup-intake="met"]');
  await expect(met).toContainText(ko.intake.headline.met);
  await expect(met.locator('[data-intake-item]')).toHaveCount(0);
  await met.getByRole('button').click();
  await expect(met.locator('[data-intake-state="met"]')).toHaveCount(6);
  await page.getByRole('button', { name: ko.popup.close }).click();

  // Met where judged is not all met: the header says so, the section folds, the row says why.
  await pick(working.serial_number);
  await page.locator('[data-popup-details]').click();
  const unjudged = page.locator('[data-popup-intake="unjudged"]');
  await expect(unjudged).toContainText(ko.intake.headline.unjudged);
  await unjudged.getByRole('button').click();
  await expect(unjudged.locator('[data-intake-item="payload"][data-intake-state="notJudged"]')).toContainText(
    ko.intake.notJudgedWhy.payload,
  );
  await page.getByRole('button', { name: ko.popup.close }).click();

  // A reason this build cannot place may be any item's, the robot's too: nothing is drawn met.
  await pick(odd.serial_number);
  const oddIntake = page.locator('[data-popup-intake="refused"]');
  await expect(oddIntake.locator('[data-intake-unknown="battery_low"]')).toBeVisible();
  await expect(oddIntake.locator('[data-intake-item="robot"][data-intake-state="unconfirmed"]')).toBeVisible();
  await expect(oddIntake.locator('[data-intake-item="payload"][data-intake-state="notJudged"]')).toBeVisible();
  await expect(oddIntake.locator('[data-intake-state="met"]')).toHaveCount(0);
  await expect(oddIntake.locator('[data-intake-unconfirmed="unknownReason"]')).toHaveText(
    ko.intake.unconfirmedWhy.unknownReason,
  );
  await page.getByRole('button', { name: ko.popup.close }).click();

  // A frame without intake shows no section rather than a guess.
  await pick(before.serial_number);
  await expect(page.locator('[data-popup-details]')).not.toContainText(ko.intake.title);
  await expect(page.locator('[data-popup-intake]')).toHaveCount(0);
});

test('monitor - a robot popup names the kind its master data model gives, and none for a robot not in master data', async ({
  page,
  request,
  cleanup,
}) => {
  const model = 'e2e-kind-forklift';
  const serial = 'E2E-FL-001';
  // Tracked before the live seed, whose reclaim then clears what an earlier run left of these too.
  cleanup.track('robot-instances', serial);
  cleanup.track('robot-models', model);
  const live = await seedLiveSolution(request, cleanup);
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const created = await request.post('/api/v1/robot-models', {
    ...auth,
    data: { name: model, robot_kind: 'forklift' },
  });
  expect(created.status()).toBe(201);
  const { id } = (await created.json()) as { id: string };
  const instance = await request.post('/api/v1/robot-instances', {
    ...auth,
    data: { model_id: id, serial_number: serial },
  });
  expect(instance.status()).toBe(201);
  const { id: robotId } = (await instance.json()) as { id: string };

  const forklift = { ...READY_ROBOT, ...BELOW_MIDDLE, robot_id: robotId, serial_number: serial };
  const unregistered = { ...FAULT_ROBOT, x: 7, y: 2.5 };
  await mockFleetSocket(page, frame({ robots: [forklift, unregistered] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: serial }).click();
  await expect(page.locator('[data-popup-kind]')).toHaveText(solutionKo.robots.kind.forklift);
  await page.getByRole('button', { name: ko.popup.close }).click();

  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: unregistered.serial_number }).click();
  await expect(page.locator('[data-popup-details]')).toBeVisible();
  await expect(page.locator('[data-popup-kind]')).toHaveCount(0);
});

test('monitor - on a map too low for a popup head and actions, the popup scrolls whole and both stay reachable', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...BELOW_MIDDLE }] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  const close = page.getByRole('button', { name: ko.popup.close });
  await expect(close).toBeVisible();

  // The window shrinks under the open popup until the map is lower than the popup's head and
  // actions together. The head, with the close button, stays on the map; the actions are a scroll
  // away inside the popup rather than cut off.
  await page.setViewportSize({ width: 1280, height: 420 });
  const map = page.getByTestId('layout-canvas');
  await expect.poll(async () => (await map.boundingBox())?.height ?? 0).toBeLessThan(260);
  await expect
    .poll(async () => {
      const [mapBox, closeBox] = await Promise.all([map.boundingBox(), close.boundingBox()]);
      if (!mapBox || !closeBox) return false;
      return closeBox.y >= mapBox.y && closeBox.y + closeBox.height <= mapBox.y + mapBox.height;
    })
    .toBe(true);
  await page.locator('[data-popup-follow]').click({ trial: true });
  await close.click();
  await expect(close).toHaveCount(0);
});

test('monitor - a laden robot without a sensor is marked, and confirming the same side only records it', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const posts = await stubPayloadSettle(page, 200);
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...BELOW_MIDDLE, payload_aboard: true, load: null }] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-chip="robot"]').click();
  const row = page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number });
  await expect(row.locator('[data-payload-chip="laden"]')).toHaveText(ko.payload.ladenChip);
  await row.click();

  // A load that agrees is read on the dashboard; its memory, sensor and settling are in the details.
  await expect(page.locator('[data-popup-gauge="load"]')).toHaveText(ko.popup.loadAboard);
  await page.locator('[data-popup-details]').click();
  const section = page.locator('[data-popup-payload="laden"]');
  await expect(section.locator('[data-payload-sensor]')).toHaveText(ko.payload.noSensor);
  await section.locator('[data-payload-confirm="aboard"]').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.locator('[data-payload-change]')).toHaveText(
    ko.payload.unchanged.replace('{{value}}', ko.payload.aboard),
  );
  await expect(dialog.locator('[data-payload-sensor-line]')).toHaveText(ko.payload.sensorNone);
  await dialog.getByRole('button', { name: ko.payload.confirm }).click();
  await expect(dialog).toHaveCount(0);
  expect(posts).toEqual([{ aboard: true }]);

  // The popup's head, where its close button is, was panned into view with the rest of it.
  await page.getByRole('button', { name: ko.popup.close }).click();
  await expect(section).toHaveCount(0);

  // A person fits the map to the site again; the same robot shown again is a new popup and pans
  // into view again.
  await page.getByRole('button', { name: ko.map.fit }).click();
  await page.locator('[data-chip="robot"]').click();
  await row.click();
  await expect(page.locator('[data-popup-details="folded"]')).toBeVisible();
  const viewport = (await page.locator('.ol-viewport').first().boundingBox())!;
  await expect(async () => {
    const head = (await page.getByRole('button', { name: ko.popup.close }).boundingBox())!;
    expect(head.y).toBeGreaterThanOrEqual(viewport.y);
  }).toPass();
  await page.getByRole('button', { name: ko.popup.close }).click();
  await expect(section).toHaveCount(0);
});

test('monitor - the load cell reads what the fleet judges a working robot carries, and a pick in hand is not empty', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  let socket: { send(message: string): void } | null = null;
  // Work picked a payload up: the memory between orders is false, the fleet's judgement present.
  const working = { ...READY_ROBOT, ...BELOW_MIDDLE, payload_aboard: false, load: null };
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(frame({ robots: [{ ...working, carrying: 'present' }] }));
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();

  const cell = page.locator('[data-popup-gauge="load"]');
  await expect(cell).toHaveText(ko.popup.loadAboard);
  socket!.send(frame({ robots: [{ ...working, carrying: 'unknown' }] }));
  await expect(cell).toHaveText(ko.popup.loadHandling);
  socket!.send(frame({ robots: [{ ...working, carrying: 'absent' }] }));
  await expect(cell).toHaveText(ko.popup.loadEmpty);
});

test('monitor - a robot of several slots says which holds what, and a word is on the slot chosen or on all of them', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const posts = await stubPayloadSettle(page, 200);
  const slot = (name: string, carrying: string, more: object = {}) => ({
    slot: name,
    carrying,
    payload_aboard: carrying === 'present',
    load: null,
    payload_type: null,
    payload_id: null,
    ...more,
  });
  const robot = { ...READY_ROBOT, ...BELOW_MIDDLE, payload_aboard: true, carrying: 'present', load: null };
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(
      frame({
        robots: [
          {
            ...robot,
            deck: [
              slot('A1', 'present', { payload_type: 'pallet', payload_id: 'P-7', load: true }),
              slot('A2', 'absent', { load: false }),
              slot('B1', 'unknown', { load: true }),
              slot('B2', 'present', { payload_type: 'tray', load: false }),
            ],
          },
        ],
      }),
    );
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  const row = page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number });
  const chip = row.locator('[data-payload-chip="laden"]');
  await expect(chip).toHaveText(`${ko.payload.ladenChip} 2/4`);
  await row.click();

  // In view without opening the details: the slots that hold a payload or may, then the empty ones.
  const cell = page.locator('[data-popup-gauge="load"]');
  await expect(cell).toHaveText(ko.popup.loadSlots.replace('{{slots}}', '2/4'));
  const section = page.locator('[data-popup-payload="laden"]');
  const line = (name: string) => section.locator(`[data-deck-slot="${name}"]`);
  const says = (value: string) => ko.payload.deck.sensorSays.replace('{{value}}', value);
  await expect(section.locator('[data-deck-slot]')).toHaveCount(3);
  await expect(line('A1')).toHaveText(`A1${ko.payload.aboard}pallet · P-7`);
  await expect(line('B1')).toHaveText(`B1${ko.payload.deck.unknown}${says(ko.payload.aboard)}`);
  await expect(line('B2')).toHaveText(`B2${ko.payload.aboard}tray · ${says(ko.payload.empty)}`);
  await expect(section.locator('[data-deck-empty]')).toHaveText(ko.payload.deck.empty.replace('{{slots}}', 'A2'));
  await expect(section.locator('[data-deck-unplaced]')).toHaveCount(0);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/deck.png` });

  // One slot: which was looked at is asked first, with what is known of each beside it.
  const deckWords = ko.payload.deck;
  const dialog = page.getByRole('dialog');
  const of = (value: string) => dialog.locator(`[data-payload-of="${value}"]`);
  const answer = (value: string) => dialog.locator(`[data-payload-answer="${value}"]`);
  const confirm = dialog.getByRole('button', { name: ko.payload.confirm, exact: true });
  await expect(section.locator('[data-payload-confirm]')).toHaveText([deckWords.confirm]);
  await section.locator('[data-payload-confirm]').click();
  await expect(dialog.locator('[data-payload-of]')).toHaveCount(5);
  await expect(of('slot:A1')).toHaveText(`A1${ko.payload.aboard} · pallet · P-7`);
  await expect(of('slot:A2')).toHaveText(`A2${ko.payload.empty}`);
  await expect(of('slot:B1')).toHaveText(`B1${deckWords.unknown} · ${says(ko.payload.aboard)}`);
  await expect(dialog.locator('[data-payload-answer]')).toHaveCount(0);
  await expect(confirm).toBeDisabled();
  await of('slot:A1').click();
  await expect(dialog.getByText(deckWords.inSlot.replace('{{slot}}', 'A1'))).toBeVisible();
  await expect(confirm).toBeDisabled();
  await answer('empty').click();
  // The other payload stays aboard, and the slot's own sensor still reads one in it.
  await expect(dialog.locator('[data-payload-change]')).toHaveText(`${ko.payload.aboard} → ${ko.payload.empty}`);
  await expect(dialog.locator('[data-payload-after]')).toHaveText(ko.payload.afterAboard);
  await expect(dialog.locator('[data-payload-sensor-line]')).toHaveText(deckWords.sensorDiffers.replace('{{sensor}}', ko.payload.aboard));
  await expect(dialog.locator('[data-payload-deck-line]')).toHaveCount(0);
  // Against the sensor too it is the person's word that is taken.
  await expect(confirm).toBeEnabled();
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/slot-settle.png`, animations: 'disabled' });

  // The answer for one slot is none for another, nor for the whole robot, whose "none" is of every slot.
  await of('whole').click();
  await expect(confirm).toBeDisabled();
  await expect(answer('empty')).toHaveText(`${ko.payload.empty}${deckWords.wholeEmpty}`);
  await answer('empty').click();
  await expect(dialog.locator('[data-payload-deck-line]')).toHaveText(deckWords.emptiesAll.replace('{{n}}', '4'));
  await expect(dialog.locator('[data-payload-after]')).toHaveText(ko.payload.afterEmpty);
  await expect(dialog.locator('[data-payload-sensor-line]')).toHaveCount(0);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/deck-settle.png` });
  await confirm.click();
  await expect(dialog).toHaveCount(0);
  expect(posts).toEqual([{ aboard: false }]);

  await section.locator('[data-payload-confirm]').click();
  await expect(confirm).toBeDisabled();
  await of('slot:B1').click();
  await answer('aboard').click();
  await confirm.click();
  await expect(dialog).toHaveCount(0);
  expect(posts.slice(1)).toEqual([{ aboard: true, slot: 'B1' }]);

  // The last slot known to be laden, emptied: the robot takes any order only if no payload is aboard in
  // a slot nobody knows, which the frame says as it changes.
  const lastOne = { ...robot, deck: [slot('A1', 'present'), slot('A2', 'unknown')] };
  socket!.send(frame({ robots: [{ ...lastOne, payload_in_no_slot: true }] }));
  await expect(section.locator('[data-deck-unplaced]')).toHaveText(deckWords.unplaced);
  await section.locator('[data-payload-confirm]').click();
  await of('slot:A1').click();
  await answer('empty').click();
  await expect(dialog.locator('[data-payload-after]')).toHaveText(ko.payload.afterAboard);
  socket!.send(frame({ robots: [lastOne] }));
  await expect(dialog.locator('[data-payload-after]')).toHaveText(ko.payload.afterEmpty);
  await expect(section.locator('[data-deck-unplaced]')).toHaveCount(0);
  await confirm.click();
  await expect(dialog).toHaveCount(0);

  // A payload the fleet remembers in no slot is said to be aboard, and nowhere.
  socket!.send(frame({ robots: [{ ...robot, payload_in_no_slot: true, deck: [slot('A1', 'unknown'), slot('A2', 'unknown')] }] }));
  await expect(section.locator('[data-deck-unplaced]')).toHaveText(ko.payload.deck.unplaced);
  await expect(cell).toHaveText(ko.popup.loadAboard);
  await expect(chip).toHaveText(ko.payload.ladenChip);

  // Every slot empty is a detail again, and an unknown one without a memory reads as not known.
  const empty = { ...robot, payload_aboard: false, carrying: 'absent' };
  socket!.send(frame({ robots: [{ ...empty, deck: [slot('A1', 'absent'), slot('A2', 'absent')] }] }));
  await expect(cell).toHaveText(ko.popup.loadEmpty);
  await expect(page.locator('[data-popup-payload]')).toHaveCount(0);
  socket!.send(frame({ robots: [{ ...empty, carrying: 'unknown', deck: [slot('A1', 'unknown'), slot('A2', 'absent')] }] }));
  await expect(cell).toHaveText(ko.popup.loadUnknown);
  await expect(page.locator('[data-popup-payload="empty"] [data-deck-slot="A1"]')).toBeVisible();
});

test('monitor - a robot popup reads its drive limits once for the speed gauge, again only unfolded, and names what set each', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  let asked = 0;
  await page.route(`**/robots/${READY_ROBOT.robot_id}/drive-limits`, async (route) => {
    const cors = {
      'access-control-allow-origin': '*',
      'access-control-allow-methods': 'GET, OPTIONS',
      'access-control-allow-headers': 'authorization',
    };
    if (route.request().method() === 'OPTIONS') {
      await route.fulfill({ status: 204, headers: cors });
      return;
    }
    asked += 1;
    await route.fulfill({
      status: 200,
      headers: { ...cors, 'content-type': 'application/json' },
      body: JSON.stringify({
        robot_id: READY_ROBOT.robot_id,
        reported: {
          axes: [
            { axis: 'speed_mps', value: 0.4, source: 'slowing_held' },
            { axis: 'lateral_accel_mps2', value: 0.25, source: 'tag', payload: 'tote', tag: 'open-tank' },
          ],
        },
        hardware: [{ axis: 'speed_mps', value: 1.6 }],
      }),
    });
  });
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...BELOW_MIDDLE }] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();

  // The fleet keeps the limits off the frame: the speed gauge reads its scale on opening, and the
  // folded details ask for nothing more. The count is taken after the gauge has its scale because
  // the dev server's strict mode mounts the popup twice and may send a first, aborted read.
  const gauge = page.locator('[data-popup-speed-limit]');
  await expect(gauge).toHaveAttribute('data-popup-speed-limit', '0.40');
  // The arc ends at what the hardware can do; the limit stands as a tick a quarter of the way along.
  await expect(gauge).toHaveAttribute('data-popup-speed-ceiling', '1.60');
  await expect(gauge).toHaveAttribute('data-popup-speed-mark', '0.25');
  await expect(gauge.locator('[data-speed-mark]')).toHaveCount(1);
  const gaugeReads = asked;
  expect(gaugeReads).toBeGreaterThanOrEqual(1);
  await page.locator('[data-popup-details]').click();
  const section = page.locator('[data-popup-drive-limits]');
  await expect(section).toHaveAttribute('data-popup-drive-limits', 'folded');
  expect(asked).toBe(gaugeReads);
  await section.getByRole('button', { name: '주행 제한값' }).click();
  await expect(section.locator('[data-axis="speed_mps"]')).toContainText('감속에 묶임');
  await expect(section.locator('[data-axis="lateral_accel_mps2"]')).toContainText('프로파일 · open-tank');
  // An axis the robot does not report is not drawn as limited.
  await expect(section.locator('[data-axis="accel_mps2"]')).toHaveCount(0);
  await expect(section.locator('[data-drive-limits-without-settings]')).toHaveCount(0);
});

test('monitor - a robot driving without drive settings shows its hardware limits and says so', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await page.route(`**/robots/${READY_ROBOT.robot_id}/drive-limits`, async (route) => {
    const cors = {
      'access-control-allow-origin': '*',
      'access-control-allow-methods': 'GET, OPTIONS',
      'access-control-allow-headers': 'authorization',
    };
    if (route.request().method() === 'OPTIONS') {
      await route.fulfill({ status: 204, headers: cors });
      return;
    }
    await route.fulfill({
      status: 200,
      headers: { ...cors, 'content-type': 'application/json' },
      body: JSON.stringify({
        robot_id: READY_ROBOT.robot_id,
        reported: { axes: [{ axis: 'speed_mps', value: 1.2, source: 'hardware' }], without_settings: true },
      }),
    });
  });
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...BELOW_MIDDLE }] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();

  // A fleet that leaves the hardware ceiling out: the arc ends at the limit, with no tick on it.
  const gauge = page.locator('[data-popup-speed-limit]');
  await expect(gauge).toHaveAttribute('data-popup-speed-limit', '1.20');
  await expect(gauge).toHaveAttribute('data-popup-speed-ceiling', 'unknown');
  await expect(gauge.locator('[data-speed-mark]')).toHaveCount(0);

  await page.locator('[data-popup-details]').click();
  const section = page.locator('[data-popup-drive-limits]');
  await section.getByRole('button', { name: '주행 제한값' }).click();
  await expect(section.locator('[data-drive-limits-without-settings]')).toHaveText(
    '주행 설정을 받지 않아 하드웨어 · 설치 후 튜닝 제한값으로 달립니다',
  );
  await expect(section.locator('[data-axis="speed_mps"]')).toContainText('1.2');
});

test('monitor - a robot popup names the zone the robot stands in, and no zone for one outside them all', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  // The seeded zone runs from (1, 1) to (5, 3).
  await mockFleetSocket(
    page,
    frame({ robots: [{ ...READY_ROBOT, x: 3, y: 2 }, { ...FAULT_ROBOT, x: 8, y: 2 }] }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);
  const pick = async (serial: string) => {
    await page.locator('[data-chip="robot"]').click();
    await page.getByRole('option').filter({ hasText: serial }).click();
    await expect(page.locator('[data-popup-head]')).toContainText(serial);
  };

  await pick(READY_ROBOT.serial_number);
  await expect(page.locator('[data-popup-where]')).toHaveText(`${ko.popup.zone} 작업`);

  await pick(FAULT_ROBOT.serial_number);
  await expect(page.locator('[data-popup-where]')).toHaveCount(0);
});

test('monitor - a robot carrying out a redirect says where a person sent it, in its popup and when followed', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const sender = '33333333-3333-3333-3333-333333333333';
  // Who sent it is read by id from the user list, which every signed-in role may read.
  await page.route(`**/api/v1/users/${sender}`, (route) =>
    route.fulfill({ json: { id: sender, username: 'kim-operator', role: 'Operator', state: 'Active' } }),
  );
  await mockFleetSocket(
    page,
    frame({ robots: [{ ...READY_ROBOT, ...BELOW_MIDDLE, redirect: { place: 'DROP-9', by: sender } }] }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();

  // A place the layout does not name reads by its id; the sender reads by name, never by id.
  const line = page.locator('[data-popup-redirect]');
  await expect(line).toHaveText('다시 운반 · DROP-9');
  await line.hover();
  await expect(page.getByRole('tooltip')).toHaveText('보낸 사람 kim-operator');

  await page.locator('[data-popup-follow]').click();
  const task = page.locator('[data-navigation-task]');
  await expect(task).toHaveAttribute('data-navigation-task', 'redirect');
  await expect(task).toContainText('다시 운반 목적지');
  await expect(task).toContainText('DROP-9');
});

test('monitor - a robot putting a wrong payload away says the setting sent it, not an unknown person', async ({ page }) => {
  const redirect = { place: 'REJECT-1', by: null, put_away: true };
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...BELOW_MIDDLE, redirect }] }));
  await page.goto('/fleet');
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  const line = page.locator('[data-popup-redirect]');
  await expect(line).toHaveText(ko.popup.putAway.replace('{{place}}', 'REJECT-1'));
  await line.hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.popup.putAwayWhy);
  await page.locator('[data-popup-follow]').click();
  await expect(page.locator('[data-navigation-task="redirect"]')).toContainText(ko.nav.task.putAwayTo);
});

test('monitor - a curved link drawn before the curve kernel came is drawn anew along its curve', async ({ page, request, cleanup }) => {
  // Two askings end in silence before the picture is taken, and the next comes half a minute later.
  test.setTimeout(100_000);
  const live = await seedLiveSolution(request, cleanup);
  const node = (id: string, x: number, y: number) => ({ id, position: { x, y, theta: 0 }, constraints: [] });
  await page.route('**/api/v1/solutions/*/overlay', (route) =>
    route.fulfill({
      json: {
        solution_id: live.solutionId,
        version: 1,
        data: {
          nodes: [node('A', 5, 1), node('B', 9, 5)],
          links: [
            {
              id: 'L',
              from: 'A',
              to: 'B',
              trajectory: {
                degree: 2,
                knot_vector: [0, 0, 0, 1, 1, 1],
                control_points: [{ x: 5, y: 1 }, { x: 9, y: 1, weight: Math.SQRT1_2 }, { x: 9, y: 5 }],
              },
            },
          ],
        },
      },
    }),
  );
  await mockFleetSocket(page, frame({ robots: [] }));
  const map = page.locator('.ol-viewport').first();
  await page.goto('/fleet');
  await pickLive(page, live.name);
  const curved = await settledShot(page, map);

  let release = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  await page.route(isKernelFile, async (route) => {
    await released;
    await route.continue().catch(() => undefined);
  });
  await page.reload();
  await expect(map).toBeVisible();
  expect((await settledShot(page, map)).equals(curved)).toBe(false);
  release();
  await expect.poll(async () => (await settledShot(page, map)).equals(curved), { timeout: 45_000 }).toBe(true);
});

/** A picture of `target` once two in a row are the same. */
async function settledShot(page: Page, target: Locator): Promise<Buffer> {
  await expect(target).toBeVisible();
  let last = await target.screenshot({ animations: 'disabled' });
  for (let i = 0; i < 20; i += 1) {
    await page.waitForTimeout(400);
    const next = await target.screenshot({ animations: 'disabled' });
    if (next.equals(last)) return next;
    last = next;
  }
  throw new Error('the picture does not settle');
}

/** A boot check waiting on two devices' first answer, with two steps still ahead. */
const BOOT_CHECK_RUNNING = {
  occasion: 'Boot',
  finished: false,
  steps: [
    { item: 'DevicesAnswer', state: 'Running', waiting_for: ['front-lidar', 'drive-2'], elapsed_ms: 4200, limit_ms: 10000 },
    { item: 'SafetySelfTest', state: 'Waiting', waiting_for: [] },
    { item: 'FirstPose', state: 'Waiting', waiting_for: [] },
  ],
};

test('monitor - a robot checking itself is marked in the roster, and its popup says what it waits for and until when', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(
    page,
    frame({
      robots: [{ ...READY_ROBOT, ...INSIDE_SITE, status: 'Starting', self_check: BOOT_CHECK_RUNNING }, FAULT_ROBOT],
    }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-chip="robot"]').click();
  const row = page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number });
  // Still booting, it takes no work: its status says so, never "ready".
  await expect(row).toContainText(ko.status.Starting);
  await expect(row).not.toContainText(ko.status.Ready);
  await expect(row.locator('[data-roster-self-check]')).toHaveText(ko.selfCheck.chip);
  // A robot that sends no check carries no chip.
  const other = page.getByRole('option').filter({ hasText: FAULT_ROBOT.serial_number });
  await expect(other.locator('[data-roster-self-check]')).toHaveCount(0);
  await row.click();

  const section = page.locator('[data-popup-self-check="running"]');
  await expect(section).toContainText(ko.selfCheck.running);
  await expect(section.locator('[data-self-check-occasion]')).toHaveText(ko.selfCheck.occasion.Boot);
  // Only the started step has a line; the two ahead fold into a count.
  await expect(section.locator('[data-self-check-step]')).toHaveCount(1);
  const step = section.locator('[data-self-check-step="DevicesAnswer"]');
  await expect(step).toContainText(ko.selfCheck.item.DevicesAnswer);
  await expect(step).toContainText(ko.selfCheck.state.Running);
  await expect(step).toContainText(
    ko.selfCheck.awaitingReply.replace('{{elapsed}}', '4.2 s').replace('{{limit}}', '10 s'),
  );
  await expect(step).toContainText(ko.selfCheck.noReply.replace('{{devices}}', 'front-lidar · drive-2'));
  await expect(section).toContainText(ko.selfCheck.moreWaiting.replace('{{count}}', '2'));
});

test('monitor - a finished check keeps an unconfirmed step open with its alarm, folds when all passed, and says when there is none', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const unconfirmed = {
    occasion: 'AfterCharge',
    finished: true,
    steps: [
      { item: 'ChargeContactorOpen', state: 'Unconfirmed', code: 'CONTACTOR_OPEN_UNCONFIRMED', waiting_for: [] },
    ],
  };
  const passed = {
    occasion: 'Boot',
    finished: true,
    steps: [
      { item: 'DevicesAnswer', state: 'Passed', waiting_for: [] },
      { item: 'FirstPose', state: 'Passed', waiting_for: [] },
    ],
  };
  const silent = {
    ...READY_ROBOT,
    robot_id: '33333333-3333-3333-3333-333333333333',
    serial_number: 'E2E-AMR-003',
    x: 6,
    y: 3,
  };
  await mockFleetSocket(
    page,
    frame({
      robots: [
        { ...READY_ROBOT, ...INSIDE_SITE, self_check: unconfirmed },
        { ...FAULT_ROBOT, ...BELOW_MIDDLE, self_check: passed },
        silent,
      ],
      alarms: [
        {
          code: 'CONTACTOR_OPEN_UNCONFIRMED',
          grade: 'Warning',
          message: 'Charge contactor not confirmed open',
          raised_at_ms: 4100,
          recovery: 'Auto',
          source: READY_ROBOT.robot_id,
          params: {},
        },
      ],
    }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);

  await page.locator('[data-chip="robot"]').click();
  const row = page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number });
  // A finished check is the popup's to show, not the roster's.
  await expect(row.locator('[data-roster-self-check]')).toHaveCount(0);
  await row.click();

  const last = page.locator('[data-popup-self-check="last"]');
  await expect(last).toContainText(ko.selfCheck.last);
  await expect(last.locator('[data-self-check-occasion]')).toHaveText(ko.selfCheck.occasion.AfterCharge);
  const step = last.locator('[data-self-check-step="ChargeContactorOpen"]');
  await expect(step).toContainText(ko.selfCheck.state.Unconfirmed);
  const alarm = step.locator('[data-self-check-alarm="CONTACTOR_OPEN_UNCONFIRMED"]');
  // The console words a known code itself rather than showing the robot's English message.
  await expect(alarm).toContainText(ko.alarm.message.CONTACTOR_OPEN_UNCONFIRMED);
  await expect(alarm).toContainText('CONTACTOR_OPEN_UNCONFIRMED');

  // The step's alarm leads to the alarm lane's standing list.
  await alarm.click();
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  const active = opsPanel.getByRole('list', { name: ko.stats.active });
  await expect(active.getByRole('listitem')).toHaveCount(1);
  await expect(active).toContainText(ko.alarm.message.CONTACTOR_OPEN_UNCONFIRMED);

  // All passed is a detail: it sits in the popup's folded details, folds behind its own header and
  // opens on a press.
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: FAULT_ROBOT.serial_number }).click();
  await page.locator('[data-popup-details]').click();
  const folded = page.locator('[data-popup-self-check="allPassed"]');
  await expect(folded).toContainText(ko.selfCheck.allPassed);
  await expect(folded.locator('[data-self-check-step]')).toHaveCount(0);
  await folded.getByRole('button').click();
  await expect(folded.locator('[data-self-check-step]')).toHaveCount(2);

  // A robot that sends no check says so rather than hiding the section.
  await page.getByRole('option').filter({ hasText: silent.serial_number }).click();
  await page.locator('[data-popup-details]').click();
  await expect(page.locator('[data-popup-self-check="unknown"]')).toContainText(ko.selfCheck.unknown);
});

test('monitor view - with a live solution the map canvas stays inside its own slot', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  // The selector picked a live solution = only solutions true on both the promotion and run
  // axes appear. The default selection is the first list item, which may not be this run's
  // (shared DB), so pick the one this test made.
  // Autocomplete: the selected value is the input value, not textContent.
  const selector = page.getByRole('combobox');
  await expect(selector).not.toHaveValue('');
  await selector.click();
  await page.getByRole('option', { name: live.name }).click();
  await expect(selector).toHaveValue(live.name);

  // The canvas really renders (the OL path, not the empty state).
  const canvas = page.locator('.ol-viewport').first();
  await expect(canvas).toBeVisible();

  // **The canvas stays inside its slot.** `LayoutCanvas` is `position:absolute; inset:0`,
  // so without a positioned ancestor it spreads over the viewport and covers the header;
  // the screen just turns grey with no error.
  // The anchor is the live selector: the title is screen-reader only and has no bounding box.
  // Both sit in the same row, so the geometry check means the same.
  const selectorBox = (await selector.boundingBox())!;
  const canvasBox = (await canvas.boundingBox())!;
  expect(canvasBox.y).toBeGreaterThan(selectorBox.y + selectorBox.height - 1);

  // The operations panel is not swallowed by the canvas either.
  const panelBox = (await page.getByRole('region', { name: ko.ops.title }).boundingBox())!;
  expect(canvasBox.x + canvasBox.width).toBeLessThanOrEqual(panelBox.x + 1);

  // A live solution cannot be deleted by design; stop it and let the cleanup fixture force-delete it.
  await request.post(`/api/v1/solutions/${live.solutionId}/stop`, live.auth);
});

/**
 * Map rendering depth.
 *
 * The planned route arrives as a chain of node ids (no coordinates; resolved from overlay
 * nodes), and the screen draws a dashed route for the selected robot only. The canvas is
 * OL, not DOM, so the DEV hook (`__probeLayoutTest.route`) counts **the features actually
 * drawn** (the fact that something was drawn is not in the DOM).
 */
test('monitor view - the selected robot planned route and zone occupancy reach the canvas', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  // A robot left on the seeded overlay's node chain (n1 -> n2), positioned inside the site.
  const routed = {
    ...READY_ROBOT,
    x: 2,
    y: 1.5,
    route: ['n1', 'n2'],
  };
  await mockFleetSocket(
    page,
    frame({
      robots: [routed],
      zones: [{ zone_id: 'z1', occupants: [READY_ROBOT.robot_id], reserved: [] }],
      chargers: [{ charger_id: 'EQ-CH1', status: 'Charging', robot_id: READY_ROBOT.robot_id }],
    }),
  );
  await page.goto('/fleet');

  const selector = page.getByRole('combobox');
  await selector.click();
  await page.getByRole('option', { name: live.name }).click();
  await expect(page.locator('.ol-viewport').first()).toBeVisible();

  const routeFeatures = () =>
    page.evaluate(
      () =>
        (
          window as unknown as {
            __probeLayoutTest?: { route?: { getFeatures(): unknown[] } };
          }
        ).__probeLayoutTest?.route?.getFeatures().length ?? -1,
    );

  // Before selection the route layer is empty: the planned route is shown for the selected robot only.
  await expect.poll(routeFeatures).toBe(0);

  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, READY_ROBOT.serial_number).click();
  // After selection the planned route features are drawn (the trail accumulates with movement, so one frame has none).
  await expect.poll(routeFeatures).toBeGreaterThan(0);

  // The new layers join the existing toggles: route and trail in display options, plus a legend.
  await page.getByRole('button', { name: '표시 옵션' }).click();
  const pathToggle = page.getByRole('menuitemcheckbox').filter({ hasText: ko.map.layer.paths });
  await expect(pathToggle).toBeVisible();
  await expect(page.getByText('범례')).toBeVisible();
  await expect(page.getByText(ko.map.legend.zoneOccupied)).toBeVisible();
  await expect(page.locator('[data-status-legend]')).toHaveCount(6);

  // Turning the toggle off removes the route.
  await pathToggle.click();
  await expect.poll(routeFeatures).toBe(0);

  // The panel is not modal: with it open, the wheel still zooms the map and the panel stays.
  const resolution = () =>
    page.evaluate(
      () =>
        (
          window as unknown as {
            __probeLayoutTest?: { map?: { getView(): { getResolution(): number | undefined } } };
          }
        ).__probeLayoutTest?.map?.getView().getResolution() ?? -1,
    );
  const before = await resolution();
  // The selected robot's popup sits over the map and keeps the wheel to itself, as any map overlay
  // does, so the wheel goes to a point where the map canvas itself is on top.
  const bare = await page.evaluate(() => {
    const viewport = document.querySelector('.ol-viewport')!.getBoundingClientRect();
    for (const fy of [0.5, 0.65, 0.35, 0.8, 0.2]) {
      for (const fx of [0.2, 0.8, 0.35, 0.65, 0.5]) {
        const x = viewport.left + viewport.width * fx;
        const y = viewport.top + viewport.height * fy;
        const hit = document.elementFromPoint(x, y);
        if (hit instanceof HTMLCanvasElement && hit.closest('.ol-layers')) return { x, y };
      }
    }
    return null;
  });
  expect(bare).not.toBeNull();
  await page.mouse.move(bare!.x, bare!.y);
  await page.mouse.wheel(0, -600);
  await expect.poll(resolution).toBeLessThan(before);
  await expect(pathToggle).toBeVisible();
  await page.keyboard.press('Escape');

  // The popup head runs in two lines: the name with close, then the robot's marks below.
  // Both are read in one frame: the popup may slide to stay on the map between two separate reads.
  const chipsBelowClose = await page.locator('[data-popup-head]').evaluate((head) => {
    const close = head.querySelector('button')?.getBoundingClientRect();
    const chips = head.querySelector('[data-robot-state-chips]')?.getBoundingClientRect();
    return !!close && !!chips && chips.top >= close.bottom - 1;
  });
  expect(chipsBelowClose).toBe(true);

  // Following the robot, its task card reads the drive from where it began to where it goes, with the
  // destination the largest word. The wheel zoom above moved the popup with its robot; it still stays
  // on the map and clear of the rewind bar, so its follow button takes a pointer.
  await page.locator('[data-popup-follow]').click();
  await expect(page.locator('[data-navigation-task]')).toHaveAttribute('data-navigation-task', 'moving');
  await expect(page.locator('[data-navigation-origin]')).toHaveText('출발 P1 →');
  await expect(page.locator('[data-navigation-destination]')).toHaveText('P2');

  await request.post(`/api/v1/solutions/${live.solutionId}/stop`, live.auth);
});

/**
 * The overlay document usually arrives after the map is built from the background version. The
 * canvas builds zone, node, port and equipment features once per document, so a late document
 * must still reach the canvas. Holding the overlay until the background version has answered
 * forces that order.
 */
/** What the monitor draws for a robot, or for one kind of site object, at a given metres per pixel. */
async function drawnOnMap(page: Page, source: 'robots' | 'zones', id: string, resolution: number) {
  return page.evaluate(
    ([from, key, res]) => {
      type Color = string | number[] | CanvasPattern;
      interface DrawnStyle {
        getZIndex(): number | undefined;
        getText(): { getText(): string; getOffsetY(): number } | null;
        getStroke(): { getColor(): Color; getLineDash(): number[] | null } | null;
        getFill(): { getColor(): Color } | null;
        getImage(): {
          getSrc?(): string | undefined;
          getRotation(): number;
          getDisplacement(): number[];
          getImage(ratio: number): HTMLElement | null;
        } | null;
      }
      interface Source {
        getFeatures(): Array<{ get(key: string): unknown }>;
      }
      const hook = (
        window as unknown as {
          __probeLayoutTest?: Record<string, Source> & {
            map: { getLayers(): { getArray(): Array<{ getSource?(): unknown; getStyleFunction?(): (f: unknown, r: number) => DrawnStyle | DrawnStyle[] }> } };
          };
        }
      ).__probeLayoutTest;
      const feature = hook?.[from].getFeatures().find((f) => f.get('featureId') === key);
      const layer = hook?.map.getLayers().getArray().find((l) => l.getSource?.() === hook[from]);
      if (!feature || !layer?.getStyleFunction) return null;
      // An alarm's tag is a picture, which carries the name it shows.
      const tagOf = (style: DrawnStyle) => style.getImage()?.getImage(1)?.dataset?.name;
      return [layer.getStyleFunction()(feature, res)].flat().map((style) => ({
        z: style.getZIndex() ?? 0,
        text: style.getText()?.getText() ?? tagOf(style) ?? null,
        // How far above the robot the text stands, px.
        lift: tagOf(style) ? style.getImage()!.getDisplacement()[1] : -(style.getText()?.getOffsetY() ?? 0),
        stroke: String(style.getStroke()?.getColor() ?? ''),
        dashed: Boolean(style.getStroke()?.getLineDash()?.length),
        patterned: style.getFill()?.getColor() instanceof CanvasPattern,
        icon: style.getImage()?.getImage(1)?.dataset?.src ?? style.getImage()?.getSrc?.() ?? null,
        turned: style.getImage()?.getRotation() ?? 0,
      }));
    },
    [source, id, resolution] as const,
  );
}

/**
 * The robots whose names are on the map now. A style only asks for a name: the map drops it where it
 * would cover something, so this reads the boxes the last frame gave room to. The place a robot takes has
 * a box as well, which names no robot.
 */
async function namedOnMap(page: Page): Promise<string[]> {
  return page.evaluate(
    () =>
      new Promise<string[]>((done) => {
        interface Placed {
          value: { get(key: string): unknown };
        }
        interface Frame {
          declutter: Record<string, { all(): Placed[] }> | null;
        }
        const { map } = (
          window as unknown as {
            __probeLayoutTest: {
              map: {
                once(type: 'postrender', listener: (event: { frameState: Frame | null }) => void): void;
                render(): void;
              };
            };
          }
        ).__probeLayoutTest;
        map.once('postrender', ({ frameState }) => {
          const names = new Set<string>();
          for (const box of Object.values(frameState?.declutter ?? {}).flatMap((tree) => tree.all())) {
            if (box.value.get('featureKind') === 'robot') names.add(box.value.get('featureId') as string);
          }
          done([...names].sort());
        });
        map.render();
      }),
  );
}

test('monitor map - a robot with an alarm is drawn over the others and named above a caution', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const calm = { ...WORKING_ROBOT, x: 3, y: 2 };
  // Working, as most robots with an alarm are: the disc's colour says nothing of it.
  const warned = { ...WORKING_ROBOT, robot_id: '44444444-4444-4444-4444-444444444444', serial_number: 'E2E-AMR-004', x: 7, y: 4 };
  const urgent = { ...FAULT_ROBOT, x: 5, y: 1 };
  const cautioned = { ...WORKING_ROBOT, robot_id: '55555555-5555-5555-5555-555555555555', serial_number: 'E2E-AMR-005', x: 6, y: 2 };
  const alarm = (source: string, grade: string) => ({ ...ACTIVE_ALARMS[0], source, grade });
  await mockFleetSocket(
    page,
    frame({
      robots: [calm, warned, urgent, cautioned],
      events: [],
      alarms: [alarm(warned.robot_id, 'Warning'), alarm(urgent.robot_id, 'Emergency'), alarm(cautioned.robot_id, 'Caution')],
    }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();

  const drawn = async (robot: { robot_id: string }) => (await drawnOnMap(page, 'robots', robot.robot_id, 0.5)) ?? [];
  const top = async (robot: { robot_id: string }) => Math.max(0, ...(await drawn(robot)).map((style) => style.z));
  const names = async (robot: { robot_id: string }) =>
    (await drawn(robot)).flatMap((style) => (style.text === null ? [] : [{ text: style.text, raised: style.z > 0 }]));
  await expect.poll(async () => (await drawn(warned)).length).toBeGreaterThan(0);

  // Higher grades over lower ones, and any alarm over none.
  const order = [await top(calm), await top(cautioned), await top(warned), await top(urgent)];
  expect(order).toEqual([...order].sort((a, b) => a - b));
  expect(new Set(order).size).toBe(4);
  // One name each. The alarmed ones carry theirs in the raised tag; a caution leaves the usual label.
  for (const robot of [calm, cautioned, warned, urgent]) expect(await names(robot)).toHaveLength(1);
  expect((await names(calm))[0].raised).toBe(false);
  expect((await names(warned))[0]).toEqual({ text: '004', raised: true });
  expect((await names(urgent))[0]).toEqual({ text: '002', raised: true });
  // No name may cover a robot: every disc is placed, and drawn, before any of them.
  const labelTop = Math.max(...(await Promise.all([calm, cautioned, warned, urgent].map(drawn))).flat().filter((s) => s.text).map((s) => s.z));
  for (const robot of [calm, cautioned, warned, urgent]) expect(await top(robot)).toBeGreaterThan(labelTop);
  // Standing apart, all four have room for their names, with an alarm or without.
  await expect.poll(() => namedOnMap(page)).toEqual([calm, cautioned, warned, urgent].map((r) => r.robot_id).sort());
});

test('monitor map - the rings alone tell the five alarm grades apart, colour left out', async ({ page, request, cleanup }) => {
  const live = await seedLiveSolution(request, cleanup);
  // One robot, so nothing but its grade changes. Where robots crowd, the ring is all that is left of the mark.
  const robot = { ...WORKING_ROBOT, x: 5, y: 3 };
  const seen = (grade: string) =>
    frame({ robots: [robot], events: [], alarms: [{ ...ACTIVE_ALARMS[0], source: robot.robot_id, grade }] });
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(seen('Caution'));
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();

  const disc = async () => {
    const styles = (await drawnOnMap(page, 'robots', robot.robot_id, 0.5)) ?? [];
    return decodeURIComponent(styles.find((style) => style.icon)?.icon ?? '');
  };
  const shapes = new Set<string>();
  let last = '';
  for (const grade of ['Caution', 'Warning', 'Danger', 'Emergency', 'Critical']) {
    socket!.send(seen(grade));
    await expect.poll(disc).not.toBe(last);
    last = await disc();
    expect(last).toContain('<svg');
    shapes.add(last.replace(/#[0-9a-f]{3,8}\b|rgba?\([^)]*\)/gi, 'ink'));
  }
  expect(shapes.size).toBe(5);
});

test('monitor map - a robot marker tells every status apart, colour left out, until it is out of service', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const seen = (status: string, enabled = true) =>
    frame({ robots: [{ ...READY_ROBOT, x: 5, y: 3, status, enabled }], events: [], alarms: [] });
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(seen('Ready'));
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();

  // Every picture of the marker in one ink. The arrow is on all of them alike.
  const shape = async () =>
    ((await drawnOnMap(page, 'robots', READY_ROBOT.robot_id, 0.5)) ?? [])
      .map((style) => decodeURIComponent(style.icon ?? '').replace(/#[0-9a-f]{3,8}\b|rgba?\([^)]*\)/gi, 'ink'))
      .join('|');
  await expect.poll(shape).toContain('<svg');
  const shapes = new Set([await shape()]);
  for (const status of ['Working', 'Charging', 'Fault', 'Offline', 'Starting']) {
    socket!.send(seen(status));
    await expect.poll(async () => shapes.has(await shape()), status).toBe(false);
    shapes.add(await shape());
  }
  expect(shapes.size).toBe(6);

  // Out of service has one look, whatever the status under it.
  socket!.send(seen('Offline', false));
  await expect.poll(async () => shapes.has(await shape())).toBe(false);
  const offDuty = await shape();
  socket!.send(seen('Charging'));
  await expect.poll(shape).not.toBe(offDuty);
  socket!.send(seen('Charging', false));
  await expect.poll(shape).toBe(offDuty);
});

test('monitor map - a press on a robot standing where a higher alarm would put its name picks that robot', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const warned = { ...WORKING_ROBOT, x: 5, y: 3 };
  const cautioned = { ...READY_ROBOT, x: 5, y: 3 };
  const seen = (robots: unknown[], standing = true) =>
    frame({
      robots,
      events: [],
      alarms: !standing ? [] : [
        { ...ACTIVE_ALARMS[0], source: warned.robot_id, grade: 'Warning' },
        { ...ACTIVE_ALARMS[0], source: cautioned.robot_id, grade: 'Caution' },
      ],
    });
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(seen([warned], false));
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();

  // The neighbour stands north of it by exactly as much as the name does, whatever size that is drawn at.
  await pagePoint(page, warned.x, warned.y);
  const { resolution } = await mapView(page);
  const tagLift = async () =>
    (await drawnOnMap(page, 'robots', warned.robot_id, resolution))?.find((style) => style.text)?.lift ?? 0;
  // Its name is under it until the alarm comes, though it stands still meanwhile.
  await expect.poll(tagLift).toBeLessThan(0);
  socket!.send(seen([warned]));
  await expect.poll(tagLift).toBeGreaterThan(0);
  await expect.poll(() => namedOnMap(page)).toContain(warned.robot_id);
  cautioned.y += (await tagLift()) * resolution;
  socket!.send(seen([warned, cautioned]));
  await expect
    .poll(async () => (await drawnOnMap(page, 'robots', cautioned.robot_id, resolution))?.length ?? 0)
    .toBeGreaterThan(0);
  await expect.poll(() => namedOnMap(page)).not.toContain(warned.robot_id);

  const at = await pagePoint(page, cautioned.x, cautioned.y);
  await page.mouse.click(at.x, at.y);
  await expect(page.locator('[data-popup-head]')).toContainText(cautioned.serial_number);
});

test('monitor map - a robot is there from the first frame of a new zoom', async ({ page, request, cleanup }) => {
  const live = await seedLiveSolution(request, cleanup);
  const robot = { ...WORKING_ROBOT, x: 5, y: 3 };
  await mockFleetSocket(page, frame({ robots: [robot], events: [], alarms: [] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();
  await pagePoint(page, robot.x, robot.y);

  // How opaque the middle of its disc is, read in the same breath as the disc is asked for.
  const opacityAt = (resolution: number) =>
    page.evaluate(
      ([id, res]) => {
        type Drawn = { getImage(): { getImage(ratio: number): HTMLCanvasElement } | null };
        interface Hook {
          robots: { getFeatures(): Array<{ get(key: string): unknown }> };
          map: { getLayers(): { getArray(): Array<{ getSource?(): unknown; getStyleFunction?(): (f: unknown, r: number) => Drawn[] }> } };
        }
        const { robots, map } = (window as unknown as { __probeLayoutTest: Hook }).__probeLayoutTest;
        const feature = robots.getFeatures().find((f) => f.get('featureId') === id);
        const layer = map.getLayers().getArray().find((l) => l.getSource?.() === robots);
        const disc = layer!.getStyleFunction!()(feature, res)[0].getImage()!.getImage(1);
        return disc.getContext('2d')!.getImageData(disc.width / 2, disc.height / 2, 1, 1).data[3];
      },
      [robot.robot_id, resolution] as const,
    );
  // Its look has been read by now; the sizes below, which shrink with the zoom, have not been asked for.
  const { resolution } = await mapView(page);
  await expect.poll(() => opacityAt(resolution)).toBe(255);
  const seen = [];
  for (const res of [0.0505, 0.0565, 0.0625, 0.0705]) seen.push(await opacityAt(res));
  expect(seen).toEqual([255, 255, 255, 255]);
});

test('monitor map - a robot that drives on while the map is dragged keeps its name', async ({ page, request, cleanup }) => {
  const live = await seedLiveSolution(request, cleanup);
  const robot = { ...WORKING_ROBOT, x: 5, y: 3 };
  const seen = () => frame({ robots: [robot], events: [], alarms: [] });
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(seen());
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();
  const at = await pagePoint(page, robot.x, robot.y);
  const { resolution } = await mapView(page);
  await expect.poll(() => namedOnMap(page)).toContain(robot.robot_id);

  // Held, not released: the map keeps drawing the robot where it stood when the drag began.
  await page.mouse.move(at.x + 120, at.y - 60);
  await page.mouse.down();
  await page.mouse.move(at.x + 150, at.y - 40, { steps: 5 });
  // Towards its own name, by more than the free space between the two.
  robot.y -= 5 * resolution;
  socket!.send(seen());
  const northing = () =>
    page.evaluate((id) => {
      type Robot = { get(key: string): unknown; getGeometry(): { getCoordinates(): number[] } };
      const hook = (window as unknown as { __probeLayoutTest: { robots: { getFeatures(): Robot[] } } }).__probeLayoutTest;
      return hook.robots.getFeatures().find((f) => f.get('featureId') === id)!.getGeometry().getCoordinates()[1];
    }, robot.robot_id);
  await expect.poll(northing).toBeCloseTo(robot.y);
  expect(await namedOnMap(page)).toContain(robot.robot_id);
  await page.mouse.up();
  await expect.poll(() => namedOnMap(page)).toContain(robot.robot_id);
});

test('monitor map - on a map turned to the heading of the robot followed, the others keep their names', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  // Heading 20 degrees off the axes, so the map stands turned by as much.
  const followed = { ...WORKING_ROBOT, x: 5, y: 3, theta: (20 * Math.PI) / 180 };
  const plain = { ...READY_ROBOT, x: 6.5, y: 3 };
  const warned = { ...FAULT_ROBOT, x: 3.5, y: 3 };
  const alarms = [{ ...ACTIVE_ALARMS[0], source: warned.robot_id, grade: 'Warning' }];
  await mockFleetSocket(page, frame({ robots: [followed, plain, warned], events: [], alarms }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, followed.serial_number).click();
  await page.locator('[data-popup-follow]').click();
  const turned = () =>
    page.evaluate(() => {
      type Hook = { map: { getView(): { getRotation(): number; getAnimating(): boolean } } };
      const view = (window as unknown as { __probeLayoutTest: Hook }).__probeLayoutTest.map.getView();
      return view.getAnimating() ? 0 : Math.abs(Math.sin(2 * view.getRotation()));
    });
  await expect.poll(turned).toBeGreaterThan(0.5);
  const names = await namedOnMap(page);
  expect(names).toContain(plain.robot_id);
  expect(names).toContain(warned.robot_id);
});

test('monitor map - a robot standing still is drawn anew when its state, alarm, load, heading, pick or theme changes', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const robot = { ...WORKING_ROBOT, x: 5, y: 3 };
  const alarm = (grade: string) => ({ alarms: [{ ...ACTIVE_ALARMS[0], source: robot.robot_id, grade }] });
  const seen = (change: object = {}, rest: object = {}) => frame({ robots: [{ ...robot, ...change }], events: [], ...rest });
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(seen());
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();
  // At the map's own resolution, where a kept drawing would be found.
  await pagePoint(page, robot.x, robot.y);
  const { resolution } = await mapView(page);
  const look = async () => JSON.stringify(await drawnOnMap(page, 'robots', robot.robot_id, resolution));
  await expect.poll(look).toContain('003');
  const plain = await look();

  // Each change is one frame, and the frame after it takes the change back.
  const looks = new Set([plain]);
  for (const changed of [
    seen({ status: 'Fault' }),
    seen({}, alarm('Caution')),
    seen({}, alarm('Warning')),
    seen({}, alarm('Critical')),
    seen({ payload_aboard: true }),
    seen({ enabled: false }),
    seen({ theta: Math.PI / 2 }),
  ]) {
    socket!.send(changed);
    await expect.poll(look).not.toBe(plain);
    looks.add(await look());
    socket!.send(seen());
    await expect.poll(look).toBe(plain);
  }
  // And no two of them look alike.
  expect(looks.size).toBe(8);

  await page.getByRole('button', { name: new RegExp(`${common.theme.toggleLight}|${common.theme.toggleDark}`) }).click();
  await expect.poll(look).not.toBe(plain);
  const themed = await look();
  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, robot.serial_number).click();
  await expect.poll(look).not.toBe(themed);
});

test('monitor map - seen whole the site is drawn neutral, and close in its zones take their colours back', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const zone = (id: string, taxonomy: string) => ({
    id,
    name: id,
    taxonomy,
    polygon: [[1, 1], [3, 1], [3, 3], [1, 3]],
  });
  await page.route('**/api/v1/solutions/*/overlay', async (route) => {
    const response = await route.fetch();
    const body = (await response.json()) as { data: { zones: unknown[] } };
    body.data.zones = [zone('z-route', 'route'), zone('z-barred', 'restricted')];
    await route.fulfill({ response, json: body });
  });
  await mockFleetSocket(page, frame({ events: [] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();
  const outline = async (id: string, resolution: number) => (await drawnOnMap(page, 'zones', id, resolution))?.[0] ?? null;
  await expect.poll(() => outline('z-route', 1)).not.toBeNull();

  const [whole, close] = [await outline('z-route', 1), await outline('z-route', 0.05)];
  expect(whole!.stroke).not.toBe(close!.stroke);
  // Never red, which is an alarm's here, nor dashed, which says out of use.
  for (const resolution of [1, 0.05]) {
    const barred = await outline('z-barred', resolution);
    expect(barred!.patterned).toBe(true);
    expect(barred!.dashed).toBe(false);
    expect(barred!.stroke).not.toBe(close!.stroke);
  }
});

test('monitor view - an overlay that arrives after the map still draws its zones', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame());

  let versionAnswered!: () => void;
  const versionLoaded = new Promise<void>((resolve) => (versionAnswered = resolve));
  page.on('response', (response) => {
    if (/\/api\/v1\/maps\/[^/]+\/versions/.test(response.url())) versionAnswered();
  });
  await page.route('**/api/v1/solutions/*/overlay', async (route) => {
    await versionLoaded;
    // The response event fires on headers; give the extent a moment to reach the map.
    await new Promise((resolve) => setTimeout(resolve, 500));
    await route.continue();
  });

  await page.goto('/fleet');
  await page.getByRole('combobox').click();
  await page.getByRole('option', { name: live.name }).click();
  await expect(page.locator('.ol-viewport').first()).toBeVisible();

  const zoneFeatures = () =>
    page.evaluate(
      () =>
        (
          window as unknown as {
            __probeLayoutTest?: { zones?: { getFeatures(): unknown[] } };
          }
        ).__probeLayoutTest?.zones?.getFeatures().length ?? -1,
    );
  await expect.poll(zoneFeatures).toBe(1);

  await request.post(`/api/v1/solutions/${live.solutionId}/stop`, live.auth);
});

test('monitor view - switching chips changes the stats row and primary action together', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  // Located by a dedicated hook: picking by position (first `button`) would silently measure
  // something else as soon as the header gains one more button.
  const primary = ops.locator('[data-primary-action]');

  // Showing "add mission" while viewing all would misalign list and action.
  const expected: Array<[string, string, string[]]> = [
    // All and order both open the order dialog, so both say so.
    ['all', ko.control.addOrder, [ko.stats.orders, ko.stats.missions, ko.stats.robots, ko.stats.alarms]],
    ['order', ko.control.addOrder, [ko.stats.assigned, ko.stats.unassigned]],
    ['mission', ko.control.addMission, [ko.stats.inProgress, ko.stats.waiting]],
    ['robot', ko.control.registerRobot, [ko.stats.ready, ko.stats.working, ko.stats.charging, ko.stats.fault, ko.stats.offline]],
    ['alarm', ko.control.markAllRead, [ko.stats.active, ko.stats.critical, ko.stats.warning, ko.stats.info]],
  ];
  for (const [chip, action, stats] of expected) {
    await page.locator(`[data-chip="${chip}"]`).click();
    await expect(primary).toHaveText(action);
    await expect(ops.locator('[data-stat]')).toHaveCount(stats.length);
    for (const label of stats) {
      await expect(ops.locator('[data-stat]').filter({ hasText: label })).toHaveCount(1);
    }
  }

  // A disabled primary action **says why**. Mission and robot are not "coming soon": their
  // path is not here. Missions come from orders and robot registration belongs to master data.
  // The tooltip is held by the span wrapping the disabled button.
  for (const [chip, why] of [
    ['mission', ko.control.addMissionWhy],
    ['robot', ko.control.registerRobotWhy],
  ] as const) {
    await page.locator(`[data-chip="${chip}"]`).click();
    await expect(primary).toBeDisabled();
    await primary.hover({ force: true });
    await expect(page.getByRole('tooltip')).toHaveText(why);
    await page.keyboard.press('Escape');
  }

  // A stats cell is both a number and a filter: choosing fault leaves only faulted robots,
  // and pressing again returns to all (the frame has Ready 1 + Fault 1).
  await page.locator('[data-chip="robot"]').click();
  const roster = page.getByRole('listbox', { name: ko.filter.robot });
  await expect(roster.getByRole('option')).toHaveCount(2);
  await ops.locator('[data-stat="Fault"]').click();
  await expect(ops.locator('[data-stat="Fault"]')).toHaveAttribute('aria-pressed', 'true');
  await expect(roster.getByRole('option')).toHaveCount(1);
  await expect(roster.getByText(FAULT_ROBOT.serial_number)).toBeVisible();
  await ops.locator('[data-stat="Fault"]').click();
  await expect(roster.getByRole('option')).toHaveCount(2);

  // Switching chips clears the secondary filter too; its vocabulary differs, so it must not linger.
  await ops.locator('[data-stat="Ready"]').click();
  await page.locator('[data-chip="alarm"]').click();
  await page.locator('[data-chip="robot"]').click();
  await expect(roster.getByRole('option')).toHaveCount(2);
});

test('monitor view - with no data an empty-state surface appears instead of blank space', async ({ page }) => {
  // Send no frame at all = right after installation (0 robots, 0 events, 0 live).
  await mockFleetSocket(page, null);
  await page.goto('/fleet');

  // The initial pose panel has a robot list too, so scope to the operations panel region.
  const ops = page.getByRole('region', { name: ko.ops.title });
  await expect(ops.getByText(ko.empty.timelineTitle)).toBeVisible();
  await page.locator('[data-chip="robot"]').click();
  await expect(ops.getByText(ko.empty.rosterTitle, { exact: true })).toBeVisible();
});

/**
 * Placing a robot on the map.
 *
 * A gesture, not a coordinate form, and it appears **only with a robot selected**: the action lives
 * in the popup because that is where the robot is already determined; if that premise broke, a robot
 * ID would have to be asked for somewhere again.
 */
test('monitor view - a position to send is a robot popup -> map gesture, not a form', async ({ page }) => {
  // Only this test moves the robot inside the site. The shared fixture's (10, 20) lies outside
  // the seeded background (10 x 6 m), so the popup sits outside the viewport and cannot be
  // clicked: the popup is anchored to the marker, which is off screen.
  const inView = { ...READY_ROBOT, x: 2, y: 2 };
  await mockFleetSocket(page, frame({ robots: [inView] }));
  await page.goto('/fleet');

  // The old coordinate form (robot ID, x, y, theta) must be gone.
  await expect(page.getByLabel('로봇 ID')).toHaveCount(0);
  // No action before selecting either: sending a position means nothing without a target.
  await expect(page.getByRole('button', { name: ko.poseSend.action })).toHaveCount(0);

  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, READY_ROBOT.serial_number).click();

  const assign = page.getByRole('button', { name: ko.poseSend.action });
  await expect(assign).toBeVisible();
  await assign.click();

  // The screen must say the mode is on; otherwise the user reads robots not being
  // selectable as a fault.
  const banner = page.locator('[data-seed-banner]');
  await expect(banner).toBeVisible();
  await expect(banner).toContainText(READY_ROBOT.serial_number);
  await expect(banner).toContainText('위치를 클릭');
  // The popup steps aside while placing: it would cover the map where the robot is to be put.
  await expect(assign).toHaveCount(0);

  await banner.getByRole('button', { name: '취소' }).click();
  await expect(banner).toHaveCount(0);
  // The robot is still the selected one, so its popup comes back.
  await expect(assign).toBeVisible();
});

test('monitor view - an unlocalized robot is not placed at the origin and takes a seed as "pose unknown"', async ({
  page,
}) => {
  // An unlocalized AGV still sends coordinates in its frame (the protocol cannot omit them),
  // so it reports the origin. If `localized: false` were ignored those coordinates would become
  // the pose, and the operator's seed would lose to an unmeasured (0,0).
  const unlocalized = { ...READY_ROBOT, x: 0, y: 0, theta: 0, localized: false };
  await mockFleetSocket(page, frame({ robots: [unlocalized] }));
  await page.goto('/fleet');

  // It stays in the roster: an unknown pose does not make the robot disappear.
  await page.locator('[data-chip="robot"]').click();
  const rosterEntry = rosterRow(page, READY_ROBOT.serial_number);
  await expect(rosterEntry).toBeVisible();
  await rosterEntry.click();

  // The popup appears, and **it must**: this is the robot that needs a seed most, and a popup
  // tied only to the marker would leave initial pose unreachable for exactly this robot.
  const unknown = page.locator('[data-pose-unknown]');
  await expect(unknown).toBeVisible();
  await expect(unknown).toHaveText(ko.popup.poseUnknown);
  // And a position can be sent right there.
  await expect(page.getByRole('button', { name: ko.poseSend.action })).toBeVisible();
});

test('monitor view - a localized robot shows its area instead of "pose unknown" (control)', async ({ page }) => {
  const localized = { ...READY_ROBOT, x: 2, y: 2, localized: true };
  await mockFleetSocket(page, frame({ robots: [localized] }));
  await page.goto('/fleet');

  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, READY_ROBOT.serial_number).click();

  await expect(page.getByRole('button', { name: ko.poseSend.action })).toBeVisible();
  await expect(page.locator('[data-pose-unknown]')).toHaveCount(0);
});

/**
 * Answers the rewind reads with a recording of `entries`, 10 s to 20 s after the wall time
 * `wallMs`, and one completed mission marked 5 s into it.
 */
async function mockRewind(page: Page, wallMs: number, entries: unknown[]) {
  await page.route('**/rewind/**', (route) => {
    // The Authorization header triggers a preflight; the reply must match the real
    // server's OPTIONS response for the GET to pass the browser.
    if (route.request().method() === 'OPTIONS') {
      return route.fulfill({
        status: 204,
        headers: {
          'access-control-allow-origin': '*',
          'access-control-allow-headers': 'authorization',
          'access-control-allow-methods': 'GET, OPTIONS',
        },
      });
    }
    // Player contract (ADR-042): entry = manifest (shape of the recording), frames = window.
    const path = new URL(route.request().url()).pathname;
    if (path.endsWith('/rewind/manifest')) {
      return route.fulfill({
        status: 200,
        headers: { 'access-control-allow-origin': '*' },
        contentType: 'application/json',
        body: JSON.stringify({
          segments: [
            {
              file: 'rewind-0000000000000.mcap',
              wall_start_ms: wallMs + 10_000,
              wall_from_ms: wallMs + 10_000,
              wall_to_ms: wallMs + 20_000,
              sim_from_ms: 10_000,
              sim_to_ms: 20_000,
              entries: entries.length,
              seekable: true,
              run: 0,
              run_id: 0,
            },
          ],
          has_live_tail: false,
          default_span_secs: 30,
          max_span_secs: 120,
          current_run: null,
          retention_secs: null,
        }),
      });
    }
    // The track's marks (ADR-042 W4): one bucket, a completed mission 5 s into the recording.
    if (path.endsWith('/rewind/marks')) {
      const from = Number(new URL(route.request().url()).searchParams.get('from_wall_ms'));
      const to = Number(new URL(route.request().url()).searchParams.get('to_wall_ms'));
      const buckets = Number(new URL(route.request().url()).searchParams.get('buckets'));
      const bucketMs = Math.ceil((to - from) / buckets);
      const at = wallMs + 15_000;
      return route.fulfill({
        status: 200,
        headers: { 'access-control-allow-origin': '*' },
        contentType: 'application/json',
        body: JSON.stringify({
          bucket_ms: bucketMs,
          buckets: [
            {
              index: Math.floor((at - from) / bucketMs),
              count: 1,
              top_grade: null,
              event: {
                id: 1,
                wall_ms: at,
                sim_ms: 15_000,
                kind: 'MissionCompleted',
                category: 'Mission',
                robot_id: null,
                grade: null,
                detail: null,
              },
            },
          ],
        }),
      });
    }
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify({ entries, truncated: false }),
    });
  });
}

test('monitor view - Live Rewind: enter, past-state signals, event marker toggle, return to live', async ({
  page,
}) => {
  // The wall clock the run recorded on: the track is wall-clock, and the live frame is "now".
  const W = 1_700_000_000_000;
  await mockFleetSocket(page, frame({ wall_time_ms: W + 20_000 }));
  // Rewind window: three frames (10 s, 15 s, 20 s) with one event in the last. Entry is
  // 6 s before the right edge (= 14 s), so that event is still in the future.
  const entries = [10_000, 15_000, 20_000].map((t) => ({
    sim_time_ms: t,
    kind: 'Frame',
    payload: frame({
      sim_time_ms: t,
      wall_time_ms: W + t,
      // The robot has been renamed since the recording.
      robots: [{ ...READY_ROBOT, serial_number: 'E2E-AMR-PAST' }, FAULT_ROBOT],
      events:
        t === 20_000
          ? [
              {
                sim_time_ms: t,
                kind: 'MissionCompleted',
                category: 'Mission',
                robot_id: null,
                mission_id: 'm-1',
                order_id: null,
                severity: null,
                detail: null,
              },
            ]
          : [],
    }),
  }));
  await mockRewind(page, W, entries);
  await page.goto('/fleet');

  // The bar is always visible, even live: live badge state.
  const bar = page.locator('[data-rewind-bar]');
  await expect(bar).toBeVisible();
  await expect(bar.getByText(ko.rewind.badge.live)).toBeVisible();
  // "1× 2× 4×" alone reads as the simulation rate: a visible label names it, and names the group.
  await expect(bar.getByText(ko.rewind.speedLabel, { exact: true })).toBeVisible();
  await expect(bar.getByRole('group', { name: ko.rewind.speedLabel })).toBeVisible();

  // Pause -> enter rewind. Three past-state signals appear together: the pill on top of the
  // map, the operations header indicator and the hidden-ahead banner (one future event).
  await page.getByRole('button', { name: ko.rewind.enterPause }).click();
  await expect(page.locator('[data-rewind-pill]')).toBeVisible();
  await expect(page.locator('[data-ops-rewind]')).toBeVisible();
  await expect(page.locator('[data-hidden-ahead]')).toContainText('1');

  // An order goes out now, so none is added from the past, and the button says so.
  const addOrder = page.locator('[data-primary-action]');
  await expect(addOrder).toBeDisabled();
  await addOrder.locator('..').hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.rewind.noOrders);
  await expect(page.locator('[data-off-badge]')).toHaveCount(0);

  // Event markers can be turned off in display options (with 100 robots the timeline fills with markers).
  await expect(page.locator('[data-rewind-tick]')).toHaveCount(1);
  await page.getByRole('button', { name: ko.map.layers }).click();
  await page.getByRole('menuitemcheckbox', { name: ko.rewind.eventMarks }).click();
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-rewind-tick]')).toHaveCount(0);

  // Return to live: every past-state signal goes away and the badge returns to live.
  await page.getByRole('button', { name: ko.rewind.returnLive }).click();
  await expect(page.locator('[data-rewind-pill]')).toHaveCount(0);
  await expect(bar.getByText(ko.rewind.badge.live)).toBeVisible();
  await expect(addOrder).toBeEnabled();
  await expect(page.locator('[data-off-badge]')).toHaveCount(1);
});

test('monitor rewind - a moment with no record shows nothing of now, and nothing can be sent from it', async ({ page }) => {
  const W = 1_700_000_000_000;
  const world = {
    current_hash: 'a1b2c3d4e5f60718',
    reserved: true,
    reserved_hash: '7c41e2a9deadbeef',
    blocking_missions: ['8f2a10b1-0000-0000-0000-000000000000'],
    charging_robots: [],
    parking_robots: [],
  };
  await page.route(fleetRoute('world$'), (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill({ status: 204, headers: CORS })
      : route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(world) }),
  );
  await mockFleetSocket(page, calmFrame({ wall_time_ms: W + 20_000 }));
  await mockRewind(page, W, []);
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  const robots = ops.locator('[data-stat="robot"]');
  await expect(robots).toContainText('3');
  await expect(page.locator('[data-world-band]')).toBeVisible();
  await expect(page.locator('[data-kpi="utilization"]')).toBeVisible();

  await page.getByRole('button', { name: ko.rewind.enterPause }).click();
  await expect(page.locator('[data-rewind-pill="noRecord"]')).toContainText(ko.rewind.pillMissing.noRecord);
  await expect(page.locator('[data-ops-rewind]')).toBeVisible();
  // Unknown, not zero, and not the robots of now.
  await expect(robots).toContainText('—');
  await expect(page.locator('[data-world-band]')).toHaveCount(0);
  await expect(page.locator('[data-kpi]')).toHaveCount(0);
  await expect(page.locator('[data-off-badge]')).toHaveCount(0);
  await expect(page.locator('[data-primary-action]')).toBeDisabled();
  await page.locator('[data-chip="robot"]').click();
  await expect(ops.getByRole('option')).toHaveCount(0);

  await page.getByRole('button', { name: ko.rewind.returnLive }).click();
  await expect(ops.getByRole('option')).toHaveCount(3);
  await expect(page.locator('[data-world-band]')).toBeVisible();
});

test('monitor rewind - a robot of the past is read but not acted on, though its live one is gone', async ({ page }) => {
  const W = 1_700_000_000_000;
  const breaker = { ...BREAKER_ALARM, source: READY_ROBOT.robot_id };
  const past = { robots: [{ ...READY_ROBOT, x: 2, y: 2, enabled: true }, FAULT_ROBOT], alarms: [breaker], events: [] };
  let send: ((payload: string) => void) | undefined;
  await page.routeWebSocket(WS_URL, (ws) => {
    send = (payload) => ws.send(payload);
    ws.send(frame({ ...past, wall_time_ms: W + 20_000 }));
  });
  await mockRewind(
    page,
    W,
    [10_000, 15_000, 20_000].map((t) => ({
      sim_time_ms: t,
      kind: 'Frame',
      payload: frame({ ...past, sim_time_ms: t, wall_time_ms: W + t }),
    })),
  );
  await page.goto('/fleet');
  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, READY_ROBOT.serial_number).click();
  const seed = page.getByRole('button', { name: ko.poseSend.action });
  await expect(seed).toBeEnabled();
  await expect(page.locator('[data-breaker-release]')).toBeEnabled();

  await page.getByRole('button', { name: ko.rewind.enterPause }).click();
  await expect(page.locator('[data-rewind-pill]')).toBeVisible();
  await expect(seed).toBeDisabled();
  await seed.locator('..').hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.poseSend.rewindBlocked);
  await expect(page.locator('[data-breaker-release]')).toBeDisabled();
  await expect(page.locator('[data-popup-estop]')).toBeDisabled();
  await page.locator('[data-popup-details]').click();
  await expect(page.locator('[data-override-blocked]')).toHaveText(ko.override.rewindBlocked);
  await expect(page.getByRole('switch', { name: ko.override.use })).toBeDisabled();

  // The robot leaves the fleet now: the past one stays under the person's eyes, and an alarm raised
  // now waits unread for the return.
  const alarmNow = { sim_time_ms: 21_000, kind: 'AlarmRaised', category: 'Alarm', robot_id: FAULT_ROBOT.robot_id, mission_id: null, order_id: null, severity: 'Critical', detail: 'now' };
  send?.(frame({ robots: [FAULT_ROBOT], alarms: [], events: [alarmNow], sim_time_ms: 21_000, wall_time_ms: W + 21_000 }));
  await expect(page.locator('[data-popup-head]')).toContainText(READY_ROBOT.serial_number);
  await page.locator('[data-chip="alarm"]').click();
  await expect(page.locator('[data-popup-head]')).toContainText(READY_ROBOT.serial_number);
  await page.getByRole('button', { name: ko.rewind.returnLive }).click();
  await expect(page.locator('[data-popup-head]')).toHaveCount(0);
  await expect(page.getByRole('button', { name: ko.control.markAllRead })).toBeEnabled();
});

test('monitor rewind - a window still on its way when rewind ends says nothing over the live screen', async ({ page }) => {
  const W = 1_700_000_000_000;
  await mockFleetSocket(page, frame({ wall_time_ms: W + 20_000 }));
  await mockRewind(page, W, []);
  let answer: (() => Promise<void>) | undefined;
  await page.route('**/rewind/window**', (route) => {
    if (route.request().method() === 'OPTIONS') return route.fallback();
    answer = () => route.fulfill(settingsReply({ error: 'segment 3 is damaged' }, 500));
    return undefined;
  });
  await page.goto('/fleet');
  await page.getByRole('button', { name: ko.rewind.enterPause }).click();
  await expect(page.locator('[data-rewind-pill="loading"]')).toContainText(ko.rewind.pillMissing.loading);
  await expect.poll(() => answer !== undefined).toBe(true);
  await page.getByRole('button', { name: ko.rewind.returnLive }).click();
  await expect(page.locator('[data-rewind-pill]')).toHaveCount(0);
  const landed = page.waitForResponse((r) => r.url().includes('/rewind/window'));
  await answer!();
  await landed;
  await page.waitForTimeout(300);
  await expect(page.getByText('segment 3 is damaged')).toHaveCount(0);

  // Landing during rewind it is told, and the empty map does not claim that nothing was recorded.
  answer = undefined;
  await page.getByRole('button', { name: ko.rewind.enterPause }).click();
  await expect.poll(() => answer !== undefined).toBe(true);
  await answer!();
  await expect(page.locator('[data-rewind-pill="failed"]')).toContainText(ko.rewind.pillMissing.failed);
  await expect(page.getByText('segment 3 is damaged')).toBeVisible();
});

test('monitor view - an alarm in the robot popup names another robot, never its id', async ({ page }) => {
  const handedOver = {
    code: 'robot_charge_handed_over',
    grade: 'Warning',
    message: 'server words',
    origin: 'Control',
    raised_at_ms: 1000,
    recovery: 'Auto',
    source: READY_ROBOT.robot_id,
    params: { charger: 'CH-1', to_robot: FAULT_ROBOT.robot_id },
  };
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, x: 2, y: 2 }, FAULT_ROBOT], alarms: [handedOver], events: [] }));
  await page.goto('/fleet');
  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, READY_ROBOT.serial_number).click();
  const said = page.locator('[data-robot-alarm]');
  await expect(said).toContainText(FAULT_ROBOT.serial_number);
  await expect(said).not.toContainText(FAULT_ROBOT.robot_id.slice(0, 8));
});

/** A working robot that is standing still: the input for the stall candidate KPI. */
const WORKING_ROBOT = {
  ...READY_ROBOT,
  robot_id: '33333333-3333-3333-3333-333333333333',
  serial_number: 'E2E-AMR-003',
  status: 'Working',
  velocity: 0,
  battery: 0.55,
};

/** A frame with no alarms: the condition for the strip to show KPIs. */
function calmFrame(overrides: Record<string, unknown> = {}) {
  return frame({
    ...overrides,
    robots: [READY_ROBOT, FAULT_ROBOT, WORKING_ROBOT],
    events: [
      {
        sim_time_ms: 4100,
        kind: 'MissionStarted',
        category: 'Mission',
        robot_id: null,
        mission_id: 'm-1',
        order_id: null,
        severity: null,
        detail: null,
      },
    ],
  });
}

test('monitor header - the strip shows only metrics no other surface shows', async ({ page }) => {
  // Throughput (completed today) and the completion rate (over a window) are server-aggregated
  // time-axis KPIs sourced from `/timeline/throughput`; the window asked for picks the counts.
  const windows: string[] = [];
  const byWindow: Record<string, [number, number]> = { '60': [8, 6], '120': [10, 5], '90': [4, 4] };
  await page.route('**/timeline/throughput**', (route) => {
    if (route.request().method() === 'OPTIONS') {
      return route.fulfill({
        status: 204,
        headers: {
          'access-control-allow-origin': '*',
          'access-control-allow-headers': 'authorization',
          'access-control-allow-methods': 'GET, OPTIONS',
        },
      });
    }
    const window = new URL(route.request().url()).searchParams.get('window_minutes');
    if (window) windows.push(window);
    const [received, completed] = window ? (byWindow[window] ?? [0, 0]) : [20, 12];
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify({
        window_from_ms: 0,
        window_to_ms: 86_400_000,
        received_orders: received,
        completed_orders: completed,
        completed_missions: 15,
        completed_tasks: 40,
      }),
    });
  });
  await mockFleetSocket(page, calmFrame());
  await page.goto('/fleet');

  const strip = page.locator('[data-kpi-strip]');
  await expect(strip).toHaveAttribute('data-strip-mode', 'kpi');

  // Utilization is a **ratio**; the operations panel gives only absolute counts. The
  // denominator is the 3 robots the server knows, with 1 Working.
  await expect(strip.locator('[data-kpi="utilization"]')).toContainText('33');
  // Lowest battery = the fleet minimum plus that robot; the robot popup only shows each robot alone.
  const battery = strip.locator('[data-kpi="battery"]');
  await expect(battery).toContainText('31');
  await expect(battery).toContainText(FAULT_ROBOT.serial_number);
  // Working with speed 0, which loading and waiting a turn are too: a plain count, with no warning mark.
  const standing = strip.locator('[data-kpi="stalled"]');
  await expect(standing).toContainText(ko.strip.stalled);
  await expect(standing.locator('svg')).toHaveCount(0);
  // What a cell holds fits its height, the track included, and the names stand on one line. Measured
  // within each cell, as a narrow strip wraps the last ones out of sight.
  const names: number[] = [];
  for (const cell of await strip.locator('[data-kpi]').all()) {
    const parts = await cell.locator('[data-kpi-body] > *').all();
    const [own, name, last] = await Promise.all([cell, parts[0], parts[parts.length - 1]].map(async (l) => (await l.boundingBox())!));
    names.push(Math.round(name.y - own.y));
    expect(name.y).toBeGreaterThanOrEqual(own.y);
    expect(last.y + last.height).toBeLessThanOrEqual(own.y + own.height);
  }
  expect(new Set(names).size).toBe(1);
  // Throughput (completed today) = server-aggregated time-axis KPI, a different axis from instantaneous values.
  const throughput = strip.locator('[data-kpi="throughput"]');
  await expect(throughput).toContainText('12');
  await expect(throughput).toContainText(ko.strip.throughput);

  // The completion rate: orders completed of those received over the last hour by default.
  const rate = strip.locator('[data-kpi="rate"]');
  const label = (window: string) => ko.strip.rate.replace('{{window}}', window);
  const hours = (n: number) => ko.strip.hours.replace('{{n}}', String(n));
  await expect(rate).toContainText(label(hours(1)));
  await expect(rate).toContainText('75');
  await expect(rate).toContainText(ko.strip.rateSub.replace('{{received}}', '8').replace('{{completed}}', '6'));
  expect(windows).toContain('60');

  // Another window from the cell's menu reads the counts over it, and the browser keeps the choice.
  await rate.click();
  await page.locator('[data-rate-window="120"]').click();
  await expect(rate).toContainText(label(hours(2)));
  await expect(rate).toContainText('50');
  await page.reload();
  await expect(page.locator('[data-kpi="rate"]')).toContainText(label(hours(2)));

  // Any other window is typed in minutes, within what the fleet accepts.
  await page.locator('[data-kpi="rate"]').click();
  const custom = page.locator('[data-rate-window-custom]');
  await custom.fill('5');
  await expect(page.getByRole('button', { name: ko.strip.rateApply })).toBeDisabled();
  await custom.fill('90');
  await custom.press('Enter');
  await expect(page.locator('[data-kpi="rate"]')).toContainText(label(ko.strip.minutes.replace('{{n}}', '90')));
  await expect(page.locator('[data-kpi="rate"]')).toContainText('100');

  // Escape in the field closes the menu and keeps the window.
  await page.locator('[data-kpi="rate"]').click();
  await custom.fill('');
  await custom.press('3');
  await expect(custom).toHaveValue('3');
  await custom.press('Escape');
  await expect(custom).toBeHidden();
  await expect(page.locator('[data-kpi="rate"]')).toContainText(label(ko.strip.minutes.replace('{{n}}', '90')));

  // Tab moves between the field and the apply button, and Tab past the button leaves the menu, as on
  // a menu item, without choosing the typed window.
  await page.locator('[data-kpi="rate"]').click();
  await custom.fill('45');
  const apply = page.getByRole('button', { name: ko.strip.rateApply });
  await custom.press('Tab');
  await expect(apply).toBeFocused();
  await apply.press('Shift+Tab');
  await expect(custom).toBeFocused();
  await custom.press('Tab');
  await apply.press('Tab');
  await expect(custom).toBeHidden();
  await expect(page.locator('[data-kpi="rate"]')).toContainText(label(ko.strip.minutes.replace('{{n}}', '90')));
});

test('monitor header - a standing alarm of Danger and above takes over the strip', async ({
  page,
}) => {
  // One Emergency and one Warning stand; only the Emergency folds to critical and takes the slot.
  await mockFleetSocket(page, frame({ alarms: ACTIVE_ALARMS }));
  await page.goto('/fleet');

  const strip = page.locator('[data-kpi-strip]');
  await expect(strip).toHaveAttribute('data-strip-mode', 'alarm');
  await expect(strip).toContainText(ko.strip.recentAlarm);
  await expect(strip).toContainText(ko.severity.critical);
  await expect(strip).toContainText(FAULT_ROBOT.serial_number);
  await expect(strip).not.toContainText(READY_ROBOT.serial_number);
  // The alarm lane now has several publishers (ADR-054), so no "contract pending" marker appears.
  await expect(strip).not.toContainText('계약 준비 중');

  // While an alarm holds the slot the KPIs step back: two things share one slot.
  await expect(strip.locator('[data-kpi="utilization"]')).toHaveCount(0);
});

test('monitor header - the cells keep their place and width whatever they count', async ({ page }) => {
  // Wide enough for every cell of a large site.
  await page.setViewportSize({ width: 1920, height: 900 });
  const small = [{ ...READY_ROBOT, serial_number: 'R1', battery: 0.09 }];
  const large = Array.from({ length: 300 }, (_, i) => ({
    ...WORKING_ROBOT,
    robot_id: `33333333-3333-3333-3333-${String(i).padStart(12, '0')}`,
    serial_number: `AMR-${String(i).padStart(4, '0')}-A`,
    battery: 1,
    x: i % 30,
    y: Math.floor(i / 30),
  }));
  let counts = { received: 0, completed: 0, missions: 0, tasks: 0 };
  let held = [{ ...HELD_ROWS[0], since_ms: 4200 }];
  const headers = {
    'access-control-allow-origin': '*',
    'access-control-allow-headers': 'authorization',
    'access-control-allow-methods': 'GET, OPTIONS',
  };
  await page.route('**/timeline/throughput**', (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill({ status: 204, headers })
      : route.fulfill({
          headers,
          json: {
            window_from_ms: 0,
            window_to_ms: 86_400_000,
            received_orders: counts.received,
            completed_orders: counts.completed,
            completed_missions: counts.missions,
            completed_tasks: counts.tasks,
          },
        }),
  );
  await page.route(fleetRoute('missions/held'), (route) =>
    route.request().method() === 'OPTIONS' ? route.fulfill({ status: 204, headers }) : route.fulfill({ headers, json: held }),
  );
  let robots: unknown[] = small;
  let say: (payload: string) => void = () => undefined;
  await page.routeWebSocket(WS_URL, (ws) => {
    say = (payload) => ws.send(payload);
    say(frame({ robots, events: [] }));
  });
  await page.goto('/fleet');

  const strip = page.locator('[data-kpi-strip]');
  const value = (key: string) => strip.locator(`[data-kpi="${key}"]`);
  const places = async () =>
    Object.fromEntries(
      await strip.locator('[data-kpi]').evaluateAll((cells) =>
        cells.map((cell) => {
          const { x, y, width } = cell.getBoundingClientRect();
          return [(cell as HTMLElement).dataset.kpi, [x, y, width].map(Math.round)] as const;
        }),
      ),
    );
  await expect(value('battery')).toContainText('R1');
  await expect(value('held')).toContainText('1');
  const before = await places();
  expect(Object.keys(before)).toHaveLength(6);

  // The next frame of the stream, from one robot at rest to three hundred at work.
  robots = large;
  say(frame({ robots, events: [] }));
  await expect(value('utilization')).toContainText('300/300');
  await expect(value('battery')).toContainText('AMR-0000-A');
  expect(await places()).toEqual(before);

  // With robots out of service, what the share is of can still be read, in full in the tooltip.
  robots = large.map((robot, i) => (i < 100 ? { ...robot, enabled: false } : robot));
  say(frame({ robots, events: [] }));
  const share = value('utilization').locator('[title]');
  await expect(share).toHaveText(
    ko.strip.utilizationOff.replace('{{count}}', '200').replace('{{total}}', '200').replace('{{off}}', '100'),
  );
  await expect(share).toHaveAttribute('title', new RegExp(ko.strip.offDuty.replace('{{count}}', '100')));
  expect(await share.evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
  expect(await places()).toEqual(before);

  // The counts the fleet adds up, from none to a large site's.
  counts = { received: 12_345, completed: 23_456, missions: 23_456, tasks: 98_765 };
  held = Array.from({ length: 12 }, (_, i) => ({ ...HELD_ROWS[0], mission_id: `held-${i}`, since_ms: 4200 - 999 * 60_000 }));
  await page.reload();
  await expect(value('throughput')).toContainText('23456');
  await expect(value('rate')).toContainText('190');
  await expect(value('held')).toContainText('12');
  expect(await places()).toEqual(before);
  // Nothing of it is cut short.
  expect(
    await strip.locator('[data-kpi-body] *').evaluateAll((parts) => parts.filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.textContent)),
  ).toEqual([]);
});

test('monitor header - a raised alarm event alone leaves the KPIs on the strip', async ({
  page,
}) => {
  // The default frame carries an `AlarmRaised` event but no standing alarm: the event belongs to
  // the operations panel, and the strip keeps the KPIs.
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  const strip = page.locator('[data-kpi-strip]');
  await expect(strip).toHaveAttribute('data-strip-mode', 'kpi');
  await expect(strip.locator('[data-kpi="utilization"]')).toHaveCount(1);
});

test('monitor header - the strip gives the slot back once the alarm clears', async ({
  page,
}) => {
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(frame({ alarms: ACTIVE_ALARMS }));
  });
  await page.goto('/fleet');

  const strip = page.locator('[data-kpi-strip]');
  await expect(strip).toHaveAttribute('data-strip-mode', 'alarm');
  // The Emergency clears and only the Warning still stands.
  socket!.send(frame({ sim_time_ms: 5200, alarms: [ACTIVE_ALARMS[0]] }));
  await expect(strip).toHaveAttribute('data-strip-mode', 'kpi');
});

test('monitor header - a cell that names robots picks them on the map, one per press', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  // All inside the seeded site, apart from one another: the lowest battery and two stalled robots.
  const low = { ...FAULT_ROBOT, x: 7, y: 4 };
  const stalledA = { ...WORKING_ROBOT, x: 3, y: 2 };
  const stalledB = {
    ...WORKING_ROBOT,
    robot_id: '44444444-4444-4444-4444-444444444444',
    serial_number: 'E2E-AMR-004',
    battery: 0.6,
    x: 5,
    y: 1,
  };
  await mockFleetSocket(page, frame({ robots: [low, stalledA, stalledB], events: [] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();

  const strip = page.locator('[data-kpi-strip]');
  await expect(strip).toHaveAttribute('data-strip-mode', 'kpi');
  await page.locator('[data-chip="robot"]').click();
  const selected = page.getByRole('option', { selected: true });
  // Whether a site point is on the map now. Not the exact centre: the view moves to the robot and
  // then on by as much as its popup needs to fit.
  const onMap = (robot: { x: number; y: number }) =>
    page.evaluate(([x, y]) => {
      const map = (
        window as unknown as {
          __probeLayoutTest: {
            map: { getPixelFromCoordinate(c: number[]): number[] | null; getSize(): number[] | undefined };
          };
        }
      ).__probeLayoutTest.map;
      const pixel = map.getPixelFromCoordinate([x, y]);
      const size = map.getSize();
      return !!pixel && !!size && pixel[0] >= 0 && pixel[1] >= 0 && pixel[0] <= size[0] && pixel[1] <= size[1];
    }, [robot.x, robot.y] as const);
  const shown = (robot: { x: number; y: number }) => expect.poll(() => onMap(robot)).toBe(true);

  // Close in on the far corner, where none of the three is on the map.
  await page.evaluate(() => {
    const view = (
      window as unknown as {
        __probeLayoutTest: {
          map: { getView(): { setCenter(c: number[]): void; setZoom(z: number): void; getMaxZoom(): number } };
        };
      }
    ).__probeLayoutTest.map.getView();
    view.setZoom(view.getMaxZoom());
    view.setCenter([0, 6]);
  });
  // Pixels come from the last frame drawn, so the check waits for the closer view to draw.
  for (const robot of [low, stalledA, stalledB]) await expect.poll(() => onMap(robot)).toBe(false);

  await strip.locator('[data-kpi="battery"]').click();
  await expect(selected).toContainText(low.serial_number);
  await shown(low);

  // Two stalled robots: each press moves on to the next, and the last leads back to the first.
  const stalled = strip.locator('[data-kpi="stalled"]');
  await stalled.click();
  await expect(selected).toContainText(stalledA.serial_number);
  await shown(stalledA);
  await stalled.click();
  await expect(selected).toContainText(stalledB.serial_number);
  await shown(stalledB);
  await stalled.click();
  await expect(selected).toContainText(stalledA.serial_number);

  // The cells are buttons a keyboard reaches as well.
  await strip.locator('[data-kpi="battery"]').focus();
  await page.keyboard.press('Enter');
  await expect(selected).toContainText(low.serial_number);
  await shown(low);
});

test('monitor - collapsing the operations panel gives its space to the map and keeps signals on the rail', async ({
  page,
}) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  const panel = page.getByRole('region', { name: ko.ops.title });
  await expect(panel.locator('[data-chip="all"]')).toBeVisible();

  const openWidth = (await panel.boundingBox())!.width;
  await panel.getByRole('button', { name: ko.ops.collapse }).click();

  // Collapsed, the feed and chips disappear and only the vertical rail remains.
  await expect(panel.locator('[data-chip="all"]')).toHaveCount(0);
  await expect(panel.getByText(ko.ops.title)).toBeVisible();
  // Collapsing must not hide signals: the unread badge stays on the rail.
  await expect(panel.locator('[data-ops-unread]')).toHaveText('1');

  // The map takes the freed space (its sibling is flex:1); that only holds if the panel really shrinks.
  await expect(async () => {
    expect((await panel.boundingBox())!.width).toBeLessThan(openWidth / 2);
  }).toPass();

  await panel.getByRole('button', { name: ko.ops.expand }).click();
  await expect(panel.locator('[data-chip="all"]')).toBeVisible();
});

test('monitor - the more menu lists only items that have an execution path', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  const panel = page.getByRole('region', { name: ko.ops.title });
  // Exact: "load older" in the same panel also says "more".
  await panel.getByRole('button', { name: ko.control.more, exact: true }).click();

  const menu = page.getByRole('menu', { name: ko.control.more });
  await expect(menu.locator('[data-menu-item="exportVisible"]')).toBeVisible();
  await expect(menu.locator('[data-menu-item="clearFeed"]')).toBeVisible();
  await expect(menu.locator('[data-menu-item="markAllRead"]')).toBeVisible();

  // Items that need a command Fleet does not offer are not listed at all, so no menu entry
  // does nothing when pressed.
  await expect(menu.getByRole('menuitem')).toHaveCount(3);

  // Clearing the feed really works (client timeline).
  await menu.locator('[data-menu-item="clearFeed"]').click();
  await expect(page.getByText(ko.event.MissionStarted)).toHaveCount(0);
});

/** One order, shaped like the server `OrderLive`. */
function order(externalId: string, state: string) {
  return {
    order_id: `00000000-0000-4000-8000-${externalId.padStart(12, '0')}`,
    external_id: externalId,
    source: 'OrderSimulator',
    state,
    origin: 'N-WH-N',
    destination: 'N-SHIP',
    payload_type: 'pallet',
    priority: 1,
    priority_by: 'order',
    mission_ids: state === 'Processing' ? ['m-1'] : [],
  };
}

/** Four orders: three wait for a robot at different priorities, and a robot took the fourth. */
function ordersByPriority() {
  const waits = (id: string, priority: number, by: string) => ({
    ...order(id, 'Processing'),
    mission_ids: ['m-2'],
    priority,
    priority_by: by,
  });
  return {
    orders: [waits('101', 1, 'order'), waits('102', 2, 'waiting'), waits('103', 3, 'person'), order('104', 'Processing')],
    missions: [
      { mission_id: 'm-1', state: 'Running', total_tasks: 4, completed_tasks: 1, waiting_for_robot: false },
      { mission_id: 'm-2', state: 'Running', total_tasks: 2, completed_tasks: 0, waiting_for_robot: true },
    ],
  };
}

test('monitor order tab - waiting orders are listed as they will be assigned, and a priority is changed', async ({ page }) => {
  await mockFleetSocket(page, frame(ordersByPriority()));
  const asked: unknown[] = [];
  const answers = [
    settingsReply({ error: 'taken', reason_code: 'fleet.order_assigned' }, 409),
    settingsReply({ order_id: order('101', '').order_id, from: 1, priority: 3 }, 202),
  ];
  await page.route('**/orders/*/priority', (route) => {
    if (route.request().method() === 'OPTIONS') {
      return route.fulfill({
        ...SETTINGS_PREFLIGHT,
        headers: { ...SETTINGS_PREFLIGHT.headers, 'access-control-allow-methods': 'POST, OPTIONS' },
      });
    }
    asked.push([new URL(route.request().url()).pathname, route.request().postDataJSON()]);
    return route.fulfill(answers[asked.length - 1]);
  });
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();
  await ops.locator('[data-stat="unassigned"]').click();

  // The most urgent first; the one a robot took is not here.
  const rows = ops.locator('[data-order]');
  await expect(rows).toHaveCount(3);
  expect(await rows.evaluateAll((els) => els.map((el) => el.getAttribute('data-order')))).toEqual(['103', '102', '101']);
  const row = (id: string) => ops.locator(`[data-order="${id}"]`);
  await expect(row('103').locator('[data-priority]')).toHaveText(ko.orderList.level['3']);
  // A level waiting raised is told apart from one a person set, and an order's own says nothing.
  await expect(row('103')).toContainText(ko.orderList.by.person);
  await expect(row('102')).toContainText(ko.orderList.by.waiting);
  await expect(row('102').locator('[data-priority-by] svg')).toHaveCount(1);
  await expect(row('103').locator('[data-priority-by] svg')).toHaveCount(0);
  await expect(row('101').locator('[data-priority-by]')).toHaveText('');

  await row('101').locator('[data-change-priority]').click();
  const dialog = page.getByRole('dialog');
  const submit = dialog.getByRole('button', { name: ko.orderList.submit, exact: true });
  await expect(submit).toBeDisabled();
  await dialog.getByRole('button', { name: ko.orderList.level['3'], exact: true }).click();
  await submit.click();
  // A robot took it while the question was open: the fleet's reason stands and nothing closes.
  await expect(dialog.locator('[data-priority-failed]')).toContainText(ko.server.fleet.order_assigned);
  await submit.click();
  await expect(dialog).toHaveCount(0);
  await expect(
    page.getByText(ko.orderList.result.unrecorded.replace('{{order}}', '101').replace('{{level}}', ko.orderList.level['3'])),
  ).toBeVisible();
  const path = `/orders/${order('101', '').order_id}/priority`;
  expect(asked).toEqual([[path, { priority: 3 }], [path, { priority: 3 }]]);

  // The level waiting raised can be taken as it is: it becomes the person's own.
  await row('102').locator('[data-change-priority]').click();
  await expect(submit).toBeEnabled();
  await expect(dialog).toContainText(ko.orderList.raisedLine);
  await page.keyboard.press('Escape');

  // An assigned order shows its priority, which can no longer change.
  await ops.locator('[data-stat="assigned"]').click();
  await expect(rows).toHaveCount(1);
  await expect(row('104').locator('[data-priority]')).toHaveText(ko.orderList.level['1']);
  await expect(ops.locator('[data-change-priority]')).toHaveCount(0);
});

test('monitor order tab - a role below manager reads the priorities and cannot change them', async ({ page }) => {
  await mockFleetSocket(page, frame(ordersByPriority()));
  await showAsOperator(page);
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();
  await ops.locator('[data-stat="unassigned"]').click();
  await expect(ops.locator('[data-order]')).toHaveCount(3);
  await expect(ops.locator('[data-change-priority]')).toHaveCount(0);
});

test('monitor order tab - while rewinding no priority can be changed, and the button says why', async ({ page }) => {
  const W = 1_700_000_000_000;
  await mockFleetSocket(page, frame({ ...ordersByPriority(), wall_time_ms: W + 20_000 }));
  await mockRewind(
    page,
    W,
    [10_000, 15_000, 20_000].map((t) => ({
      sim_time_ms: t,
      kind: 'Frame',
      payload: frame({ ...ordersByPriority(), sim_time_ms: t, wall_time_ms: W + t }),
    })),
  );
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();
  await ops.locator('[data-stat="unassigned"]').click();
  const change = ops.locator('[data-order="101"] [data-change-priority]');
  await expect(change).toBeEnabled();

  await page.getByRole('button', { name: ko.rewind.enterPause }).click();
  await expect(page.locator('[data-ops-rewind]')).toBeVisible();
  // The recorded orders stay listed with their buttons, every one of them disabled.
  await expect(ops.locator('[data-order]')).toHaveCount(3);
  await expect(ops.locator('[data-change-priority]:disabled')).toHaveCount(3);
  // The disabled button takes no pointer, so the reason hangs on what wraps it.
  await change.locator('..').hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.orderList.rewindBlocked);

  await page.getByRole('button', { name: ko.rewind.returnLive }).click();
  await expect(change).toBeEnabled();
});

test('monitor order tab - an order says its withdrawal was refused, why and when, and where it went before', async ({ page }) => {
  const at = Date.UTC(2026, 11, 26, 5, 3);
  const { orders, missions } = ordersByPriority();
  const plain = order('105', 'Processing');
  const before = 'LINE-A-INBOUND-EQUIPMENT-0012-PORT-03';
  await mockFleetSocket(
    page,
    frame({
      missions,
      orders: [
        ...orders,
        { ...plain, cancel_refusal: { at_ms: at, reason: 'payload_aboard' } },
        {
          ...order('106', 'Processing'),
          destination: 'N-WH-S',
          destination_changed_from: before,
          cancel_refusal: { at_ms: at, reason: 'payload_may_be_aboard' },
        },
      ],
    }),
  );
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();
  await ops.locator('[data-stat="assigned"]').click();
  const row = (id: string) => ops.locator(`[data-order="${id}"]`);
  const said = ko.orderList;
  const time = await page.evaluate((ms) => {
    const d = new Date(ms);
    return [d.getHours(), d.getMinutes()].map((n) => String(n).padStart(2, '0')).join(':');
  }, at);

  await expect(row('105').locator('[data-cancel-refused]')).toHaveText(
    `${said.cancelRefused} · ${said.cancelRefusedWhy.payload_aboard}${time}`,
  );
  await expect(row('105').locator('[data-destination-changed]')).toHaveCount(0);
  await expect(row('106').locator('[data-cancel-refused]')).toContainText(said.cancelRefusedWhy.payload_may_be_aboard);
  await expect(row('106')).toContainText('N-WH-N → N-WH-S');
  await expect(row('106').locator('[data-destination-changed]')).toHaveText(
    said.destinationChanged.replace('{{from}}', before),
  );
  // An order nobody asked to withdraw or send elsewhere says neither.
  await expect(row('104').locator('[data-cancel-refused], [data-destination-changed]')).toHaveCount(0);
  // Neither line is cut off, however long the place's name is.
  for (const line of await ops.locator('[data-cancel-refused] p:first-child, [data-destination-changed]').all()) {
    expect(await line.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  }
});

test('monitor order tab - an order whose work was given out again says how often and what came before, quietly', async ({ page }) => {
  const { orders, missions } = ordersByPriority();
  const again = (times: number, reason: string, robot: { robot_id: string }) => ({
    given_again: { times, reason, robot_id: robot.robot_id },
  });
  const sent = (over: object, serial = READY_ROBOT.serial_number) =>
    frame({
      robots: [{ ...READY_ROBOT, serial_number: serial }, FAULT_ROBOT],
      missions,
      orders: [...orders, { ...order('105', 'Processing'), ...over }],
    });
  let say: ((text: string) => void) | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    say = (text) => ws.send(text);
    ws.send(sent({}));
  });
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();
  await ops.locator('[data-stat="assigned"]').click();
  const line = ops.locator('[data-order="105"] [data-given-again]');
  await expect(ops.locator('[data-order="105"]')).toBeVisible();
  await expect(ops.locator('[data-given-again]')).toHaveCount(0);

  // The row on screen follows the frames: a second time, another reason, and the robot's new name.
  const words = (times: number, robot: string, reason: string) => `${times}번째 다시 맡김 · 앞 로봇 ${robot}: ${reason}`;
  const cause = ko.held.causes;
  say!(sent(again(1, 'task_failed', READY_ROBOT)));
  await expect(line).toHaveText(words(1, READY_ROBOT.serial_number, cause.task_failed));
  say!(sent(again(2, 'dispatch_refused', FAULT_ROBOT)));
  await expect(line).toHaveText(words(2, FAULT_ROBOT.serial_number, cause.dispatch_refused));
  say!(sent(again(2, 'dispatch_refused', READY_ROBOT), 'AMR-RENAMED'));
  await expect(line).toHaveText(words(2, 'AMR-RENAMED', cause.dispatch_refused));

  // Nothing is asked of anybody, so it is drawn as the route above it is, and cut off nowhere.
  const colour = (at: Locator) => at.evaluate((el) => getComputedStyle(el).color);
  expect(await colour(line)).toBe(await colour(ops.locator('[data-order="105"] p', { hasText: 'N-WH-N' })));
  expect(await line.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/given-again.png` });
});

/** When each medium of {@link stubSignalMap} was first heard. */
const HEARD_SINCE = { wifi: 1_699_500_000_000, cellular: 1_699_900_000_000 };

/** The answers of the signal map: a dead block, a cell of each other grade, and a second medium. */
async function stubSignalMap(page: Page, asked: string[] = []) {
  const cell = (x: number, y: number, grade: string, medium = 'wifi') => ({
    x, y, grade, medium, samples: 60, drops: 0, drop_ms: 0, last_ms: 1_700_000_000_000, low_dbm: -70, median_dbm: -60,
  });
  const cells = [
    ...[21, 23, 25].flatMap((x) => [29, 31].map((y) => cell(x, y, 'dead'))),
    cell(27, 29, 'bad'), cell(27, 31, 'weak'), cell(29, 29, 'good'), cell(29, 31, 'unknown'),
    cell(41, 11, 'weak', 'cellular'),
  ];
  const zone = (over: object) => ({
    medium: 'wifi', x: 23, y: 30, min_x: 20, min_y: 28, max_x: 26, max_y: 32, area_m2: 24,
    drops: 9, drops_per_hour: 0.8, drop_ms: 60_000, robots: 2, low_dbm: -92, ...over,
  });
  const zones = [zone({}), zone({ x: 50, y: 10, min_x: 49, min_y: 9, max_x: 51, max_y: 11, area_m2: 4, drops: 0, drops_per_hour: 0, robots: 0 })];
  const drop = { medium: 'wifi', robot_id: READY_ROBOT.robot_id, started_ms: 1, duration_ms: 9000, from_x: 21, from_y: 29, to_x: 27, to_y: 31 };
  await page.route(fleetRoute('signal/'), (route) => {
    const url = new URL(route.request().url());
    asked.push(url.pathname + url.search);
    const kind = url.pathname.split('/').at(-1);
    // As the fleet answers: of the medium asked for, or of all of them when none is.
    const medium = url.searchParams.get('medium');
    const told = <T extends { medium: string }>(all: T[]) => all.filter((one) => medium === null || one.medium === medium);
    const since = Object.entries(HEARD_SINCE).filter(([heard]) => medium === null || heard === medium).map(([, at]) => at);
    const window = {
      cell_m: 2, days: 7, every_secs: 600, from_ms: 1_699_000_000_000, map_id: 'm',
      last_ms: since.length ? 1_700_000_000_000 : null, observed_since_ms: since.length ? Math.min(...since) : null,
    };
    const body =
      kind === 'cells' ? { cells: told(cells), total_cells: told(cells).length, window }
      : kind === 'zones' ? { zones: told(zones), total_zones: told(zones).length, window }
      : { days: 7, from_ms: 0, more: false, drops: told([drop]) };
    return route.fulfill({ json: body, headers: { 'access-control-allow-origin': '*' } });
  });
}

test('monitor map - the signal map is off until asked for, tells its grades apart and takes the map to a dead zone', async ({ page }) => {
  const asked: string[] = [];
  await stubSignalMap(page, asked);
  await mockFleetSocket(page, frame({}));
  await page.goto('/fleet');
  const card = page.getByTestId('signal-card');
  await expect(page.locator('.ol-viewport').first()).toBeVisible();
  await expect(card).toHaveCount(0);
  expect(asked).toEqual([]);

  await page.getByRole('button', { name: ko.map.layers }).click();
  await page.locator('[data-signal-toggle]').click();
  await page.keyboard.press('Escape');
  const said = ko.signalMap;
  const since = card.locator('[data-signal-since]');
  await expect(since).toContainText('부터 모음 · 10분마다 더해짐');
  await expect(since).toHaveAttribute('data-signal-since', String(HEARD_SINCE.wifi));
  expect(asked.sort()).toEqual([
    ...['cellular', 'unknown', 'wifi'].map((medium) => `/signal/cells?days=7&medium=${medium}`),
    ...['cellular', 'wifi'].map((medium) => `/signal/zones?days=7&medium=${medium}`),
  ]);
  // Every grade has its word beside its mark, and a place no robot was in is told from a weak one.
  await expect(card.locator('[data-signal-legend]')).toHaveText(Object.values({ good: said.grade.good, weak: said.grade.weak, bad: said.grade.bad, dead: said.grade.dead, unknown: said.grade.unknown }));
  await expect(card.getByText(said.bare)).toBeVisible();

  // One medium at a time: the zones are those of the one shown.
  const zones = card.locator('[data-signal-zone]');
  await expect(zones).toHaveCount(2);
  await expect(zones.nth(0)).toContainText('24 m²');
  await expect(zones.nth(0)).toContainText('시간당 0.8번 끊김 · 로봇 2대 · -92 dBm');
  await expect(zones.nth(1)).toContainText(said.zoneBySignal);
  await zones.nth(0).click();
  await expect(zones.nth(0)).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(async () => { const at = await mapView(page); return [Math.round(at.x), Math.round(at.y)]; }).toEqual([23, 30]);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/signal-map.png` });
  await card.getByRole('button', { name: said.media.cellular }).click();
  await expect(zones).toHaveCount(0);
  await expect(card.getByText(said.noZones)).toBeVisible();
  // Since when the one shown was heard, not the one heard first.
  await expect(since).toHaveAttribute('data-signal-since', String(HEARD_SINCE.cellular));
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/signal-cellular.png` });

  // Where reports broke off is asked for only when it is to be shown.
  await card.getByRole('button', { name: said.media.wifi }).click();
  await card.getByRole('checkbox').check();
  await expect.poll(() => asked.filter((path) => path.startsWith('/signal/drops')).sort()).toEqual([
    '/signal/drops?days=7&medium=cellular',
    '/signal/drops?days=7&medium=wifi',
  ]);
  await card.getByRole('button', { name: '30일', exact: true }).click();
  await expect.poll(() => asked).toContain('/signal/cells?days=30&medium=wifi');
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/signal-drops.png` });

  // Folded, the card uncovers the map and the marks stay on it.
  await card.getByRole('button', { name: said.fold }).click();
  await expect(zones.first()).toBeHidden();
  const drawn = () => page.evaluate(() => (window as unknown as { __probeLayoutTest: { signal: { getVisible(): boolean } } }).__probeLayoutTest.signal.getVisible());
  expect(await drawn()).toBe(true);
  await card.getByRole('button', { name: said.close }).click();
  await expect(card).toHaveCount(0);
  expect(await drawn()).toBe(false);
});

test('monitor map - a signal map that cannot be read says why, and one with nothing yet is not said to be free of dead zones', async ({ page }) => {
  let answer: 'down' | 'empty' = 'down';
  const window = { cell_m: 2, days: 7, every_secs: 600, from_ms: 0, last_ms: null, observed_since_ms: null, map_id: 'm' };
  await page.route(fleetRoute('signal/'), (route) =>
    answer === 'down'
      ? route.fulfill({ status: 503, contentType: 'application/problem+json', body: JSON.stringify({ reason_code: 'fleet.ledger_not_reached', error: 'the ledger is not reached yet' }), headers: { 'access-control-allow-origin': '*' } })
      : route.fulfill({ json: { cells: [], total_cells: 0, zones: [], total_zones: 0, window }, headers: { 'access-control-allow-origin': '*' } }),
  );
  await mockFleetSocket(page, frame({}));
  await page.goto('/fleet');
  await page.getByRole('button', { name: ko.map.layers }).click();
  await page.locator('[data-signal-toggle]').click();
  await page.keyboard.press('Escape');
  const card = page.getByTestId('signal-card');
  await expect(card.getByRole('alert')).toContainText('관제 데이터베이스를 확인하세요');
  answer = 'empty';
  await card.getByRole('alert').getByRole('button').click();
  await expect(card.getByRole('alert')).toHaveCount(0);
  await expect(card.getByText(ko.signalMap.zonesUnknown)).toBeVisible();
  await expect(card.getByText(ko.signalMap.noZones)).toHaveCount(0);
});

test('monitor order tab - a cancelled order that is still listed says what for and which robot it waits for', async ({ page }) => {
  const { orders, missions } = ordersByPriority();
  const waits = (cause: string, ...robots: Array<{ robot_id: string }>) => ({
    cancel_waits_for: { cause, robot_ids: robots.map((r) => r.robot_id) },
  });
  const sent = (over: object) =>
    frame({
      missions,
      orders: [
        ...orders,
        { ...order('105', 'Processing'), ...over },
        { ...order('106', 'Processing'), ...waits('world_swap') },
      ],
    });
  let say: ((text: string) => void) | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    say = (text) => ws.send(text);
    ws.send(sent({}));
  });
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();
  await ops.locator('[data-stat="assigned"]').click();
  const line = (id: string) => ops.locator(`[data-order="${id}"] [data-cancel-waits]`);
  const said = ko.orderList;
  const cause = ko.held.causes;
  await expect(line('106')).toHaveText(`${said.cancelling} · ${cause.world_swap} · ${said.cancelWaitsUnnamed}`);
  await expect(line('105')).toHaveCount(0);
  await expect(line('104')).toHaveCount(0);

  // A row on screen follows the frames: cancelled, one robot's answer in, and the other's left.
  const both = `${READY_ROBOT.serial_number}, ${FAULT_ROBOT.serial_number}`;
  say!(sent(waits('operator_cancel', READY_ROBOT, FAULT_ROBOT)));
  await expect(line('105')).toHaveText(
    `${said.cancelling} · ${cause.operator_cancel} · ${said.cancelWaits.replace('{{robots}}', both)}`,
  );
  say!(sent(waits('operator_cancel', FAULT_ROBOT)));
  await expect(line('105')).toHaveText(
    `${said.cancelling} · ${cause.operator_cancel} · ${said.cancelWaits.replace('{{robots}}', FAULT_ROBOT.serial_number)}`,
  );
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/cancel-waits.png` });
});

test('monitor order tab - the listed orders are exported in their order, with who set each priority', async ({ page }) => {
  const at = Date.UTC(2026, 11, 26, 5, 3);
  const { orders, missions } = ordersByPriority();
  const [first, ...rest] = orders;
  const changed = {
    ...first,
    destination_changed_from: 'N-WH-S',
    cancel_refusal: { at_ms: at, reason: 'payload_aboard' },
    cancel_waits_for: { cause: 'operator_cancel', robot_ids: [READY_ROBOT.robot_id] },
  };
  await mockFleetSocket(page, frame({ missions, orders: [changed, ...rest] }));
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();
  await ops.locator('[data-stat="unassigned"]').click();
  await expect(ops.locator('[data-order]')).toHaveCount(3);

  await ops.getByRole('button', { name: ko.control.more, exact: true }).click();
  const menu = page.getByRole('menu', { name: ko.control.more });
  // Open orders are current state the fleet resends, so there is nothing to clear.
  await expect(menu.locator('[data-menu-item="clearFeed"]')).toHaveCount(0);
  const started = page.waitForEvent('download');
  await menu.locator('[data-menu-item="exportVisible"]').click();
  const download = await started;
  expect(download.suggestedFilename()).toBe('probe-orders-unassigned.csv');

  const e = ko.export;
  const line = (id: string, level: '1' | '2' | '3', by: 'order' | 'waiting' | 'person', ...upstream: string[]) =>
    [id, 'N-WH-N', 'N-SHIP', 'pallet', ko.orderList.level[level], ko.orderList.by[by], ...upstream].join(',');
  const told = await page.evaluate((ms) => {
    const d = new Date(ms);
    const [month, day, hour, minute] = [d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes()].map((n) =>
      String(n).padStart(2, '0'),
    );
    return `${d.getFullYear()}-${month}-${day} ${hour}:${minute}`;
  }, at);
  expect((await readFile(await download.path(), 'utf8')).replace(/^\uFEFF/, '').split('\r\n')).toEqual([
    [
      ...[e.order, e.origin, e.destination, e.payload, ko.orderList.priority, e.prioritySetBy],
      ...[e.destinationBefore, ko.orderList.cancelRefused, e.cancelRefusedAt],
      ...[ko.orderList.cancelling, e.cancelWaitsRobots],
    ].join(','),
    line('103', '3', 'person', '', '', '', '', ''),
    line('102', '2', 'waiting', '', '', '', '', ''),
    line(
      ...(['101', '1', 'order', 'N-WH-S', ko.orderList.cancelRefusedWhy.payload_aboard, told] as const),
      ...[ko.held.causes.operator_cancel, READY_ROBOT.serial_number],
    ),
  ]);
});

test('monitor order tab - assigned/unassigned count orders a robot took and orders still waiting for one', async ({ page }) => {
  await mockFleetSocket(
    page,
    frame({
      orders: [
        order('1', 'Processing'),
        // Turned into a mission the moment it came in, but no robot took it yet.
        { ...order('2', 'Processing'), mission_ids: ['m-2'] },
        order('3', 'Received'),
        // Finished orders stay on screen briefly but are not in the open order count.
        order('4', 'Completed'),
      ],
      missions: [
        { mission_id: 'm-1', state: 'Running', total_tasks: 4, completed_tasks: 1, waiting_for_robot: false },
        { mission_id: 'm-2', state: 'Running', total_tasks: 2, completed_tasks: 0, waiting_for_robot: true },
      ],
    }),
  );
  await page.goto('/fleet');

  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();

  await expect(ops.locator('[data-stat="assigned"]')).toContainText('1');
  await expect(ops.locator('[data-stat="unassigned"]')).toContainText('2');

  // The no-contract marker being gone from this spot is the observable result; if the
  // asterisk returns, the order axis has regressed.
  await expect(ops.getByText('계약 준비 중')).toHaveCount(0);
  await expect(ops.locator('[data-stat] span[aria-hidden]')).toHaveCount(0);

  // The order cell on the all tab also counts open orders, not events.
  await ops.locator('[data-chip="all"]').click();
  await expect(ops.locator('[data-stat="order"]')).toContainText('3');
});

/** Answers a cross-origin settings preflight: Authorization + Content-Type need PUT allowed. */
const SETTINGS_PREFLIGHT = {
  status: 204,
  headers: {
    'access-control-allow-origin': '*',
    'access-control-allow-headers': 'authorization, content-type',
    'access-control-allow-methods': 'GET, PUT, OPTIONS',
  },
};

/** A JSON reply the console may read cross-origin. */
function settingsReply(body: unknown, status = 200) {
  return {
    status,
    headers: { 'access-control-allow-origin': '*' },
    contentType: 'application/json',
    body: JSON.stringify(body),
  };
}

const COMMS = {
  offline_after_secs: 10,
  min_offline_after_secs: 3,
  max_offline_after_secs: 300,
  default_offline_after_secs: 10,
  danger_after_mins: 5,
  min_danger_after_mins: 1,
  max_danger_after_mins: 60,
  default_danger_after_mins: 5,
  restart_claim_secs: 120,
  min_restart_claim_secs: 30,
  max_restart_claim_secs: 1800,
  default_restart_claim_secs: 120,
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
};

/** `GET /config/retention` at the fleet's defaults. */
const RETENTION = {
  ops_history_retention_days: 30,
  rewind_retention_hours: 24,
  order_retention_days: 90,
  min_order_retention_days: 7,
  max_order_retention_days: 3650,
  default_order_retention_days: 90,
  boundary_kind: 'calendar-day',
  boundary_utc_offset_minutes: 540,
};

/** `GET /config/intake` on a fleet that follows its robots. */
const INTAKE = {
  max_live_orders: null,
  applied_max_live_orders: 200,
  default_max_live_orders: 200,
  min_max_live_orders: 10,
  max_max_live_orders: 5000,
};

/** `GET /config/network` at the fleet's defaults. */
const NETWORK = {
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
};

/** `GET /config/layout-rollout` at the fleet's defaults. */
const LAYOUT_ROLLOUT = {
  take_limit_s: 120,
  min_take_limit_s: 30,
  max_take_limit_s: 900,
  default_take_limit_s: 120,
  fetches_at_once: 8,
  min_fetches_at_once: 1,
  max_fetches_at_once: 32,
  default_fetches_at_once: 8,
};

const SW_UPDATE = {
  timeout_mins: 20,
  min_timeout_mins: 5,
  max_timeout_mins: 240,
  default_timeout_mins: 20,
};

const DRIVE_STALL = {
  timeout_s: 30,
  min_timeout_s: 10,
  max_timeout_s: 600,
  default_timeout_s: 30,
  danger_after_s: 180,
  min_danger_after_s: 60,
  max_danger_after_s: 3600,
  default_danger_after_s: 180,
};

/** `GET /config/clock-tolerance` at the fleet's defaults. */
const CLOCK_TOLERANCE = {
  warn_ms: 1000,
  error_ms: 5000,
  min_ms: 100,
  max_ms: 3_600_000,
  default_warn_ms: 1000,
  default_error_ms: 5000,
};

/**
 * Answers every `GET /config/*` read of the settings dialog at the fleet's defaults, so the dialog
 * opens; a test routes the one it exercises after this, and that route wins.
 */
async function routeFleetConfig(page: Page) {
  const reads: Record<string, unknown> = {
    retention: RETENTION,
    intake: INTAKE,
    network: NETWORK,
    comms: COMMS,
    'sw-update': SW_UPDATE,
    'drive-stall': DRIVE_STALL,
    'layout-rollout': LAYOUT_ROLLOUT,
    'clock-tolerance': CLOCK_TOLERANCE,
  };
  for (const [path, body] of Object.entries(reads)) {
    await page.route(`**/config/${path}`, (route) =>
      route.request().method() === 'OPTIONS' ? route.fulfill(SETTINGS_PREFLIGHT) : route.fulfill(settingsReply(body)),
    );
  }
}

test('monitor view - rewind bar gear -> fleet settings save round trip', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);

  // Intercepts Fleet `/config/retention` and `/config/comms`: GET returns the current values, PUT
  // echoes the update.
  let retentionPut: Record<string, number> | null = null;
  let commsPut: Record<string, number> | null = null;
  let comms: Record<string, number> = COMMS;
  let swUpdatePut: Record<string, number> | null = null;
  let rolloutPut: Record<string, number> | null = null;
  await page.route('**/config/layout-rollout', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') {
      rolloutPut = req.postDataJSON() as Record<string, number>;
      return route.fulfill(settingsReply({ ...LAYOUT_ROLLOUT, ...rolloutPut }));
    }
    return route.fulfill(settingsReply(LAYOUT_ROLLOUT));
  });
  await page.route('**/config/sw-update', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') {
      swUpdatePut = req.postDataJSON() as Record<string, number>;
      return route.fulfill(settingsReply({ ...SW_UPDATE, timeout_mins: swUpdatePut.timeout_mins }));
    }
    return route.fulfill(settingsReply(SW_UPDATE));
  });
  await page.route('**/config/retention', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') {
      retentionPut = req.postDataJSON() as Record<string, number>;
      return route.fulfill(settingsReply({ ...RETENTION, ...retentionPut }));
    }
    return route.fulfill(settingsReply(RETENTION));
  });
  await page.route('**/config/comms', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') {
      commsPut = req.postDataJSON() as Record<string, number>;
      comms = { ...comms, ...commsPut };
    }
    return route.fulfill(settingsReply(comms));
  });

  await page.goto('/fleet');
  await expect(page.locator('[data-rewind-bar]')).toBeVisible();

  // The gear at the right end of the rewind bar opens the dialog.
  await page.locator('[data-fleet-settings]').click();
  await expect(page.getByText(ko.fleetSettings.title, { exact: true })).toBeVisible();

  // The server's current values fill the fields (30 days, 24 hours, 10 seconds).
  const hist = page.locator('[data-settings-field="hist"]');
  const rec = page.locator('[data-settings-field="rec"]');
  const offline = page.locator('[data-settings-field="offline"]');
  const swUpdate = page.locator('[data-settings-field="swUpdate"]');
  await expect(hist).toHaveValue('30');
  await expect(rec).toHaveValue('24');
  await expect(offline).toHaveValue('10');
  await expect(swUpdate).toHaveValue('20');

  // Below the range the field says so and save stays locked.
  await offline.fill('2');
  await expect(page.getByRole('button', { name: ko.fleetSettings.save })).toBeDisabled();

  // History to 7 days and the threshold to 20 seconds: one save sends each to its own surface.
  await hist.fill('7');
  await offline.fill('20');
  await swUpdate.fill('45');
  await page.getByRole('button', { name: ko.fleetSettings.save }).click();
  // A shorter history deletes what is older, so the save asks first.
  await page.getByRole('button', { name: ko.fleetSettings.shrink.save }).click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  expect(retentionPut).toEqual({ ops_history_retention_days: 7, rewind_retention_hours: 24 });
  // The danger threshold was left alone, so the PUT leaves it out and the fleet keeps it.
  expect(commsPut).toEqual({ offline_after_secs: 20 });
  expect(swUpdatePut).toEqual({ timeout_mins: 45 });

  // After saving the values equal the applied ones, so save locks again (no changes).
  await expect(page.getByRole('button', { name: ko.fleetSettings.save })).toBeDisabled();

  // The danger threshold: past its range save locks; within it, it rides the same comms PUT.
  const danger = page.locator('[data-settings-field="danger"]');
  await expect(danger).toHaveValue('5');
  await danger.fill('61');
  await expect(page.getByRole('button', { name: ko.fleetSettings.save })).toBeDisabled();
  await danger.fill('15');
  await page.getByRole('button', { name: ko.fleetSettings.save }).click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  expect(commsPut).toEqual({ offline_after_secs: 20, danger_after_mins: 15 });
  await expect(page.getByRole('button', { name: ko.fleetSettings.save })).toBeDisabled();

  // The wait for robots after a restart rides the same PUT, alone: the danger threshold saved
  // before is not sent again.
  const restartClaim = page.locator('[data-settings-field="restartClaim"]');
  await expect(restartClaim).toHaveValue('120');
  await restartClaim.fill('1801');
  await expect(page.getByRole('button', { name: ko.fleetSettings.save })).toBeDisabled();
  await restartClaim.fill('300');
  await page.getByRole('button', { name: ko.fleetSettings.save }).click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  expect(commsPut).toEqual({ offline_after_secs: 20, restart_claim_secs: 300 });
  await expect(restartClaim).toHaveValue('300');
  await expect(page.getByRole('button', { name: ko.fleetSettings.save })).toBeDisabled();

  // The layout rollout: its own section, both values in one PUT even when one changed.
  await expect(page.getByText(ko.fleetSettings.section.layoutRollout, { exact: true })).toBeVisible();
  const takeLimit = page.locator('[data-settings-field="takeLimit"]');
  const fetches = page.locator('[data-settings-field="fetchesAtOnce"]');
  await expect(takeLimit).toHaveValue('120');
  await expect(fetches).toHaveValue('8');
  await fetches.fill('33');
  await expect(page.getByRole('button', { name: ko.fleetSettings.save })).toBeDisabled();
  await fetches.fill('4');
  await page.getByRole('button', { name: ko.fleetSettings.save }).click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  expect(rolloutPut).toEqual({ take_limit_s: 120, fetches_at_once: 4 });
  await expect(page.getByRole('button', { name: ko.fleetSettings.save })).toBeDisabled();
});

/**
 * The settings that used to be the fleet's environment only. Every part is answered by a store that
 * keeps what was put, so a value is proven kept by opening the dialog again.
 */
test('monitor view - fleet settings keep each value that was an environment variable, and leave the rest', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  const store: Record<string, Record<string, unknown>> = { retention: RETENTION, intake: INTAKE, network: NETWORK, comms: COMMS };
  const puts: Array<[string, unknown]> = [];
  for (const part of Object.keys(store)) {
    await page.route(`**/config/${part}`, (route) => {
      const req = route.request();
      if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
      if (req.method() === 'PUT') {
        const body = req.postDataJSON() as Record<string, unknown>;
        puts.push([part, body]);
        store[part] = { ...store[part], ...body };
      }
      return route.fulfill(settingsReply(store[part]));
    });
  }
  await page.goto('/fleet');
  const field = (key: string) => page.locator(`[data-settings-field="${key}"]`);
  const dialog = page.getByRole('dialog', { name: ko.fleetSettings.title });
  const save = page.getByRole('button', { name: ko.fleetSettings.save, exact: true });
  const open = async () => {
    await page.locator('[data-fleet-settings]').click();
    await expect(field('offline')).toBeVisible();
  };
  await open();
  // All of it shows without scrolling, which is why the dialog has two columns. On a screen too low
  // for that the fields scroll, and the title and the buttons stay.
  const content = page.locator('.MuiDialogContent-root');
  const past = () => content.evaluate((el) => el.scrollHeight - el.clientHeight);
  await page.setViewportSize({ width: 1600, height: 900 });
  await expect.poll(past).toBeLessThanOrEqual(0);
  await page.setViewportSize({ width: 1280, height: 720 });
  await expect.poll(past).toBeGreaterThan(0);
  await field('linkDropGap').scrollIntoViewIfNeeded();
  await expect(save).toBeInViewport();
  await expect(dialog.getByText(ko.fleetSettings.title, { exact: true })).toBeInViewport();

  // Empty means the guard follows the robots: the field shows what that gives now.
  await expect(field('maxLiveOrders')).toHaveValue('');
  await expect(field('maxLiveOrders')).toHaveAttribute('placeholder', ko.fleetSettings.auto.replace('{{value}}', '200'));

  const cases: Array<[string, string, string, Record<string, unknown>]> = [
    ['orderRetention', '120', 'retention', { ops_history_retention_days: 30, rewind_retention_hours: 24, order_retention_days: 120 }],
    ['maxLiveOrders', '400', 'intake', { max_live_orders: 400 }],
    ['offGraphFactor', '1.2', 'network', { off_graph_size_factor: 1.2 }],
    ['offGraphDistance', '0.8', 'network', { off_graph_tolerance_m: 0.8 }],
    ['worldSwapPark', '25', 'network', { world_swap_park_limit_m: 25 }],
    ['newPlaceWait', '90', 'comms', { offline_after_secs: 10, new_place_wait_secs: 90 }],
    ['weakWifi', '-80', 'comms', { offline_after_secs: 10, weak_wifi_dbm: -80 }],
    ['weakCellular', '-105', 'comms', { offline_after_secs: 10, weak_cellular_dbm: -105 }],
    ['weakAfter', '20', 'comms', { offline_after_secs: 10, weak_after_secs: 20 }],
    ['linkDropGap', '5', 'comms', { offline_after_secs: 10, link_drop_gap_secs: 5 }],
  ];
  for (const [key, value, part, body] of cases) {
    puts.length = 0;
    await field(key).fill(value);
    await save.click();
    await expect(page.locator('[data-settings-applied]')).toBeVisible();
    // Its own part alone, and in it no other value that a save would fix in place of the host's.
    expect(puts).toEqual([[part, body]]);
    await expect(save).toBeDisabled();
  }

  await page.getByRole('button', { name: ko.fleetSettings.cancel, exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await open();
  for (const [key, value] of cases) await expect(field(key)).toHaveValue(value);
  await expect(field('restartClaim')).toHaveValue('120');

  // The gap kept above may not be longer than the offline threshold: whichever of the two is
  // changed says so and holds the save.
  const { comms, linkDropGap } = ko.fleetSettings;
  await field('offline').fill('4');
  await expect(dialog.getByText(comms.order.replace('{{limit}}', '5'))).toBeVisible();
  await expect(save).toBeDisabled();
  await field('offline').fill('10');
  await field('linkDropGap').fill('11');
  await expect(dialog.getByText(linkDropGap.order.replace('{{limit}}', '10'))).toBeVisible();
  await expect(save).toBeDisabled();
  await field('linkDropGap').fill('5');

  // Emptied again, the guard goes back to following the robots, and that is sent as a choice.
  puts.length = 0;
  await field('maxLiveOrders').fill('');
  await save.click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  expect(puts).toEqual([['intake', { max_live_orders: null }]]);
});

test('monitor view - shortening how long the fleet keeps records asks first, and cancel sends nothing', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  const puts: unknown[] = [];
  await page.route('**/config/retention', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() !== 'PUT') return route.fulfill(settingsReply(RETENTION));
    puts.push(req.postDataJSON());
    return route.fulfill(settingsReply({ ...RETENTION, ...(req.postDataJSON() as object) }));
  });
  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  const orders = page.locator('[data-settings-field="orderRetention"]');
  await orders.fill('30');
  await page.locator('[data-settings-field="rec"]').fill('48');
  await page.getByRole('button', { name: ko.fleetSettings.save, exact: true }).click();

  // Only the shortened period is named; the lengthened one deletes nothing.
  const shrink = page.locator('[data-settings-shrink]');
  await expect(shrink).toHaveText(`${ko.fleetSettings.orderRetention.label}90일 → 30일`);
  await page.getByRole('button', { name: ko.fleetSettings.cancel }).last().click();
  await expect(shrink).toHaveCount(0);
  expect(puts).toEqual([]);
  await expect(orders).toHaveValue('30');

  await page.getByRole('button', { name: ko.fleetSettings.save, exact: true }).click();
  await page.getByRole('button', { name: ko.fleetSettings.shrink.save }).click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  expect(puts).toEqual([{ ops_history_retention_days: 30, rewind_retention_hours: 48, order_retention_days: 30 }]);
});

test('monitor view - fleet settings whose recording does not run say which periods have no effect', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  let recording = false;
  await page.route(/\/rewind\/manifest/, (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    return recording
      ? route.fulfill(settingsReply({ segments: [], wall_from_ms: 0, wall_to_ms: 0, sim_from_ms: 0, sim_to_ms: 0 }))
      : route.fulfill(settingsReply({ error: 'off', reason_code: 'fleet.recording_off' }, 503));
  });
  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  const note = page.locator('[data-settings-no-recording]');
  await expect(note).toHaveText(ko.fleetSettings.noRecording);
  await expect(page.locator('[data-settings-field="orderRetention"]')).toBeEnabled();
  await page.getByRole('button', { name: ko.fleetSettings.cancel, exact: true }).click();
  recording = true;
  await page.locator('[data-fleet-settings]').click();
  await expect(page.locator('[data-settings-field="orderRetention"]')).toBeEnabled();
  await expect(note).toHaveCount(0);
});

test('monitor view - fleet settings without recording still set the offline threshold', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  await page.route('**/config/retention', (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill(SETTINGS_PREFLIGHT)
      : route.fulfill({ status: 503, headers: { 'access-control-allow-origin': '*' }, json: { error: 'off', reason_code: 'fleet.recording_off' } }),
  );
  // The host set a wait outside the range the console may set: it shows as it is, and neither locks
  // the save nor goes with it.
  const hostSet = { ...COMMS, restart_claim_secs: 10 };
  let commsPut: Record<string, number> | null = null;
  await page.route('**/config/comms', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') {
      commsPut = req.postDataJSON() as Record<string, number>;
      return route.fulfill(settingsReply({ ...hostSet, offline_after_secs: commsPut.offline_after_secs }));
    }
    return route.fulfill(settingsReply(hostSet));
  });

  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  await expect(page.locator('[data-settings-unavailable="retention"]')).toBeVisible();
  await expect(page.locator('[data-settings-field="hist"]')).toHaveCount(0);

  await expect(page.locator('[data-settings-field="restartClaim"]')).toHaveValue('10');
  await page.locator('[data-settings-field="offline"]').fill('30');
  await page.getByRole('button', { name: ko.fleetSettings.save }).click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  expect(commsPut).toEqual({ offline_after_secs: 30 });
});

test('monitor view - fleet settings set the robot clock thresholds, the warning never past the error', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  let clockPut: Record<string, number> | null = null;
  await page.route('**/config/clock-tolerance', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') {
      clockPut = req.postDataJSON() as Record<string, number>;
      return route.fulfill(settingsReply({ ...CLOCK_TOLERANCE, ...clockPut }));
    }
    return route.fulfill(settingsReply(CLOCK_TOLERANCE));
  });
  // Recording off, so the dialog opens on the other settings without a retention reply.
  await page.route('**/config/retention', (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill(SETTINGS_PREFLIGHT)
      : route.fulfill({ status: 503, headers: { 'access-control-allow-origin': '*' }, json: { error: 'off', reason_code: 'fleet.recording_off' } }),
  );

  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  await expect(page.getByText(ko.fleetSettings.section.robotClock, { exact: true })).toBeVisible();
  const warn = page.locator('[data-settings-field="clockWarn"]');
  const error = page.locator('[data-settings-field="clockError"]');
  await expect(warn).toHaveValue('1000');
  await expect(error).toHaveValue('5000');
  const save = page.getByRole('button', { name: ko.fleetSettings.save });

  // The stepper moves by 100 ms.
  await page.getByRole('button', { name: ko.fleetSettings.increase.replace('{{name}}', ko.fleetSettings.clockWarn.label).replace('{{step}}', '100') }).click();
  await expect(warn).toHaveValue('1100');

  // A warning past the error locks save and says why on the error row.
  await warn.fill('6000');
  await expect(save).toBeDisabled();
  await expect(page.getByText(ko.fleetSettings.clockError.order.replace('{{limit}}', '6000'))).toBeVisible();

  // Both go in one PUT even when one changed.
  await warn.fill('2000');
  await save.click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  expect(clockPut).toEqual({ warn_ms: 2000, error_ms: 5000 });
  await expect(save).toBeDisabled();
});

test('monitor view - fleet settings set when a blocked robot is raised to Danger, later than its alarm starts', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  const puts: unknown[] = [];
  let stall: Record<string, number> = DRIVE_STALL;
  await page.route('**/config/drive-stall', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') {
      const body = req.postDataJSON() as Record<string, number>;
      puts.push(body);
      stall = { ...stall, ...body };
    }
    return route.fulfill(settingsReply(stall));
  });
  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  const starts = page.locator('[data-settings-field="driveStall"]');
  const danger = page.locator('[data-settings-field="driveDanger"]');
  await expect(danger).toHaveValue('180');
  const save = page.getByRole('button', { name: ko.fleetSettings.save, exact: true });

  // Neither may reach the other; the one that was changed says so.
  await starts.fill('180');
  await expect(page.getByText(ko.fleetSettings.driveStall.order.replace('{{limit}}', '180'))).toBeVisible();
  await expect(save).toBeDisabled();
  await starts.fill('100');
  await danger.fill('100');
  await expect(page.getByText(ko.fleetSettings.driveDanger.order.replace('{{limit}}', '100'))).toBeVisible();
  await expect(save).toBeDisabled();
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/danger-order.png` });

  // One left alone is not sent, so the fleet keeps it.
  await danger.fill('180');
  await save.click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  await danger.fill('300');
  await save.click();
  await expect.poll(() => puts).toEqual([{ timeout_s: 100 }, { timeout_s: 100, danger_after_s: 300 }]);
});

test('monitor view - a fleet settings save leaves what another person saved meanwhile', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  const puts: unknown[] = [];
  let stall: Record<string, number> = DRIVE_STALL;
  await page.route('**/config/drive-stall', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') {
      const body = req.postDataJSON() as Record<string, number>;
      puts.push(body);
      stall = { ...stall, ...body };
    }
    return route.fulfill(settingsReply(stall));
  });
  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  await page.locator('[data-settings-field="driveDanger"]').fill('300');
  stall = { ...stall, timeout_s: 45 };
  await page.getByRole('button', { name: ko.fleetSettings.save, exact: true }).click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  expect(puts).toEqual([{ timeout_s: 45, danger_after_s: 300 }]);
  await expect(page.locator('[data-settings-field="driveStall"]')).toHaveValue('45');
});

test('monitor view - a retention in force but not saved is told as not saved, and can be saved again', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  let retention: Record<string, unknown> = RETENTION;
  let saves = false;
  let puts = 0;
  await page.route('**/config/retention', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') {
      puts += 1;
      retention = { ...retention, ...(req.postDataJSON() as object) };
      if (!saves) return route.fulfill(settingsReply({ error: 'x', reason_code: 'fleet.retention_not_saved_for_pair' }, 500));
    }
    return route.fulfill(settingsReply(retention));
  });
  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  await page.locator('[data-settings-field="hist"]').fill('60');
  const save = page.getByRole('button', { name: ko.fleetSettings.save, exact: true });
  const failed = page.locator('[data-settings-save-failed]');
  // Pressed twice: that it is in force already must not read as saved the second time either.
  for (const n of [1, 2]) {
    await save.click();
    await expect.poll(() => puts).toBe(n);
    await expect(failed).toHaveText(
      ko.fleetSettings.saveFailed.replace('{{detail}}', ko.server.fleet.retention_not_saved_for_pair),
    );
    await expect(save).toBeEnabled();
  }
  saves = true;
  await save.click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
});

test('monitor view - a fleet settings read that fails leaves the dialog unreachable', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  await page.route('**/config/clock-tolerance', (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill(SETTINGS_PREFLIGHT)
      : route.fulfill({ status: 500, headers: { 'access-control-allow-origin': '*' }, json: { error: 'failed' } }),
  );
  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  // The fleet answered, so its reason is said rather than that it cannot be reached.
  await expect(page.locator('[data-settings-unavailable="unreachable"]')).toHaveText(
    ko.fleetSettings.readFailed.replace('{{detail}}', 'failed'),
  );
  await expect(page.locator('[data-settings-field="offline"]')).toHaveCount(0);
  await expect(page.getByRole('button', { name: ko.fleetSettings.save })).toBeDisabled();
});

test('monitor view - a fleet settings save that fails says why', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  let answers = true;
  await page.route('**/config/sw-update', (route) => {
    const method = route.request().method();
    if (method === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (method !== 'PUT') return route.fulfill(settingsReply(SW_UPDATE));
    if (!answers) return route.abort('connectionrefused');
    return route.fulfill(settingsReply({ error: 'not saved', reason_code: 'fleet.setting_not_saved' }, 503));
  });
  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  await page.locator('[data-settings-field="swUpdate"]').fill('45');
  const save = page.getByRole('button', { name: ko.fleetSettings.save });
  await save.click();
  const failed = page.locator('[data-settings-save-failed]');
  await expect(failed).toHaveText(
    ko.fleetSettings.saveFailed.replace('{{detail}}', ko.server.fleet.setting_not_saved),
  );
  // Only a fleet that gave no answer is said to give none.
  answers = false;
  await save.click();
  await expect(failed).toHaveText(ko.fleetSettings.saveNoAnswer);
});

test('monitor view - rewind and earlier records that cannot be read say why', async ({ page }) => {
  await mockFleetSocket(page, frame());
  const refuse = (pattern: string, status: number, body: Record<string, string>) =>
    page.route(pattern, (route) =>
      route.request().method() === 'OPTIONS'
        ? route.fulfill(SETTINGS_PREFLIGHT)
        : route.fulfill(settingsReply(body, status)),
    );
  await refuse('**/rewind/**', 500, { error: 'segment 3 is damaged' });
  await refuse('**/timeline/list**', 503, { error: 'no history', reason_code: 'fleet.history_off' });
  await page.goto('/fleet');

  await expect(page.locator('[data-ops-more-failed]')).toHaveText(
    ko.control.loadMoreFailed.replace('{{detail}}', ko.server.fleet.history_off),
  );
  await page.getByRole('button', { name: ko.rewind.enterPause }).click();
  await expect(page.getByText(ko.rewind.loadFailed.replace('{{detail}}', 'segment 3 is damaged'))).toBeVisible();
});

test('monitor map - toolbar search finds by name and goes to that spot', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await expect(page.getByRole('heading', { name: ko.title })).toBeVisible();

  // Magnifier -> a popover in the same place as display options. Empty, it lists everything
  // (what can be found comes first).
  await page.getByTestId('map-search-button').click();
  const popover = page.getByTestId('map-search-popover');
  await expect(popover).toBeVisible();
  await expect(popover.getByTestId('map-search-hit').first()).toBeVisible();
  await expect(popover.getByText(ko.map.searchKind.robot).first()).toBeVisible();

  // Narrow by name: one charging dock node in the demo world.
  await popover.getByRole('textbox').fill('충전 도크 1');
  const hits = popover.getByTestId('map-search-hit');
  await expect(hits).toHaveCount(1);
  await expect(hits.first()).toContainText('N-CH1');
  await expect(hits.first()).toContainText(ko.map.searchKind.node);

  // Picking (1) closes the popover and (2) gives the same state as clicking on the map: that node's object popup.
  await hits.first().click();
  await expect(popover).toBeHidden();
  const objectPopup = page.locator('[data-object-popup="node"]');
  await expect(objectPopup).toBeVisible();
  await expect(objectPopup).toContainText('충전 도크 1');

  // An unknown name is stated in text.
  await page.getByTestId('map-search-button').click();
  await popover.getByRole('textbox').fill('그런 이름 없음');
  await expect(popover.getByText(ko.map.searchEmpty)).toBeVisible();
  await expect(popover.getByTestId('map-search-hit')).toHaveCount(0);
});

// ── Held missions ─────────────────────────────────────────────────────────────────────

const NIL = '00000000-0000-0000-0000-000000000000';

/** Three held missions shaped like `GET /missions/held` (`HeldMission` in the Fleet OpenAPI). */
const HELD_ROWS = [
  {
    mission_id: 'aaaaaaaa-0000-0000-0000-000000000001',
    order_id: 'bbbbbbbb-0000-0000-0000-000000000001',
    external_id: 'WMS-58812',
    robot_id: READY_ROBOT.robot_id,
    cause: 'emergency_stop',
    judgement: 'present',
    outcome: 'mission_failed',
    place: { kind: 'on_robot', robot_id: READY_ROBOT.robot_id },
    since_ms: 0,
    resumable: false,
    can_resume: true,
    can_redirect: true,
    can_finish_midway: false,
  },
  {
    mission_id: 'aaaaaaaa-0000-0000-0000-000000000002',
    order_id: 'bbbbbbbb-0000-0000-0000-000000000002',
    external_id: 'WMS-58790',
    robot_id: FAULT_ROBOT.robot_id,
    cause: 'upstream_cancel',
    judgement: 'unknown',
    outcome: 'cancelled',
    place: { kind: 'origin', target: 'P-1' },
    since_ms: 0,
    resumable: true,
    can_resume: false,
    can_redirect: true,
    can_finish_midway: false,
  },
  {
    mission_id: 'aaaaaaaa-0000-0000-0000-000000000003',
    order_id: 'bbbbbbbb-0000-0000-0000-000000000003',
    external_id: 'WMS-58771',
    robot_id: NIL,
    cause: 'restart_suspect',
    judgement: 'unknown',
    outcome: 'mission_failed',
    place: { kind: 'unknown' },
    since_ms: 0,
    resumable: false,
    can_resume: true,
    can_redirect: false,
    can_finish_midway: false,
  },
];

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-headers': 'authorization, content-type',
  'access-control-allow-methods': 'GET, POST, OPTIONS',
};

/**
 * Serves the held list from `rows` (mutated by the test to act like the server) and records every
 * resume and settle the console sends.
 */
async function mockHeld(page: Page, rows: typeof HELD_ROWS) {
  const acts: Array<{ path: string; body: unknown }> = [];
  await page.route(fleetRoute('missions/'), (route) => {
    const request = route.request();
    if (request.method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const path = new URL(request.url()).pathname;
    if (path.endsWith('/missions/held')) {
      return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(rows) });
    }
    const id = path.split('/')[2];
    acts.push({ path, body: request.postDataJSON() as unknown });
    rows.splice(rows.findIndex((r) => r.mission_id === id), 1);
    const reply = path.endsWith('/resume') || path.endsWith('/redirect')
      ? { robot_id: READY_ROBOT.robot_id }
      : { place: { kind: 'named', place: 'P-7' } };
    return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(reply) });
  });
  return acts;
}

test('held missions - the KPI cell opens the held list under the order chip', async ({ page }) => {
  await mockHeld(page, structuredClone(HELD_ROWS));
  // No standing alarm: a critical one would take the strip over and hide the KPI cells.
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  const cell = page.locator('[data-kpi="held"]');
  await expect(cell).toHaveAttribute('data-kpi-hot', 'true');
  await expect(cell).toContainText('3');
  await cell.click();

  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await expect(opsPanel.locator('[data-chip="order"]')).toHaveClass(/MuiChip-filled/);
  await expect(opsPanel.locator('[data-held-badge] .MuiBadge-badge')).toHaveText('3');
  await expect(opsPanel.locator('[data-held]')).toHaveCount(3);
  // Codes become words; a robot-less row says so instead of showing a blank.
  await expect(opsPanel.getByText(ko.held.causes.emergency_stop)).toBeVisible();
  await expect(opsPanel.getByText(ko.held.noRobot)).toBeVisible();
  // Adding an order would compete with the rows' own acts, so the bar is gone.
  await expect(opsPanel.locator('[data-primary-action]')).toHaveCount(0);
});

test('held missions - resuming with the cause still there takes a deliberate override', async ({ page }) => {
  const rows = structuredClone(HELD_ROWS);
  const acts = await mockHeld(page, rows);
  // No standing alarm: a critical one would take the strip over and hide the KPI cells.
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();

  const first = page.locator(`[data-held="${HELD_ROWS[0].mission_id}"]`);
  await first.locator('[data-held-resume]').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.locator('[data-held-cause-active]')).toBeVisible();
  await dialog.getByRole('button', { name: ko.held.resumeAnyway }).click();

  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${HELD_ROWS[0].mission_id}/resume`, body: null }]);
  // The list is fetched again at once: the row leaves without waiting for the next cycle.
  await expect(first).toHaveCount(0);

  // A mission of a withdrawn order is settled, never resumed.
  const withdrawn = page.locator(`[data-held="${HELD_ROWS[1].mission_id}"]`);
  await expect(withdrawn.locator('[data-held-resume]')).toBeDisabled();
});

test('held missions - settling elsewhere needs the place and sends it', async ({ page }) => {
  const acts = await mockHeld(page, structuredClone(HELD_ROWS));
  // No standing alarm: a critical one would take the strip over and hide the KPI cells.
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();

  await page.locator(`[data-held="${HELD_ROWS[1].mission_id}"] [data-held-settle]`).click();
  const dialog = page.getByRole('dialog');
  const submit = dialog.getByRole('button', { name: ko.held.settle });
  await expect(submit).toBeDisabled();

  await dialog.locator('[data-settle-option="elsewhere"]').click();
  // Anything but delivered ends the order as it would have: this one was cancelled upstream.
  await expect(dialog.locator('[data-settle-option="elsewhere"]')).toContainText(ko.held.outcomes.cancelled);
  await expect(submit).toBeDisabled();
  await dialog.locator('[data-settle-place]').fill('P-7');
  await submit.click();

  await expect(dialog).toBeHidden();
  expect(acts).toEqual([
    { path: `/missions/${HELD_ROWS[1].mission_id}/settle`, body: { outcome: 'elsewhere', place: 'P-7' } },
  ]);
});

test('held missions - an order whose cancel was refused waits for a destination and ends as cancelled', async ({ page }) => {
  const row = { ...HELD_ROWS[0], cause: 'upstream_cancel', resumable: true };
  await mockHeld(page, [row]);
  // Its destination was changed before the cancel, so where it goes on to is named.
  const order = {
    order_id: row.order_id,
    external_id: row.external_id,
    state: 'Processing',
    origin: 'P-1',
    destination: 'P-9',
    destination_changed_from: 'P-2',
    source: 'WMS',
    priority: 1,
    mission_ids: [row.mission_id],
  };
  await mockFleetSocket(page, frame({ orders: [order] }));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();

  const card = page.locator(`[data-held="${row.mission_id}"]`);
  await expect(card).toContainText(ko.held.waitsForPlace);
  // Nothing that stopped it is there to clear.
  await expect(card.locator('[data-held-resolved]')).toHaveCount(0);
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });

  await card.locator('[data-held-settle]').click();
  const dialog = page.getByRole('dialog');
  await dialog.locator('[data-settle-option="elsewhere"]').click();
  await expect(dialog.locator('[data-settle-option="elsewhere"]')).toContainText(ko.held.outcomes.cancelled);
  await page.keyboard.press('Escape');

  await card.locator('[data-held-resume]').click();
  await expect(dialog).toContainText('이 주문의 목적지 P-9 (으)로 이어 갑니다');
});

test('held missions - an order whose destination the upstream changed says where it goes once resumed, and what it ends as', async ({
  page,
}) => {
  // Stopped by a fault it stands until a person has it go on; withdrawn, it goes there and ends as cancelled.
  const stopped = { ...HELD_ROWS[0], cause: 'task_failed', resumable: true };
  const withdrawn = { ...HELD_ROWS[1], can_resume: true };
  await mockHeld(page, [stopped, withdrawn]);
  const orders = [stopped, withdrawn].map((row, i) => ({
    order_id: row.order_id,
    external_id: row.external_id,
    state: 'Processing',
    origin: 'P-1',
    destination: `P-${i + 8}`,
    destination_changed_from: 'P-2',
    source: 'WMS',
    priority: 1,
    mission_ids: [row.mission_id],
  }));
  await mockFleetSocket(page, frame({ orders }));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  const card = (row: { mission_id: string }) => page.locator(`[data-held="${row.mission_id}"]`);
  const dialog = page.getByRole('dialog');
  await expect(card(stopped)).toContainText(ko.held.changedResume.replace('{{destination}}', 'P-8'));
  await card(stopped).locator('[data-held-resume]').click();
  await expect(dialog).toContainText('이 주문의 목적지 P-8 (으)로 이어 갑니다');
  await expect(dialog.locator('[data-resume-ends]')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await card(withdrawn).locator('[data-held-resume]').click();
  await expect(dialog).toContainText('이 주문의 목적지 P-9 (으)로 이어 갑니다');
  await expect(dialog.locator('[data-resume-ends]')).toContainText(ko.held.outcomes.cancelled);
});

/** The frame's order and mission of a held `row`: `left` of its four steps are still to do. */
function heldOrderFrame(row: (typeof HELD_ROWS)[number], left: number, [origin, destination] = ['P-1', 'P-8']) {
  return frame({
    missions: [{ mission_id: row.mission_id, state: 'Running', total_tasks: 4, completed_tasks: 4 - left, waiting_for_robot: false }],
    orders: [
      {
        order_id: row.order_id,
        external_id: row.external_id,
        state: 'Processing',
        origin,
        destination,
        source: 'WMS',
        priority: 1,
        mission_ids: [row.mission_id],
      },
    ],
  });
}

test('held missions - a failed pick asks where its payload is before it resumes, and sends the answer', async ({ page }) => {
  const row = { ...HELD_ROWS[0], cause: 'task_failed', judgement: 'unknown', resumable: true, stopped_in: 'pick' };
  const acts = await mockHeld(page, [row]);
  await mockFleetSocket(page, heldOrderFrame(row, 3));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  await page.locator(`[data-held="${row.mission_id}"] [data-held-resume]`).click();

  // Nobody knows where it is, so nothing is chosen and the button says what it waits for.
  const dialog = page.getByRole('dialog');
  const submit = dialog.getByRole('button', { name: ko.held.resume });
  await expect(dialog.getByRole('radio')).toHaveCount(2);
  await expect(dialog.getByRole('radio', { checked: true })).toHaveCount(0);
  await expect(submit).toBeDisabled();
  await submit.locator('..').hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.held.pickWhere);

  const aboard = dialog.locator('[data-resume-option="on_robot"]');
  const atPort = dialog.locator('[data-resume-option="at_equipment"]');
  await expect(aboard).toContainText(ko.held.next.destination.replace('{{destination}}', 'P-8'));
  await expect(atPort).toContainText(ko.held.found.at_pick);
  await expect(atPort).toContainText(ko.held.next.pick);
  await aboard.click();
  await submit.click();
  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${row.mission_id}/resume`, body: { payload: 'on_robot' } }]);
});

test('held missions - a payload only reasoned to be aboard is left for the person to place', async ({ page }) => {
  const row = { ...HELD_ROWS[0], cause: 'task_failed', resumable: true, stopped_in: 'pick', evidence: 'progress' };
  const acts = await mockHeld(page, [row]);
  await mockFleetSocket(page, heldOrderFrame(row, 3));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  await page.locator(`[data-held="${row.mission_id}"] [data-held-resume]`).click();

  // The dialog asks for a look, so it does not answer for the person.
  const dialog = page.getByRole('dialog');
  const submit = dialog.getByRole('button', { name: ko.held.resume });
  await expect(dialog.locator('[data-held-grounds="check"]')).toContainText(ko.held.grounds.check);
  await expect(dialog.getByRole('radio', { checked: true })).toHaveCount(0);
  await expect(submit).toBeDisabled();
  await dialog.locator('[data-resume-option="at_equipment"]').click();
  await submit.click();
  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${row.mission_id}/resume`, body: { payload: 'at_equipment' } }]);
});

test('held missions - a word on where the payload is may be taken back while the robot stays in the dock', async ({ page }) => {
  const stopped = {
    ...HELD_ROWS[0],
    cause: 'task_failed',
    judgement: 'unknown',
    resumable: true,
    stopped_in: 'pick',
    place: { kind: 'unknown' },
  };
  const rows = [stopped];
  const acts = await mockHeld(page, rows);
  await mockFleetSocket(page, heldOrderFrame(stopped, 3));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  const resume = page.locator(`[data-held="${stopped.mission_id}"] [data-held-resume]`);
  const dialog = page.getByRole('dialog');
  const submit = dialog.getByRole('button', { name: ko.held.resume });
  await resume.click();
  await dialog.locator('[data-resume-option="on_robot"]').click();
  await submit.click();
  await expect(dialog).toBeHidden();

  // The robot does not come out, so it is held in the pick again, on that word.
  const doubted = {
    ...stopped,
    judgement: 'present',
    evidence: 'person',
    stopped_step_done: true,
    place: HELD_ROWS[0].place,
  };
  rows.splice(0, rows.length, doubted);
  await page.reload();
  await page.locator('[data-kpi="held"]').click();
  await resume.click();
  await expect(dialog.locator('[data-held-grounds="check"]')).toContainText(ko.held.grounds.by.person);
  await expect(dialog.getByRole('radio', { checked: true })).toHaveCount(0);
  await expect(submit).toBeDisabled();
  const atPort = dialog.locator('[data-resume-option="at_equipment"]');
  await expect(atPort).toContainText(ko.held.next.pick);
  await atPort.click();
  await submit.click();
  await expect(dialog).toBeHidden();
  const path = `/missions/${stopped.mission_id}/resume`;
  expect(acts).toEqual([
    { path, body: { payload: 'on_robot' } },
    { path, body: { payload: 'at_equipment' } },
  ]);
});

test('held missions - work a person had held, and work that could not go out to its robot, say so', async ({ page }) => {
  const asked = { ...HELD_ROWS[0], cause: 'held_by_person', resumable: false };
  const blocked = {
    ...HELD_ROWS[1],
    cause: 'task_failed',
    outcome: 'mission_failed',
    resumable: true,
    can_resume: true,
    blocked_by: 'fleet_route_unavailable',
  };
  await mockHeld(page, [asked, blocked]);
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();

  const first = page.locator(`[data-held="${asked.mission_id}"]`);
  await expect(first).toContainText(ko.held.byPerson);
  await expect(first).not.toContainText(ko.held.causes.operator_cancel);
  await expect(first.locator('[data-held-resolved]')).toHaveCount(0);

  const second = page.locator(`[data-held="${blocked.mission_id}"]`);
  const why = ko.held.blocked.why.fleet_route_unavailable;
  await expect(second).toContainText(ko.held.blocked.cause);
  await expect(second.locator('[data-held-blocked]')).toHaveText(why);
  // Its robot is in order; nothing says that a route is there by now.
  await expect(second.locator('[data-held-resolved]')).toHaveCount(0);
  await second.locator('[data-held-resume]').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.locator('[data-resume-blocked]')).toHaveText(ko.held.blocked.again.replace('{{why}}', why));
  await expect(dialog.getByRole('button', { name: ko.held.resume, exact: true })).toBeEnabled();
});

test('held missions - a drop taken for done asks where its payload is once the robot is out of the dock', async ({ page }) => {
  const row = {
    ...HELD_ROWS[0],
    cause: 'held_by_person',
    judgement: 'unknown',
    place: { kind: 'unknown' },
    can_redirect: false,
    stopped_in: 'drop',
    stopped_step_done: true,
  };
  const acts = await mockHeld(page, [row]);
  await mockFleetSocket(page, heldOrderFrame(row, 1));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  const card = page.locator(`[data-held="${row.mission_id}"]`);
  // It has left the dock, so nothing says that it stands there.
  await expect(card.locator('[data-held-place-first]')).toHaveCount(0);
  await card.locator('[data-held-redirect]').locator('..').hover();
  // The pointer may have crossed the button beside it, whose tooltip fades meanwhile.
  await expect(page.getByRole('tooltip').filter({ hasText: ko.held.redirect.cannotPutDown })).toBeVisible();
  await card.locator('[data-held-resume]').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('radio', { checked: true })).toHaveCount(0);
  await expect(dialog.locator('[data-resume-option="on_robot"]')).toContainText(ko.held.next.drop);
  await dialog.locator('[data-resume-option="on_robot"]').click();
  await dialog.getByRole('button', { name: ko.held.resume, exact: true }).click();
  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${row.mission_id}/resume`, body: { payload: 'on_robot' } }]);
});

test('held missions - an order whose robot does not go on with its payload is moved to held by a person', async ({ page }) => {
  const mission = (id: string, can_hold: boolean) => ({
    mission_id: id,
    state: 'Running',
    total_tasks: 4,
    completed_tasks: 2,
    waiting_for_robot: false,
    can_hold,
  });
  const live = (id: string, mission_id: string) => ({
    order_id: `bbbbbbbb-0000-0000-0000-000000000${id}`,
    external_id: id,
    state: 'Processing',
    origin: 'P-1',
    destination: 'P-8',
    source: 'WMS',
    priority: 1,
    mission_ids: [mission_id],
  });
  await mockHeld(page, []);
  await mockFleetSocket(
    page,
    frame({ missions: [mission('m-1', true), mission('m-2', false)], orders: [live('201', 'm-1'), live('202', 'm-2')] }),
  );
  const asked: string[] = [];
  const answers = [settingsReply({ error: 'at it', reason_code: 'fleet.mission_under_way' }, 409), settingsReply({ robot_id: 'r' }, 200)];
  await page.route(fleetRoute('missions/.*/hold'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    asked.push(new URL(route.request().url()).pathname);
    return route.fulfill(answers[asked.length - 1]);
  });
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();
  await ops.locator('[data-stat="assigned"]').click();
  // Only where the fleet would take it: an order whose robot is at the work offers none.
  await expect(ops.locator('[data-order]')).toHaveCount(2);
  await expect(ops.locator('[data-order="202"] [data-hold-mission]')).toHaveCount(0);
  await ops.locator('[data-order="201"] [data-hold-mission]').click();

  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText(ko.orderList.holdLine);
  const submit = dialog.getByRole('button', { name: ko.orderList.holdSubmit, exact: true });
  // The robot took it up while the dialog was open: the reason stands and nothing closes.
  await submit.click();
  await expect(dialog.locator('[data-hold-failed]')).toContainText(ko.server.fleet.mission_under_way);
  await submit.click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText(ko.orderList.held.replace('{{order}}', '201'))).toBeVisible();
  expect(asked).toEqual(['/missions/m-1/hold', '/missions/m-1/hold']);
});

test('held missions - a robot that refuses to leave the dock says why, and its payload is placed before its reset', async ({ page }) => {
  const row = {
    ...HELD_ROWS[0],
    cause: 'task_failed',
    stopped_in: 'pick',
    stopped_step_done: true,
    evidence: 'robot_sensor',
    refused_reason:
      'equipment: the payload may hang between the robot and the port, as their sensors do not both say where it is, so the robot stays in the dock until a person drives it out',
  };
  const other = {
    ...HELD_ROWS[1],
    cause: 'task_failed',
    outcome: 'mission_failed',
    resumable: true,
    can_resume: true,
    refused_reason: 'battery: too low',
  };
  const lift = {
    ...row,
    mission_id: HELD_ROWS[2].mission_id,
    order_id: HELD_ROWS[2].order_id,
    external_id: HELD_ROWS[2].external_id,
    refused_reason:
      'equipment: the fork is not known to stand at one of its heights at the port, so the robot stays in the dock until a person drives it out',
  };
  const acts = await mockHeld(page, [row, other, lift]);
  await mockFleetSocket(page, heldOrderFrame(row, 2));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  const card = page.locator(`[data-held="${row.mission_id}"]`);
  const said = ko.held.refused;
  await expect(card).toContainText(said.cause);
  await expect(card.locator('[data-held-refused]')).toHaveText(said.why.payload_between);
  await expect(card.locator('[data-held-place-first]')).toHaveText(said.placeFirst);
  // Nothing sends the person to the robot's reset first.
  await expect(card.locator('[data-held-resolved]')).toHaveCount(0);
  // Words the console does not know are the robot's own.
  await expect(page.locator(`[data-held="${other.mission_id}"] [data-held-refused]`)).toHaveText('battery: too low');
  await expect(page.locator(`[data-held="${other.mission_id}"] [data-held-place-first]`)).toHaveCount(0);
  // Its robot is back, but nothing says that it would take the work now.
  await expect(page.locator(`[data-held="${other.mission_id}"] [data-held-resolved]`)).toHaveCount(0);
  // Its fork keeps it there whatever is said of the payload: the cause stands, and says what to do.
  const forked = page.locator(`[data-held="${lift.mission_id}"]`);
  await expect(forked.locator('[data-held-refused]')).toHaveText(said.why.lift_between);
  await expect(forked.locator('[data-held-place-first]')).toHaveCount(0);
  await expect(forked.locator('[data-held-resolved="false"]')).toHaveText(ko.held.stillActive);

  await card.locator('[data-held-resume]').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.locator('[data-resume-refused]')).toContainText(said.why.payload_between);
  await expect(dialog.locator('[data-resume-place-first]')).toHaveText(said.placeFirstWhy);
  await expect(dialog.locator('[data-held-cause-active]')).toHaveCount(0);
  // Its sensor reads the payload, which may hang there all the same: the person places it.
  await expect(dialog.locator('[data-held-grounds="check"]')).toContainText(ko.held.grounds.by.robot_sensor);
  await expect(dialog.getByRole('radio', { checked: true })).toHaveCount(0);
  await dialog.locator('[data-resume-option="at_equipment"]').click();
  await dialog.getByRole('button', { name: ko.held.resume, exact: true }).click();
  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${row.mission_id}/resume`, body: { payload: 'at_equipment' } }]);
});

test('held missions - a drop done on a word that is in doubt does not end an order with a drive left', async ({ page }) => {
  const row = {
    ...HELD_ROWS[0],
    cause: 'task_failed',
    judgement: 'unknown',
    resumable: true,
    stopped_in: 'drop',
    stopped_step_done: true,
    place: { kind: 'unknown' },
  };
  const acts = await mockHeld(page, [row]);
  await mockFleetSocket(page, heldOrderFrame(row, 1));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  await page.locator(`[data-held="${row.mission_id}"] [data-held-resume]`).click();

  const dialog = page.getByRole('dialog');
  const atPort = dialog.locator('[data-resume-option="at_equipment"]');
  await expect(atPort).toContainText(ko.held.next.step);
  await expect(dialog.locator('[data-resume-option="on_robot"]')).toContainText(ko.held.next.drop);
  await atPort.click();
  await dialog.getByRole('button', { name: ko.held.resume }).click();
  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${row.mission_id}/resume`, body: { payload: 'at_equipment' } }]);
});

test('held missions - a payload whose id was not read resumes only from where it is not aboard', async ({ page }) => {
  const row = {
    ...HELD_ROWS[0],
    cause: 'payload_unread',
    stopped_in: 'pick',
    stopped_step_done: true,
    evidence: 'person',
    waits_for: 'payload_id',
  };
  const acts = await mockHeld(page, [row]);
  await mockFleetSocket(page, heldOrderFrame(row, 3));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  const card = page.locator(`[data-held="${row.mission_id}"]`);
  await expect(card.locator('[data-held-id-in-dock]')).toHaveText(ko.payloadId.inDock);
  await card.locator('[data-held-resume]').click();

  // Said to be elsewhere, its id is no cause left to clear, so this overrides nothing.
  const dialog = page.getByRole('dialog');
  await expect(dialog.locator('[data-held-cause-active]')).toHaveCount(0);
  await expect(dialog.getByRole('radio')).toHaveCount(1);
  await expect(dialog.locator('[data-resume-needs-id]')).toHaveText(ko.held.aboardNeedsId);
  await dialog.locator('[data-resume-option="at_equipment"]').click();
  await dialog.getByRole('button', { name: ko.held.resume }).click();
  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${row.mission_id}/resume`, body: { payload: 'at_equipment' } }]);
});

test('held missions - a payload stuck between the robot and the equipment is moved on once its cause is said to be cleared', async ({
  page,
}) => {
  const row = { ...HELD_ROWS[0], cause: 'task_failed', judgement: 'unknown', resumable: true, stopped_in: 'pick', can_finish_midway: true };
  const acts = await mockHeld(page, [row]);
  await mockFleetSocket(page, heldOrderFrame(row, 3));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  await page.locator(`[data-held="${row.mission_id}"] [data-held-resume]`).click();

  const dialog = page.getByRole('dialog');
  const submit = dialog.getByRole('button', { name: ko.held.resume });
  const cleared = dialog.locator('[data-resume-cleared]');
  await expect(dialog.getByRole('radio')).toHaveCount(3);
  await expect(cleared).toHaveCount(0);
  const between = dialog.locator('[data-resume-option="between"]');
  await expect(between).toContainText(ko.held.next.between);
  await between.click();

  // The robot moves the payload from where it failed, so the person says first that the cause is gone.
  await expect(submit).toBeDisabled();
  await submit.locator('..').hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.held.clearedFirst);
  await cleared.getByRole('checkbox').check();
  await submit.click();
  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${row.mission_id}/resume`, body: { payload: 'between' } }]);
});

test('held missions - a failed drop is placed by the person though the sensor reads it, and one at the equipment ends the order', async ({
  page,
}) => {
  // Withdrawn since, it ends as cancelled: on arrival, or at once where it is put down already.
  const row = {
    ...HELD_ROWS[1],
    cause: 'task_failed',
    judgement: 'present',
    can_resume: true,
    stopped_in: 'drop',
    evidence: 'robot_sensor',
  };
  const acts = await mockHeld(page, [row]);
  await mockFleetSocket(page, heldOrderFrame(row, 1));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  await page.locator(`[data-held="${row.mission_id}"] [data-held-resume]`).click();

  const dialog = page.getByRole('dialog');
  const aboard = dialog.locator('[data-resume-option="on_robot"]');
  const atPort = dialog.locator('[data-resume-option="at_equipment"]');
  await expect(dialog.getByRole('radio', { checked: true })).toHaveCount(0);
  await expect(dialog.locator('[data-held-grounds="check"]')).toContainText(ko.held.grounds.by.robot_sensor);
  await expect(aboard).toContainText(ko.held.next.drop);
  await aboard.click();
  await expect(dialog.locator('[data-resume-ends]')).toContainText(ko.held.outcomes.cancelled);
  await expect(atPort).toContainText(ko.held.found.at_drop);
  await expect(atPort).toContainText(ko.held.next.ends.replace('{{outcome}}', ko.held.outcomes.cancelled));
  await atPort.click();
  await expect(dialog.locator('[data-resume-ends]')).toHaveCount(0);
  await dialog.getByRole('button', { name: ko.held.resume }).click();
  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${row.mission_id}/resume`, body: { payload: 'at_equipment' } }]);
});

/**
 * A person has the robot go on by where the payload is, so the screens say how that is known: read or
 * told, or only reasoned from the work done, which asks for a look before anything moves.
 */
test('held missions - how the place of a payload is known stands in the list, the resume dialog and the popup', async ({ page }) => {
  const now = Date.now();
  const read = {
    ...HELD_ROWS[0],
    cause: 'task_failed',
    resumable: true,
    evidence: 'robot_sensor',
    known_at_ms: now - 3 * 60_000,
    place: { kind: 'on_robot', robot_id: READY_ROBOT.robot_id, node_id: 'n1' },
  };
  const inferred = {
    ...HELD_ROWS[1],
    judgement: 'present',
    can_resume: true,
    evidence: 'progress',
    known_at_ms: now - 2 * 3_600_000,
    place: { kind: 'on_robot', robot_id: FAULT_ROBOT.robot_id },
  };
  const rows = [read, inferred, HELD_ROWS[2]];
  await mockHeld(page, rows);
  await mockFleetSocket(page, frame({ wall_time_ms: now }));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();

  const card = (row: { mission_id: string }) => page.locator(`[data-held="${row.mission_id}"]`);
  const { by, check } = ko.held.grounds;
  await expect(card(read)).toContainText('로봇 위 · n1 부근');
  await expect(card(read).locator('[data-held-grounds="confirmed"]')).toHaveText(`${by.robot_sensor} · 3분 전`);
  await expect(card(inferred).locator('[data-held-grounds="check"]')).toContainText(`${by.progress} · 2시간 전`);
  await expect(card(inferred).locator('[data-held-grounds="check"]')).toContainText(check);
  // A row the fleet gives no grounds for says nothing of them.
  await expect(card(HELD_ROWS[2]).locator('[data-held-grounds]')).toHaveCount(0);

  await card(inferred).locator('[data-held-resume]').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.locator('[data-held-grounds="check"]')).toContainText(check);
  await page.keyboard.press('Escape');

  // Picking the row picks its robot, whose popup says the same.
  await card(read).click();
  await expect(page.locator('[data-popup-held-grounds="confirmed"]')).toHaveText(`로봇 위 · ${by.robot_sensor} · 3분 전`);

  // Taken on by signals and not seen since, it asks for a look in every place that names it.
  rows.splice(0, rows.length, { ...read, evidence: 'handshake', resumable: true });
  await page.reload();
  await page.locator('[data-kpi="held"]').click();
  await expect(card(read).locator('[data-held-grounds="check"]')).toContainText(`${by.handshake} · 3분 전`);
  for (const act of ['resume', 'redirect']) {
    await card(read).locator(`[data-held-${act}]`).click();
    await expect(dialog.locator('[data-held-grounds="check"]')).toContainText(check);
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
  }
  await card(read).click();
  await expect(page.locator('[data-popup-held-grounds="check"]')).toContainText(check);
});

test('held missions - sending a payload elsewhere takes a place the layout has and says what arrival reports', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const acts = await mockHeld(page, structuredClone(HELD_ROWS));
  // The held order is still in the frame, so its own destination is known: n2.
  const order = {
    order_id: HELD_ROWS[0].order_id,
    external_id: HELD_ROWS[0].external_id,
    origin: 'n1',
    destination: 'n2',
    payload_type: 'tote',
    priority: 0,
    source: 'wms',
    state: 'Active',
    mission_ids: [HELD_ROWS[0].mission_id],
  };
  await mockFleetSocket(page, frame({ orders: [order] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-kpi="held"]').click();

  // A mission with a pick or drop still to do is settled, never sent elsewhere; a withdrawn order
  // cannot resume, but its payload can still be taken somewhere.
  await expect(page.locator(`[data-held="${HELD_ROWS[2].mission_id}"] [data-held-redirect]`)).toBeDisabled();
  await expect(page.locator(`[data-held="${HELD_ROWS[1].mission_id}"] [data-held-redirect]`)).toBeEnabled();

  await page.locator(`[data-held="${HELD_ROWS[0].mission_id}"] [data-held-redirect]`).click();
  const dialog = page.getByRole('dialog');
  const submit = dialog.getByRole('button', { name: ko.held.redirect.action });
  const place = dialog.locator('[data-redirect-place]');
  await expect(submit).toBeDisabled();
  // A place the running layout does not have is refused before the fleet would refuse it.
  await place.fill('n9');
  await expect(dialog).toContainText(ko.held.redirect.unknownPlace);
  await expect(submit).toBeDisabled();

  // The order's own destination leads the suggestions and completes the order on arrival.
  await place.fill('');
  await expect(dialog.locator('[data-redirect-suggestion]').first()).toHaveAttribute('data-redirect-suggestion', 'n2');
  await dialog.locator('[data-redirect-suggestion="n2"]').click();
  const reported = dialog.locator('[data-redirect-home]');
  await expect(reported).toHaveAttribute('data-redirect-home', 'true');
  await expect(reported).toContainText(ko.held.outcomes.completed);
  // Anywhere else the order ends as it would have when it stopped.
  await place.fill('n1');
  await expect(reported).toContainText(ko.held.outcomes.mission_failed);
  await submit.click();

  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${HELD_ROWS[0].mission_id}/redirect`, body: { place: 'n1' } }]);
  await expect(page.locator(`[data-held="${HELD_ROWS[0].mission_id}"]`)).toHaveCount(0);
});

/** A payload the robot could not identify: the work stands until a person says which it is. */
const UNREAD_ROW = {
  ...HELD_ROWS[0],
  cause: 'payload_unread',
  resumable: false,
  can_resume: false,
  evidence: 'robot_sensor',
  waits_for: 'payload_id',
  payload_identity: { expected: 'PLT-0042', state: 'unreadable' },
};
/** The payload of another order: it goes where a person or the upstream says, and the order fails. */
const WRONG_ROW = {
  ...UNREAD_ROW,
  cause: 'payload_mismatch',
  outcome: 'payload_mismatch',
  waits_for: 'destination',
  payload_identity: { expected: 'PLT-0042', scanned: 'PLT-0099', state: 'mismatch' },
};

test('payload id - a person enters what the label says, and is not shown what the order names', async ({ page }) => {
  const acts = await mockHeld(page, [UNREAD_ROW]);
  await mockFleetSocket(page, heldOrderFrame(UNREAD_ROW, 2));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  const card = page.locator(`[data-held="${UNREAD_ROW.mission_id}"]`);
  await expect(card.locator('[data-payload-identity="unreadable"]')).toHaveText(ko.payloadId.state.unreadable);
  await expect(card).not.toContainText('PLT-0042');
  // It waits for an answer: nothing has cleared.
  await expect(card.locator('[data-held-resolved]')).toHaveCount(0);
  await expect(card.locator('[data-held-resume]')).toBeDisabled();

  await card.locator('[data-held-payload-id]').click();
  const dialog = page.getByRole('dialog');
  const field = dialog.locator('[data-payload-id]');
  const submit = dialog.locator('button[type="submit"]');
  await expect(dialog).toContainText(ko.payloadId.instruct);
  await expect(dialog).not.toContainText('PLT-0042');
  await expect(submit).toBeDisabled();

  // A slip is not sent: it would fail the order for good. The dialog asks for a second look.
  await field.fill('PLT-0024');
  await field.press('Enter');
  // Its row does not say what is done with a wrong one, so the dialog says what holds either way.
  await expect(dialog.locator('[data-payload-id-differs]')).toHaveText(`${ko.payloadId.differs} ${ko.payloadId.then.unknown}`);
  await expect(dialog).not.toContainText('PLT-0042');
  await expect(submit).toBeDisabled();
  expect(acts).toEqual([]);

  // What a label scanner types next replaces the slip.
  await page.keyboard.type('PLT-0042');
  await expect(field).toHaveValue('PLT-0042');
  await expect(dialog.locator('[data-payload-id-differs]')).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(page.getByText(ko.payloadId.result.match.replace('{{order}}', UNREAD_ROW.external_id))).toBeVisible();
  expect(acts).toEqual([{ path: `/missions/${UNREAD_ROW.mission_id}/payload-id`, body: { payload_id: 'PLT-0042' } }]);
});

// What follows is as the held row says: the payload waits for a place or is put away, and fails its order,
// or goes on.
for (const [onMismatch, result] of [
  ['wait', 'waits'],
  ['carry_on', 'carried'],
  ['put_away', 'put_away'],
] as const) {
  test(`payload id - another payload is marked wrong only once the person has looked again, and then ${result}`, async ({ page }) => {
    const asked = { ...UNREAD_ROW, on_mismatch: onMismatch };
    const rows = [asked];
    const acts = await mockHeld(page, rows);
    await mockFleetSocket(page, heldOrderFrame(UNREAD_ROW, 2));
    await page.goto('/fleet');
    await page.locator('[data-kpi="held"]').click();
    await page.locator('[data-held-payload-id]').click();
    const dialog = page.getByRole('dialog');
    await dialog.locator('[data-payload-id]').fill('PLT-0099');
    await dialog.getByRole('button', { name: ko.payloadId.submit, exact: true }).click();
    await expect(dialog.locator('[data-payload-id-differs]')).toHaveText(`${ko.payloadId.differs} ${ko.payloadId.then[onMismatch]}`);
    const mark = dialog.getByRole('button', { name: ko.payloadId.submitWrong });
    await expect(mark).toBeDisabled();
    await dialog.locator('[data-payload-id-looked]').getByRole('checkbox').check();
    // The act takes the first row away; where the payload waits, the fleet lists it as a wrong one.
    if (onMismatch === 'wait') rows.push(WRONG_ROW as unknown as typeof asked);
    await mark.click();
    await expect(dialog).toBeHidden();
    await expect(page.getByText(ko.payloadId.result[result].replace('{{order}}', UNREAD_ROW.external_id))).toBeVisible();
    expect(acts).toEqual([{ path: `/missions/${UNREAD_ROW.mission_id}/payload-id`, body: { payload_id: 'PLT-0099' } }]);
  });
}

test('payload id - what the fleet refuses is said in the dialog, which stays', async ({ page }) => {
  await mockHeld(page, [{ ...UNREAD_ROW, payload_identity: { state: 'unreadable' } } as typeof UNREAD_ROW]);
  await page.route(/\/missions\/[^/]+\/payload-id$/, (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill({ status: 204, headers: CORS })
      : route.fulfill({
          status: 409,
          headers: CORS,
          contentType: 'application/json',
          body: JSON.stringify({ error: 'awaits none', reason_code: 'fleet.no_payload_id_awaited' }),
        }),
  );
  await mockFleetSocket(page, heldOrderFrame(UNREAD_ROW, 2));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  await page.locator('[data-held-payload-id]').click();
  const dialog = page.getByRole('dialog');
  // With nothing to compare with, any id is taken, and the dialog says so.
  await expect(dialog.locator('[data-payload-id-any]')).toHaveText(ko.payloadId.noneOrdered);
  await dialog.locator('[data-payload-id]').fill('PLT-0099');
  await dialog.getByRole('button', { name: ko.payloadId.submit, exact: true }).click();
  await expect(dialog.getByRole('alert')).toContainText(ko.server.fleet.no_payload_id_awaited);
  await expect(dialog).toBeVisible();
});

test('payload id - a wrong payload shows both ids and says before any act that its order fails', async ({ page, request, cleanup }) => {
  const live = await seedLiveSolution(request, cleanup);
  const acts = await mockHeld(page, [WRONG_ROW]);
  await mockFleetSocket(page, heldOrderFrame(WRONG_ROW, 2, ['n1', 'n2']));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-kpi="held"]').click();
  const card = page.locator(`[data-held="${WRONG_ROW.mission_id}"]`);
  const mark = card.locator('[data-payload-identity="mismatch"]');
  await expect(mark).toContainText(ko.payloadId.state.mismatch);
  await expect(mark).toContainText('PLT-0042');
  await expect(mark).toContainText('PLT-0099');
  const ends = ko.held.wrong.ends.replace('{{outcome}}', ko.held.outcomes.payload_mismatch);
  await expect(card.locator('[data-held-wrong]')).toHaveText(ends);
  await expect(card.locator('[data-held-resolved]')).toHaveCount(0);
  await expect(card.locator('[data-held-payload-id]')).toHaveCount(0);
  await expect(card.locator('[data-held-resume]')).toBeDisabled();
  await card.locator('[data-held-resume]').locator('..').hover();
  // The pointer may have crossed the button beside it, whose tooltip fades meanwhile.
  await expect(page.getByRole('tooltip').filter({ hasText: ko.held.wrong.cannotResume })).toBeVisible();

  // Taken to the order's own destination, it still is not what the order asked for.
  const dialog = page.getByRole('dialog');
  await card.locator('[data-held-settle]').click();
  await expect(dialog.locator('[data-settle-notice]')).toHaveText(ends);
  await expect(dialog.locator('[data-settle-option="delivered"]')).toContainText(ko.held.outcomes.payload_mismatch);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await card.locator('[data-held-redirect]').click();
  await expect(dialog.locator('[data-redirect-wrong]')).toHaveText(ends);
  await dialog.locator('[data-redirect-suggestion="n2"]').click();
  await expect(dialog.locator('[data-redirect-home="false"]')).toContainText(ko.held.outcomes.payload_mismatch);
  await dialog.getByRole('button', { name: ko.held.redirect.action }).click();
  await expect(dialog).toBeHidden();
  expect(acts).toEqual([{ path: `/missions/${WRONG_ROW.mission_id}/redirect`, body: { place: 'n2' } }]);
});

test('payload id - a wrong payload that could not be put away says why, and that a person has to send the robot off', async ({ page }) => {
  const settled = {
    ...WRONG_ROW,
    mission_id: HELD_ROWS[1].mission_id,
    order_id: HELD_ROWS[1].order_id,
    can_redirect: false,
    not_put_away: 'not_aboard',
  };
  const plain = { ...WRONG_ROW, mission_id: HELD_ROWS[2].mission_id, order_id: HELD_ROWS[2].order_id };
  await mockHeld(page, [Object.assign({}, WRONG_ROW, { not_put_away: 'no_way' }), settled, plain]);
  await mockFleetSocket(page, heldOrderFrame(WRONG_ROW, 2));
  await page.goto('/fleet');
  await page.locator('[data-kpi="held"]').click();
  const card = (row: { mission_id: string }) => page.locator(`[data-held="${row.mission_id}"]`);
  await expect(card(WRONG_ROW).locator('[data-held-not-put-away]')).toHaveText(ko.held.notPutAway.why.no_way);
  await expect(card(WRONG_ROW).locator('[data-held-put-away-by-hand]')).toHaveText(ko.held.notPutAway.redirect);
  // One that cannot be sent on is settled instead.
  await expect(card(settled).locator('[data-held-not-put-away]')).toHaveText(ko.held.notPutAway.why.not_aboard);
  await expect(card(settled).locator('[data-held-put-away-by-hand]')).toHaveText(ko.held.notPutAway.settle);
  await expect(card(plain).locator('[data-held-not-put-away]')).toHaveCount(0);
});

test('payload id - the order list says how what was read compares, in words', async ({ page }) => {
  const identities = [
    { expected: 'PLT-1', state: 'not_scanned' },
    { expected: 'PLT-2', scanned: 'PLT-2', state: 'match' },
    { expected: 'PLT-3', scanned: 'PLT-9', state: 'mismatch' },
    { expected: 'PLT-4', state: 'unreadable' },
    { expected: 'PLT-5', scanned: 'PLT-5', state: 'person_confirmed' },
    // Nothing to compare with: only what was read.
    { scanned: 'PLT-6' },
    null,
  ];
  const orders = identities.map((payload_identity, i) => ({
    order_id: `dddddddd-0000-0000-0000-00000000000${i}`,
    external_id: `ID-${i}`,
    state: 'Processing',
    origin: 'P-1',
    destination: 'P-8',
    payload_type: 'tote',
    source: 'WMS',
    priority: 1,
    mission_ids: [`eeeeeeee-0000-0000-0000-00000000000${i}`],
    payload_identity,
  }));
  const missions = orders.map((o) => ({
    mission_id: o.mission_ids[0],
    state: 'Running',
    total_tasks: 4,
    completed_tasks: 1,
    waiting_for_robot: false,
  }));
  await mockFleetSocket(page, frame({ orders, missions }));
  await page.goto('/fleet');
  const ops = page.getByRole('region', { name: ko.ops.title });
  await ops.locator('[data-chip="order"]').click();
  await ops.getByRole('button', { name: ko.stats.assigned }).click();
  const mark = (i: number) => ops.locator(`[data-order="ID-${i}"] [data-payload-identity]`);
  const said = ko.payloadId;
  await expect(mark(0)).toHaveText(`${said.state.not_scanned}${said.ordered}PLT-1`);
  await expect(mark(1)).toHaveText(`${said.state.match}${said.aboard}PLT-2`);
  await expect(mark(2)).toHaveText(`${said.state.mismatch}${said.ordered}PLT-3${said.aboard}PLT-9`);
  await expect(mark(3)).toHaveText(said.state.unreadable);
  await expect(mark(4)).toHaveText(`${said.state.person_confirmed}${said.aboard}PLT-5`);
  await expect(mark(5)).toHaveText(`${said.aboard}PLT-6`);
  await expect(ops.locator('[data-order="ID-6"]')).toBeVisible();
  await expect(mark(6)).toHaveCount(0);
});

/** One order this fleet cannot read, shaped like `GET /orders/unreadable` (`UnreadableOrder`). */
const UNREADABLE_ROWS = [
  {
    order_id: 'cccccccc-0000-0000-0000-000000000001',
    external_id: 'WMS-60001',
    host_system: 'wms-north',
    received_at: '2026-11-25T01:02:00Z',
  },
];

/**
 * Serves the unreadable orders from `rows` (mutated like the server: a settled order leaves) and
 * records every settle the console sends, answering `status` instead of 200 when given.
 */
async function mockUnreadable(page: Page, rows: typeof UNREADABLE_ROWS, status = 200) {
  const acts: Array<{ path: string; body: unknown }> = [];
  await page.route(fleetRoute('orders/'), (route) => {
    const request = route.request();
    if (request.method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const path = new URL(request.url()).pathname;
    if (path.endsWith('/orders/unreadable')) {
      return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(rows) });
    }
    if (!path.endsWith('/settle-unreadable')) return route.fallback();
    acts.push({ path, body: request.postDataJSON() as unknown });
    rows.splice(rows.findIndex((r) => path.includes(r.order_id)), 1);
    return status === 200
      ? route.fulfill({ status, headers: CORS, contentType: 'application/json', body: JSON.stringify({ place: { kind: 'destination' } }) })
      : route.fulfill({ status, headers: CORS, json: { error: 'not an unreadable order', reason_code: 'fleet.order_not_unreadable' } });
  });
  return acts;
}

test('held missions - an order the fleet cannot read stands apart and settles only once checked on site', async ({ page }) => {
  await mockHeld(page, [structuredClone(HELD_ROWS[0])]);
  const acts = await mockUnreadable(page, structuredClone(UNREADABLE_ROWS));
  // No standing alarm: a critical one would take the strip over and hide the KPI cells.
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  // One held mission and one unreadable order: both wait on a person, so both are counted.
  const cell = page.locator('[data-kpi="held"]');
  await expect(cell).toContainText('2');
  await cell.click();
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await expect(opsPanel.locator('[data-held-badge] .MuiBadge-badge')).toHaveText('2');

  // Its own group above the held rows, saying there is no robot or payload record rather than blanks.
  const group = opsPanel.locator('[data-held-unreadable]');
  await expect(group).toContainText(ko.held.unreadable.title);
  await expect(group).toContainText(ko.held.unreadable.notice);
  const row = group.locator(`[data-unreadable-order="${UNREADABLE_ROWS[0].order_id}"]`);
  await expect(row).toContainText('WMS-60001');
  await expect(row).toContainText('wms-north');
  await expect(row).toContainText(ko.held.causes.unreadable_record);
  await expect(row).toContainText(ko.held.unreadable.noRecord);
  await expect(opsPanel.locator('[data-held]')).toHaveCount(1);

  await row.locator('[data-unreadable-settle]').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.locator('[data-settle-notice]')).toContainText(ko.held.unreadable.notice);
  const submit = dialog.getByRole('button', { name: ko.held.settle });
  await dialog.locator('[data-settle-option="returned_to_origin"]').click();
  // Anything but delivered fails an unreadable order.
  await expect(dialog.locator('[data-settle-option="returned_to_origin"]')).toContainText(ko.held.outcomes.mission_failed);
  await dialog.locator('[data-settle-option="delivered"]').click();
  await expect(dialog.locator('[data-settle-option="delivered"]')).toContainText(ko.held.outcomes.completed);
  // What the person saw is the only evidence, so settling waits for the box.
  await expect(submit).toBeDisabled();
  await dialog.locator('[data-settle-confirm]').click();
  await submit.click();

  await expect(dialog).toBeHidden();
  expect(acts).toEqual([
    { path: `/orders/${UNREADABLE_ROWS[0].order_id}/settle-unreadable`, body: { outcome: 'delivered' } },
  ]);
  await expect(group).toHaveCount(0);
  await expect(opsPanel.locator('[data-held-badge] .MuiBadge-badge')).toHaveText('1');
});

test('held missions - an unreadable order taken back meanwhile leaves quietly, and its alarm opens the list', async ({ page }) => {
  await mockHeld(page, []);
  const acts = await mockUnreadable(page, structuredClone(UNREADABLE_ROWS), 404);
  const unreadableAlarm = {
    code: 'fleet_unreadable_orders',
    grade: 'Warning',
    message: 'this fleet version cannot read 1 unfinished order',
    raised_at_ms: 1000,
    recovery: 'Auto',
    origin: 'Control',
    source: 'fleet',
    params: { count: '1', orders: 'WMS-60001' },
  };
  await mockFleetSocket(page, frame({ alarms: [unreadableAlarm] }));
  await page.goto('/fleet');

  // The fleet's alarm row leads to the held list, where the orders are settled.
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await page.locator('[data-chip="alarm"]').click();
  await opsPanel.locator('[data-stat="active"]').click();
  await opsPanel.getByRole('list', { name: ko.stats.active }).getByRole('listitem').first().click();
  await expect(opsPanel.locator('[data-chip="order"]')).toHaveClass(/MuiChip-filled/);
  const group = opsPanel.locator('[data-held-unreadable]');
  await expect(group).toBeVisible();

  // A fleet that reads the order took it back before the settle landed: no error, the row just goes.
  await group.locator('[data-unreadable-settle]').click();
  const dialog = page.getByRole('dialog');
  await dialog.locator('[data-settle-option="unknown"]').click();
  await dialog.locator('[data-settle-confirm]').click();
  await dialog.getByRole('button', { name: ko.held.settle }).click();
  await expect(dialog).toBeHidden();
  expect(acts).toHaveLength(1);
  await expect(group).toHaveCount(0);
});

test('held missions - a locked robot says so in the roster and its popup, and both lead to the list', async ({ page }) => {
  await mockHeld(page, structuredClone(HELD_ROWS));
  await mockFleetSocket(page, frame({ events: [] }));
  await page.goto('/fleet');

  await page.locator('[data-chip="robot"]').click();
  const roster = page.getByRole('listbox', { name: ko.filter.robot });
  const locked = roster.getByRole('option', { name: /E2E-AMR-001/ });
  await expect(locked.locator('[data-roster-held]')).toHaveText(ko.held.lock);

  // Selecting the robot opens its map popup, which names the held order.
  await locked.click();
  const popupRow = page.locator(`[data-popup-held="${HELD_ROWS[0].mission_id}"]`);
  await expect(popupRow).toContainText(HELD_ROWS[0].external_id);

  await popupRow.click();
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await expect(opsPanel.locator('[data-held]')).toHaveCount(3);

  // The roster chip leads to the same list.
  await page.locator('[data-chip="robot"]').click();
  await roster.locator('[data-roster-held]').first().click();
  await expect(opsPanel.locator('[data-held]')).toHaveCount(3);
});

test('held missions - two of one robot are told apart by the slot, in the list, the popup and the dialogs', async ({ page }) => {
  const [first] = HELD_ROWS;
  const rows = [
    { ...first, slot: 'A1' },
    { ...first, mission_id: 'aaaaaaaa-0000-0000-0000-00000000000a', external_id: 'WMS-58813', slot: 'A2', held_with: first.mission_id, kept_by: first.mission_id },
    HELD_ROWS[1],
  ];
  await mockHeld(page, structuredClone(rows));
  const posts = await stubPayloadSettle(page, 409, 'other');
  const slot = (name: string, carrying: string) => ({
    slot: name, carrying, payload_aboard: false, load: null, payload_type: null, payload_id: null,
  });
  const robot = { ...READY_ROBOT, payload_aboard: false, carrying: 'present', deck: [slot('A1', 'present'), slot('A2', 'present'), slot('B1', 'unknown')] };
  await mockFleetSocket(page, frame({ robots: [robot, FAULT_ROBOT], events: [] }));
  await page.goto('/fleet');

  await page.locator('[data-chip="robot"]').click();
  const roster = page.getByRole('listbox', { name: ko.filter.robot });
  await roster.getByRole('option', { name: /E2E-AMR-001/ }).click();
  const inSlot = (name: string) => ko.held.inSlot.replace('{{slot}}', name);
  const notices = page.locator('[data-popup-held]');
  await expect(notices).toHaveCount(2);
  await expect(notices.locator('[data-popup-held-slot]')).toHaveText([inSlot('A1'), inSlot('A2')]);
  await expect(notices.nth(1)).toContainText('WMS-58813');
  // The one held only because of the other says which comes first.
  await expect(notices.locator('[data-popup-held-keeper]')).toHaveText([`${ko.held.keeper.label} · ${first.external_id}`]);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/held-slots-popup.png` });

  // A refusal that names no work goes by the holds of the slot it is on: B1 has none, A1 has one.
  const dialog = page.getByRole('dialog');
  const said = async (name: string) => {
    await page.locator('[data-payload-confirm="deck"]').click();
    await expect(dialog.locator('[data-payload-of="slot:A1"]')).toContainText(`${ko.held.stat} ${first.external_id}`);
    await dialog.locator(`[data-payload-of="slot:${name}"]`).click();
    await dialog.locator('[data-payload-answer="empty"]').click();
    await dialog.getByRole('button', { name: ko.payload.confirm, exact: true }).click();
  };
  await said('B1');
  await expect(dialog.locator('[data-payload-busy]')).toHaveText(ko.payload.busyWork);
  await dialog.getByRole('button', { name: ko.payload.close }).last().click();
  await said('A1');
  await expect(dialog.locator('[data-payload-busy]')).toHaveText(ko.payload.busyHeld);
  expect(posts).toEqual([{ aboard: false, slot: 'B1' }, { aboard: false, slot: 'A1' }]);
  await dialog.getByRole('button', { name: ko.payload.goHeld }).click();

  const list = page.getByRole('region', { name: ko.ops.title }).locator('[data-held]');
  await expect(list).toHaveCount(3);
  await expect(list.locator('[data-held-slot]')).toHaveText(['A1', 'A2']);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/held-slots.png` });
  const keeper = `${first.external_id} · ${inSlot('A1')} · ${ko.held.causes.emergency_stop}`;
  await expect(list.locator('[data-held-keeper]')).toHaveText([keeper]);
  await expect(list.nth(1)).toContainText(ko.held.withAnother);
  await list.nth(1).locator('[data-held-resume]').click();
  await expect(dialog.locator('[data-held-cause-active]')).toHaveText(ko.held.keeper.first.replace('{{order}}', keeper));
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/held-with-resume.png`, animations: 'disabled' });
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await list.nth(1).locator('[data-held-settle]').click();
  await expect(dialog).toContainText(`WMS-58813 · ${READY_ROBOT.serial_number} · ${inSlot('A2')}`);
});

test('held missions - one a person had held says which comes first while another keeps its robot', async ({ page }) => {
  const [first] = HELD_ROWS;
  const asked = {
    ...first, mission_id: 'aaaaaaaa-0000-0000-0000-00000000000b', external_id: 'WMS-58814', slot: 'A2',
    cause: 'held_by_person', kept_by: first.mission_id,
  };
  await mockHeld(page, structuredClone([{ ...first, slot: 'A1' }, asked]));
  await mockFleetSocket(page, frame({ events: [] }));
  await page.goto('/fleet');
  await page.locator('[data-chip="order"]').click();
  await page.locator('[data-stat="held"]').click();
  const row = page.locator(`[data-held="${asked.mission_id}"]`);
  // It stands for its own cause, not with the other.
  await expect(row).toContainText(ko.held.byPerson);
  await expect(row).not.toContainText(ko.held.withAnother);
  await expect(row.locator('[data-held-keeper]')).toContainText(first.external_id);
  await row.locator('[data-held-resume]').click();
  await expect(page.getByRole('dialog').locator('[data-held-cause-active]')).toContainText(first.external_id);
});

// ── World swap wait (ADR-039) ────────────────────────────────────────────────────────────

test('world swap - the band shows what it waits on, and withdrawing drops it', async ({ page }) => {
  const world = {
    current_hash: 'a1b2c3d4e5f60718',
    reserved: true,
    reserved_hash: '7c41e2a9deadbeef',
    blocking_missions: ['8f2a10b1-0000-0000-0000-000000000000'],
    charging_robots: [FAULT_ROBOT.robot_id],
    parking_robots: [],
  };
  const withdrawn: string[] = [];
  let refuses = true;
  // Fleet's surface only: a glob like `**/world**` would also catch the app's own `worldApi.ts` module.
  await page.route(fleetRoute('world(/withdraw)?$'), (route) => {
    const request = route.request();
    if (request.method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    if (request.method() === 'POST' && refuses) {
      return route.fulfill({ status: 503, headers: CORS, contentType: 'application/json', body: '{"error":"not now"}' });
    }
    if (request.method() === 'POST') {
      withdrawn.push(new URL(request.url()).pathname);
      world.reserved = false;
      world.reserved_hash = null as unknown as string;
      world.blocking_missions = [];
      world.charging_robots = [];
      return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: '{}' });
    }
    return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(world) });
  });
  await mockFleetSocket(page, frame({ events: [] }));
  await page.goto('/fleet');

  const band = page.locator('[data-world-band]');
  await expect(band).toContainText(ko.world.reserved);
  await expect(band).toContainText('a1b2c3d4 → 7c41e2a9');
  await expect(band.locator('[data-world-wait="mission"]')).toContainText('8f2a10b1');
  // A robot it waits on is named by its serial and selects that robot.
  await band.locator('[data-world-wait="charging"]').click();
  await expect(page.getByText('E2E-AMR-002').first()).toBeVisible();

  // Its popup lies over the band until it is closed.
  await page.locator('[data-popup-head]').getByRole('button', { name: ko.popup.close }).click();
  const question = page.getByRole('dialog');
  await band.locator('[data-world-withdraw]').click();
  await question.getByRole('button', { name: ko.world.withdraw }).click();
  await expect(question.getByRole('alert')).toBeVisible();
  // Asked again, the question does not open with the refusal of the time before.
  await question.getByRole('button', { name: ko.popup.close }).click();
  await expect(question).toHaveCount(0);
  await band.locator('[data-world-withdraw]').click();
  await expect(question).toBeVisible();
  await expect(question.getByRole('alert')).toHaveCount(0);
  refuses = false;
  await question.getByRole('button', { name: ko.world.withdraw }).click();
  await expect(band).toHaveCount(0);
  expect(withdrawn).toEqual(['/world/withdraw']);
});

test('world swap - a robot not heard is marked apart from one being moved, with what to do about it', async ({ page }) => {
  const unlisted = '33333333-3333-3333-3333-333333333333';
  const charging = { ...READY_ROBOT, robot_id: '44444444-4444-4444-4444-444444444444', serial_number: 'E2E-AMR-004', status: 'Offline' };
  const world = {
    current_hash: 'a1b2c3d4e5f60718',
    reserved: true,
    reserved_hash: '7c41e2a9deadbeef',
    blocking_missions: [] as string[],
    charging_robots: [] as string[],
    parking_robots: [READY_ROBOT.robot_id],
  };
  await page.route(fleetRoute('world$'), (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill({ status: 204, headers: CORS })
      : route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(world) }),
  );
  await mockFleetSocket(page, frame({ robots: [READY_ROBOT, { ...FAULT_ROBOT, status: 'Offline' }, charging], events: [] }));
  await page.goto('/fleet');

  const band = page.locator('[data-world-band]');
  await expect(band.locator('[data-world-wait="moving"]')).toContainText(READY_ROBOT.serial_number);
  await expect(band.locator('[data-world-offline]')).toHaveCount(0);

  // One the fleet has no row for has not been heard since the fleet started.
  world.parking_robots = [READY_ROBOT.robot_id, FAULT_ROBOT.robot_id, unlisted];
  // One that went quiet on its charge is waited for the same way.
  world.charging_robots = [charging.robot_id];
  await page.reload();
  await expect(band.locator('[data-world-wait="moving"]')).toHaveCount(1);
  await expect(band.locator('[data-world-wait="offline"]')).toHaveText([
    `${ko.status.Offline}${charging.serial_number}`,
    `${ko.status.Offline}${FAULT_ROBOT.serial_number}`,
    `${ko.status.Offline}${unlisted.slice(0, 8)}`,
  ]);
  await expect(band.locator('[data-world-offline]')).toHaveText(ko.world.offlineLine);

  // The popup a chip opens lies over the band, so it can be closed.
  await band.locator('[data-world-wait="offline"]').nth(1).click();
  const head = page.locator('[data-popup-head]');
  await expect(head).toContainText(FAULT_ROBOT.serial_number);
  await head.getByRole('button', { name: ko.popup.close }).click({ timeout: 5000 });
  await expect(head).toHaveCount(0);
});

test('fleet stopping - the connection says so and adding an order is refused with the reason', async ({ page }) => {
  await page.route(fleetRoute('status$'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    return route.fulfill({
      status: 200,
      headers: CORS,
      contentType: 'application/json',
      body: JSON.stringify({ epoch: 'e', handover_overdue: false, host: 'h', phase: 'stopping', version: '0' }),
    });
  });
  await mockFleetSocket(page, frame({ events: [] }));
  await page.goto('/fleet');

  await expect(page.getByTestId('fleet-connection')).toContainText(ko.live.stopping);
  await expect(page.locator('[data-primary-action]')).toBeDisabled();
});

test('fleet awaiting its handover - a connected socket still shows the wait and refuses orders until service starts', async ({
  page,
}) => {
  // The socket connects either way; only the fleet's phase says whether it takes orders.
  let phase = 'awaiting_handover';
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
  // The wait for the next status read outlasts the silence threshold, so the fleet keeps ticking.
  await tickingFleetSocket(page);
  await page.goto('/fleet');

  const line = page.getByTestId('fleet-connection');
  await expect(line).toContainText(ko.live.awaitingHandover);
  await expect(page.locator('[data-primary-action]')).toBeDisabled();

  // Service starts: the next status read clears the line and opens orders. Status is read every 15 s.
  phase = 'serving';
  await expect(line).toHaveCount(0, { timeout: 20_000 });
  await expect(page.locator('[data-primary-action]')).toBeEnabled();
});

test('fleet serving another solution - map and panel are covered and adding an order is refused', async ({
  page,
}) => {
  // An id no running solution has: the cover still stands, without a name to show.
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
        active_alarms: 0,
        ledger_stalled: false,
        estop_latched: false,
        serving_solution: 'ffffffff-ffff-4fff-8fff-ffffffffffff',
      }),
    });
  });
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  const cover = page.getByTestId('fleet-served-elsewhere');
  await expect(cover).toContainText(ko.live.servingOther);
  await expect(cover.getByText(ko.live.servingOtherName.replace('{{name}}', ''))).toHaveCount(0);
  await expect(page.getByTestId('fleet-connection')).toContainText(ko.live.servingOtherShort);
  await expect(page.locator('[data-primary-action]')).toBeDisabled();
  // The shell's robot summary would count the other solution's robots.
  await expect(
    page.getByText(common.status.robots.replace('{{online}}', '2').replace('{{charging}}', '0')),
  ).toHaveCount(0);
});

test('fleet serving no solution yet - nothing is covered', async ({ page }) => {
  let answered = 0;
  await page.route(fleetRoute('status$'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    answered += 1;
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
        active_alarms: 0,
        ledger_stalled: false,
        estop_latched: false,
        serving_solution: null,
      }),
    });
  });
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');

  // Judged only after the status was answered, so an absent cover is not just an unread one.
  await expect.poll(() => answered).toBeGreaterThan(0);
  // Served as it should be: no connection line, the picker's live chip says it.
  await expect(page.getByTestId('fleet-connection')).toHaveCount(0);
  await expect(page.getByTestId('fleet-served-elsewhere')).toHaveCount(0);
});

test('fleet quiet on an open socket - the line says it is not answering, and clears when frames return', async ({ page }) => {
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
        active_alarms: 0,
        ledger_stalled: false,
        estop_latched: false,
        serving_solution: null,
      }),
    });
  });
  // A fleet ticks every 200 ms; `speaking` false stands for a loop that stopped while the process
  // keeps the socket open.
  let speaking = true;
  await tickingFleetSocket(page, () => speaking);
  await page.goto('/fleet');

  const line = page.getByTestId('fleet-connection');
  const latency = page.getByTestId('status-latency');
  await expect(latency).toContainText('ms');
  await expect(line).toHaveCount(0);

  speaking = false;
  const quiet = ko.live.fleetSilent.split(' · ')[0];
  await expect(line).toContainText(quiet, { timeout: 10_000 });
  await expect(latency).toHaveText(common.status.latencyUnknown);

  speaking = true;
  await expect(line).toHaveCount(0);
  await expect(latency).toContainText('ms');
});

test('fleet unreachable - counts read as unknown, not zero, and adding an order is refused', async ({ page }) => {
  // The socket closes as soon as it opens: the console has no live stream.
  await page.routeWebSocket(WS_URL, (ws) => ws.close());
  await page.goto('/fleet');

  const ops = page.getByRole('region', { name: ko.ops.title });
  await expect(ops.locator('[data-stat="alarm"]')).toContainText('—');
  await expect(ops.locator('[data-stat="robot"]')).toContainText('—');
  await expect(page.locator('[data-primary-action]')).toBeDisabled();
  // The live chip names the floor, not the link to its fleet: a lost link keeps a line of its own.
  await expect(page.getByTestId('fleet-connection')).toBeVisible();
});

test('the all tab counts standing alarms, the same number the top bar bell shows', async ({ page }) => {
  // Two standing alarms and one raised event in the history: the cell follows the standing set.
  await mockFleetSocket(page, frame({ alarms: ACTIVE_ALARMS }));
  await page.goto('/fleet');

  const ops = page.getByRole('region', { name: ko.ops.title });
  await expect(ops.locator('[data-stat="alarm"]')).toContainText(String(ACTIVE_ALARMS.length));
});

test('the bell can leave warnings out, says so, and keeps the choice after a reload', async ({ page }) => {
  // One Warning and one Emergency standing.
  await mockFleetSocket(page, frame({ alarms: ACTIVE_ALARMS }));
  await page.goto('/fleet');

  const bell = page.getByTestId('appbar-alarms');
  await expect(bell.locator('.MuiBadge-badge')).toHaveText(String(ACTIVE_ALARMS.length));
  await expect(bell).toHaveAccessibleName(common.app.alarms);

  await page.getByRole('button', { name: 'admin' }).click();
  const option = page.getByTestId('bell-excludes-warnings');
  await expect(option).toHaveAttribute('aria-checked', 'false');
  await option.click();
  await page.keyboard.press('Escape');

  await expect(bell.locator('.MuiBadge-badge')).toHaveText('1');
  await expect(bell).toHaveAccessibleName(common.app.alarmsNoWarnings);

  await page.reload();
  await expect(bell.locator('.MuiBadge-badge')).toHaveText('1');
});

test('fleet database stalled - a banner says orders wait and adding an order is refused with the reason', async ({ page }) => {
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
        active_alarms: 1,
        ledger_stalled: true,
      }),
    });
  });
  await mockFleetSocket(page, frame({ events: [] }));
  await page.goto('/fleet');

  // Said in words with an icon, not by colour alone.
  const banner = page.locator('[data-ledger-stalled]');
  await expect(banner).toContainText(ko.live.ledgerStalled);
  await expect(banner.locator('svg')).toBeVisible();
  await expect(page.locator('[data-primary-action]')).toBeDisabled();
});

/** Answers the fleet's `GET /status` with a serving run and `extra` over it. */
async function stubRunStatus(page: Page, extra: Record<string, unknown>) {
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
        active_alarms: 0,
        ledger_stalled: false,
        estop_latched: false,
        serving_solution: null,
        ...extra,
      }),
    });
  });
}

test('fleet event stream behind - a banner counts the order events not sent and their wait; none measured shows none', async ({
  page,
}) => {
  await stubRunStatus(page, { unsent_order_events: 4, oldest_unsent_order_event_age_ms: 45_000 });
  await mockFleetSocket(page, frame({ events: [] }));
  await page.goto('/fleet');

  // Said in words with an icon, not by colour alone; orders are still taken.
  const banner = page.locator('[data-stream-behind]');
  await expect(banner).toHaveText(ko.live.streamBehind.replace('{{count}}', '4').replace('{{s}}', '45'));
  await expect(banner.locator('svg')).toBeVisible();
  await expect(page.locator('[data-primary-action]')).toBeEnabled();
});

test('fleet event stream not measured - no banner and no count, as unknown is not zero', async ({ page }) => {
  await stubRunStatus(page, { unsent_order_events: null, oldest_unsent_order_event_age_ms: null });
  await mockFleetSocket(page, frame({ events: [] }));
  await page.goto('/fleet');

  await expect(page.locator('[data-primary-action]')).toBeEnabled();
  await expect(page.locator('[data-stream-behind]')).toHaveCount(0);
});

test('fleet standby that cannot take over - with no socket, as a standby opens none, the line and the order button say why', async ({
  page,
}) => {
  // A standby serves `/status` and no `/ws`: the socket is left unrouted, so it fails as it does there.
  await stubRunStatus(page, { phase: 'standby_incompatible' });
  await page.goto('/fleet');

  const line = page.getByTestId('fleet-connection');
  await expect(line).toContainText(ko.live.standbyIncompatible);
  await expect(line).not.toContainText(common.connection.disconnected);
  const add = page.locator('[data-primary-action]');
  await expect(add).toBeDisabled();
  await add.locator('..').hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.live.standbyIncompatibleNoOrders);
});

test('fleet standby behind a main that is down - the standby is asked without a socket and says it waits for a person', async ({
  page,
}) => {
  await refuseDownFleet(page);
  await page.route(/\/api\/v1\/solutions\/[^/]+\/fleet-console$/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ urls: [DOWN_FLEET_WS_URL, FLEET_WS_URL] }),
    }),
  );
  await stubRunStatus(page, { phase: 'standby_manual' });
  await page.goto('/fleet');

  await expect(page.getByTestId('fleet-connection')).toContainText(ko.live.standbyManual);
  await expect(page.locator('[data-primary-action]')).toBeDisabled();
});

// ── Doors (ADR-102) ────────────────────────────────────────────────────

test('monitor - a door left open: the alarm row opens the door, which a person confirms closed', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup, [
    { id: 'dr1', equipment_type: 'Door', pose: { x: 5, y: 1.5, theta: 0 } },
  ]);
  const leftOpen = {
    code: 'door_left_open',
    grade: 'Warning',
    message: 'a robot drove through the door and could not get it closed',
    raised_at_ms: 1000,
    recovery: 'Auto',
    origin: 'Control',
    source: 'dr1',
    params: { robot: READY_ROBOT.robot_id, task: '33333333-3333-3333-3333-333333333333', stage: '5' },
  };
  const doorZone = {
    zone_id: 'door:dr1',
    occupants: [READY_ROBOT.robot_id],
    reserved: [FAULT_ROBOT.robot_id],
    polygon: [[4, 1], [6, 1], [6, 2], [4, 2]],
  };
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(frame({ alarms: [leftOpen], zones: [doorZone] }));
  });
  let confirmed = 0;
  await page.route('**/doors/dr1/closed', async (route) => {
    confirmed += 1;
    await route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ door: 'dr1' }) });
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);

  // The alarm row brings the person to the door's popup; it carries no control itself.
  const opsPanel = page.getByRole('region', { name: ko.ops.title });
  await page.locator('[data-chip="alarm"]').click();
  await opsPanel.locator('[data-stat="active"]').click();
  const row = opsPanel.getByRole('list', { name: ko.stats.active }).getByRole('listitem').first();
  // The alarm names the robot that left the door open by its name, not its id.
  await expect(row).toContainText('E2E-AMR-001');
  await expect(row).not.toContainText(READY_ROBOT.robot_id);
  await row.click();

  const popup = page.locator('[data-object-popup="equipment"]');
  await expect(popup.locator('[data-door-section]')).toBeVisible();
  // Who holds the door zone, in words: the robot in it and the one reserved.
  await expect(popup.locator('[data-door-holder="occupied"]')).toContainText('E2E-AMR-001');
  await expect(popup.locator('[data-door-holder="reserved"]')).toContainText('E2E-AMR-002');
  const panel = popup.locator('[data-door-left-open]');
  await expect(panel).toContainText(ko.door.leftOpen);
  await expect(panel).toContainText('E2E-AMR-001');

  // The dialog asks for the on-site check before it lets the person confirm.
  await panel.locator('[data-door-confirm]').click();
  const dialog = page.getByRole('dialog', { name: ko.door.confirmTitle });
  const submit = dialog.getByRole('button', { name: ko.door.confirm });
  await expect(submit).toBeDisabled();
  await dialog.getByRole('checkbox', { name: ko.door.check }).check();
  await submit.click();
  await expect(dialog).toBeHidden();
  expect(confirmed).toBe(1);

  // The fleet clears the alarm; the popup then says who confirmed it and when.
  socket!.send(frame({ alarms: [], zones: [] }));
  await expect(panel).toHaveCount(0);
  await expect(popup.locator('[data-door-confirmed]')).toBeVisible();
  await expect(popup.locator('[data-door-section]')).toContainText(ko.door.free);
});

/** The view the map shows now: centre in site metres and rotation in radians, through the dev hook. */
async function mapView(page: Page): Promise<{ x: number; y: number; rotation: number; resolution: number }> {
  return page.evaluate(() => {
    const view = (
      window as unknown as {
        __probeLayoutTest: {
          map: { getView(): { getCenter(): number[]; getRotation(): number; getResolution(): number } };
        };
      }
    ).__probeLayoutTest.map.getView();
    const [x, y] = view.getCenter();
    return { x, y, rotation: view.getRotation(), resolution: view.getResolution() };
  });
}

/** An angle folded into (-π, π], so a turn the long way round compares equal to the short one. */
function folded(angle: number): number {
  return Math.atan2(Math.sin(angle), Math.cos(angle));
}

test('monitor - following a robot keeps it in place, turns the map with its heading, pauses on a drag, and ends on its button or Esc', async ({
  page,
  request,
  cleanup,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const live = await seedLiveSolution(request, cleanup);
  let socket: { send(message: string): void } | null = null;
  // Facing east (θ = 0): heading up turns the map a quarter turn the other way.
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(frame({ robots: [{ ...READY_ROBOT, ...INSIDE_SITE, theta: 0 }] }));
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);

  // A person cannot twist the map: only a follow turns it, and nothing else would turn it back.
  // Picking the solution builds its map afresh: measured before that map has drawn, the box is the
  // one being taken down.
  await pagePoint(page, 0, 0);
  const canvas = page.locator('.ol-viewport').first();
  await expect(canvas).toBeVisible();
  const box = (await canvas.boundingBox())!;
  await page.keyboard.down('Alt');
  await page.keyboard.down('Shift');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 3);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 120, box.y + box.height / 3 + 60, { steps: 8 });
  await page.mouse.up();
  await page.keyboard.up('Shift');
  await page.keyboard.up('Alt');
  expect((await mapView(page)).rotation).toBe(0);

  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  await page.locator('[data-popup-follow]').click();

  // The navigation chrome takes the place of the popup and the toolbar, and the minimap goes.
  const nav = page.locator('[data-navigation]');
  await expect(nav).toBeVisible();
  await expect(nav).toContainText(READY_ROBOT.serial_number);
  await expect(page.locator('[data-popup-details]')).toHaveCount(0);
  await expect(page.getByRole('button', { name: ko.map.fit })).toBeHidden();
  await expect(nav.locator('[data-navigation-dashboard] [data-popup-gauge="battery"]')).toHaveText('82%');
  await expect(page.locator('.ol-overviewmap')).toBeHidden();

  await expect.poll(async () => folded((await mapView(page)).rotation)).toBeCloseTo(-Math.PI / 2, 2);
  await expect.poll(async () => (await mapView(page)).x).toBeCloseTo(INSIDE_SITE.x, 2);
  await expect.poll(async () => (await mapView(page)).y).toBeCloseTo(INSIDE_SITE.y, 2);
  await page.screenshot({ path: '../storages/e2e/shots/navigation-heading-up.png' });

  // The robot drives on and turns to face west: the map follows it and turns with it.
  socket!.send(frame({ robots: [{ ...READY_ROBOT, x: 6, y: 3.5, theta: Math.PI }] }));
  await expect.poll(async () => (await mapView(page)).x).toBeCloseTo(6, 2);
  await expect.poll(async () => (await mapView(page)).y).toBeCloseTo(3.5, 2);
  await expect.poll(async () => folded((await mapView(page)).rotation)).toBeCloseTo(Math.PI / 2, 2);

  // North up keeps the map upright whatever the robot's heading.
  await nav.locator('[data-navigation-north]').click();
  await expect.poll(async () => (await mapView(page)).rotation).toBeCloseTo(0, 3);
  socket!.send(frame({ robots: [{ ...READY_ROBOT, x: 6, y: 3.5, theta: 1 }] }));
  await expect.poll(async () => (await mapView(page)).rotation).toBeCloseTo(0, 3);
  await nav.locator('[data-navigation-heading]').click();
  await expect.poll(async () => folded((await mapView(page)).rotation)).toBeCloseTo(1 - Math.PI / 2, 2);

  // A tap on the map is no pick while following: it neither ends the follow nor pauses it.
  await page.mouse.click(box.x + 120, box.y + 120);
  await expect(nav).toBeVisible();
  await expect(nav.locator('[data-navigation-resume]')).toHaveCount(0);

  // A drag means looking elsewhere: the follow pauses where the person left the map, turned as it
  // was, and a robot driving on does not pull the map back.
  await page.mouse.move(box.x + 200, box.y + 200);
  await page.mouse.down();
  await page.mouse.move(box.x + 320, box.y + 260, { steps: 6 });
  await page.mouse.up();
  await expect(nav).toBeVisible();
  const resume = nav.locator('[data-navigation-resume]');
  await expect(resume).toHaveText(ko.nav.resume);
  // The pan glides on a moment after the release; where it comes to rest is where the person left it.
  await pagePoint(page, 0, 0);
  const left = await mapView(page);
  expect(folded(left.rotation)).toBeCloseTo(1 - Math.PI / 2, 2);
  socket!.send(frame({ robots: [{ ...READY_ROBOT, x: 7, y: 3.5, theta: 1 }] }));
  await expect(nav).toBeVisible();
  // A follow would take the frame at once; half a second without a move says it did not.
  await page.waitForTimeout(500);
  expect((await mapView(page)).x).toBeCloseTo(left.x, 2);

  // One tap brings the map back onto the robot.
  await resume.click();
  await expect(resume).toHaveCount(0);
  await expect.poll(async () => (await mapView(page)).x).toBeCloseTo(7, 2);

  // The end button leaves the mode, and the map stands upright again.
  await nav.locator('[data-navigation-end]').click();
  await expect(nav).toHaveCount(0);
  await expect.poll(async () => (await mapView(page)).rotation).toBeCloseTo(0, 3);
  await expect(page.getByRole('button', { name: ko.map.fit })).toBeVisible();

  // Following again from the popup, Esc ends it too.
  await page.locator('[data-popup-follow]').click();
  await expect(nav).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(nav).toHaveCount(0);

  // A robot with no position cannot be followed, and the button says so.
  socket!.send(frame({ robots: [{ ...READY_ROBOT, x: 0, y: 0, theta: 0, localized: false }] }));
  await expect(page.locator('[data-popup-follow]')).toBeDisabled();
});

test('monitor - a followed robot stands above the cards along the bottom, however many rows they wrap onto', async ({
  page,
  request,
  cleanup,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const live = await seedLiveSolution(request, cleanup);
  // One frame alone: a robot that stands sends no change that would bring the map to it.
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...INSIDE_SITE, theta: 0 }] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  await page.locator('[data-popup-follow]').click();

  const cards = page.locator('[data-navigation-bottom]');
  /** Px between the robot's position and the top of the cards. */
  const clearance = async () => {
    const robot = await pagePoint(page, INSIDE_SITE.x, INSIDE_SITE.y);
    return (await cards.boundingBox())!.y - robot.y;
  };
  // Half the marker and its name under it.
  const marker = 40;
  await expect.poll(async () => (await cards.boundingBox())!.height).toBeGreaterThan(200);
  await expect.poll(clearance).toBeGreaterThan(marker);

  // A wider window puts the cards back onto one row, and a scale the person chose stays theirs.
  await page.locator('[data-navigation]').getByRole('button', { name: ko.map.zoomOut }).click();
  await pagePoint(page, 0, 0);
  const { resolution } = await mapView(page);
  await page.setViewportSize({ width: 1920, height: 1000 });
  await expect.poll(async () => (await cards.boundingBox())!.height).toBeLessThan(200);
  await expect.poll(clearance).toBeGreaterThan(marker);
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect.poll(async () => (await cards.boundingBox())!.height).toBeGreaterThan(200);
  await expect.poll(clearance).toBeGreaterThan(marker);
  expect((await mapView(page)).resolution).toBeCloseTo(resolution, 6);
});

test('monitor - following a robot names its operating mode, automatic included', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  let socket: { send(message: string): void } | null = null;
  // `run_state` present: a frame from after the mode got an axis of its own.
  const automatic = { ...READY_ROBOT, ...INSIDE_SITE, mode: 'Automatic', run_state: 'Idle' };
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(frame({ robots: [automatic] }));
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  await page.locator('[data-popup-follow]').click();

  const nav = page.locator('[data-navigation]');
  const mode = nav.locator('[data-robot-mode]');
  await expect(mode).toHaveText(ko.mode.Automatic);

  // A person turns the key: the tag follows.
  socket!.send(frame({ robots: [{ ...automatic, mode: 'Manual' }] }));
  await expect(mode).toHaveText(ko.mode.Manual);
  socket!.send(frame({ robots: [{ ...automatic, mode: 'Maintenance' }] }));
  await expect(mode).toHaveText(ko.mode.Maintenance);
});

test('monitor - while following, the nearest node band says how far the node lies and how far to turn, and turns green on it', async ({
  page,
  request,
  cleanup,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const live = await seedLiveSolution(request, cleanup);
  let socket: { send(message: string): void } | null = null;
  // Short of P2 and a little to its left, facing almost the way the link from P1 drives in (east).
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(frame({ robots: [{ ...READY_ROBOT, x: 8.3, y: 1.6, theta: 0.02 }] }));
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  await page.locator('[data-popup-follow]').click();

  const band = page.locator('[data-nearest-node]');
  await expect(band).toHaveAttribute('data-nearest-node', 'n2');
  await expect(band).toContainText('P2');
  await expect(band.locator('[data-nearest-reference]')).toHaveText('← P1');
  const detail = band.locator('[data-nearest-detail]');
  const words = (key: 'ahead' | 'toRight', m: string) => ko.nav[key].replace('{{m}}', m);
  await expect(detail).toHaveText(`${words('ahead', '0.20')} · ${words('toRight', '0.10')} · ${ko.nav.headingOk}`);
  await expect(band).toHaveAttribute('data-aligned', 'no');
  // At 1280 the cards wrap rather than push the band's dial off the map's left edge.
  const mapBox = (await page.locator('.ol-viewport').first().boundingBox())!;
  expect((await band.boundingBox())!.x).toBeGreaterThanOrEqual(mapBox.x);
  await page.screenshot({ path: '../storages/e2e/shots/503/f-manual-1280.png' });

  // On the node and facing the way in: the band says both and turns green.
  socket!.send(frame({ robots: [{ ...READY_ROBOT, x: 8.45, y: 1.5, theta: 0.01 }] }));
  await expect(detail).toHaveText(`${ko.nav.onNode} · ${ko.nav.headingOk}`);
  await expect(band).toHaveAttribute('data-aligned', 'yes');
  await page.screenshot({ path: '../storages/e2e/shots/navigation-aligned.png' });

  // Turned away on the node: it says which way and how far to turn back.
  socket!.send(frame({ robots: [{ ...READY_ROBOT, x: 8.45, y: 1.5, theta: 0.5 }] }));
  await expect(detail).toHaveText(`${ko.nav.onNode} · ${ko.nav.turnRight.replace('{{deg}}', '29')}`);
  await expect(band).toHaveAttribute('data-aligned', 'no');
  // The robot stops there and sends nothing new: the map still comes to face its heading, even when
  // the change arrived while the view was gliding.
  await expect.poll(async () => folded((await mapView(page)).rotation)).toBeCloseTo(0.5 - Math.PI / 2, 2);
  await expect.poll(async () => (await mapView(page)).x).toBeCloseTo(8.45, 2);
  await page.screenshot({ path: '../storages/e2e/shots/navigation-turn.png' });

  // A last turn smaller than the wobble the map ignores while driving: once the robot settles there,
  // the map still faces it exactly rather than staying askew.
  socket!.send(frame({ robots: [{ ...READY_ROBOT, x: 8.45, y: 1.5, theta: 0.52 }] }));
  await expect.poll(async () => folded((await mapView(page)).rotation)).toBeCloseTo(0.52 - Math.PI / 2, 3);
  socket!.send(frame({ robots: [{ ...READY_ROBOT, x: 8.45, y: 1.5, theta: 0.5 }] }));
  await expect.poll(async () => folded((await mapView(page)).rotation)).toBeCloseTo(0.5 - Math.PI / 2, 3);

  // Driving itself, the robot is lined up by no one: the band names the node alone, and the long
  // destination beside it wraps whole instead of losing its end.
  const dashboard = page.locator('[data-navigation-dashboard]');
  const manualBox = (await band.boundingBox())!;
  const manualDashboard = (await dashboard.boundingBox())!;
  const longPlace = 'SECONDARY-BATTERY_CELL-LINE-07_OUTFEED-PORT';
  socket!.send(
    frame({
      robots: [
        {
          ...READY_ROBOT,
          x: 8.45,
          y: 1.5,
          theta: 0.5,
          mode: 'Automatic',
          run_state: 'Driving',
          redirect: { place: longPlace, by: null },
        },
      ],
    }),
  );
  await expect(band).toHaveAttribute('data-nearest-brief');
  await expect(band).toContainText('P2');
  await expect(detail).toHaveCount(0);
  const destination = page.locator('[data-navigation-destination]');
  await expect(destination).toHaveText(longPlace);
  expect(await destination.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  // Switching to automatic moves no card: each keeps its place and size.
  type Box = { x: number; y: number; width: number; height: number };
  const sameBox = (a: Box, b: Box) =>
    Math.abs(a.x - b.x) < 1 && Math.abs(a.y - b.y) < 1 && Math.abs(a.width - b.width) < 1 && Math.abs(a.height - b.height) < 1;
  expect(sameBox((await band.boundingBox())!, manualBox)).toBe(true);
  expect(sameBox((await dashboard.boundingBox())!, manualDashboard)).toBe(true);
  await page.screenshot({ path: '../storages/e2e/shots/503/i-auto-1280.png' });

  // Without a position there is no node to read against: the lost notice speaks, and the node card
  // keeps its place with a dash.
  socket!.send(frame({ robots: [{ ...READY_ROBOT, x: 0, y: 0, theta: 0, localized: false }] }));
  await expect(page.locator('[data-navigation-lost]')).toHaveText(ko.nav.lost);
  await expect(band).toHaveCount(0);
  const none = page.locator('[data-nearest-none]');
  await expect(none).toContainText('—');
  expect(sameBox((await none.boundingBox())!, manualBox)).toBe(true);
});

test('monitor - on a wide screen the followed robot cards keep fixed widths, and the dashboard says the alarm in words and where the robot stands', async ({
  page,
  request,
  cleanup,
}) => {
  await page.setViewportSize({ width: 2560, height: 1000 });
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(
    page,
    frame({
      robots: [{ ...READY_ROBOT, x: 8.45, y: 1.5, theta: Math.PI / 2, payload_aboard: true, load: true }],
      alarms: [PAYLOAD_MISSING_ALARM],
    }),
  );
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  await page.locator('[data-popup-follow]').click();

  const dashboard = page.locator('[data-navigation-dashboard]');
  // The alarm's sentence under its cell, where the robot stands under localization.
  const alarmLine = dashboard.locator('[data-dashboard-alarm]');
  await expect(alarmLine).toBeVisible();
  await expect(alarmLine).toHaveText(ko.alarm.message.robot_payload_mismatch_missing);
  await expect(dashboard.locator('[data-popup-gauge="pose"] [data-dashboard-pose]')).toHaveText(
    ko.popup.poseAt.replace('{{x}}', '8.45').replace('{{y}}', '1.50').replace('{{deg}}', '90'),
  );
  // The cells keep their words whole.
  const alarmCell = dashboard.locator('[data-popup-gauge="alarm"] p').first();
  expect(await alarmCell.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  // A wide map gives the cards no more than their widths: the node and the dashboard keep theirs,
  // and the row stops at its cap rather than stretching the destination across the screen.
  expect(Math.round((await page.locator('[data-nearest-node]').boundingBox())!.width)).toBe(340);
  expect(Math.round((await dashboard.boundingBox())!.width)).toBe(560);
  expect(Math.round((await page.locator('[data-navigation-bottom]').boundingBox())!.width)).toBeLessThanOrEqual(1400);
  await page.screenshot({ path: '../storages/e2e/shots/503/j-wide-2560.png' });
});

/**
 * The page point a site coordinate is drawn at, through the dev hook, once the map has drawn and
 * holds still. A popup opening pans the map into view; measured while that pan runs, the point is
 * where the marker was, not where a click lands on it.
 */
async function pagePoint(page: Page, x: number, y: number): Promise<{ x: number; y: number }> {
  await page.waitForFunction(() => {
    const hook = (
      window as unknown as {
        __probeLayoutTest?: {
          map: {
            getPixelFromCoordinate(c: number[]): number[] | null;
            getView(): { getAnimating(): boolean; getInteracting(): boolean };
          };
        };
      }
    ).__probeLayoutTest;
    const view = hook?.map.getView();
    return Boolean(hook?.map.getPixelFromCoordinate([0, 0])) && !view!.getAnimating() && !view!.getInteracting();
  });
  // The frame that ends a pan is drawn on the next animation frame; the pixel is read from it.
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  return page.evaluate(
    ([sx, sy]) => {
      const map = (
        window as unknown as { __probeLayoutTest: { map: { getPixelFromCoordinate(c: number[]): number[] } } }
      ).__probeLayoutTest.map;
      const [px, py] = map.getPixelFromCoordinate([sx, sy]);
      const box = document.querySelector('.ol-viewport')!.getBoundingClientRect();
      return { x: box.left + px, y: box.top + py };
    },
    [x, y],
  );
}

test('monitor - a right click or a long press on a robot opens its menu: follow, open the dashboard, send a position', async ({
  page,
  request,
  cleanup,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const live = await seedLiveSolution(request, cleanup);
  const other = { ...FAULT_ROBOT, x: 7, y: 2.5, theta: 0 };
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...INSIDE_SITE }, other] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  const menu = page.locator(`[data-robot-menu="${other.robot_id}"]`);

  // A right click on the marker opens the menu there; a right click on empty map does not.
  const empty = await pagePoint(page, 2, 4.5);
  await page.mouse.click(empty.x, empty.y, { button: 'right' });
  await expect(page.locator('[data-robot-menu]')).toHaveCount(0);
  let at = await pagePoint(page, other.x, other.y);
  await page.mouse.click(at.x, at.y, { button: 'right' });
  await expect(menu).toBeVisible();
  await expect(menu).toContainText(other.serial_number);
  const items = menu.getByRole('menuitem');
  await expect(items).toHaveText([ko.nav.follow, ko.nav.openDashboard, ko.poseSend.action]);
  // Measured once the menu has grown open: it opens from a smaller scale.
  await expect.poll(async () => (await items.first().boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await page.screenshot({ path: '../storages/e2e/shots/robot-menu.png' });

  // Open the dashboard: the robot's popup, picked without a first click.
  await items.filter({ hasText: ko.nav.openDashboard }).click();
  await expect(menu).toHaveCount(0);
  await expect(page.locator('[data-popup-follow]')).toBeVisible();
  await page.getByRole('button', { name: ko.popup.close }).click();

  // Follow from the menu.
  at = await pagePoint(page, other.x, other.y);
  await page.mouse.click(at.x, at.y, { button: 'right' });
  await menu.getByRole('menuitem', { name: ko.nav.follow }).click();
  const nav = page.locator('[data-navigation]');
  await expect(nav).toContainText(other.serial_number);
  await nav.locator('[data-navigation-end]').click();
  await expect(nav).toHaveCount(0);
  await expect.poll(async () => (await mapView(page)).rotation).toBeCloseTo(0, 3);

  // A finger resting on the marker opens the same menu; the release picks nothing.
  at = await pagePoint(page, other.x, other.y);
  const viewport = page.locator('.ol-viewport').first();
  const touch = { pointerType: 'touch', isPrimary: true, pointerId: 7, clientX: at.x, clientY: at.y, bubbles: true };
  await viewport.dispatchEvent('pointerdown', touch);
  await expect(menu).toBeVisible();
  await page.locator('.MuiBackdrop-root').last().dispatchEvent('pointerup', touch);

  // Send a position from the menu: the placing starts for that robot.
  await menu.getByRole('menuitem', { name: ko.poseSend.action }).click();
  await expect(page.locator('[data-seed-banner]')).toContainText(other.serial_number);
});

test('monitor - the map is built once, so a language switch still relabels the minimap button', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await expect(page.locator('.ol-overviewmap')).toBeVisible();

  // The switch is saved on the signed-in account, so it is put back whatever happens: left on
  // English, every later spec would open in English.
  try {
    await page.getByRole('button', { name: '언어 — 한국어' }).click();
    await page.getByRole('menuitem', { name: 'English' }).click();
    await expect(page.getByRole('button', { name: 'Collapse minimap' })).toHaveAttribute('title', 'Minimap');
  } finally {
    const reset = await request.put('/api/v1/auth/me/language', {
      headers: { authorization: `Bearer ${await apiToken(request)}` },
      data: { language: 'ko' },
    });
    expect(reset.status(), 'language put back').toBe(204);
  }
});

test('monitor - the minimap folds away while the whole site is in view', async ({ page, request, cleanup }) => {
  const live = await seedLiveSolution(request, cleanup);
  await mockFleetSocket(page, frame());
  await page.goto('/fleet');
  await pickLive(page, live.name);
  // In view as a whole, the site's view box covers the minimap, its button's corner included.
  await page.getByRole('button', { name: '미니맵 접기' }).click({ timeout: 5_000 });
  await expect(page.getByRole('button', { name: '미니맵 펼치기' })).toHaveAttribute('aria-expanded', 'false');
});

const BREAKER_ALARM = {
  code: 'robot_circuit_breaker_tripped',
  grade: 'Warning',
  message: 'robot failed its work too many times in a row',
  raised_at_ms: 4000,
  recovery: 'Manual',
  source: READY_ROBOT.robot_id,
};

/** The fleet stopped the robot for moving with no order, and believes its position no more. */
const HELD_TWICE = [
  {
    code: 'robot_task_mismatch',
    grade: 'Warning',
    message: 'the robot moves with no order',
    raised_at_ms: 4000,
    recovery: 'None',
    source: READY_ROBOT.robot_id,
    params: { variant: 'ended_kept', moved_m: '1.4', from: '1.0, 2.0', mode: 'Automatic', mode_since_ms: '1766700000000' },
  },
  {
    code: 'robot_position_implausible',
    grade: 'Danger',
    message: 'the robot is farther from its last place than it can drive in the time',
    raised_at_ms: 4100,
    recovery: 'None',
    source: READY_ROBOT.robot_id,
    params: { variant: 'jumped', last: '1.0, 2.0', said: '9.0, 2.0', times: '3' },
  },
];

test('monitor - a robot held for its position and for moving with no order asks after both, and one in passing doubt has no release', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const passing = { ...HELD_TWICE[1], grade: 'Warning', source: FAULT_ROBOT.robot_id };
  const robots = [
    { ...READY_ROBOT, ...INSIDE_SITE },
    { ...FAULT_ROBOT, ...INSIDE_SITE },
  ];
  let socket: { send(message: string): void } | null = null;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(frame({ robots, alarms: [...HELD_TWICE, passing] }));
  });
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();

  await page.getByRole('option').filter({ hasText: FAULT_ROBOT.serial_number }).click();
  await expect(page.locator('[data-popup-head]')).toContainText(FAULT_ROBOT.serial_number);
  await expect(page.locator('[data-robot-alarm]')).toContainText('(1.0, 2.0) → (9.0, 2.0) m');
  await expect(page.locator('[data-popup-breaker]')).toHaveCount(0);

  await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
  // The band over the page words the alarm by its grade, as the popup does.
  const lasting = ko.alarm.message.robot_position_implausible_lasting.slice(0, 22);
  await expect(page.locator('[data-robot-alarm]')).toContainText(lasting);
  await expect(page.locator('[data-kpi-strip]')).toContainText(lasting);
  const notice = page.locator('[data-popup-breaker]');
  await expect(notice).toHaveAttribute('data-popup-breaker', 'position uncommanded');
  await expect(notice).toContainText(`${ko.breaker.title.position} · ${ko.breaker.title.uncommanded}`);
  await expect(page.locator('[data-breaker-release]')).toBeInViewport({ ratio: 1 });
  await page.locator('[data-breaker-release]').click();
  const asks = page.getByRole('dialog').locator('[data-release-asks]');
  await expect(asks).toHaveText([ko.breaker.confirm.position, ko.breaker.confirm.uncommanded]);

  // One release lets go of all, so what comes to hold the robot while the question is open is asked too.
  socket!.send(frame({ robots, alarms: [...HELD_TWICE, passing, BREAKER_ALARM] }));
  await expect(asks).toHaveText([
    ko.breaker.confirm.breaker,
    ko.breaker.confirm.position,
    ko.breaker.confirm.uncommanded,
  ]);
});

// The notice stands only on the robot with the alarm; releasing asks once and says what the fleet answered.
for (const [status, result] of [
  [200, 'released'],
  [202, 'unrecorded'],
  [409, 'nothingHeld'],
] as const) {
  test(`monitor - a tripped breaker is released from the robot popup (${status})`, async ({ page, request, cleanup }) => {
    const live = await seedLiveSolution(request, cleanup);
    const posts: string[] = [];
    await page.route(`**/robots/${READY_ROBOT.robot_id}/breaker/release`, async (route) => {
      const cors = {
        'access-control-allow-origin': '*',
        'access-control-allow-methods': 'POST, OPTIONS',
        'access-control-allow-headers': 'authorization, content-type',
      };
      if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: cors });
      posts.push(route.request().method());
      return route.fulfill({
        status,
        headers: { ...cors, 'content-type': 'application/json' },
        body: JSON.stringify({ robot_id: READY_ROBOT.robot_id, failures: 3 }),
      });
    });
    const intake = {
      refused: ['circuit_breaker', 'uncommanded', 'fleet_move:park'],
      missing_capabilities: [],
      not_judged: [],
      contract_version: 7,
    };
    await mockFleetSocket(
      page,
      frame({
        robots: [
          { ...READY_ROBOT, ...INSIDE_SITE, intake },
          { ...FAULT_ROBOT, ...INSIDE_SITE },
        ],
        alarms: [BREAKER_ALARM],
      }),
    );
    await page.goto('/fleet');
    await pickLive(page, live.name);
    await page.locator('[data-chip="robot"]').click();

    // The other robot carries no such notice.
    await page.getByRole('option').filter({ hasText: FAULT_ROBOT.serial_number }).click();
    await expect(page.locator('[data-popup-head]')).toContainText(FAULT_ROBOT.serial_number);
    await expect(page.locator('[data-popup-breaker]')).toHaveCount(0);

    await page.getByRole('option').filter({ hasText: READY_ROBOT.serial_number }).click();
    await expect(page.locator('[data-popup-breaker]')).toContainText(ko.breaker.title.breaker);
    // The way out is on screen as the popup opens, not below its fold.
    await expect(page.locator('[data-breaker-release]')).toBeInViewport({ ratio: 1 });
    await expect(page.locator('[data-intake-reason="circuit_breaker"]')).toContainText(ko.intake.reason.circuit_breaker);
    await expect(page.locator('[data-intake-reason="uncommanded"]')).toContainText(ko.intake.reason.uncommanded);
    await expect(page.locator('[data-intake-reason="fleet_move_park"]')).toContainText(ko.intake.reason.fleet_move_park);

    await page.locator('[data-breaker-release]').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.locator('[data-release-asks]')).toHaveText([ko.breaker.confirm.breaker]);
    await expect(dialog).toContainText(ko.breaker.effect);
    expect(posts).toEqual([]);
    await dialog.getByRole('button', { name: ko.breaker.release }).click();

    await expect(dialog).toHaveCount(0);
    const said = ko.breaker.result[result].replace('{{robot}}', READY_ROBOT.serial_number);
    await expect(page.getByText(said)).toBeVisible();
    expect(posts).toEqual(['POST']);
  });
}

// ── A position sent to a robot (ADR-011) ───────────────────────────────

/** Serves frames that change on `send`, and records what the console posts under `path`. */
async function commandedFleet(page: Page, first: Record<string, unknown>, path: string) {
  const posts: { path: string; body: unknown }[] = [];
  const answer: { status: number; body: unknown } = { status: 202, body: { request_id: 'q1' } };
  const socket: { send?: (message: string) => void; close?: () => Promise<void> } = {};
  let last = first;
  let down = false;
  await page.routeWebSocket(WS_URL, (ws) => {
    if (down) return void ws.close();
    socket.send = (message) => ws.send(message);
    socket.close = () => ws.close();
    ws.send(frame(first));
    // A serving fleet never leaves its socket quiet; an event is told once.
    const timer = setInterval(() => !down && ws.send(frame({ ...last, events: [] })), 1_000);
    ws.onClose(() => clearInterval(timer));
  });
  await page.route(fleetRoute(path), (route) => {
    const request = route.request();
    if (request.method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    posts.push({ path: new URL(request.url()).pathname, body: request.postDataJSON() });
    return route.fulfill({ status: answer.status, headers: CORS, contentType: 'application/json', body: JSON.stringify(answer.body) });
  });
  return {
    posts,
    answer,
    send: (over: Record<string, unknown>) => {
      last = over;
      socket.send!(frame(over));
    },
    /** Drops the console's socket and takes no new one. */
    hangUp: () => {
      down = true;
      void socket.close!();
    },
  };
}

test('monitor - a position placed on the map is looked over, sent to the robot, and its answer read in the popup', async ({
  page,
  request,
  cleanup,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const live = await seedLiveSolution(request, cleanup);
  const robot = { ...READY_ROBOT, ...INSIDE_SITE, velocity: 0 };
  const fleet = await commandedFleet(page, { robots: [robot], events: [] }, 'robots/[^/]+/pose$');
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, robot.serial_number).click();
  await page.getByRole('button', { name: ko.poseSend.action }).click();

  const banner = page.locator('[data-seed-banner]');
  const place = async (x: number, y: number) => {
    // Pressed within a quarter of a second of the last press, the map takes the two for a double click.
    await page.waitForTimeout(400);
    const at = await pagePoint(page, x, y);
    await page.mouse.click(at.x, at.y);
  };
  await expect(banner).toContainText('위치를 클릭');
  await place(6, 2.5);
  await expect(banner).toContainText('방향을 클릭');
  await place(6, 4);
  // Nothing goes to the robot before the person has looked at where it would stand.
  const send = banner.getByRole('button', { name: ko.poseSend.send });
  await expect(send).toBeVisible();
  expect(fleet.posts).toEqual([]);

  await banner.getByRole('button', { name: ko.poseSend.retake }).click();
  await expect(banner).toContainText('위치를 클릭');
  await place(6, 3);
  await expect(banner).toContainText('방향을 클릭');
  await place(8, 3);

  // A refusal by the fleet itself keeps the position placed, so it can be sent again.
  fleet.answer.status = 503;
  fleet.answer.body = { error: 'the fleet is stopping' };
  await send.click();
  await expect(banner).toContainText('the fleet is stopping');
  fleet.answer.status = 202;
  await send.click();
  await expect(banner).toHaveCount(0);
  expect(fleet.posts).toHaveLength(2);
  const body = fleet.posts[1].body as { x: number; y: number; theta: number };
  expect(fleet.posts[1].path).toBe(`/robots/${robot.robot_id}/pose`);
  expect(body.x).toBeCloseTo(6, 0);
  expect(body.y).toBeCloseTo(3, 0);
  expect(body.theta).toBeCloseTo(0, 1);

  const now = Date.now();
  const asked = { request_id: 'q1', ...body, by: 'u1', sent_ms: now, answered_ms: null };
  const says = async (over: Record<string, unknown>, robotOver: Record<string, unknown>, stage: string, text: string) => {
    fleet.send({ robots: [{ ...robot, ...robotOver, pose_request: { ...asked, ...over } }], events: [], wall_time_ms: now + 1_000 });
    const notice = page.locator('[data-pose-request]');
    await expect(notice).toHaveAttribute('data-pose-request', stage);
    await expect(notice).toContainText(text);
  };
  await says({ state: 'sent' }, {}, 'sent', ko.poseSend.stage.sent);
  await says(
    { state: 'refused', refusal: 'pose_too_far', off_mm: 3240, off_mrad: 1571, answered_ms: now + 200 },
    {},
    'refused',
    ko.poseSend.refusal.pose_too_far_by.replace('{{m}}', '3.2').replace('{{deg}}', '90'),
  );
  // Taken is not found: that is the robot's own word for its position.
  await says({ state: 'taken', answered_ms: now + 200 }, { localized: false }, 'finding', ko.poseSend.stage.finding);
  await says({ state: 'taken', answered_ms: now + 200 }, {}, 'found', ko.poseSend.stage.found);

  // The operations history keeps both: who sent it, and what the robot said.
  const event = (kind: string, params: Record<string, string>, detail?: string) => ({
    sim_time_ms: 5_000,
    kind,
    category: 'Robot',
    robot_id: robot.robot_id,
    params: { request_id: 'q1', ...params },
    detail: detail ?? null,
  });
  await page.route('**/api/v1/users/u-sender', (route) => route.fulfill({ json: { username: 'kim', state: 'Active' } }));
  await page.locator('[data-chip="all"]').click();
  fleet.send({
    robots: [robot],
    events: [
      event('RobotPoseSent', { by: 'u-sender', role: 'Operator', x: '6.000', y: '3.000', theta: '0.000' }),
      event('RobotPoseAnswered', { state: 'refused', refusal: 'pose_too_far', off_mm: '3240', off_mrad: '1571' }),
      event('RobotPoseAnswered', { state: 'refused' }, 'no such place'),
      event('RobotPoseAnswered', { state: 'no_answer' }),
    ],
  });
  await expect(page.getByText('kim', { exact: true })).toBeVisible();
  await expect(page.getByText(`${ko.poseSend.answer.refused} · 3.2 m · 90° 차이`, { exact: true })).toBeVisible();
  // A robot that gives no code is quoted.
  await expect(page.getByText(`${ko.poseSend.answer.refused} · no such place`, { exact: true })).toBeVisible();
  await expect(page.getByText(ko.poseSend.answer.noAnswer, { exact: true })).toBeVisible();

  // A robot that takes none says what to do instead.
  fleet.send({ robots: [{ ...robot, pose_blocked: 'pose_not_supported' }], events: [] });
  const action = page.getByRole('button', { name: ko.poseSend.action });
  await expect(action).toBeDisabled();
  await action.locator('..').hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.poseSend.blocked.pose_not_supported);
});

test('monitor - a position being placed ends with its floor, and tells of the robot placed, not of the one picked since', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  const placed = { ...READY_ROBOT, ...INSIDE_SITE, velocity: 0.8 };
  const other = { ...FAULT_ROBOT, x: 3, y: 2, velocity: 0 };
  const fleet = await commandedFleet(page, { robots: [placed, other], events: [] }, 'robots/[^/]+/pose$');
  await page.goto('/fleet');
  const floor = page.getByRole('combobox');
  await expect(floor).not.toHaveValue('');
  const elsewhere = await floor.inputValue();
  expect(elsewhere).not.toBe(live.name);
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, placed.serial_number).click();
  await page.getByRole('button', { name: ko.poseSend.action }).click();

  const banner = page.locator('[data-seed-banner]');
  await expect(banner).toContainText(ko.poseSend.moving);
  await rosterRow(page, other.serial_number).click();
  await expect(banner).toContainText(placed.serial_number);
  await expect(banner).toContainText(ko.poseSend.moving);

  for (const [x, y] of [[6, 2.5], [6, 4]]) {
    // Pressed too soon after the last press, the map takes the two for a double click.
    await page.waitForTimeout(400);
    const at = await pagePoint(page, x, y);
    await page.mouse.click(at.x, at.y);
  }
  await expect(banner.getByRole('button', { name: ko.poseSend.send })).toBeVisible();
  await pickLive(page, elsewhere);
  await expect(banner).toHaveCount(0);
  // It does not come back with the floor either.
  await pickLive(page, live.name);
  await expect(page.locator('.ol-viewport').first()).toBeVisible();
  await expect(banner).toHaveCount(0);
  expect(fleet.posts).toEqual([]);
});

test('monitor - what a robot makes of its model settings: refused and waiting first, each with its values', async ({
  page,
  request,
  cleanup,
}) => {
  const live = await seedLiveSolution(request, cleanup);
  let body: Record<string, unknown> = {
    robot_id: READY_ROBOT.robot_id,
    takes_settings: true,
    sent: {
      start_warning: { standstill_ms: 8_000 },
      after_charge: { contactor: true },
      start_up: { first_pose_timeout_ms: 300_000 },
      faces: { transfer_mrad: [1_571, -1_571] },
    },
    in_force: {
      start_warning: { standstill_ms: 8_000, warning_ms: 2_000 },
      after_charge: { contactor: false },
      start_up: { first_pose_timeout_ms: 180_000 },
      faces: { transfer_mrad: [0] },
    },
    refused: [{ path: 'after_charge.contactor', name: 'after_charge.contactor', reason: 'not_fitted' }],
    waiting: [
      { path: 'start_up.first_pose_timeout_ms', name: 'start_up.first_pose_timeout_ms', until: 'next_start' },
      { path: 'faces.transfer_mrad', name: 'faces.transfer_mrad', until: 'standing' },
    ],
  };
  await page.route(`**/robots/${READY_ROBOT.robot_id}/settings`, (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill(SETTINGS_PREFLIGHT)
      : route.fulfill(settingsReply(body)),
  );
  await mockFleetSocket(page, frame({ robots: [{ ...READY_ROBOT, ...BELOW_MIDDLE }] }));
  await page.goto('/fleet');
  await pickLive(page, live.name);
  await page.locator('[data-chip="robot"]').click();
  await rosterRow(page, READY_ROBOT.serial_number).click();
  await page.locator('[data-popup-details]').click();
  const row = page.locator('[data-popup-settings]');
  await expect(row).toContainText('거절 1');
  await expect(row).toContainText('대기 2');
  await row.click();
  const rows = page.locator('[data-live-setting]');
  await expect(rows).toHaveText([
    '컨택터 점검점검함점검 안 함거절 · 장치 없음',
    '첫 위치 찾기 한도300초180초다시 켜면 적용',
    '이재 쪽왼쪽 · 오른쪽앞일이 끝나고 운반물을 내리면 적용',
    '서 있던 시간8초8초',
    '경고 시간—2초로봇 파일',
  ]);
  await page.getByRole('dialog').getByRole('button', { name: '닫기' }).click();

  // A robot whose software takes none says so, and there is nothing to open.
  body = { robot_id: READY_ROBOT.robot_id, takes_settings: false, sent: {}, in_force: null, refused: [], waiting: [] };
  await expect(row).toContainText('설정을 받지 않음', { timeout: 10_000 });
  await row.click();
  await expect(rows).toHaveCount(0);
});

// ── The emergency stop (ADR-088) ───────────────────────────────────────

const STOP_POSTS = '(estop/(release|resume)|robots/[^/]+/estop)$';
const estopStop = (id: string, over: Record<string, unknown> = {}) => ({
  id,
  scope: 'fleet',
  by: { kind: 'unknown' },
  cause: 'immediate_stop',
  since_ms: Date.now(),
  ...over,
});
const FLEET_STOP = estopStop('s1');
const OWN_STOP = estopStop('s2', {
  scope: 'robot',
  robot_id: FAULT_ROBOT.robot_id,
  cause: 'robot_stopped_by_person',
  by: { kind: 'person', sub: 'u-stopper' },
});
/** A frame with these stops, where every robot they hold says that it stands for one. */
const estopFrame = (over: Record<string, unknown> | null) => {
  const stops = (over?.stops ?? []) as Array<{ scope: string; robot_id?: string }>;
  const robots = [{ ...READY_ROBOT, x: 2, y: 2 }, { ...FAULT_ROBOT, x: 4, y: 2 }].map((robot) => ({
    ...robot,
    fault: stops.some((s) => s.scope === 'fleet' || s.robot_id === robot.robot_id) ? 'EmergencyStop' : 'None',
  }));
  return { robots, events: [], estop: over && { phase: 'none', stops: [], standing: [], ...over } };
};
/** The parts of the emergency stop on screen; `sure` is the dialog asked before anything is sent. */
const estopParts = (page: Page) => ({
  cell: page.locator('[data-estop-status]'),
  panel: page.locator('[data-estop-panel]'),
  release: page.locator('[data-estop-panel] [data-estop-release]'),
  resume: page.locator('[data-estop-panel] [data-estop-resume]'),
  sure: page.getByRole('dialog').filter({ has: page.locator('form') }),
});

test('emergency stop - released and resumed in two steps, and says which robots still stand and why', async ({ page }) => {
  await page.route('**/api/v1/users/u-stopper', (route) => route.fulfill({ json: { username: 'kim', state: 'Active' } }));
  const fleet = await commandedFleet(page, estopFrame({ phase: 'engaged', stops: [FLEET_STOP, OWN_STOP] }), STOP_POSTS);
  await page.goto('/fleet');
  const { cell, panel, release, resume, sure } = estopParts(page);

  // One cell of the head bar, in words and not by colour alone; the map stays where it is.
  await expect(cell).toHaveText(ko.estopStatus.stage.engaged);
  const map = page.locator('.ol-viewport').first();
  // The map is built anew while the floor loads, so its place is read once it stands.
  let before: Awaited<ReturnType<typeof map.boundingBox>> = null;
  await expect(async () => {
    before = await map.boundingBox();
    expect(before).not.toBeNull();
  }).toPass();
  await cell.click();
  await expect(panel.locator('[data-estop-stop="s1"]')).toContainText(ko.estopStatus.wholeFleet);
  await expect(panel.locator('[data-estop-stop="s1"]')).toContainText(ko.estopStatus.actor.unknown);
  await expect(panel.locator('[data-estop-stop="s2"]')).toContainText(FAULT_ROBOT.serial_number);
  await expect(panel.locator('[data-estop-stop="s2"]')).toContainText('kim');
  // Resuming stands beside it from the start, not yet to be pressed and saying why.
  await expect(resume).toBeDisabled();
  await resume.locator('..').hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.estopStatus.releaseFirst);

  // Closing the question sends nothing; one of several is let go by its own line, the rest by the button for all.
  await release.click();
  await expect(sure).toContainText(ko.estopStatus.releaseLine);
  await page.keyboard.press('Escape');
  await expect(sure).toHaveCount(0);
  await panel.locator('[data-estop-stop="s2"]').getByRole('button', { name: ko.estopStatus.releaseOne }).click();
  await sure.getByRole('button', { name: ko.estopStatus.release }).click();
  await expect(sure).toHaveCount(0);
  await release.click();
  await sure.getByRole('button', { name: ko.estopStatus.release }).click();
  await expect(sure).toHaveCount(0);
  expect(fleet.posts).toEqual([
    { path: '/estop/release', body: { stop_id: 's2' } },
    { path: '/estop/release', body: { stop_id: 's1' } },
    { path: '/estop/release', body: { stop_id: 's2' } },
  ]);

  fleet.send(estopFrame({ phase: 'released', released_ms: Date.now() }));
  await expect(cell).toHaveText(ko.estopStatus.stage.released);
  await expect(release).toBeDisabled();
  // A refusal is said in the question, which stays.
  fleet.answer.status = 409;
  fleet.answer.body = { error: 'x', reason_code: 'fleet.estop_not_released' };
  await resume.click();
  await expect(sure).toContainText(ko.estopStatus.resumeLine);
  await expect(sure.locator('[data-estop-stays]')).toHaveCount(0);
  await sure.getByRole('button', { name: ko.estopStatus.resume }).click();
  await expect(sure).toContainText(ko.server.fleet.estop_not_released);
  fleet.answer.status = 200;
  await sure.getByRole('button', { name: ko.estopStatus.resume }).click();
  await expect(sure).toHaveCount(0);
  expect(fleet.posts.at(-1)).toEqual({ path: '/estop/resume', body: {} });

  fleet.send(
    estopFrame({
      phase: 'resuming',
      resumed_ms: Date.now(),
      standing: [
        { robot_id: READY_ROBOT.robot_id, reason: 'field_occupied' },
        { robot_id: FAULT_ROBOT.robot_id, reason: 'not_automatic' },
      ],
    }),
  );
  await expect(cell).toHaveText(ko.estopStatus.stage.resuming.replace('{{count}}', '2'));
  await expect(panel.locator('[data-standing="itself"]')).toContainText(ko.estopStatus.reason.field_occupied);
  const visit = panel.locator('[data-standing="go"]');
  await expect(visit).toContainText(ko.estopStatus.reason.not_automatic);
  expect(await map.boundingBox()).toEqual(before);
  // Nothing is left to press: each robot sets off as what holds it clears.
  await expect(resume).toHaveCount(0);
  // A robot named there is picked on the map, and the list gets out of its way.
  await visit.getByRole('button', { name: new RegExp(FAULT_ROBOT.serial_number) }).click();
  await expect(panel).toHaveCount(0);
  await expect(page.locator('[data-popup-head]')).toContainText(FAULT_ROBOT.serial_number);

  fleet.send(estopFrame({}));
  await expect(cell).toHaveCount(0);
});

test('emergency stop - the others resume while one robot keeps its own stop, which its line releases', async ({ page }) => {
  const fleet = await commandedFleet(page, estopFrame({ phase: 'released', released_ms: Date.now(), stops: [OWN_STOP] }), STOP_POSTS);
  await page.goto('/fleet');
  const { cell, panel, release, resume, sure } = estopParts(page);
  const line = panel.locator('[data-estop-stop="s2"]').getByRole('button', { name: ko.estopStatus.releaseOne });

  // The stop still in force is told beside the others' release.
  const own = ko.estopStatus.stage.robots.replace('{{count}}', '1');
  await expect(cell).toHaveText(`${ko.estopStatus.stage.released} · ${own}`);
  await cell.click();
  await expect(line).toBeVisible();
  await expect(release).toHaveCount(0);
  await resume.click();
  // Said before it is sent: this one stays.
  await expect(sure.locator('[data-estop-stays]')).toHaveText(ko.estopStatus.resumeExcept.replace('{{count}}', '1'));
  await sure.getByRole('button', { name: ko.estopStatus.resume }).click();
  await expect(sure).toHaveCount(0);

  const standing = [{ robot_id: READY_ROBOT.robot_id, reason: 'traffic' }];
  fleet.send(estopFrame({ phase: 'resuming', resumed_ms: Date.now(), stops: [OWN_STOP], standing }));
  await expect(cell).toHaveText(`${ko.estopStatus.stage.resuming.replace('{{count}}', '1')} · ${own}`);
  await line.click();
  await sure.getByRole('button', { name: ko.estopStatus.release }).click();
  await expect(sure).toHaveCount(0);
  expect(fleet.posts).toEqual([
    { path: '/estop/resume', body: {} },
    { path: '/estop/release', body: { stop_id: 's2' } },
  ]);

  // The others are on their way: it reads as one robot's stop, not the fleet's.
  fleet.send(estopFrame({ phase: 'engaged', stops: [OWN_STOP] }));
  await expect(cell).toHaveText(ko.estopStatus.stage.robots.replace('{{count}}', '1'));
  await expect(release).toBeEnabled();
  await expect(resume).toBeDisabled();
});

test('emergency stop - one robot is stopped from its popup at once, and one that was not says what to do', async ({ page }) => {
  const fleet = await commandedFleet(page, estopFrame({}), STOP_POSTS);
  await page.goto('/fleet');
  await expect(page.locator('[data-estop-status]')).toHaveCount(0);
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('listbox').getByText(FAULT_ROBOT.serial_number, { exact: true }).first().click();

  const one = page.locator('[data-popup-estop]');
  fleet.answer.status = 502;
  fleet.answer.body = { error: 'no answer' };
  await one.click();
  await expect(page.getByText(ko.estopStatus.stopFailed.replace('{{reason}}', 'no answer'))).toBeVisible();
  // Once it stands, from wherever it was stopped, there is nothing left to say of that.
  fleet.send(estopFrame({ phase: 'engaged', stops: [OWN_STOP] }));
  await expect(one).toBeDisabled();
  await expect(page.getByText(ko.estopStatus.stopFailed.replace('{{reason}}', 'no answer'))).toHaveCount(0);
  fleet.send(estopFrame({}));
  fleet.answer.status = 200;
  await one.click();
  await expect.poll(() => fleet.posts.length).toBe(2);
  expect(fleet.posts.at(-1)).toEqual({ path: `/robots/${FAULT_ROBOT.robot_id}/estop`, body: {} });
  fleet.send(estopFrame({ phase: 'engaged', stops: [OWN_STOP] }));
  await expect(one).toBeDisabled();
  const { cell, panel } = estopParts(page);
  await cell.click();
  await expect(panel).toBeVisible();
  // A panel left open goes with the last stop, and the next stop does not open it over the map.
  fleet.send(estopFrame({}));
  await expect(panel).toHaveCount(0);
  fleet.send(estopFrame({ phase: 'engaged', stops: [FLEET_STOP] }));
  await expect(cell).toBeVisible();
  await expect(panel).toHaveCount(0);
});

test('emergency stop - stops the fleet has not read are not shown as none, and who is no administrator only reads', async ({
  page,
}) => {
  await showAsOperator(page);
  const fleet = await commandedFleet(page, estopFrame(null), STOP_POSTS);
  await page.goto('/fleet');
  const { cell, panel, release, resume } = estopParts(page);
  await expect(cell).toHaveText(ko.estopStatus.stage.unread);
  await cell.hover();
  await expect(page.getByRole('tooltip')).toHaveText(ko.estopStatus.unreadWhy);

  fleet.send(estopFrame({ phase: 'released', stops: [OWN_STOP] }));
  await cell.click();
  await expect(panel).toContainText(ko.estopStatus.byAdministrator);
  await expect(panel.locator('[data-estop-stop="s2"]')).toContainText(FAULT_ROBOT.serial_number);
  await expect(panel.getByRole('button', { name: ko.estopStatus.releaseOne })).toHaveCount(0);
  await expect(release).toHaveCount(0);
  await expect(resume).toHaveCount(0);
  fleet.send(estopFrame({ phase: 'resuming', stops: [OWN_STOP], standing: [{ robot_id: READY_ROBOT.robot_id, reason: 'traffic' }] }));
  await expect(panel.locator('[data-standing="itself"]')).toBeVisible();
  await expect(panel).toContainText(ko.estopStatus.byAdministrator);
  // Stopping is anyone's.
  await page.keyboard.press('Escape');
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('listbox').getByText(READY_ROBOT.serial_number, { exact: true }).first().click();
  await expect(page.locator('[data-popup-estop]')).toBeEnabled();
});

/** Opens the popup of `serial` from the robots' list. */
async function openPopup(page: Page, serial: string) {
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('listbox').getByText(serial, { exact: true }).first().click();
}

test('emergency stop - a stop the robot has not answered is not called standing, and says to press its button', async ({ page }) => {
  // Of a stop in force the fleet names the robots it does not know to have stopped, and why.
  const told = (robot: Record<string, unknown>, reason?: string) => ({
    ...estopFrame({
      phase: 'engaged',
      stops: [OWN_STOP],
      standing: reason ? [{ robot_id: FAULT_ROBOT.robot_id, reason }] : [],
    }),
    robots: [READY_ROBOT, { ...FAULT_ROBOT, x: 4, y: 2, fault: 'None', ...robot }],
  });
  const fleet = await commandedFleet(page, told({ status: 'Offline' }, 'stop_unconfirmed'), STOP_POSTS);
  await page.goto('/fleet');
  const { cell, panel } = estopParts(page);
  await openPopup(page, FAULT_ROBOT.serial_number);
  const one = page.locator('[data-popup-estop]');
  await expect(page.locator('[data-popup-estop-answer]')).toHaveText(ko.estopStatus.stopUnanswered);
  await expect(one).toBeEnabled();
  await expect(cell).toContainText(ko.estopStatus.unanswered.replace('{{count}}', '1'));
  await cell.click();
  await expect(panel.locator('[data-standing="unanswered"]')).toContainText(FAULT_ROBOT.serial_number);
  await expect(panel.locator('[data-standing="unanswered"]')).toContainText(ko.estopStatus.reason.stop_unconfirmed);
  fleet.send(told({ status: 'Working' }, 'stop_not_taken'));
  await expect(panel.locator('[data-standing="unanswered"]')).toContainText(ko.estopStatus.reason.stop_not_taken);
  await expect(page.locator('[data-popup-estop-answer]')).toHaveText(ko.estopStatus.stopUnanswered);
  // Asked just now it has yet to say, which is no reason to send anyone.
  fleet.send(told({ status: 'Working' }));
  await expect(panel.locator('[data-standing="unanswered"]')).toHaveCount(0);
  await expect(page.locator('[data-popup-estop-answer]')).toHaveText(ko.estopStatus.stopAsked);
  await page.keyboard.press('Escape');

  // Heard, and saying it stands.
  fleet.send(estopFrame({ phase: 'engaged', stops: [OWN_STOP] }));
  await expect(one).toBeDisabled();
  await expect(page.locator('[data-popup-estop-answer]')).toHaveCount(0);
  await expect(cell).toHaveText(ko.estopStatus.stage.robots.replace('{{count}}', '1'));
});

test('emergency stop - out of contact with the fleet the stop shown is not of now, and a robot can still be stopped', async ({ page }) => {
  const fleet = await commandedFleet(page, estopFrame({ phase: 'engaged', stops: [OWN_STOP] }), STOP_POSTS);
  await page.goto('/fleet');
  const { cell, panel, release, resume } = estopParts(page);
  await openPopup(page, FAULT_ROBOT.serial_number);
  const one = page.locator('[data-popup-estop]');
  await expect(one).toBeDisabled();
  fleet.hangUp();
  const before = ko.estopStatus.stage.robots.replace('{{count}}', '1');
  await expect(cell).toHaveText(ko.estopStatus.stageStale.replace('{{stage}}', before));
  await expect(one).toBeEnabled();
  // What holds now is not seen, so nothing is let go of from here.
  await cell.click();
  await expect(panel).toContainText(ko.estopStatus.staleWhy);
  await expect(release).toBeDisabled();
  await expect(resume).toBeDisabled();
  await page.keyboard.press('Escape');
  fleet.answer.status = 200;
  await one.click();
  await expect(page.locator('[data-popup-estop-answer]')).toHaveText(ko.estopStatus.stopUnseen);
  expect(fleet.posts).toEqual([{ path: `/robots/${FAULT_ROBOT.robot_id}/estop`, body: {} }]);
});

test('emergency stop - contact lost with a robot not known to stand keeps what to do at that robot', async ({ page }) => {
  const standing = [{ robot_id: FAULT_ROBOT.robot_id, reason: 'stop_unconfirmed' }];
  const fleet = await commandedFleet(page, estopFrame({ phase: 'engaged', stops: [FLEET_STOP], standing }), STOP_POSTS);
  await page.goto('/fleet');
  const { cell } = estopParts(page);
  await openPopup(page, FAULT_ROBOT.serial_number);
  const note = page.locator('[data-popup-estop-answer]');
  await expect(note).toHaveText(ko.estopStatus.stopUnanswered);
  fleet.hangUp();
  await expect(cell).toHaveText(new RegExp(`^${ko.estopStatus.stageStale.replace('{{stage}}', '')}`));
  await expect(cell).toContainText(ko.estopStatus.unanswered.replace('{{count}}', '1'));
  await expect(note).toHaveText(ko.estopStatus.stopUnanswered);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/estop-stale.png` });
});

test('emergency stop - a request the fleet leaves unanswered says to press the button on the robot', async ({ page }) => {
  const fleet = await commandedFleet(page, estopFrame({}), STOP_POSTS);
  await page.route(fleetRoute('robots/[^/]+/estop$'), (route) =>
    route.request().method() === 'OPTIONS' ? route.fulfill({ status: 204, headers: CORS }) : new Promise<void>(() => undefined),
  );
  await page.goto('/fleet');
  await openPopup(page, FAULT_ROBOT.serial_number);
  const one = page.locator('[data-popup-estop]');
  await one.click();
  await expect(page.getByText(ko.estopStatus.stopNoAnswer)).toBeVisible({ timeout: 5_000 });
  await expect(one).toBeEnabled();
  // Taken after all, the frame says so.
  fleet.send(estopFrame({ phase: 'engaged', stops: [OWN_STOP] }));
  await expect(one).toBeDisabled();
  await expect(page.getByText(ko.estopStatus.stopNoAnswer)).toHaveCount(0);
  // Let go of again, the failed press of before is not told anew.
  fleet.send(estopFrame({}));
  await expect(one).toBeEnabled();
  await expect(page.getByText(ko.estopStatus.stopNoAnswer)).toHaveCount(0);
});

test('emergency stop - a release names what it lets go of, and leaves a stop set since', async ({ page }) => {
  const fleet = await commandedFleet(page, estopFrame({ phase: 'engaged', stops: [OWN_STOP] }), STOP_POSTS);
  fleet.answer.status = 200;
  await page.goto('/fleet');
  const { cell, release, sure } = estopParts(page);
  await cell.click();
  await release.click();
  await expect(sure).toContainText(FAULT_ROBOT.serial_number);
  fleet.send(estopFrame({ phase: 'engaged', stops: [OWN_STOP, FLEET_STOP] }));
  await expect(cell).toHaveText(ko.estopStatus.stage.engaged);
  await sure.getByRole('button', { name: ko.estopStatus.release }).click();
  await expect(sure).toHaveCount(0);
  expect(fleet.posts).toEqual([{ path: '/estop/release', body: { stop_id: 's2' } }]);

  // One another person let go of meanwhile is let go of all the same.
  await release.click();
  await expect(sure).toContainText(ko.estopStatus.wholeFleet);
  await expect(sure).toContainText(FAULT_ROBOT.serial_number);
  fleet.answer.status = 409;
  fleet.answer.body = { error: 'x', reason_code: 'fleet.no_estop_latched' };
  await sure.getByRole('button', { name: ko.estopStatus.release }).click();
  await expect(sure).toHaveCount(0);
  expect(fleet.posts.slice(1)).toEqual([
    { path: '/estop/release', body: { stop_id: 's2' } },
    { path: '/estop/release', body: { stop_id: 's1' } },
  ]);
});

test('emergency stop - a question open when the stops could not be read does not come back by itself', async ({ page }) => {
  const fleet = await commandedFleet(page, estopFrame({ phase: 'engaged', stops: [FLEET_STOP] }), STOP_POSTS);
  await page.goto('/fleet');
  const { cell, panel, release, sure } = estopParts(page);
  await cell.click();
  await release.click();
  await expect(sure).toBeVisible();
  fleet.send(estopFrame(null));
  await expect(cell).toHaveText(ko.estopStatus.stage.unread);
  fleet.send(estopFrame({ phase: 'engaged', stops: [FLEET_STOP] }));
  await expect(cell).toHaveText(ko.estopStatus.stage.engaged);
  await expect(sure).toHaveCount(0);
  await expect(panel).toHaveCount(0);
});

test('emergency stop - gone from the head bar once no solution runs', async ({ page }) => {
  await commandedFleet(page, estopFrame({ phase: 'engaged', stops: [OWN_STOP] }), STOP_POSTS);
  await page.goto('/fleet');
  const { cell } = estopParts(page);
  await expect(cell).toBeVisible();
  await page.getByRole('link', { name: '솔루션', exact: true }).first().click();
  await expect(cell).toHaveCount(0);
  await page.route(/\/api\/v1\/solutions\?/, (route) => route.fulfill({ json: { items: [], page: 0, page_size: 100, total: 0 } }));
  await page.goBack();
  await expect(page).toHaveURL(/fleet/);
  await expect(page.locator('[data-rewind-bar]')).toHaveCount(0);
  await expect(cell).toHaveCount(0);
});

test('monitor view - fleet settings saved in part say what was saved', async ({ page }) => {
  await mockFleetSocket(page, frame());
  await routeFleetConfig(page);
  let retention: Record<string, unknown> = RETENTION;
  await page.route('**/config/retention', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() === 'PUT') retention = { ...retention, ...(req.postDataJSON() as object) };
    return route.fulfill(settingsReply(retention));
  });
  // Taken, with the answer lost on its way.
  let comms: Record<string, unknown> = COMMS;
  let answers = false;
  await page.route('**/config/comms', (route) => {
    const req = route.request();
    if (req.method() === 'OPTIONS') return route.fulfill(SETTINGS_PREFLIGHT);
    if (req.method() !== 'PUT') return route.fulfill(settingsReply(comms));
    if (!answers) return route.fulfill(settingsReply({ error: 'not saved', reason_code: 'fleet.setting_not_saved' }, 503));
    comms = { ...comms, ...(req.postDataJSON() as object) };
    return route.abort('connectionrefused');
  });
  await page.goto('/fleet');
  await page.locator('[data-fleet-settings]').click();
  await page.locator('[data-settings-field="hist"]').fill('60');
  await page.locator('[data-settings-field="offline"]').fill('20');
  const save = page.getByRole('button', { name: ko.fleetSettings.save, exact: true });
  await save.click();
  await expect(page.locator('[data-settings-save-failed]')).toHaveText(
    ko.fleetSettings.savedPart.replace('{{count}}', '1').replace('{{detail}}', ko.server.fleet.setting_not_saved),
  );
  await expect(page.locator('[data-settings-field="offline"]')).toHaveValue('20');
  answers = true;
  await save.click();
  await expect(page.locator('[data-settings-applied]')).toBeVisible();
  await expect(save).toBeDisabled();
});

test('emergency stop - resumed with no robot there, it says that those to come set off by it too', async ({ page }) => {
  const fleet = await commandedFleet(page, { ...estopFrame({ phase: 'released' }), robots: [] }, STOP_POSTS);
  await page.goto('/fleet');
  const { cell, resume, sure } = estopParts(page);
  await cell.click();
  await resume.click();
  await expect(sure).toContainText(ko.estopStatus.resumeNoRobots);
  fleet.send(estopFrame({ phase: 'released' }));
  await expect(sure).not.toContainText(ko.estopStatus.resumeNoRobots);
});

test('emergency stop - the operations history says who stopped, released and resumed, and why', async ({ page }) => {
  await page.route('**/api/v1/users/u-stopper', (route) => route.fulfill({ json: { username: 'kim', state: 'Active' } }));
  const fleet = await commandedFleet(page, estopFrame({ phase: 'engaged', stops: [FLEET_STOP] }), STOP_POSTS);
  await page.goto('/fleet');
  const event = (kind: string, params: Record<string, string>, over: Record<string, unknown> = {}) => ({
    sim_time_ms: 5_000,
    kind,
    category: 'Alarm',
    params: { role: 'Administrator', ...params },
    detail: null,
    ...over,
  });
  await expect(page.locator('[data-estop-status]')).toBeVisible();
  fleet.send({
    ...estopFrame({}),
    events: [
      event('EstopEngaged', { stop_id: 's1', scope: 'fleet', cause: 'immediate_stop', actor: 'unknown' }, { severity: 'Emergency' }),
      event('EstopReleased', { stop_id: 's1', scope: 'fleet', by: 'u-stopper' }),
      event('EstopResumed', { by: 'u-stopper' }),
    ],
  });
  const { immediate_stop } = ko.estopStatus.cause;
  await expect(page.getByText(`${immediate_stop} · ${ko.estopStatus.actor.unknown}`, { exact: true })).toBeVisible();
  await expect(page.getByText(`${ko.estopStatus.wholeFleet} · kim`, { exact: true })).toBeVisible();
  await expect(page.getByText(ko.event.EstopResumed, { exact: true })).toBeVisible();
  await expect(page.getByText('kim', { exact: true })).toBeVisible();
});

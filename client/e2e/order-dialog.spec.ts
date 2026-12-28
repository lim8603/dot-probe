import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { type Page } from '@playwright/test';
import { apiToken, FLEET_HTTP_URL, FLEET_WS_URL } from './helpers';
import { expect, forceDeletePath, test } from './fixtures';

/**
 * Order dialog E2E.
 *
 * Same discipline as fleet-monitor: no Fleet runs at the e2e fleet address. The spec **intercepts
 * the WS** to stream a roster, intercepts `/sw-releases` for packages and versions, and
 * intercepts Fleet `/orders` to return the verdict. That covers "render dialog -> pick
 * release and targets -> submit -> notice or rejection" in a real browser without running
 * two servers. The full three-server round trip (a robot actually leaving and returning)
 * belongs to the multi-process gate.
 */

const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/fleet.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/fleet.json');

const WS_URL = FLEET_WS_URL;
const ORDERS_URL = `${FLEET_HTTP_URL}/orders`;

const ROBOT = (id: string, serial: string, status: string, mode: string) => ({
  robot_id: id,
  serial_number: serial,
  x: 10,
  y: 20,
  theta: 0,
  velocity: 0.4,
  mode,
  health: 'Nominal',
  battery: 0.8,
  localized: true,
  current_task: null,
  status,
  route: [] as string[],
});

const ID_A = '11111111-1111-1111-1111-111111111111';
const ID_B = '22222222-2222-2222-2222-222222222222';

function roster(extra = 0) {
  return [
    ROBOT(ID_A, 'E2E-AMR-001', 'Ready', 'Automatic'),
    ROBOT(ID_B, 'E2E-AMR-002', 'Working', 'Manual'),
    ...Array.from({ length: extra }, (_, i) => {
      const n = String(i + 3).padStart(3, '0');
      return ROBOT(`33333333-3333-3333-3333-333333333${n}`, `E2E-AMR-${n}`, 'Ready', 'Automatic');
    }),
  ];
}

/** Robot A renamed, and its old name given to robot B: both under one frame, as a roster delivers it. */
const RENAMED = [
  ROBOT(ID_A, 'E2E-AMR-NEW', 'Ready', 'Automatic'),
  ROBOT(ID_B, 'E2E-AMR-001', 'Working', 'Manual'),
];

function frame(robots: Array<ReturnType<typeof ROBOT>> = roster(), simTimeMs = 4200) {
  return JSON.stringify({
    sim_time_ms: simTimeMs,
    robots,
    events: [],
    missions: [],
    orders: [],
    zones: [],
    chargers: [],
  });
}

const RELEASES = {
  items: [
    release('r-drive-420', 'p-drive', 'robot-drive', '4.2.0'),
    release('r-drive-416', 'p-drive', 'robot-drive', '4.1.6'),
    release('r-agent-241', 'p-agent', 'probe-agent', '2.4.1'),
  ],
  page: 0,
  page_size: 200,
  total: 3,
};

function release(id: string, packageId: string, packageName: string, version: string) {
  return {
    id,
    package_id: packageId,
    package_name: packageName,
    version,
    artifact_count: 1,
    os_list: 'linux',
    target_device_type: 'robot',
    total_size_bytes: 1024,
    created_at: '2026-08-14T00:00:00Z',
  };
}

/** CORS headers: the browser preflights the cross-origin POST, so OPTIONS is answered too. */
const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-methods': 'POST, OPTIONS',
  'access-control-allow-headers': 'authorization, content-type',
};

/**
 * Answers `POST /orders` with a fixed receipt and returns the bodies the dialog sent, so a test
 * checks what the screen assembled, not only what it showed.
 */
async function stubOrders(page: Page, receipt: Record<string, unknown>): Promise<unknown[]> {
  const posts: unknown[] = [];
  await page.route(ORDERS_URL, async (route) => {
    if (route.request().method() === 'OPTIONS') {
      await route.fulfill({ status: 204, headers: CORS });
      return;
    }
    posts.push(route.request().postDataJSON());
    await route.fulfill({
      status: 200,
      headers: { ...CORS, 'content-type': 'application/json' },
      body: JSON.stringify(receipt),
    });
  });
  return posts;
}

/** Opens the dialog and returns a sender of later frames, for what changes while it stands open. */
async function openDialog(page: Page, extraRobots = 0) {
  let socket: { send: (payload: string) => void } | undefined;
  await page.routeWebSocket(WS_URL, (ws) => {
    socket = ws;
    ws.send(frame(roster(extraRobots)));
  });
  await page.route('**/sw-releases**', (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(RELEASES) }),
  );
  await page.goto('/fleet');
  // The default filter is "all"; the primary action (+ add order) opens the dialog.
  await page.locator('[data-primary-action]').click();
  await expect(page.getByRole('dialog')).toBeVisible();
  let simTimeMs = 4200;
  return (robots: Array<ReturnType<typeof ROBOT>>) => {
    simTimeMs += 200;
    socket?.send(frame(robots, simTimeMs));
  };
}

async function openSoftware(page: Page) {
  const send = await openDialog(page);
  await page.getByRole('dialog').locator('[data-order-kind="sw"]').click();
  return send;
}

/** The first tab's choice between a transport and a move. */
const haul = (page: Page, name: string) => page.getByRole('dialog').getByRole('radio', { name, exact: true });

/** Move and carry locations come from the live solution overlay (zones and equipment), mocked here. */
const SOLUTION = {
  id: 'sol-e2e',
  name: 'e2e-sol',
  map_id: 'map-e2e',
  state: 'Running',
  lifecycle: 'live',
};
const OVERLAY = {
  solution_id: 'sol-e2e',
  version: 1,
  data: {
    zones: [{ id: 'ZB', name: '적재 B', taxonomy: 'work', polygon: [[0, 0], [2, 0], [2, 2]] }],
    equipments: [{ id: 'C2', label: '충전기 C2', equipment_type: 'charger', pose: { x: 3, y: 3, theta: 0 } }],
  },
};
const PAYLOADS = { items: [{ id: 'pl-1', name: '톤백' }], page: 0, page_size: 200, total: 1 };

/**
 * Job template list: each row carries its derived `placeholders` from the server. One is a
 * course with a placeholder, the other a patrol without any (submitted as is).
 */
const JOB_TEMPLATES = {
  items: [
    {
      id: 'jt-1',
      name: '집하 코스',
      description: null,
      mission_skeleton: [],
      organization_id: null,
      created_at: '2026-08-14T00:00:00Z',
      updated_at: '2026-08-14T00:00:00Z',
      version: 1,
      placeholders: ['station'],
    },
    {
      id: 'jt-2',
      name: '고정 순찰',
      description: null,
      mission_skeleton: [],
      organization_id: null,
      created_at: '2026-08-14T00:00:00Z',
      updated_at: '2026-08-14T00:00:00Z',
      version: 1,
      placeholders: [],
    },
    {
      id: 'jt-3',
      name: '반납 놓기',
      description: null,
      mission_skeleton: [],
      organization_id: null,
      created_at: '2026-08-14T00:00:00Z',
      updated_at: '2026-08-14T00:00:00Z',
      version: 1,
      placeholders: [],
      starts_with_drop: true,
    },
  ],
  page: 0,
  page_size: 200,
  total: 3,
};

/** Mocks the job template list (source of templates and placeholders for the job tab). */
async function openDialogJobs(page: Page) {
  await page.route(/\/job-templates/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(JOB_TEMPLATES) }),
  );
  return openDialog(page);
}

/** Mocks the live solution, its overlay (zones and equipment) and payloads (source of move and carry locations). */
async function openDialogLive(page: Page, extraRobots = 0) {
  await page.route(/\/solutions\?/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [SOLUTION], page: 0, page_size: 100, total: 1 }),
    }),
  );
  await page.route(/\/solutions\/[^/]+\/overlay/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(OVERLAY) }),
  );
  // No fleet install chosen: the console's own fleet address, which the socket stub answers for.
  await page.route(/\/solutions\/[^/]+\/fleet-console/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ urls: [] }) }),
  );
  await page.route(/\/payloads/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(PAYLOADS) }),
  );
  return openDialog(page, extraRobots);
}

/**
 * Until the console knows which floor it shows there is no fleet to order from. An add button that
 * is live for that moment and then goes dead while the floor connects also loses a click that spans
 * the change.
 */
test('order dialog - the add button waits for the live floor instead of flickering off', async ({ page }) => {
  let release = () => {};
  const listed = new Promise<void>((resolve) => (release = resolve));
  await page.route(/\/solutions\?/, async (route) => {
    await listed;
    await route.continue();
  });
  await page.routeWebSocket(WS_URL, (ws) => ws.send(frame()));
  await page.goto('/fleet');

  const add = page.locator('[data-primary-action]');
  await expect(add).toBeVisible();
  await expect(add).toBeDisabled();
  release();
  await expect(add).toBeEnabled();
});

test('order dialog - picking a release and target then submitting shows the accepted notice', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-1', mission_count: 1 });
  await openDialog(page);

  const dialog = page.getByRole('dialog');
  // Three tabs; the dialog opens on the everyday order.
  await expect(dialog.locator('[data-order-kind]')).toHaveCount(3);
  await expect(dialog.locator('[data-order-kind="order"]')).toHaveAttribute('aria-selected', 'true');
  await dialog.locator('[data-order-kind="sw"]').click();
  await expect(dialog.getByText(ko.order.release)).toBeVisible();
  // The roster shows in the dialog's vocabulary (serial numbers).
  await expect(dialog.getByText('E2E-AMR-001')).toBeVisible();

  // Release = package, then version.
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: 'robot-drive' }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: '4.2.0' }).click();

  // Check one target robot.
  await dialog.getByRole('option', { name: /E2E-AMR-001/ }).click();

  await page.locator('[data-order-submit]').click();

  // Success = the dialog closes and one line appears in the operations status.
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.locator('[data-order-notice]')).toContainText('robot-drive');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  // The chosen version's release and the checked robot's serial.
  expect(posts).toEqual([
    { kind: 'software_update', release_id: 'r-drive-420', robots: ['E2E-AMR-001'] },
  ]);
});

test('order dialog - a server rejection (no service point) comes back to the form', async ({ page }) => {
  await stubOrders(page, { accepted: false, rejection: 'NoServicePoint' });
  await openSoftware(page);

  const dialog = page.getByRole('dialog');
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: 'robot-drive' }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: '4.2.0' }).click();
  await dialog.getByRole('option', { name: /E2E-AMR-001/ }).click();

  await page.locator('[data-order-submit]').click();

  // A rejection stays in place: the dialog remains open with the rejection box.
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();
  await expect(page.getByRole('dialog')).toBeVisible();
});

test('order dialog - a missing release or target is caught on screen without a round trip', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true });
  await openSoftware(page);

  const dialog = page.getByRole('dialog');
  // Submitting with nothing chosen: the screen catches both omissions at once.
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();
  expect(posts).toHaveLength(0);
});

test('order dialog - missing fields of a move and a transport are caught on screen too', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true });
  await openDialog(page);
  const dialog = page.getByRole('dialog');

  // Move: submitting without a destination is caught on screen (even with no locations).
  await haul(page, ko.order.kind.move).click();
  await expect(dialog).not.toContainText('계약 준비 중');
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();

  // Transport: submitting without origin, destination and payload is caught on screen.
  await haul(page, ko.order.kind.carry).click();
  await expect(dialog).not.toContainText('계약 준비 중');
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();
  expect(posts).toHaveLength(0);
});

test('order dialog - move tab: picking a destination (zone or equipment) and submitting shows the accepted notice', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-2', mission_count: 1 });
  await openDialogLive(page);
  const dialog = page.getByRole('dialog');

  await haul(page, ko.order.kind.move).click();
  // Pick the destination from the location dropdown (zones and equipment mixed).
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();
  // No robot named (the default): Fleet assigns one.

  await page.locator('[data-order-submit]').click();
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  // No `robot` key at all: an absent robot is what lets Fleet choose.
  expect(posts).toEqual([{ kind: 'move', destination: 'ZB' }]);
});

test('order dialog - job tab: picking a template, filling its placeholders and submitting shows the accepted notice', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-4', mission_count: 1 });
  await openDialogJobs(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="job"]').click();
  // Picking a template adds one input per placeholder (station), from the server-derived list.
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '집하 코스' }).click();
  await dialog.locator('[data-order-binding="station"]').fill('STK-01');

  await page.locator('[data-order-submit]').click();
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([
    { kind: 'job_template', template_id: 'jt-1', bindings: { station: 'STK-01' } },
  ]);
});

test('order dialog - lists that cannot be read say why, and do not read as none registered', async ({ page }) => {
  const refuse = (pattern: RegExp | string, error: string) =>
    page.route(pattern, (route) => route.fulfill({ status: 500, json: { error } }));
  await refuse(/\/payloads\?/, 'the payloads are locked');
  await refuse(/\/job-templates\?/, 'the templates are locked');
  await openDialog(page);
  const dialog = page.getByRole('dialog');
  await expect(
    dialog.getByText(ko.order.carry.payloadsError.replace('{{detail}}', 'the payloads are locked')),
  ).toBeVisible();
  await expect(dialog.getByText(ko.order.carry.noPayloads)).toHaveCount(0);
  await dialog.locator('[data-order-kind="job"]').click();
  await expect(
    dialog.getByText(ko.order.job.templatesError.replace('{{detail}}', 'the templates are locked')),
  ).toBeVisible();
  await expect(dialog.getByText(ko.order.job.noTemplates)).toHaveCount(0);

  // Reopened, the lists are read again: releases that fail this time say so on the software tab.
  await dialog.getByRole('button', { name: ko.order.cancel }).first().click();
  await refuse('**/sw-releases**', 'the releases are locked');
  await page.locator('[data-primary-action]').click();
  await dialog.locator('[data-order-kind="sw"]').click();
  await expect(
    dialog.getByText(ko.order.loadError.replace('{{detail}}', 'the releases are locked')),
  ).toBeVisible();
});

test('order dialog - job tab: a template without placeholders submits as is', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-5', mission_count: 1 });
  await openDialogJobs(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="job"]').click();
  // A template without placeholders shows only a note and submits as is.
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '고정 순찰' }).click();
  await expect(dialog.locator('[data-order-no-bindings]')).toBeVisible();

  await page.locator('[data-order-submit]').click();
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([{ kind: 'job_template', template_id: 'jt-2', bindings: {} }]);
});

test('order dialog - job tab: a missing template or placeholder is caught on screen first', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true });
  await openDialogJobs(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="job"]').click();
  // Submitting without a template is caught on screen.
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();

  // With a template but an empty placeholder, the screen catches the blank first.
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '집하 코스' }).click();
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeVisible();
  expect(posts).toHaveLength(0);
});

test('order dialog - job tab: a template that starts with a drop requires a named robot', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-6', mission_count: 1 });
  await openDialogJobs(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="job"]').click();
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '반납 놓기' }).click();
  // Its payload is already aboard some robot, which only the one ordering knows.
  await expect(dialog.locator('[data-field-tag]')).toHaveText(ko.order.job.pinRequired);
  await expect(dialog.locator('[data-order-job-robot="none"]')).toHaveAttribute('aria-disabled', 'true');

  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toContainText(ko.order.reject.dropWithoutRobot);
  expect(posts).toHaveLength(0);

  await dialog.locator('[data-order-job-robot="E2E-AMR-001"]').click();
  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([
    { kind: 'job_template', template_id: 'jt-3', bindings: {}, robot: 'E2E-AMR-001' },
  ]);
});

test('order dialog - job tab: any template may name its robot, and none is the default', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-7', mission_count: 1 });
  await openDialogJobs(page);
  const dialog = page.getByRole('dialog');

  await dialog.locator('[data-order-kind="job"]').click();
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '고정 순찰' }).click();
  await expect(dialog.locator('[data-field-tag]')).toHaveText(ko.order.job.pinOptional);
  await expect(dialog.locator('[data-order-job-robot="none"]')).toHaveAttribute('aria-checked', 'true');
  await dialog.locator('[data-order-job-robot="E2E-AMR-002"]').click();

  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([{ kind: 'job_template', template_id: 'jt-2', bindings: {}, robot: 'E2E-AMR-002' }]);
});

test('order dialog - carry tab: origin equal to destination is flagged inline, distinct points submit', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-3', mission_count: 1 });
  await openDialogLive(page);
  const dialog = page.getByRole('dialog');

  // The dialog opens on a transport.
  // Origin and destination set to the same zone: inline warning, nothing sent to the server.
  await dialog.getByRole('combobox').nth(0).click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();
  await expect(dialog.locator('[data-order-same-location]')).toBeVisible();

  // Change the destination to equipment, pick a payload, submit.
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: /C2 충전기 C2/ }).click();
  await dialog.getByRole('combobox').nth(2).click();
  await page.getByRole('option', { name: '톤백' }).click();

  await page.locator('[data-order-submit]').click();
  await expect(page.locator('[data-order-notice]')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  // Only the distinct pair is sent; the payload travels by name.
  expect(posts).toEqual([
    { kind: 'transport', origin: 'ZB', destination: 'C2', payload_type: '톤백' },
  ]);
});

/**
 * A robot that seems off is tried out on its own: a transport names it as a move does, and the one
 * robot of the tab keeps its place when the order switches between carrying and moving.
 */
test('order dialog - a transport may name its robot, kept across carry and move', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true });
  await openDialogLive(page);
  const dialog = page.getByRole('dialog');

  await expect(dialog.locator('[data-order-robot="none"]')).toHaveAttribute('aria-checked', 'true');
  await dialog.locator('[data-order-robot="E2E-AMR-002"]').click();
  await haul(page, ko.order.kind.move).click();
  await expect(dialog.locator('[data-order-robot="E2E-AMR-002"]')).toHaveAttribute('aria-checked', 'true');
  await haul(page, ko.order.kind.carry).click();

  await dialog.getByRole('combobox').nth(0).click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: /C2 충전기 C2/ }).click();
  await dialog.getByRole('combobox').nth(2).click();
  await page.getByRole('option', { name: '톤백' }).click();

  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([
    { kind: 'transport', origin: 'ZB', destination: 'C2', payload_type: '톤백', robot: 'E2E-AMR-002' },
  ]);
});

/**
 * Every pick field of the dialog takes what is typed: a long list of places, payloads, templates,
 * lines or versions is narrowed rather than scrolled, and Enter takes the first match.
 */
test('order dialog - places that cannot be read say why, and do not read as an empty layout', async ({ page }) => {
  await page.route(/\/solutions\?/, (route) =>
    route.fulfill({ status: 200, json: { items: [SOLUTION], page: 0, page_size: 100, total: 1 } }),
  );
  await page.route(/\/solutions\/[^/]+\/fleet-console/, (route) => route.fulfill({ status: 200, json: { urls: [] } }));
  await page.route(/\/solutions\/[^/]+\/overlay/, (route) =>
    route.fulfill({ status: 500, json: { error: 'the overlay is locked' } }),
  );
  await openDialog(page);
  const dialog = page.getByRole('dialog');
  // Origin and destination both say it.
  await expect(
    dialog.getByText(ko.order.locationsError.replace('{{detail}}', 'the overlay is locked')),
  ).toHaveCount(2);
  await expect(dialog.getByText(ko.order.noLocations)).toHaveCount(0);
});

/**
 * The dialog reads its lists again each time it opens. Until that read answers, and once it has
 * failed, the lists of the last opening offer nothing: an order goes out on what is registered now.
 */
const REREAD_LISTS = [
  {
    list: 'payloads',
    read: /\/payloads\?/,
    field: '[data-order-payload]',
    option: '톤백',
    error: ko.order.carry.payloadsError,
    fill: async (page: Page) => {
      await pickIn(page, '[data-order-origin]', /ZB 적재 B/);
      await pickIn(page, '[data-order-dest]', /C2 충전기 C2/);
    },
  },
  {
    list: 'places',
    read: /\/solutions\/[^/]+\/overlay/,
    field: '[data-order-dest]',
    option: /ZB 적재 B/,
    error: ko.order.locationsError,
    fill: (page: Page) => haul(page, ko.order.kind.move).click(),
  },
  {
    list: 'job templates',
    read: /\/job-templates\?/,
    field: '[data-order-template]',
    option: '고정 순찰',
    error: ko.order.job.templatesError,
    fill: (page: Page) => page.locator('[data-order-kind="job"]').click(),
  },
  {
    list: 'releases',
    read: /\/sw-releases\?/,
    field: '[data-order-line]',
    option: 'robot-drive',
    error: ko.order.loadError,
    fill: async (page: Page) => {
      await page.locator('[data-order-kind="sw"]').click();
      await page.getByRole('dialog').getByRole('option', { name: /E2E-AMR-001/ }).click();
    },
  },
] as const;

/** Opens a pick field's list and takes the option when it is offered; says whether it was. */
async function pickIfOffered(page: Page, field: string, option: string | RegExp): Promise<boolean> {
  await page.getByRole('dialog').locator(field).click();
  const list = page.locator('.MuiAutocomplete-popper');
  await expect(list).toBeVisible();
  const choice = list.getByRole('option', { name: option });
  const offered = (await choice.count()) > 0;
  if (offered) await choice.first().click();
  else await page.keyboard.press('Escape');
  await expect(list).toHaveCount(0);
  return offered;
}

async function pickIn(page: Page, field: string, option: string | RegExp) {
  await expect.poll(() => pickIfOffered(page, field, option)).toBe(true);
}

for (const { list, read, field, option, error, fill } of REREAD_LISTS) {
  test(`order dialog - reopened while its ${list} cannot be read, nothing from the last opening is ordered`, async ({ page }) => {
    const posts = await stubOrders(page, { accepted: true, order_id: 'o-9', mission_count: 1 });
    await page.route(/\/job-templates/, (route) => route.fulfill({ status: 200, json: JOB_TEMPLATES }));
    await openDialogLive(page);
    const dialog = page.getByRole('dialog');
    await fill(page);
    await pickIn(page, field, option);
    await dialog.getByRole('button', { name: ko.order.cancel }).last().click();
    await expect(dialog).toHaveCount(0);

    let fail = () => {};
    const held = new Promise<void>((resolve) => (fail = resolve));
    await page.route(read, async (route) => {
      await held;
      await route.fulfill({ status: 500, json: { error: 'the list is locked' } });
    });
    await page.locator('[data-primary-action]').click();
    await fill(page);
    const offered = await pickIfOffered(page, field, option);
    if (offered && list === 'releases') await pickIfOffered(page, '[data-order-version]', '4.2.0');
    // Still being read: an empty list is not "none registered" yet.
    const none = dialog.getByText(
      new RegExp([ko.order.carry.noPayloads, ko.order.noLocations, ko.order.job.noTemplates].join('|')),
    );
    const saidNone = await none.count();

    fail();
    await expect(dialog.getByText(error.replace('{{detail}}', 'the list is locked')).first()).toBeVisible();
    await page.locator('[data-order-submit]').click();
    // Either the dialog holds the order back or it went out: the notice then names it.
    await expect(page.locator('[data-order-rejects], [data-order-notice]')).toBeVisible();
    expect(posts).toEqual([]);
    expect(offered).toBe(false);
    expect(saidNone).toBe(0);
  });
}

/** Answers `POST /orders` only when told to, with the receipt or refusal given then. */
async function heldOrders(page: Page) {
  let answer: (reply: { status: number; json: unknown }) => void = () => {};
  let sent = 0;
  await page.route(ORDERS_URL, async (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const reply = new Promise<{ status: number; json: unknown }>((resolve) => (answer = resolve));
    sent += 1;
    const { status, json } = await reply;
    return route.fulfill({ status, headers: { ...CORS, 'content-type': 'application/json' }, body: JSON.stringify(json) });
  });
  return { answer: (status: number, json: unknown) => answer({ status, json }), sent: () => sent };
}

/** Orders a move to zone ZB and closes the dialog while the order is still out. */
async function orderMoveAndClose(page: Page, orders: { sent: () => number }) {
  const before = orders.sent();
  await haul(page, ko.order.kind.move).click();
  await pickIn(page, '[data-order-dest]', /ZB 적재 B/);
  await page.locator('[data-order-submit]').click();
  await expect.poll(orders.sent).toBe(before + 1);
  await page.getByRole('dialog').getByRole('button', { name: ko.order.cancel }).last().click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
}

const MOVE_TO_ZB = ko.order.named.move.replace('{{dest}}', `${ko.order.loc.zone} · ZB 적재 B`);

test('order dialog - an order refused or failed after the dialog closed is said outside it, by name', async ({ page }) => {
  const orders = await heldOrders(page);
  await openDialogLive(page);
  await orderMoveAndClose(page, orders);
  orders.answer(200, { accepted: false, rejection: 'NoServicePoint' });
  const said = page.getByRole('alert').filter({ hasText: MOVE_TO_ZB });
  await expect(said).toHaveCount(1);
  await expect(page.locator('[data-order-notice]')).toHaveCount(0);

  await page.locator('[data-primary-action]').click();
  // The refusal was the last order's, not something wrong with this one.
  await expect(page.locator('[data-order-rejects]')).toHaveCount(0);
  await orderMoveAndClose(page, orders);
  orders.answer(500, { error: 'the ledger is locked' });
  await expect(said.filter({ hasText: 'the ledger is locked' })).toHaveCount(1);
});

test('order dialog - a refusal said outside names the robots its order named', async ({ page }) => {
  const orders = await heldOrders(page);
  await openDialogLive(page, 3);
  const dialog = page.getByRole('dialog');
  await haul(page, ko.order.kind.move).click();
  await dialog.locator('[data-order-robot="E2E-AMR-001"]').click();
  await orderMoveAndClose(page, orders);
  orders.answer(200, { accepted: false, rejection: 'NoServicePoint' });
  await expect(page.getByRole('alert').filter({ hasText: `${MOVE_TO_ZB} · E2E-AMR-001 — ` })).toHaveCount(1);

  await page.locator('[data-primary-action]').click();
  await dialog.locator('[data-order-kind="sw"]').click();
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: 'robot-drive' }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: '4.2.0' }).click();
  for (const n of ['001', '002', '003', '004', '005']) {
    await dialog.getByRole('option', { name: new RegExp(`E2E-AMR-${n}`) }).click();
  }
  await page.locator('[data-order-submit]').click();
  await expect.poll(orders.sent).toBe(2);
  await dialog.getByRole('button', { name: ko.order.cancel }).last().click();
  await expect(dialog).toHaveCount(0);
  orders.answer(200, { accepted: false, rejection: 'NoServicePoint' });
  await expect(
    page.getByRole('alert').filter({ hasText: 'E2E-AMR-001, E2E-AMR-002, E2E-AMR-003 외 2대 — ' }),
  ).toHaveCount(1);
});

test('order dialog - the answer to the last order leaves a reopened dialog as it is', async ({ page }) => {
  const orders = await heldOrders(page);
  await openDialogLive(page);
  await orderMoveAndClose(page, orders);
  await page.locator('[data-primary-action]').click();
  const dialog = page.getByRole('dialog');
  await haul(page, ko.order.kind.move).click();
  await pickIn(page, '[data-order-dest]', /C2 충전기 C2/);

  orders.answer(200, { accepted: true, order_id: 'o-1', mission_count: 1 });
  await expect(page.locator('[data-order-notice]')).toContainText('ZB 적재 B');
  await expect(dialog).toBeVisible();
  await expect(dialog.locator('[data-order-dest]')).toHaveValue(/C2 충전기 C2/);
  await expect(page.locator('[data-order-submit]')).toBeEnabled();
});

test('order dialog - every pick field is filled by typing', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true });
  await page.route(/\/job-templates/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(JOB_TEMPLATES) }),
  );
  await openDialogLive(page);
  const dialog = page.getByRole('dialog');
  const typeIn = async (name: string, text: string) => {
    const field = dialog.getByRole('combobox', { name, exact: true });
    await field.fill(text);
    await field.press('Enter');
    await expect(field).toHaveAttribute('aria-expanded', 'false');
  };

  await typeIn(ko.order.carry.selectOrigin, 'zb');
  await typeIn(ko.order.carry.selectDest, '충전기');
  // Nothing matches: the list says so and Enter takes nothing.
  const payload = dialog.getByRole('combobox', { name: ko.order.carry.payload, exact: true });
  await payload.fill('없는 운반물');
  await expect(page.getByText(ko.order.noPick)).toBeVisible();
  await typeIn(ko.order.carry.payload, '톤');
  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);

  await page.locator('[data-primary-action]').click();
  await dialog.locator('[data-order-kind="job"]').click();
  await typeIn(ko.order.job.template, '순찰');
  await expect(dialog.locator('[data-order-no-bindings]')).toBeVisible();
  await dialog.locator('[data-order-kind="sw"]').click();
  await typeIn(ko.order.selectLine, 'drive');
  await typeIn(ko.order.selectVersion, '4.1');
  await expect(dialog.getByRole('combobox', { name: ko.order.selectVersion, exact: true })).toHaveValue('4.1.6');

  expect(posts).toEqual([{ kind: 'transport', origin: 'ZB', destination: 'C2', payload_type: '톤백' }]);
});

/** The template ordered last is offered at the foot of the job column the next time. */
test('order dialog - job tab: the templates last ordered are a click away', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-8', mission_count: 1 });
  await openDialogJobs(page);
  let dialog = page.getByRole('dialog');
  await dialog.locator('[data-order-kind="job"]').click();
  await expect(dialog.locator('[data-order-recent-templates]')).toHaveCount(0);
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '고정 순찰' }).click();
  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);

  await page.locator('[data-primary-action]').click();
  dialog = page.getByRole('dialog');
  await dialog.locator('[data-order-kind="job"]').click();
  const recent = dialog.locator('[data-order-recent-template="jt-2"]');
  await expect(recent).toHaveText('고정 순찰');
  await recent.click();
  await expect(recent).toHaveAttribute('aria-pressed', 'true');
  await expect(dialog.locator('[data-order-no-bindings]')).toBeVisible();
  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([
    { kind: 'job_template', template_id: 'jt-2', bindings: {} },
    { kind: 'job_template', template_id: 'jt-2', bindings: {} },
  ]);
});

/**
 * The frame's promises on the smaller screen with a long roster: one size for every kind, title and
 * submit always on screen, and no scrolling area inside another.
 */
test('order dialog - one size for every kind, the submit in view and no scroll within a scroll', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await openDialogLive(page, 58);
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();

  const measure = () =>
    dialog.evaluate((paper) => {
      const scrolls = (el: Element) =>
        /auto|scroll/.test(getComputedStyle(el).overflowY) && el.scrollHeight > el.clientHeight + 1;
      const scrollers = [paper, ...paper.querySelectorAll('*')].filter(scrolls);
      const box = paper.getBoundingClientRect();
      return {
        size: [Math.round(box.width), Math.round(box.height)],
        nested: scrollers.filter((el) => scrollers.some((outer) => outer !== el && outer.contains(el))).length,
      };
    });
  const seen = [await measure()];
  const check = async () => {
    await expect(dialog.getByText(ko.order.title, { exact: true }).first()).toBeInViewport();
    await expect(dialog.locator('[data-order-submit]')).toBeInViewport({ ratio: 1 });
    seen.push(await measure());
  };

  await haul(page, ko.order.kind.move).click();
  await expect(dialog.locator('[data-order-robot="E2E-AMR-001"]')).toBeVisible();
  await check();
  await dialog.locator('[data-order-kind="job"]').click();
  await check();
  await dialog.locator('[data-order-kind="sw"]').click();
  for (const serial of ['E2E-AMR-001', 'E2E-AMR-002', 'E2E-AMR-060']) {
    await dialog.getByRole('option', { name: new RegExp(serial) }).click();
  }
  // Omissions land beside the submit, which stays where it was.
  await dialog.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toBeInViewport({ ratio: 1 });
  await check();

  expect(new Set(seen.map((s) => s.size.join('x'))).size, JSON.stringify(seen)).toBe(1);
  expect(seen.map((s) => s.nested)).toEqual(seen.map(() => 0));
});

/**
 * A software order is the one that takes several choices: leaving the tab keeps them, a target can
 * be taken back where the order reads, and a refusal leaves everything in place to correct.
 */
test('order dialog - software: choices survive a tab switch, a target change and a server refusal', async ({ page }) => {
  const posts: unknown[] = [];
  await page.route(ORDERS_URL, async (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    posts.push(route.request().postDataJSON());
    const receipt = posts.length === 1 ? { accepted: false, rejection: 'NoServicePoint' } : { accepted: true };
    return route.fulfill({
      status: 200,
      headers: { ...CORS, 'content-type': 'application/json' },
      body: JSON.stringify(receipt),
    });
  });
  await openSoftware(page);
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: 'robot-drive' }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: '4.2.0' }).click();
  await dialog.getByRole('option', { name: /E2E-AMR-001/ }).click();

  await dialog.locator('[data-order-kind="job"]').click();
  await dialog.locator('[data-order-kind="sw"]').click();
  await expect(dialog.locator('[data-order-target]')).toHaveText(['E2E-AMR-001']);

  // Change of target: take one back at the order, pick another from the list.
  await dialog.locator('[data-order-target="E2E-AMR-001"] .MuiChip-deleteIcon').click();
  await expect(dialog.getByRole('option', { name: /E2E-AMR-001/ })).toHaveAttribute('aria-selected', 'false');
  await dialog.getByRole('option', { name: /E2E-AMR-002/ }).click();

  await dialog.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toContainText(ko.order.reject.noServicePoint);
  await expect(dialog.locator('[data-order-target]')).toHaveText(['E2E-AMR-002']);
  await expect(dialog.locator('[data-order-submit]')).toBeFocused();

  await dialog.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([
    { kind: 'software_update', release_id: 'r-drive-420', robots: ['E2E-AMR-002'] },
    { kind: 'software_update', release_id: 'r-drive-420', robots: ['E2E-AMR-002'] },
  ]);
});

/** Focus runs left column, then the robot, then the submit; the whole move is made without a pointer. */
test('order dialog - a move is ordered with the keyboard alone', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true });
  await openDialogLive(page);
  const dialog = page.getByRole('dialog');

  await haul(page, ko.order.kind.carry).focus();
  await page.keyboard.press('ArrowRight');
  await expect(haul(page, ko.order.kind.move)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(dialog.getByRole('combobox', { name: ko.order.move.destination })).toBeFocused();
  // Typed, not scrolled to: Enter takes the first match.
  await page.keyboard.type('zb');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('listbox')).toHaveCount(0);
  await page.keyboard.press('Tab');
  await expect(dialog.getByRole('textbox', { name: ko.order.search })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(dialog.locator('[data-order-robot="none"]')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(dialog.locator('[data-order-robot="E2E-AMR-001"]')).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(dialog.locator('[data-order-submit]')).toBeFocused();
  await page.keyboard.press('Enter');

  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([{ kind: 'move', destination: 'ZB', robot: 'E2E-AMR-001' }]);
});

/** Among three hundred robots one is typed, not scrolled to: Enter takes it and it stays in sight. */
test('order dialog - a robot among three hundred is picked by typing its serial', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true });
  await page.route(/\/job-templates/, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(JOB_TEMPLATES) }),
  );
  await openDialogLive(page, 298);
  const dialog = page.getByRole('dialog');
  await haul(page, ko.order.kind.move).click();
  await dialog.getByRole('combobox', { name: ko.order.move.destination }).click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();

  const search = dialog.getByRole('textbox', { name: ko.order.search });
  // Spaces alone are no search: Enter names no robot.
  await search.fill('   ');
  await search.press('Enter');
  await expect(dialog.locator('[data-order-robot="none"]')).toHaveAttribute('aria-checked', 'true');
  await expect(dialog.locator('[data-order-best]')).toHaveCount(0);
  await search.fill('amr-257');
  await expect(dialog.locator('[data-order-robot]')).toHaveCount(2);
  await search.press('Enter');
  const picked = dialog.locator('[data-order-robot="E2E-AMR-257"]');
  await expect(picked).toHaveAttribute('aria-checked', 'true');
  await expect(picked).toBeInViewport({ ratio: 1 });

  // Typing something else does not hide who the order names.
  await search.fill('003');
  await expect(picked).toHaveAttribute('aria-checked', 'true');
  await search.fill('nothing-like-this');
  await expect(dialog.getByText(ko.order.noMatch)).toBeVisible();
  await expect(picked).toBeVisible();

  // What was typed for a move is not carried to the job's list.
  await dialog.locator('[data-order-kind="job"]').click();
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '고정 순찰' }).click();
  await expect(dialog.getByRole('textbox', { name: ko.order.search })).toHaveValue('');
  await dialog.locator('[data-order-kind="order"]').click();

  await dialog.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([{ kind: 'move', destination: 'ZB', robot: 'E2E-AMR-257' }]);
});

test('order dialog - software targets are taken one after another from the search', async ({ page }) => {
  await openDialog(page, 298);
  const dialog = page.getByRole('dialog');
  await dialog.locator('[data-order-kind="sw"]').click();
  const search = dialog.getByRole('textbox', { name: ko.order.searchWithVersion });

  // Spaces alone are no search: Enter takes nothing and nothing is offered to take.
  await search.fill('  ');
  await search.press('Enter');
  await expect(dialog.locator('[data-order-target]')).toHaveCount(0);
  await expect(dialog.locator('[data-order-take-all]')).toHaveCount(0);
  await expect(dialog.locator('[data-order-serial-add]')).toHaveCount(0);

  await search.fill('257');
  await search.press('Enter');
  await expect(search).toHaveValue('');
  await search.fill('120');
  await search.press('ArrowDown');
  await expect(dialog.getByRole('option', { name: /E2E-AMR-120/ })).toBeFocused();
  await page.keyboard.press('Enter');

  // A serial the roster does not hold can still be named; it is marked, and refused on submit.
  // Spaces around it are not part of the serial.
  await search.fill(' r-999 ');
  await expect(dialog.getByText(ko.order.noMatch)).toBeVisible();
  await dialog.locator('[data-order-serial-add]').click();
  await expect(dialog.locator('[data-order-target]')).toHaveText(['E2E-AMR-257', 'E2E-AMR-120', 'R-999']);
});

// A robot's serial can change while the dialog stands open, and another robot can be given the old
// one. The order names robots by serial, so what was picked has to be followed by id until it is sent.

test('order dialog - a robot renamed after it was named is ordered under its new serial, not handed to the robot that took the old one', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-8', mission_count: 1 });
  const send = await openDialogLive(page);
  const dialog = page.getByRole('dialog');
  await haul(page, ko.order.kind.move).click();
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();
  await dialog.locator('[data-order-robot="E2E-AMR-001"]').click();

  send(RENAMED);
  await expect(dialog.locator('[data-order-robot="E2E-AMR-NEW"]')).toHaveAttribute('aria-checked', 'true');
  await expect(dialog.locator('[data-order-robot="E2E-AMR-001"]')).toHaveAttribute('aria-checked', 'false');

  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([{ kind: 'move', destination: 'ZB', robot: 'E2E-AMR-NEW' }]);
});

test('order dialog - job tab: a renamed robot stays the one named', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-9', mission_count: 1 });
  const send = await openDialogJobs(page);
  const dialog = page.getByRole('dialog');
  await dialog.locator('[data-order-kind="job"]').click();
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: '반납 놓기' }).click();
  await dialog.locator('[data-order-job-robot="E2E-AMR-001"]').click();

  send(RENAMED);
  await expect(dialog.locator('[data-order-job-robot="E2E-AMR-NEW"]')).toHaveAttribute('aria-checked', 'true');
  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([{ kind: 'job_template', template_id: 'jt-3', bindings: {}, robot: 'E2E-AMR-NEW' }]);
});

test('order dialog - a named robot that left the roster or lost its serial is not ordered: the dialog asks to pick again', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-10', mission_count: 1 });
  const send = await openDialogLive(page);
  const dialog = page.getByRole('dialog');
  await haul(page, ko.order.kind.move).click();
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: /ZB 적재 B/ }).click();
  await dialog.locator('[data-order-robot="E2E-AMR-001"]').click();

  const asksAgain = ko.order.reject.pickGone.replace('{{serial}}', 'E2E-AMR-001');
  // Gone, with its serial now on another robot.
  send(RENAMED.slice(1));
  await expect(dialog.locator('[data-order-robot]')).toHaveCount(2);
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toHaveText(asksAgain);

  // Present, but the fleet has no serial to order it by.
  send([{ ...RENAMED[0], serial_number: null as unknown as string }, RENAMED[1]]);
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toHaveText(asksAgain);
  expect(posts).toHaveLength(0);

  // Leaving the choice to the fleet is a pick too.
  await dialog.locator('[data-order-robot="none"]').click();
  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([{ kind: 'move', destination: 'ZB' }]);
});

test('order dialog - software: checked robots are followed through a rename, a typed serial stays as typed', async ({ page }) => {
  const posts = await stubOrders(page, { accepted: true, order_id: 'o-11', mission_count: 2 });
  await page.route(/\/sw-instances/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        items: [
          {
            id: 'sw-a',
            robot_instance_id: ID_A,
            robot_serial_number: 'E2E-AMR-001',
            package_id: 'p-drive',
            package_name: 'robot-drive',
            release_version: '4.1.6',
          },
        ],
        page: 0,
        page_size: 200,
        total: 1,
      }),
    }),
  );
  const send = await openSoftware(page);
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: 'robot-drive' }).click();
  await dialog.getByRole('combobox').nth(1).click();
  await page.getByRole('option', { name: '4.2.0' }).click();
  await dialog.getByRole('option', { name: /E2E-AMR-001/ }).click();
  const search = dialog.getByRole('textbox', { name: ko.order.searchWithVersion });
  await search.fill('e2e-amr-typed');
  await dialog.locator('[data-order-serial-add]').click();

  const targets = dialog.locator('[data-order-target]');
  // The typed serial comes to a robot; it is a name, so it means whichever robot has it.
  const third = ROBOT('33333333-3333-3333-3333-333333333003', 'E2E-AMR-TYPED', 'Ready', 'Automatic');
  send([...RENAMED, third]);
  await expect(targets).toHaveText(['E2E-AMR-NEW', 'E2E-AMR-TYPED']);
  const oldName = dialog.getByRole('option', { name: /E2E-AMR-001/ });
  await expect(oldName).toHaveAttribute('aria-selected', 'false');
  // The installed version was read with the robot, not with its name.
  await expect(oldName.locator('[data-order-robot-version]')).toHaveText('—');
  await expect(dialog.getByRole('option', { name: /E2E-AMR-NEW/ }).locator('[data-order-robot-version]')).toHaveText('4.1.6');

  // A checked robot that is gone holds the order back until it is taken off.
  send([RENAMED[1], third]);
  await expect(targets).toHaveText(['E2E-AMR-001', 'E2E-AMR-TYPED']);
  await page.locator('[data-order-submit]').click();
  await expect(dialog.locator('[data-order-rejects]')).toHaveText(
    ko.order.reject.pickGone.replace('{{serial}}', 'E2E-AMR-001'),
  );
  expect(posts).toHaveLength(0);

  send([...RENAMED, third]);
  await expect(targets).toHaveText(['E2E-AMR-NEW', 'E2E-AMR-TYPED']);
  await page.locator('[data-order-submit]').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(posts).toEqual([
    { kind: 'software_update', release_id: 'r-drive-420', robots: ['E2E-AMR-NEW', 'E2E-AMR-TYPED'] },
  ]);
});

/** The robots still on an old version are found by typing it and taken together. */
test('order dialog - software targets are found by the version they run', async ({ page }) => {
  const installed = (serial: string, packageId: string, version: string) => ({
    id: `sw-${serial}-${packageId}`,
    robot_instance_id: roster(2).find((r) => r.serial_number === serial)!.robot_id,
    robot_serial_number: serial,
    package_id: packageId,
    package_name: packageId,
    release_version: version,
  });
  const rows = [
    installed('E2E-AMR-001', 'p-drive', '4.1.6'),
    installed('E2E-AMR-002', 'p-drive', '4.2.0'),
    installed('E2E-AMR-003', 'p-drive', '4.1.6'),
    installed('E2E-AMR-001', 'p-agent', '2.4.1'),
  ];
  await page.route(/\/sw-instances/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: rows, page: 0, page_size: 200, total: rows.length }),
    }),
  );
  await openDialog(page, 2);
  const dialog = page.getByRole('dialog');
  await dialog.locator('[data-order-kind="sw"]').click();
  await dialog.getByRole('combobox').first().click();
  await page.getByRole('option', { name: 'robot-drive' }).click();

  // The column says whose version it is; each row draws it, and a robot without the line, a dash.
  await expect(dialog.locator('[data-order-list-head]')).toContainText('robot-drive 버전');
  await expect(dialog.getByRole('option', { name: /E2E-AMR-002/ }).locator('[data-order-robot-version]')).toHaveText('4.2.0');
  await expect(dialog.getByRole('option', { name: /E2E-AMR-004/ }).locator('[data-order-robot-version]')).toHaveText('—');

  const search = dialog.getByRole('textbox', { name: ko.order.searchWithVersion });
  // Another line's version finds nothing once a line is chosen.
  await search.fill('2.4.1');
  await expect(dialog.getByText(ko.order.noMatch)).toBeVisible();
  await search.fill('4.1.6');
  await expect(dialog.getByRole('option')).toHaveCount(2);
  // A version finds robots; it is not a serial to add.
  await expect(dialog.locator('[data-order-serial-add]')).toHaveCount(0);
  await dialog.locator('[data-order-take-all]').click();
  await expect(search).toHaveValue('');
  await expect(dialog.locator('[data-order-target]')).toHaveText(['E2E-AMR-001', 'E2E-AMR-003']);
});

/**
 * Operator seat: the software update tab is not drawn (Administrator and above, the same rung as
 * Fleet's gate on `POST /orders`).
 *
 * User delete is a soft delete, so the seat is force-deleted after the test.
 */
test.describe('order dialog - RBAC', () => {
  // Inheriting the admin storageState would skip the login form.
  test.use({ storageState: { cookies: [], origins: [] } });

  const pendingUsers: string[] = [];

  test.afterEach(async ({ request }) => {
    if (pendingUsers.length === 0) return;
    const auth = { headers: { authorization: `Bearer ${await apiToken(request)}` } };
    while (pendingUsers.length > 0) {
      const id = pendingUsers.pop()!;
      const res = await request.delete(forceDeletePath('users', id), auth);
      expect(res.ok(), `teardown user (${res.status()})`).toBeTruthy();
    }
  });

  test('an operator does not get the software update tab', async ({ page, request }) => {
    const auth = { headers: { authorization: `Bearer ${await apiToken(request)}` } };
    // An `e2e-` prefix per suite avoids clashing with reserved usernames.
    const seat = { username: 'e2e-order-op', password: 'e2e-order-op-pw-1' };
    const userRes = await request.post('/api/v1/users', {
      ...auth,
      data: { username: seat.username, password: seat.password, role: 'Operator' },
    });
    expect(userRes.ok(), `operator seed (${userRes.status()})`).toBeTruthy();
    pendingUsers.push(((await userRes.json()) as { id: string }).id);

    await page.goto('/login');
    await page.getByLabel('아이디').fill(seat.username);
    await page.getByLabel('비밀번호', { exact: true }).fill(seat.password);
    await page.getByRole('button', { name: '로그인', exact: true }).click();
    await page.waitForURL('**/fleet');

    await openDialog(page);
    const dialog = page.getByRole('dialog');
    await expect(dialog.locator('[data-order-kind]')).toHaveCount(2);
    await expect(dialog.locator('[data-order-kind="sw"]')).toHaveCount(0);
    await expect(dialog.locator('[data-order-kind="order"]')).toHaveAttribute('aria-selected', 'true');
    await expect(dialog.getByText(ko.order.release)).toHaveCount(0);
  });
});

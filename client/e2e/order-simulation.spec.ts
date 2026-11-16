import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { apiToken } from './helpers';
import { expect, forceDeletePath, test } from './fixtures';

// Copy is read from the bundle so that editing a translation is not a test regression.
const sim = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/simulation.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/simulation.json');

const common = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/common.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/common.json');

/**
 * Order simulation view E2E.
 *
 * This suite does not start the order-sim process (:21071). Like the monitor spec
 * intercepting Fleet `/ws`, it **intercepts `GET /state`** and serves the same shape as
 * the real contract (`SimSnapshot` in `servers/order-sim/src/lib.rs`), so the whole
 * contract -> derivation -> screen path runs in the browser without another server.
 */

/** Same shape as the server `SimSnapshot`; a field change must break here first. */
function snapshot() {
  const now = Date.UTC(2026, 7, 1, 9, 0, 0);
  return {
    running: true,
    rate: 10,
    cancel_rate: 0,
    elapsed_ms: 905_250,
    wall_time_ms: now,
    // Unbound file fallback is the default: the state that must show no editing surface.
    config_source: 'file',
    schedules: [
      {
        name: '북측 창고',
        origin: 'N-WH-N',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        period_secs: 150,
        jitter_secs: 20,
        priority: 0,
        limit: null,
        paused: false,
        published: 12,
        next_due_in_ms: 90_000,
      },
      {
        name: '남측 창고',
        origin: 'N-WH-S',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        period_secs: 180,
        jitter_secs: 0,
        priority: 0,
        limit: null,
        paused: false,
        published: 9,
        next_due_in_ms: 120_000,
      },
      // Paused: excluded from totals and has no countdown.
      {
        name: '회수 라인',
        origin: 'N-SHIP',
        destination: 'N-WH-N',
        payload_type: 'tote',
        period_secs: 300,
        jitter_secs: 0,
        priority: 0,
        limit: null,
        paused: true,
        published: 4,
        next_due_in_ms: null,
      },
    ],
    recent: [
      {
        external_id: 'OSIM-000025',
        schedule: '북측 창고',
        origin: 'N-WH-N',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        sim_time_ms: 900_000,
        wall_time_ms: now - 1_000,
        outcome: { kind: 'accepted', order_id: 'o25', state: 'processing' },
      },
      {
        external_id: 'OSIM-000024',
        schedule: '남측 창고',
        origin: 'N-WH-S',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        sim_time_ms: 880_000,
        wall_time_ms: now - 20_000,
        outcome: { kind: 'accepted', order_id: 'o24', state: 'completed' },
      },
      // Nobody judged this one; it must read as a different outcome from a rejection.
      {
        external_id: 'OSIM-000023',
        schedule: '북측 창고',
        origin: 'N-WH-N',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        sim_time_ms: 860_000,
        wall_time_ms: now - 40_000,
        outcome: { kind: 'unreachable', message: 'connection refused' },
      },
      // Rejected: the reason must be on the row so reconciliation can drill down to it. See ADR-034.
      {
        external_id: 'OSIM-000022',
        schedule: '남측 창고',
        origin: 'N-WH-S',
        destination: 'PLATFORM-9',
        payload_type: 'pallet',
        sim_time_ms: 840_000,
        wall_time_ms: now - 60_000,
        outcome: {
          kind: 'accepted',
          order_id: 'o22',
          state: 'rejected',
          reason: 'destination_unavailable',
        },
      },
      // Cancelled: whether a robot already picked it up decides the caller's next move.
      {
        external_id: 'OSIM-000021',
        schedule: '북측 창고',
        origin: 'N-WH-N',
        destination: 'N-SHIP',
        payload_type: 'pallet',
        sim_time_ms: 820_000,
        wall_time_ms: now - 80_000,
        outcome: {
          kind: 'accepted',
          order_id: 'o21',
          state: 'cancelled',
          cancel_kind: 'in_flight',
        },
      },
    ],
    tally: {
      published: 25,
      accepted: 24,
      refused: 0,
      unreachable: 1,
      completed: 7,
      partially_completed: 0,
      failed: 0,
      deadline_exceeded: 2,
      rejected: 3,
      cancelled: 2,
      orphaned: 1,
      by_reason: {
        fleet_not_ready: 0,
        external_id_conflict: 0,
        queue_overflow: 0,
        destination_unavailable: 2,
        no_route: 1,
        no_capable_robot: 0,
        position_unknown: 0,
      },
    },
  };
}

/** Intercepts `GET /state`. `fail` simulates a dead simulator. */
async function stubOrderSim(
  page: Page,
  options: {
    fail?: boolean;
    running?: boolean;
    boundTo?: string;
    empty?: boolean;
    /** No solution has started the simulator yet (ADR-070): the shape of a shipped build right after boot. */
    unstarted?: boolean;
  } = {},
) {
  await page.route('**/state', (route) => {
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
    if (options.fail) return route.abort('connectionrefused');
    const base = {
      ...snapshot(),
      running: options.running ?? true,
      // Without a starter there is no source either: the real shape right after boot.
      ...(options.unstarted ? { config_source: 'none', solution_id: null } : {}),
    };
    // Bound state (ADR-043), exactly as `SyncSimulation` would leave it.
    const bound = options.boundTo
      ? {
          ...base,
          solution_id: options.boundTo,
          snapshot_hash: 'e2e-hash-0001',
          config_source: 'sync',
        }
      : base;
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify(options.empty ? { ...bound, schedules: [], recent: [] } : bound),
    });
  });
}

test('order sim - the reservation list shows totals, countdowns and paused rows together', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const schedules = page.getByRole('table').first();
  await expect(schedules.getByText('북측 창고', { exact: true })).toBeVisible();

  // Totals = 3 reservations, **2 active** (paused excluded), 44 per hour (24 + 20).
  // Counting a paused row would make "this much goes out once started" false.
  await expect(page.getByText(/예약 3건/)).toBeVisible();
  await expect(page.getByText(/활성 2/)).toBeVisible();
  await expect(page.getByText(/시간당 예상 44건/)).toBeVisible();

  // Inflow per destination: the load at a merge point is spread across rows and only shows when summed.
  await expect(page.getByText(/N-SHIP 44\/h/)).toBeVisible();

  // Countdown is sim ms / rate (10x): 90,000 -> 9 s.
  const north = schedules.getByRole('row').filter({ hasText: '북측 창고' });
  await expect(north).toContainText('00:09');
  // A row that will not publish again has no countdown; one ticking toward 0 reads as about to fire.
  const paused = schedules.getByRole('row').filter({ hasText: '회수 라인' });
  await expect(paused).toContainText('—');
});

test('order sim - all seven reconciliation cells are real values and rejections split by reason', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const reconcile = page.getByText(sim.reconcile.title, { exact: true }).locator('..').locator('..');
  await expect(reconcile).toContainText('25');
  await expect(reconcile).toContainText('24');

  // Cells without a contract are not rendered, so no `*` marker may appear.
  await expect(reconcile.getByText('*', { exact: true })).toHaveCount(0);

  // Failed is a real zero: `OrderFailed` is actually published.
  const failedCell = reconcile
    .locator('div')
    .filter({ hasText: new RegExp(`^${sim.reconcile.failed}0$`) })
    .first();
  await expect(failedCell).toBeVisible();

  // Deadline exceeded is a separate cell from failed: the mission did not fail, the
  // payload overran its exposure window. Keeping them apart lets reconciliation point at the difference.
  const deadlineCell = reconcile
    .locator('div')
    .filter({ hasText: new RegExp(`^${sim.reconcile.deadline_exceeded}2$`) })
    .first();
  await expect(deadlineCell).toBeVisible();

  // Per-reason breakdown: only reasons that occurred, most frequent first. Five zero rows
  // would bury the two that actually happened.
  await expect(reconcile.getByText(sim.reasons.title, { exact: true })).toBeVisible();
  await expect(reconcile.getByText(sim.reasons.destination_unavailable)).toBeVisible();
  await expect(reconcile.getByText(sim.reasons.no_route)).toBeVisible();
  await expect(reconcile.getByText(sim.reasons.position_unknown)).toHaveCount(0);

  // Unreachable differs from rejected: nobody judged the order.
  await expect(reconcile.getByText(/도달 실패 1건/)).toBeVisible();

  // Orphaned is a restart symptom, not a permanent cell: the line shows only when non-zero.
  await expect(reconcile.getByText(/재시작으로 잃은 주문 1건/)).toBeVisible();
});

test('order sim - recent publications state the outcome in text (not by colour alone)', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const recent = page.getByRole('table').last();
  await expect(recent.getByText('OSIM-000025')).toBeVisible();
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000025' })).toContainText(
    sim.result.processing,
  );
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000024' })).toContainText(
    sim.result.completed,
  );
  // If not-judged and rejected used the same text, reconciliation would lie.
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000023' })).toContainText(
    sim.result.unreachable,
  );

  // Rejections carry the **reason** in text: drilling down from "rejected 3" to this row
  // must show why, not just point at it.
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000022' })).toContainText(
    sim.reasons.destination_unavailable,
  );
  // Cancellations say **where the load is**: in a transfer, the payload's location decides the next move.
  await expect(recent.getByRole('row').filter({ hasText: 'OSIM-000021' })).toContainText(
    sim.cancelKind.in_flight,
  );
});

test('order sim - when the simulator dies the numbers stay and the page says they are stale', async ({ page }) => {
  // Receive once, then drop the connection. An empty page reads as "the simulator did
  // nothing", and showing the last numbers while saying "connected" is the most dangerous
  // lie on this page. Neither may happen.
  let alive = true;
  await page.route('**/state', (route) => {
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
    if (!alive) return route.abort('connectionrefused');
    return route.fulfill({
      status: 200,
      headers: { 'access-control-allow-origin': '*' },
      contentType: 'application/json',
      body: JSON.stringify(snapshot()),
    });
  });
  await page.goto('/simulation/orders');
  await expect(page.getByText(sim.conn.live, { exact: true })).toBeVisible();

  alive = false;
  await expect(page.getByText(sim.conn.stale, { exact: true })).toBeVisible();
  await expect(page.getByText(sim.conn.live, { exact: true })).toHaveCount(0);
  // The numbers stay: a cleared page is indistinguishable from "0 orders".
  await expect(page.getByRole('table').first()).toContainText('북측 창고');
  await expect(page.getByText(/예약 3건/)).toBeVisible();
});

test('order sim - never reaching the simulator shows an empty state with the reason', async ({ page }) => {
  await stubOrderSim(page, { fail: true });
  await page.goto('/simulation/orders');

  const empty = JSON.parse(
    readFileSync(
      fileURLToPath(new URL('../src/locales/ko/simulation.json', import.meta.url)),
      'utf8',
    ),
  ) as typeof import('../src/locales/ko/simulation.json');
  await expect(page.getByText(empty.empty.noSimulator.title)).toBeVisible();
});

test.describe('reservation editing surface', () => {
  test('an unbound simulator has no editing surface and the button says why', async ({ page }) => {
    // The default stub is the unbound file fallback. A live solution can never become
    // bound (the server pushes only to Running(Simulation)), so this is what every
    // "no editing" case looks like.
    await stubOrderSim(page);
    await page.goto('/simulation/orders');

    await expect(page.getByRole('table').first().getByText('북측 창고')).toBeVisible();
    await expect(page.getByTestId('reservation-add')).toBeDisabled();
    // No row actions (edit/delete) either: disabled icons would read as clickable.
    await expect(page.getByRole('button', { name: /편집$/ })).toHaveCount(0);
    await expect(page.getByRole('button', { name: /삭제$/ })).toHaveCount(0);
  });

  test('once bound, adding a row creates a real reservation through the Solution API', async ({
    page,
    request,
    cleanup,
  }) => {
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };

    // The binding target is a draft of its own: only a draft's scenarios are edited (a live
    // solution's are kept read-only), and the edit store is the Solution DB — the push itself
    // is outside this suite (see simulation-sync.spec.ts). Its scenarios go with it.
    const draftName = 'e2e-sim-edit-draft';
    cleanup.track('solutions', draftName);
    await cleanup.reclaim();
    const solutions = (await (
      await request.get('/api/v1/solutions?page_size=1', auth)
    ).json()) as { items: { map_id: string }[] };
    expect(solutions.items.length, 'the seed must provide a solution').toBeGreaterThan(0);
    const draft = await request.post('/api/v1/solutions', {
      ...auth,
      data: { name: draftName, map_id: solutions.items[0].map_id },
    });
    expect(draft.status(), await draft.text()).toBe(201);
    const solutionId = ((await draft.json()) as { id: string }).id;

    await stubOrderSim(page, { boundTo: solutionId, empty: true });
    await page.goto('/simulation/orders');

    // Bound with an empty scenario: adding a row is enabled.
    const add = page.getByTestId('reservation-add');
    await expect(add).toBeEnabled();
    await add.click();

    await page.getByLabel(sim.dialog.name).fill('e2e-편집표면');
    await page.getByLabel(sim.dialog.origin).fill('N-WH-N');
    await page.getByLabel(sim.dialog.destination).fill('N-SHIP');
    await page.getByLabel(sim.dialog.payload).fill('pallet');
    await page.getByLabel(sim.dialog.period).fill('600');
    await page.getByRole('button', { name: sim.dialog.add, exact: true }).click();

    // Saved = the dialog closes (a failure stays in the dialog as text).
    await expect(page.getByRole('dialog')).toHaveCount(0);

    // Reflection on screen (/state) belongs to the live test; here the contract check is
    // that the edit store (Solution DB) holds it: a job exists, is active, and has the row.
    const jobs = (await (
      await request.get(`/api/v1/simulation-jobs?filter[solution_id]=${solutionId}`, auth)
    ).json()) as { items: { id: string; active: boolean }[] };
    const active = jobs.items.find((j) => j.active);
    expect(active, 'the first added row creates and activates a job').toBeTruthy();

    const rows = (await (
      await request.get(`/api/v1/simulation-jobs/${active!.id}/reservations`, auth)
    ).json()) as { name: string; period_secs: number }[];
    expect(rows.map((r) => r.name)).toContain('e2e-편집표면');
    expect(rows.find((r) => r.name === 'e2e-편집표면')?.period_secs).toBe(600);
  });
});

test.describe('simulation section - RBAC', () => {
  // Inheriting the admin storageState would skip the permission path.
  test.use({ storageState: { cookies: [], origins: [] } });

  const pendingUsers: string[] = [];

  test.afterAll(async ({ request }) => {
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };
    while (pendingUsers.length > 0) {
      const id = pendingUsers.pop()!;
      const res = await request.delete(forceDeletePath('users', id), auth);
      expect(res.ok(), `teardown user (${res.status()})`).toBeTruthy();
    }
  });

  test('an Operator has no simulation section at all, not even a disabled placeholder', async ({
    page,
    request,
  }) => {
    const adminToken = await apiToken(request);
    const userRes = await request.post('/api/v1/users', {
      headers: { authorization: `Bearer ${adminToken}` },
      data: { username: 'e2e-sim-op', password: 'e2e-sim-op-pw-1', role: 'Operator' },
    });
    expect(userRes.ok(), `Operator seed (${userRes.status()})`).toBeTruthy();
    pendingUsers.push(((await userRes.json()) as { id: string }).id);

    await page.goto('/login');
    await page.getByLabel('아이디').fill('e2e-sim-op');
    await page.getByLabel('비밀번호', { exact: true }).fill('e2e-sim-op-pw-1');
    await page.getByRole('button', { name: '로그인', exact: true }).click();
    await page.waitForURL('**/fleet');

    const nav = page.locator('[data-nav="desktop"]');
    // Positive control: other sections are visible, otherwise a wrong selector would pass.
    await expect(nav.getByText(common.nav.section.operations, { exact: true })).toBeVisible();
    await expect(nav.getByText(common.nav.section.simulation, { exact: true })).toHaveCount(0);
    await expect(page.getByRole('link', { name: common.nav.orderSim, exact: true })).toHaveCount(0);

    // Entering by URL does not open it either: hiding a menu entry is not locking it.
    await stubOrderSim(page);
    await page.goto('/simulation/orders');
    await expect(page.getByText(sim.schedules.title, { exact: true })).toHaveCount(0);
  });
});

/**
 * Run bar controls.
 *
 * **Never touches the real simulator**: pressing stop here would leave later specs with
 * a stopped simulator, and a failed run would leave it that way. The stub sets the state;
 * this spec pins **what that state becomes on screen**.
 */
test('order sim run bar - connection and run state are separate chips and only the actions possible now are buttons', async ({
  page,
}) => {
  await stubOrderSim(page, { running: true });
  await page.goto('/simulation/orders');

  // Connection and run state are **different facts**; both are needed to tell dead from stopped.
  await expect(page.getByText(sim.conn.live, { exact: true })).toBeVisible();
  await expect(page.getByText(sim.runBar.running, { exact: true })).toBeVisible();
  // While running there is stop but no start: the available action reflects the current state.
  await expect(page.getByRole('button', { name: sim.runBar.stop, exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: sim.runBar.start, exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: sim.runBar.reset, exact: true })).toBeVisible();
});

test('order sim run bar - a stopped simulator says stopped and offers start', async ({
  page,
}) => {
  await stubOrderSim(page, { running: false });
  await page.goto('/simulation/orders');

  // Stopped is **not disconnected**: the connection chip stays live.
  await expect(page.getByText(sim.conn.live, { exact: true })).toBeVisible();
  await expect(page.getByText(sim.runBar.stopped, { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: sim.runBar.start, exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: sim.runBar.stop, exact: true })).toHaveCount(0);
});

/**
 * **The run bar is not where a simulator is turned on.** See ADR-070.
 *
 * A just-booted simulator looks like "stopped" but is a different state: a stopped one
 * has a scenario to resume, a fresh one has none. That is why the button stays
 * **disabled with a reason** instead of hidden: a missing button reads as "this page has
 * no such feature", while the truth is "nobody has started it yet", and the next move differs.
 */
test('order sim run bar - a simulator no solution has started locks start and says why', async ({
  page,
}) => {
  await stubOrderSim(page, { running: false, unstarted: true });
  await page.goto('/simulation/orders');

  // The connection is live: the process is up, nobody has started it.
  await expect(page.getByText(sim.conn.live, { exact: true })).toBeVisible();
  await expect(page.getByText(sim.runBar.stopped, { exact: true })).toBeVisible();

  const start = page.getByRole('button', { name: sim.runBar.start, exact: true });
  await expect(start).toBeVisible();
  await expect(start).toBeDisabled();

  // The reason is in the tooltip: a disabled control that does not say why looks broken.
  await start.hover({ force: true });
  await expect(page.getByText(sim.runBar.notStartedBySolution)).toBeVisible();

  // Reset stays usable: only the start action is locked.
  await expect(page.getByRole('button', { name: sim.runBar.reset, exact: true })).toBeEnabled();
});

/**
 * One Solution serves a simulator per running simulation solution: the screen picks the solution
 * and reads the simulator Solution names for it. The running list and the address are stubbed so
 * the suite needs no running simulation.
 */
async function stubRunningSims(
  page: Page,
  sims: { id: string; name: string }[],
  answer: { url: string | null } | 'refused' = { url: null },
) {
  await page.route(/\/api\/v1\/solutions\?/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        items: sims.map((s) => ({ ...s, lifecycle: 'draft', state: 'Running(Simulation)', map_id: 'm' })),
        page: 0,
        page_size: 100,
        total: sims.length,
      }),
    }),
  );
  await page.route(/\/api\/v1\/solutions\/[^/]+\/order-sim-console$/, (route) =>
    answer === 'refused'
      ? route.fulfill({
          status: 409,
          contentType: 'application/json',
          body: JSON.stringify({ code: 'conflict', message: 'the install carries a socket address' }),
        })
      : route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(answer) }),
  );
}

const SIM_A = { id: '0a000000-0000-4000-8000-00000000000a', name: 'e2e-sim-a' };
const SIM_B = { id: '0b000000-0000-4000-8000-00000000000b', name: 'e2e-sim-b' };

test('order sim picker - a simulator bound to another solution covers its numbers until that one is picked', async ({
  page,
}) => {
  await stubRunningSims(page, [SIM_A, SIM_B]);
  await stubOrderSim(page, { boundTo: SIM_B.id });
  await page.goto('/simulation/orders');

  // The first simulation is picked, but the simulator serves the other one.
  const cover = page.getByTestId('order-sim-bound-elsewhere');
  await expect(cover).toContainText(sim.picker.boundElsewhere);
  await expect(cover).toContainText(sim.picker.boundElsewhereName.replace('{{name}}', SIM_B.name));
  await expect(page.getByText(sim.schedules.title, { exact: true })).toHaveCount(0);

  const picker = page.getByRole('combobox', { name: sim.picker.pick });
  await picker.click();
  await page.getByRole('option', { name: SIM_B.name }).click();
  await expect(cover).toHaveCount(0);
  await expect(page.getByText(sim.schedules.title, { exact: true })).toBeVisible();
});

test('order sim picker - an address Solution cannot give is not replaced by the default', async ({ page }) => {
  await stubRunningSims(page, [SIM_A], 'refused');
  let read = 0;
  await page.route('**/state', (route) => {
    read += 1;
    return route.abort('connectionrefused');
  });
  await page.goto('/simulation/orders');

  await expect(page.getByText(sim.picker.consoleUnknown.replace('{{name}}', SIM_A.name))).toBeVisible();
  // The console's own simulator may be another solution's: it is never read in its place.
  expect(read).toBe(0);
});

test('order sim picker - a waiting simulation opens on its reservations, edited through the Solution API before the start', async ({
  page,
  request,
  cleanup,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const draftName = 'e2e-sim-waiting-draft';
  cleanup.track('solutions', draftName);
  await cleanup.reclaim();
  const solutions = (await (await request.get('/api/v1/solutions?page_size=1', auth)).json()) as {
    items: { map_id: string }[];
  };
  const draft = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: draftName, map_id: solutions.items[0].map_id },
  });
  expect(draft.status(), await draft.text()).toBe(201);
  const solutionId = ((await draft.json()) as { id: string }).id;

  // Listed as a draft that chose a simulator and is not running; no simulator is read for it.
  await page.route(/\/api\/v1\/solutions\?/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        items: [{ id: solutionId, name: draftName, lifecycle: 'draft', state: 'Created', map_id: 'm', sim_order_sw_instance_id: SIM_A.id }],
        page: 0,
        page_size: 100,
        total: 1,
      }),
    }),
  );
  let read = 0;
  await page.route('**/state', (route) => {
    read += 1;
    return route.abort('connectionrefused');
  });
  await page.goto('/simulation/orders');

  // Nothing runs, so the console's own simulator is shown until the waiting one is picked.
  const picker = page.getByRole('combobox', { name: sim.picker.pick });
  await picker.click();
  await page.getByRole('option', { name: draftName }).click();
  const idle = page.getByTestId('idle-reservations');
  await expect(idle.getByText(sim.schedules.empty.title)).toBeVisible();
  const readBefore = read;

  await idle.getByTestId('reservation-add').click();
  await page.getByLabel(sim.dialog.name).fill('e2e-대기편집');
  await page.getByLabel(sim.dialog.origin).fill('N-WH-N');
  await page.getByLabel(sim.dialog.destination).fill('N-SHIP');
  await page.getByLabel(sim.dialog.payload).fill('pallet');
  await page.getByLabel(sim.dialog.period).fill('300');
  await page.getByRole('button', { name: sim.dialog.add, exact: true }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(idle.getByText('e2e-대기편집')).toBeVisible();
  await expect(idle.getByText('N-WH-N → N-SHIP')).toBeVisible();
  // A waiting simulation has no simulator to read.
  expect(read).toBe(readBefore);

  const jobs = (await (
    await request.get(`/api/v1/simulation-jobs?filter[solution_id]=${solutionId}`, auth)
  ).json()) as { items: { id: string; active: boolean }[] };
  const active = jobs.items.find((j) => j.active);
  const rows = (await (await request.get(`/api/v1/simulation-jobs/${active!.id}/reservations`, auth)).json()) as {
    name: string;
  }[];
  expect(rows.map((r) => r.name)).toContain('e2e-대기편집');
});

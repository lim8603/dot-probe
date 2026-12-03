import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { apiToken } from './helpers';
import { orderSimSnapshot, stubOrderSim } from './orderSimStub';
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

/** Fills a picked-or-typed field through its typed entry, for a value its list does not hold. */
async function typeIn(page: Page, label: string, value: string) {
  await page.getByRole('combobox', { name: new RegExp(`^${label}`) }).click();
  await page.getByRole('option', { name: common.pickOrType.custom }).click();
  await page.getByLabel(common.pickOrType.customLabel.replace('{{label}}', label)).fill(value);
}

test('order sim - the reservation list shows totals, countdowns and paused rows together', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const list = page.getByTestId('reservation-list');
  await expect(list.getByText('북측 창고', { exact: true })).toBeVisible();

  // Totals = 3 reservations, **2 active** (paused excluded), 44 per hour (24 + 20), on the
  // "All reservations" line and in its properties. Counting a paused row would make "this much
  // goes out once started" false.
  await expect(list.locator('[data-reservation="__all"]')).toContainText('활성 2 / 3 · 시간당 44건');
  const properties = page.getByTestId('reservation-properties');
  await expect(properties).toContainText(`${sim.detail.reservations}3건`);
  await expect(properties).toContainText(`${sim.detail.perHour}44건`);

  // Inflow per destination: the load at a merge point is spread across rows and only shows when summed.
  await expect(properties).toContainText('N-SHIP 44/h');

  // Countdown is sim ms / rate (10x): 90,000 -> 9 s.
  const north = list.locator('[data-reservation="북측 창고"]');
  await expect(north).toContainText('00:09');
  // A row that will not publish again has no countdown; one ticking toward 0 reads as about to fire.
  const paused = list.locator('[data-reservation="회수 라인"]');
  await expect(paused).toContainText('—');

  // The search and the state chips narrow the list; "All reservations" stays on top.
  await list.getByRole('textbox', { name: sim.schedules.search }).fill('회수');
  await expect(north).toHaveCount(0);
  await expect(paused).toBeVisible();
  await list.getByRole('textbox', { name: sim.schedules.search }).fill('');
  await list.getByRole('button', { name: sim.schedules.filter.paused, exact: true }).click();
  await expect(north).toHaveCount(0);
  await expect(paused).toBeVisible();
  await expect(list.locator('[data-reservation="__all"]')).toBeVisible();
});

test('order sim - a picked reservation shows its properties and only its publications', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const detail = page.getByTestId('reservation-detail');
  const log = page.getByTestId('publication-log');
  // All reservations: every publication, with the reservation column.
  await expect(detail.getByRole('heading', { name: sim.schedules.all })).toBeVisible();
  await expect(log.getByRole('columnheader', { name: sim.recent.col.schedule })).toBeVisible();
  await expect(log.locator('[data-publication]')).toHaveCount(5);

  await page.getByTestId('reservation-list').locator('[data-reservation="북측 창고"]').click();
  await expect(detail.getByRole('heading', { name: '북측 창고' })).toBeVisible();
  await expect(page.getByTestId('reservation-properties')).toContainText('N-WH-N → N-SHIP');
  await expect(log.locator('[data-publication]')).toHaveCount(3);
  await expect(log.getByRole('columnheader', { name: sim.recent.col.schedule })).toHaveCount(0);
  await expect(log.locator('[data-publication="OSIM-000024"]')).toHaveCount(0);
});

test('order sim - all seven reconciliation cells are real values and a count filters the log', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const strip = page.getByTestId('order-sim-reconcile');
  // Cells without a contract are not rendered, so no `*` marker may appear.
  await expect(strip.getByText('*', { exact: true })).toHaveCount(0);
  await expect(strip.locator('[data-tally="published"]')).toHaveText(`${sim.reconcile.published}25`);
  // Failed is a real zero: `OrderFailed` is actually published.
  await expect(strip.locator('[data-tally="failed"]')).toHaveText(`${sim.reconcile.failed}0`);
  // Deadline exceeded is a separate cell from failed: the mission did not fail, the payload overran
  // its exposure window. Keeping them apart lets reconciliation point at the difference.
  await expect(strip.locator('[data-tally="deadline_exceeded"]')).toHaveText(`${sim.reconcile.deadline_exceeded}2`);

  // Unreachable differs from rejected: nobody judged the order.
  await expect(strip.getByText(/도달 실패 1건/)).toBeVisible();
  // Orphaned is a restart symptom, not a permanent cell: the line shows only when non-zero.
  await expect(strip.getByText(/재시작으로 잃은 주문 1건/)).toBeVisible();

  // Pressing "rejected" filters the log to rejections and opens their reasons; only reasons that
  // occurred get a chip.
  const log = page.getByTestId('publication-log');
  await strip.locator('[data-tally="rejected"]').click();
  await expect(strip.locator('[data-tally="rejected"]')).toHaveAttribute('aria-pressed', 'true');
  await expect(log.locator('[data-publication]')).toHaveCount(1);
  await expect(log.locator('[data-publication="OSIM-000022"]')).toBeVisible();
  await expect(page.getByRole('group', { name: sim.recent.reasonLabel })).toContainText(sim.reasons.destination_unavailable);
  await expect(page.getByRole('group', { name: sim.recent.reasonLabel })).not.toContainText(sim.reasons.position_unknown);
  // Pressing it again shows every publication.
  await strip.locator('[data-tally="rejected"]').click();
  await expect(log.locator('[data-publication]')).toHaveCount(5);
});

test('order sim - recent publications state the outcome in text (not by colour alone)', async ({ page }) => {
  await stubOrderSim(page);
  await page.goto('/simulation/orders');

  const recent = page.getByTestId('publication-log');
  await expect(recent.getByText('OSIM-000025')).toBeVisible();
  await expect(recent.locator('[data-publication="OSIM-000025"]')).toContainText(sim.result.processing);
  await expect(recent.locator('[data-publication="OSIM-000024"]')).toContainText(sim.result.completed);
  // If not-judged and rejected used the same text, reconciliation would lie.
  await expect(recent.locator('[data-publication="OSIM-000023"]')).toContainText(sim.result.unreachable);

  // Rejections carry the **reason** in text: drilling down from "rejected 3" to this row must show
  // why, not just point at it.
  await expect(recent.locator('[data-publication="OSIM-000022"]')).toContainText(sim.reasons.destination_unavailable);
  // Cancellations say **where the load is**: in a transfer, the payload's location decides the next move.
  await expect(recent.locator('[data-publication="OSIM-000021"]')).toContainText(sim.cancelKind.in_flight);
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
      body: JSON.stringify(orderSimSnapshot()),
    });
  });
  await page.goto('/simulation/orders');
  await expect(page.getByText(sim.conn.live, { exact: true })).toBeVisible();

  alive = false;
  await expect(page.getByText(sim.conn.stale, { exact: true })).toBeVisible();
  await expect(page.getByText(sim.conn.live, { exact: true })).toHaveCount(0);
  // The numbers stay: a cleared page is indistinguishable from "0 orders".
  await expect(page.getByTestId('reservation-list')).toContainText('북측 창고');
  await expect(page.getByTestId('order-sim-reconcile').locator('[data-tally="published"]')).toContainText('25');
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

    await expect(page.getByTestId('reservation-list').getByText('북측 창고')).toBeVisible();
    await expect(page.getByTestId('reservation-add')).toBeDisabled();
    // No row actions (pause/delete) nor edit either: disabled icons would read as clickable.
    await page.getByTestId('reservation-list').locator('[data-reservation="북측 창고"]').click();
    await expect(page.getByRole('button', { name: sim.detail.edit, exact: true })).toHaveCount(0);
    await expect(page.getByRole('button', { name: sim.schedules.pause.replace('{{name}}', '북측 창고') })).toHaveCount(0);
    const detail = page.getByTestId('reservation-detail');
    await expect(detail.getByRole('button', { name: sim.detail.pause, exact: true })).toHaveCount(0);
    await expect(detail.getByRole('button', { name: sim.detail.resume, exact: true })).toHaveCount(0);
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

    // A new row starts with nothing picked, and add waits for the required fields.
    await expect(page.getByRole('combobox', { name: new RegExp(`^${sim.dialog.origin}`) })).toContainText(common.crud.choose);
    await expect(page.getByRole('button', { name: sim.dialog.add, exact: true })).toBeDisabled();
    await page.getByLabel(sim.dialog.name).fill('e2e-편집표면');
    await typeIn(page, sim.dialog.origin, 'N-WH-N');
    await typeIn(page, sim.dialog.destination, 'N-SHIP');
    await typeIn(page, sim.dialog.payload, 'pallet');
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
  await expect(page.getByTestId('order-sim-run-state')).toHaveText(sim.runBar.runningAt.replace('{{rate}}', '10'));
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
  const idle = page.getByTestId('reservation-list');
  await expect(idle.getByText(sim.schedules.empty.title)).toBeVisible();
  const readBefore = read;

  await idle.getByTestId('reservation-add').click();
  await page.getByLabel(sim.dialog.name).fill('e2e-대기편집');
  await typeIn(page, sim.dialog.origin, 'N-WH-N');
  await typeIn(page, sim.dialog.destination, 'N-SHIP');
  await typeIn(page, sim.dialog.payload, 'pallet');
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
  const readRows = async () =>
    (await (await request.get(`/api/v1/simulation-jobs/${active!.id}/reservations`, auth)).json()) as {
      name: string;
      paused: boolean;
      period_secs: number;
    }[];
  expect((await readRows()).map((r) => r.name)).toContain('e2e-대기편집');

  // Pausing from the detail saves the row with only `paused` changed.
  const line = idle.locator('[data-reservation="e2e-대기편집"]');
  await line.click();
  await page.getByTestId('reservation-detail').getByRole('button', { name: sim.detail.pause, exact: true }).click();
  await expect(line).toContainText(sim.schedules.paused);
  await expect(page.getByTestId('reservation-detail').getByRole('button', { name: sim.detail.resume, exact: true })).toBeVisible();
  const saved = (await readRows()).find((r) => r.name === 'e2e-대기편집');
  expect(saved).toMatchObject({ paused: true, period_secs: 300 });
});

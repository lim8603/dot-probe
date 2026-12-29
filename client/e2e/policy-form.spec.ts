import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { APIRequestContext, Page } from '@playwright/test';
import { DOWN_FLEET_WS_URL, FLEET_WS_URL, apiToken, fleetRoute, refuseDownFleet } from './helpers';
import { expect, test } from './fixtures';

const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/solution.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/solution.json');
const words = ko.detail.policies;

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-headers': 'authorization, content-type',
  'access-control-allow-methods': 'GET, OPTIONS',
};

/**
 * The policy tab as a form against the real server: a draft's options are changed and saved as
 * what changed, a value the form can see is wrong never leaves it, the server's refusal lands
 * beside the option it names, and a running solution's fleet values are set beside the stored ones.
 */

async function seedDraft(request: APIRequestContext, name: string, policy: unknown) {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const list = (await (await request.get('/api/v1/solutions?page_size=1', auth)).json()) as { items: { map_id: string }[] };
  const res = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name, map_id: list.items[0].map_id, policy_json: policy },
  });
  expect(res.status(), await res.text()).toBe(201);
  const id = ((await res.json()) as { id: string }).id;
  const stored = async () =>
    ((await (await request.get(`/api/v1/solutions/${id}`, auth)).json()) as { policy_json: unknown }).policy_json;
  return { id, stored };
}

async function openPolicies(page: Page, id: string) {
  await page.goto(`/solutions/${id}`);
  await page.getByRole('tab', { name: ko.detail.tabs.policies }).click();
  await expect(page.getByTestId('policy-form')).toBeVisible();
}

const row = (page: Page, key: string) => page.locator(`[data-policy-row="${key}"]`);

async function choose(page: Page, key: string, word: string) {
  await row(page, key).getByRole('combobox').click();
  await page.getByRole('option', { name: word, exact: true }).click();
}

async function typeNumber(page: Page, key: string, value: string) {
  const field = page.getByTestId(`policy-${key}`);
  await field.fill(value);
  await field.press('Enter');
}

test('policy form - what to do with a wrong payload is picked and saved, its help beside it', async ({ page, request, cleanup }) => {
  const name = 'e2e-policy-mismatch';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id, stored } = await seedDraft(request, name, {});
  await openPolicies(page, id);
  const { on_mismatch: said } = words.options.payload_hold;
  await expect(row(page, 'payload_hold.on_mismatch')).toContainText(said.label);
  await expect(row(page, 'payload_hold.on_mismatch')).toContainText(said.values.wait);
  await row(page, 'payload_hold.on_mismatch').getByText(said.label).hover();
  await expect(page.getByRole('tooltip').filter({ hasText: said.hint })).toBeVisible();
  await page.getByTestId('detail-edit').click();
  await choose(page, 'payload_hold.on_mismatch', said.values.carry_on);
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  expect(await stored()).toEqual({ payload_hold: { on_mismatch: 'carry_on' } });
});

test('policy form - the put-away port is picked from the layout by name, and one a robot cannot use says so', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-policy-put-away';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id, stored } = await seedDraft(request, name, { payload_hold: { put_away_at: 'P-gone' } });
  const node = (at: string, x: number) => ({ id: at, position: { x, y: 0, theta: 0 }, constraints: [] });
  await page.route(`**/api/v1/solutions/${id}/overlay`, (route) =>
    route.fulfill({
      json: {
        solution_id: id,
        version: 1,
        data: {
          nodes: [node('N-1', 0), node('N-2', 5)],
          equipments: [{ id: 'E-1', label: 'Reject rack', equipment_type: 'rack', pose: { x: 0, y: 1, theta: 0 } }],
          ports: [
            { id: 'P-9', node_id: 'N-1', label: 'Reject 1', equip_id: 'E-1', direction: 'In' },
            { id: 'P-off', node_id: 'N-2', label: 'Reject 2', enabled: false },
          ],
        },
      },
    }),
  );
  await openPolicies(page, id);
  const port = 'payload_hold.put_away_at';
  const note = row(page, port).locator('[data-policy-note="port"]');
  await expect(row(page, port)).toContainText('P-gone');
  await expect(note).toHaveText(words.port.absent);
  // The help says that a robot that waits does not leave once the port is put right.
  await row(page, 'payload_hold.on_mismatch').getByText(words.options.payload_hold.on_mismatch.label).hover();
  await expect(page.getByRole('tooltip').filter({ hasText: '스스로 떠나지 않으니' })).toBeVisible();

  await page.getByTestId('detail-edit').click();
  const field = row(page, port).getByRole('combobox');
  await field.click();
  await page.getByRole('option', { name: words.noPort }).click();
  await expect(note).toHaveCount(0);
  await choose(page, 'payload_hold.on_mismatch', words.options.payload_hold.on_mismatch.values.put_away);
  await expect(note).toHaveText(words.port.unset);

  // Typing narrows by the equipment too; a port that is off is not offered.
  await field.click();
  await expect(page.getByRole('option')).toHaveCount(2);
  await field.fill('reject rack');
  await page.getByRole('option', { name: /Reject 1/ }).click();
  await expect(note).toHaveCount(0);
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  expect(await stored()).toEqual({ payload_hold: { on_mismatch: 'put_away', put_away_at: 'P-9' } });
  await expect(row(page, port)).toContainText('Reject 1');
});

test('policy form - a draft saves only what changed, and keeps a value it can see is wrong from leaving', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-policy-form';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id, stored } = await seedDraft(request, name, { charge: { low_soc: 0.25 } });
  await openPolicies(page, id);

  // Read: every option shows its value, the document's where it says and the default elsewhere.
  await expect(row(page, 'charge.low_soc')).toContainText('25 %');
  await expect(row(page, 'charge.target_soc')).toContainText('90 %');
  await expect(row(page, 'traffic.laden')).toContainText(words.options.traffic.laden.values.gives_way);

  await page.getByTestId('detail-edit').click();
  await choose(page, 'traffic.laden', words.options.traffic.laden.values.holds);
  // Charging from 95 % would never end below the 90 % it charges to.
  await typeNumber(page, 'charge.low_soc', '95');
  await page.getByTestId('edit-toggle-save').click();
  await expect(row(page, 'charge.low_soc').locator('[data-policy-note="invalid"]')).toHaveText(words.invalid.belowTarget);
  expect(await stored()).toEqual({ charge: { low_soc: 0.25 } });

  await typeNumber(page, 'charge.low_soc', '20');
  await expect(row(page, 'charge.low_soc').locator('[data-policy-note]')).toHaveCount(0);
  // The fold shows what Save will send: the document's own key and the change, nothing else.
  await page.getByRole('button', { name: words.raw }).click();
  await expect(page.getByTestId('policy-raw')).toContainText('"laden": "holds"');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  expect(await stored()).toEqual({ charge: { low_soc: 0.2 }, traffic: { laden: 'holds' } });
  await expect(row(page, 'traffic.laden')).toContainText(words.options.traffic.laden.values.holds);
});

test('policy form - how long an order waits for its next priority is asked only where waiting raises it', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-policy-waiting';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id, stored } = await seedDraft(request, name, {});
  await openPolicies(page, id);
  await expect(row(page, 'orders.waiting')).toContainText(words.options.orders.waiting.values.keep);
  await expect(row(page, 'orders.raise_after_s')).toHaveCount(0);

  await page.getByTestId('detail-edit').click();
  await choose(page, 'orders.waiting', words.options.orders.waiting.values.raise);
  await typeNumber(page, 'orders.raise_after_s', '90000');
  await page.getByTestId('edit-toggle-save').click();
  await expect(row(page, 'orders.raise_after_s').locator('[data-policy-note="invalid"]')).toHaveText(words.invalid.raiseSeconds);
  await typeNumber(page, 'orders.raise_after_s', '600');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  expect(await stored()).toEqual({ orders: { waiting: 'raise', raise_after_s: 600 } });
  await expect(row(page, 'orders.raise_after_s')).toContainText('600');
});

test('policy form - how many nodes ahead a way is let on is kept, from 1 to 10', async ({ page, request, cleanup }) => {
  const name = 'e2e-policy-release';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id, stored } = await seedDraft(request, name, { traffic: { laden: 'holds' } });
  await openPolicies(page, id);
  const nodes = row(page, 'traffic.release_nodes');
  await expect(nodes).toContainText('3 노드');

  await page.getByTestId('detail-edit').click();
  await typeNumber(page, 'traffic.release_nodes', '11');
  await page.getByTestId('edit-toggle-save').click();
  await expect(nodes.locator('[data-policy-note="invalid"]')).toHaveText(words.invalid.releaseNodes);
  expect(await stored()).toEqual({ traffic: { laden: 'holds' } });
  await typeNumber(page, 'traffic.release_nodes', '5');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  expect(await stored()).toEqual({ traffic: { laden: 'holds', release_nodes: 5 } });

  await openPolicies(page, id);
  await expect(nodes).toContainText('5 노드');
});

test('policy form - an urgent order cuts a charge short only above the charge start', async ({ page, request, cleanup }) => {
  const name = 'e2e-policy-urgent';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id, stored } = await seedDraft(request, name, {});
  await openPolicies(page, id);
  const soc = row(page, 'charge.release_for_urgent_soc');
  await expect(soc).toHaveCount(0);

  await page.getByTestId('detail-edit').click();
  await choose(page, 'charge.release_for_urgent', words.options.charge.release_for_urgent.values.high);
  await typeNumber(page, 'charge.release_for_urgent_soc', '30');
  await page.getByTestId('edit-toggle-save').click();
  await expect(soc.locator('[data-policy-note="invalid"]')).toHaveText(words.invalid.aboveStart);
  await typeNumber(page, 'charge.release_for_urgent_soc', '40');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('edit-toggle-bar')).toHaveCount(0);
  expect(await stored()).toEqual({ charge: { release_for_urgent: 'high', release_for_urgent_soc: 0.4 } });
  await expect(soc).toContainText('40 %');
});

test('policy form - a refusal naming an option is shown beside that option, on the policy tab', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-policy-refusal';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id } = await seedDraft(request, name, {});
  // The server's wording, as its policy contract refuses a value out of range.
  await page.route(new RegExp(`/api/v1/solutions/${id}$`), (route) =>
    route.request().method() === 'PUT'
      ? route.fulfill({
          status: 422,
          contentType: 'application/json',
          body: JSON.stringify({
            error: 'policy_json: charge.target_soc must be between 0 and 1, got 2',
            reason_code: 'solution.policy_out_of_range',
            reason_params: { key: 'charge.target_soc' },
          }),
        })
      : route.fallback(),
  );
  await openPolicies(page, id);
  await page.getByTestId('detail-edit').click();
  await choose(page, 'order_targets', words.options.order_targets.values.id);
  // Saved from another tab, the refusal still brings the policy tab forward.
  await page.getByRole('tab', { name: ko.detail.tabs.robots }).click();
  await page.getByTestId('edit-toggle-save').click();
  await expect(row(page, 'charge.target_soc').locator('[data-policy-note="invalid"]')).toHaveText(words.invalid.range);
  await expect(page.getByTestId('edit-toggle-bar')).toBeVisible();
});

/** Serves the solution as running on the fleet at `urls` (main first), and the e2e fleet's applied policy. */
async function runningOnFleet(
  page: Page,
  id: string,
  applied: Record<string, unknown>,
  urls: readonly string[] = [FLEET_WS_URL],
) {
  await page.route(new RegExp(`/api/v1/solutions/${id}$`), async (route) => {
    if (route.request().method() !== 'GET') return route.fallback();
    const response = await route.fetch();
    const body = (await response.json()) as Record<string, unknown>;
    return route.fulfill({ response, json: { ...body, state: 'RunningSimulation' } });
  });
  await page.route(new RegExp(`/api/v1/solutions/${id}/fleet-console$`), (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ urls }) }),
  );
  await page.route(fleetRoute('policy/applied$'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(applied) });
  });
}

const FULL_DEFAULTS = {
  payload_hold: { min_grade: 'L2', exception_report: 'silent', on_stop: 'inherit', on_cancel: 'refuse_continue' },
  order_targets: 'auto',
  charge: { when_done: 'wait_node', low_soc: 0.3, target_soc: 0.9, release_for_work_soc: 0.8 },
  work: { when_done: 'wait_node' },
  traffic: { reroute_after_s: 0, laden: 'gives_way', give_way_to: 'free_node' },
  stop: { unstarted: 'cancel' },
  restart: { quarantine: 'on' },
};

/** The fleet's default route cost: by time, with the congestion weights. */
const ROUTE_COST = {
  by_time: true,
  pivots: { cruise_mm_s: 1500, turn_ms_per_rad: 1260, stop_ms: 2680 },
  steers: { cruise_mm_s: 1500, turn_ms_per_rad: 107, stop_ms: 1140 },
  busy: {
    every_ms: 3000,
    standing_ms: 5000,
    following_ms: 1000,
    opposing_ms: 20000,
    bound_ms: 500,
    zone_turn_ms: 8000,
    cap_ms: 60000,
  },
};

test('policy form - a running solution sets the fleet values beside its own where they differ', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-policy-applied';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id } = await seedDraft(request, name, { traffic: { laden: 'holds' } });
  await runningOnFleet(page, id, {
    applied_at_ms: Date.UTC(2026, 10, 22, 4, 0),
    // This boot ran by the handover before, which had quarantine off.
    boot_quarantine: { on: false, from: 'policy' },
    ignored: ['aging'],
    // The fleet runs on the defaults: the solution's laden setting has not reached it.
    policy: FULL_DEFAULTS,
    route_cost: ROUTE_COST,
    solution: id,
    stop_unstarted: 'cancel',
  });
  await openPolicies(page, id);

  await expect(page.locator('[data-policy-status="applied"]')).toBeVisible();
  await expect(page.locator('[data-policy-status="ignored"]')).toContainText('aging');
  await expect(row(page, 'traffic.laden').locator('[data-policy-note="applied"]')).toContainText(
    words.options.traffic.laden.values.gives_way,
  );
  // Where both say the same, nothing is added under the row.
  await expect(row(page, 'charge.low_soc').locator('[data-policy-note]')).toHaveCount(0);
  // The fleet holds quarantine on now, but this boot decided off from the policy before, and says so.
  const bootNote = row(page, 'restart.quarantine').locator('[data-policy-note="boot"]');
  await expect(bootNote).toContainText(words.options.restart.quarantine.values.off);
  await expect(bootNote).toContainText(words.bootFrom.policy);
  await expect(row(page, 'restart.quarantine').locator('[data-policy-note="applied"]')).toHaveCount(0);

  // The deployment's route cost reads beside the policy; the congestion weights fold until opened.
  const routeCost = page.locator('[data-policy-group="routeCost"]');
  await expect(routeCost.locator('[data-route-cost-row="by"]')).toContainText(words.routeCost.by.values.time);
  await expect(routeCost.locator('[data-route-cost-row="pivots"]')).toContainText('1.5 m/s');
  await expect(routeCost.locator('[data-route-cost-row="pivots"]')).toContainText('2.68');
  await expect(routeCost.locator('[data-route-cost-row="cap_ms"]')).toHaveCount(0);
  await routeCost.getByRole('button', { name: words.routeCost.busy.title }).click();
  await expect(routeCost.locator('[data-route-cost-row="cap_ms"]')).toContainText('60');
  // Read only: nothing there takes input.
  await expect(routeCost.locator('input')).toHaveCount(0);
});

test('policy form - with the main fleet down, the backup that took over is compared', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-policy-backup';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id } = await seedDraft(request, name, { traffic: { laden: 'holds' } });
  await refuseDownFleet(page);
  await runningOnFleet(
    page,
    id,
    {
      applied_at_ms: Date.UTC(2026, 10, 22, 4, 0),
      ignored: [],
      policy: FULL_DEFAULTS,
      route_cost: ROUTE_COST,
      solution: id,
      stop_unstarted: 'cancel',
    },
    [DOWN_FLEET_WS_URL, FLEET_WS_URL],
  );
  await openPolicies(page, id);

  await expect(page.locator('[data-policy-status="applied"]')).toBeVisible();
  await expect(row(page, 'traffic.laden').locator('[data-policy-note="applied"]')).toContainText(
    words.options.traffic.laden.values.gives_way,
  );
});

test('policy form - a fleet running another solution is not compared', async ({ page, request, cleanup }) => {
  const name = 'e2e-policy-other';
  cleanup.track('solutions', name);
  await cleanup.reclaim();
  const { id } = await seedDraft(request, name, { traffic: { laden: 'holds' } });
  await runningOnFleet(page, id, {
    applied_at_ms: null,
    ignored: [],
    policy: FULL_DEFAULTS,
    route_cost: ROUTE_COST,
    solution: 'ffffffff-ffff-4fff-8fff-ffffffffffff',
    stop_unstarted: 'cancel',
  });
  await openPolicies(page, id);

  await expect(page.locator('[data-policy-status="other"]')).toHaveText(words.appliedOther);
  await expect(page.locator('[data-policy-note]')).toHaveCount(0);
  await expect(page.locator('[data-policy-group="routeCost"]')).toHaveCount(0);
});

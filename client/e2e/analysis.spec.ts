import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { DOWN_FLEET_WS_URL, FLEET_WS_URL, fleetRoute, refuseDownFleet } from './helpers';
import { expect, test } from './fixtures';

const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/fleet.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/fleet.json');

const CORS = {
  'access-control-allow-origin': '*',
  'access-control-allow-headers': 'authorization',
  'access-control-allow-methods': 'GET, OPTIONS',
};

/** This week's tally, and the doubled window that holds the week before too. */
const TALLIES: Record<number, unknown> = {
  7: {
    days: 7,
    acts: [
      { act: 'resumed', cause: 'task_failed', count: 4 },
      { act: 'settled', cause: 'task_failed', count: 6 },
      { act: 'resumed', cause: 'emergency_stop', count: 2 },
    ],
    endings: [
      { state: 'completed', orders: 120 },
      { state: 'failed', end_reason: 'task_failed', payload: 'on_robot', orders: 11 },
      { state: 'cancelled', end_reason: 'operator_cancel', cancel_kind: 'in_flight', payload: 'origin', orders: 4 },
    ],
  },
  14: {
    days: 14,
    acts: [
      { act: 'resumed', cause: 'task_failed', count: 5 },
      { act: 'settled', cause: 'task_failed', count: 12 },
      { act: 'resumed', cause: 'emergency_stop', count: 2 },
      { act: 'settled', cause: 'circuit_breaker', count: 3 },
    ],
    endings: [
      { state: 'completed', orders: 250 },
      { state: 'failed', end_reason: 'task_failed', payload: 'on_robot', orders: 15 },
      { state: 'cancelled', end_reason: 'operator_cancel', cancel_kind: 'in_flight', payload: 'origin', orders: 4 },
    ],
  },
};

/**
 * Answers the fleet's order endings by window, its record held since `heldSince` (epoch ms, from the
 * start of time by default); records the windows asked.
 */
async function mockEndings(page: Page, status = 200, heldSince = 0, tallies = TALLIES): Promise<number[]> {
  const asked: number[] = [];
  await page.route(fleetRoute('orders/endings'), (route) => {
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS });
    const days = Number(new URL(route.request().url()).searchParams.get('days'));
    asked.push(days);
    if (status !== 200) return route.fulfill({ status, headers: CORS, json: { error: 'ledger off', reason_code: 'fleet.ledger_not_reached' } });
    const body = { held_since_ms: heldSince, ...(tallies[days] ?? { days, acts: [], endings: [] }) };
    return route.fulfill({ status: 200, headers: CORS, contentType: 'application/json', body: JSON.stringify(body) });
  });
  return asked;
}

const card = (page: Page, id: string) => page.locator(`[data-analysis-card="${id}"]`);
const row = (page: Page, id: string, key: string) => card(page, id).locator(`[data-analysis-row="${key}"]`);

test('analysis - people stepping in and unfinished orders count by cause, beside the week before', async ({ page }) => {
  const asked = await mockEndings(page);
  await page.goto('/analysis');

  const acts = card(page, 'acts');
  await expect(acts.getByRole('heading', { name: ko.analysis.acts.title })).toBeVisible();
  // task_failed: 10 this week, 17 − 10 = 7 the week before.
  const failed = row(page, 'acts', 'task_failed');
  await expect(failed).toContainText(ko.held.causes.task_failed);
  await expect(failed.locator('td').nth(5)).toHaveText('10');
  await expect(failed.locator('td').nth(6)).toHaveText('7');
  await expect(failed.locator('[data-analysis-change]')).toHaveText('+3');
  // A cause seen only the week before keeps a row, so its going away shows.
  await expect(row(page, 'acts', 'circuit_breaker').locator('[data-analysis-change]')).toHaveText('−3');
  await expect(card(page, 'acts').locator('[data-analysis-row]').first()).toHaveAttribute('data-analysis-row', 'task_failed');

  const unfinished = card(page, 'unfinished');
  await expect(unfinished.locator('[data-analysis-totals]')).toHaveText(
    ko.analysis.unfinished.totals.replace('{{completed}}', '120').replace('{{unfinished}}', '15'),
  );
  await expect(row(page, 'unfinished', 'task_failed').locator('[data-analysis-change]')).toHaveText('+7');
  await expect(row(page, 'unfinished', 'operator_cancel')).toContainText(ko.held.causes.operator_cancel);
  // Where the payloads were left, in the held list's words: the ones on a robot are to be found.
  const aboard = row(page, 'payload', 'on_robot');
  await expect(aboard).toContainText(ko.held.places.on_robot);
  await expect(aboard.locator('[data-analysis-change]')).toHaveText('+7');
  await expect(row(page, 'payload', 'origin')).toContainText(ko.held.places.origin);
  expect(asked).toEqual(expect.arrayContaining([7, 14]));

  // Another period asks its own window and the one twice as long.
  await page.getByRole('button', { name: ko.analysis.days.replace('{{count}}', '30') }).click();
  await expect.poll(() => asked).toEqual(expect.arrayContaining([30, 60]));
  await expect(card(page, 'acts')).toContainText(ko.analysis.acts.empty);
});

test('analysis - an order refused at intake counts apart, and a state without a column of its own still adds up', async ({
  page,
}) => {
  await mockEndings(page, 200, 0, {
    7: {
      days: 7,
      acts: [],
      endings: [
        { state: 'completed', orders: 42 },
        { state: 'failed', orders: 2 },
        { state: 'rejected', orders: 1 },
        { state: 'superseded', payload: 'origin', orders: 3 },
      ],
    },
  });
  await page.goto('/analysis');

  const totals = ko.analysis.unfinished.totals.replace('{{completed}}', '42').replace('{{unfinished}}', '5');
  const rejected = ko.analysis.unfinished.rejected.replace('{{rejected}}', '1');
  await expect(card(page, 'unfinished').locator('[data-analysis-totals]')).toHaveText(`${totals} · ${rejected}`);
  await expect(card(page, 'unfinished')).toContainText(ko.analysis.other);
  // Failed, partly done, cancelled, deadline exceeded, other, this period.
  const numbers = async (id: string, key: string) =>
    (await row(page, id, key).locator('td').allTextContents()).slice(1, 7).map(Number);
  expect(await numbers('unfinished', '')).toEqual([2, 0, 0, 0, 3, 5]);
  expect(await numbers('payload', '')).toEqual([2, 0, 0, 0, 0, 2]);
  expect(await numbers('payload', 'origin')).toEqual([0, 0, 0, 0, 3, 3]);
});

test('analysis - with the main fleet down, the backup that took over is counted', async ({ page }) => {
  await refuseDownFleet(page);
  await page.route(/\/api\/v1\/solutions\/[^/]+\/fleet-console$/, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ urls: [DOWN_FLEET_WS_URL, FLEET_WS_URL] }),
    }),
  );
  const asked = await mockEndings(page);
  await page.goto('/analysis');

  const failed = row(page, 'acts', 'task_failed');
  await expect(failed.locator('td').nth(5)).toHaveText('10');
  await expect(failed.locator('[data-analysis-change]')).toHaveText('+3');
  await expect(row(page, 'unfinished', 'task_failed').locator('[data-analysis-change]')).toHaveText('+7');
  expect(asked).toEqual(expect.arrayContaining([7, 14]));
});

test('analysis - a record that begins inside the week before is not compared against', async ({ page }) => {
  // A seven-day retention: the fourteen-day window counts the week before's orders as none.
  const heldSince = Date.now() - 7 * 86_400_000;
  await mockEndings(page, 200, heldSince);
  await page.goto('/analysis');

  const failed = row(page, 'acts', 'task_failed');
  await expect(failed.locator('td').nth(5)).toHaveText('10');
  await expect(failed.locator('td').nth(6)).toHaveText('—');
  await expect(failed.locator('[data-analysis-change]')).toHaveText('—');
  await expect(row(page, 'unfinished', 'task_failed').locator('[data-analysis-change]')).toHaveText('—');
  // A cause seen only in the uncovered week gets no row of its own.
  await expect(row(page, 'acts', 'circuit_breaker')).toHaveCount(0);
  // The console writes local `YYYY-MM-DD HH:mm`; the browser runs in the host's time zone.
  const at = new Date(heldSince);
  const pad = (n: number) => String(n).padStart(2, '0');
  const since = `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())} ${pad(at.getHours())}:${pad(at.getMinutes())}`;
  await expect(page.locator('[data-analysis-held]')).toHaveText(ko.analysis.heldFrom.replace('{{since}}', since));
});

test('analysis - an order record that is off says so instead of empty cards', async ({ page }) => {
  await mockEndings(page, 503);
  await page.goto('/analysis');
  await expect(page.getByText(ko.analysis.ledgerOff)).toBeVisible();
  await expect(page.locator('[data-analysis-card]')).toHaveCount(0);
});

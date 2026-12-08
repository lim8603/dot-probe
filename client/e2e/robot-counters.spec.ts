import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * A robot's lifetime counters, read from the instance list. No fleet runs in e2e, so the counters
 * read is answered here; what the server really answers for a robot that never reported is the
 * first test, which does not intercept it.
 */

const COUNTERS = /\/robot-instances\/[^/]+\/counters$/;

const value = (item: string, unit: string, n: number, source = 'robot_server') => ({ item, unit, value: n, source });

const REPORTED = {
  robot_instance_id: '00000000-0000-0000-0000-000000000001',
  serial_number: SEED.robotSerial,
  reported: {
    seq: 7,
    kind: 'report',
    taken_ms: 1_790_000_000_000,
    received_at: '2026-12-08T01:00:00Z',
    fleet_received_at: '2026-12-08T01:00:00Z',
  },
  chain: 'verified',
  robot: [
    value('pc_on_s', 's', 3_600_000, 'host_clock'),
    value('pc_on_boot_base_s', 's', 10, 'host_clock'),
    value('odometer_m', 'm', 12_345, 'commanded_velocity'),
    value('tasks_done', 'count', 42, 'fleet_link'),
    value('charges', 'count', 3, 'bms_current'),
  ],
  parts: [{ name: 'brake', serial: null, values: [value('engagements', 'count', 120, 'brake_telemetry')] }],
};

async function openCounters(page: Page) {
  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(SEED.robotModel);
  await rowByName(page, SEED.robotModel).getByRole('gridcell', { name: SEED.robotModel }).click();
  await page.getByRole('tab', { name: /^개체/ }).click();
  await rowByName(page, SEED.robotSerial).getByRole('button', { name: '누적 기록' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('heading', { name: `누적 기록 · ${SEED.robotSerial}` })).toBeVisible();
  return dialog;
}

test('robot counters - a robot that never reported says so rather than reading zero', async ({ page }) => {
  const dialog = await openCounters(page);
  await expect(dialog.getByText('이 로봇에서 받은 누적 기록이 없습니다.')).toBeVisible();
  await expect(dialog.locator('[data-testid^="counter-"]')).toHaveCount(0);
});

test('robot counters - values read in their units, by group and part', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) }));
  const dialog = await openCounters(page);

  await expect(dialog.getByTestId('counter-pc_on_s')).toContainText('1,000시간 0분');
  await expect(dialog.getByTestId('counter-odometer_m')).toContainText('12.3 km');
  await expect(dialog.getByTestId('counter-tasks_done')).toContainText('42건');
  await expect(dialog.getByRole('region', { name: 'brake' }).getByTestId('counter-engagements')).toContainText('120회');
  await expect(dialog.getByTestId('counter-pc_on_boot_base_s')).toHaveCount(0);
  await expect(dialog.getByTestId('counters-chain')).toContainText('기록 대조됨');
  // The whole record reads without scrolling on the smaller screen.
  await page.setViewportSize({ width: 1280, height: 720 });
  const scrolls = await dialog.locator('.MuiDialogContent-root').evaluate((el) => el.scrollHeight > el.clientHeight + 1);
  expect(scrolls).toBe(false);
});

test('robot counters - records that disagree are called out with the reason', async ({ page }) => {
  await page.route(COUNTERS, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ ...REPORTED, chain: 'mismatch', mismatch_reason: 'decreased' }),
    }),
  );
  const dialog = await openCounters(page);
  await expect(dialog.getByTestId('counters-mismatch')).toContainText('누적값이 줄었습니다');
});

test('robot counters - a failed read says so and a retry reads again', async ({ page }) => {
  let fail = true;
  await page.route(COUNTERS, (route) =>
    fail
      ? route.fulfill({ status: 502, body: '' })
      : route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) }),
  );
  const dialog = await openCounters(page);
  await expect(dialog.getByTestId('counters-failed')).toContainText('502');

  fail = false;
  await dialog.getByTestId('counters-failed').getByRole('button').click();
  await expect(dialog.getByTestId('counter-tasks_done')).toBeVisible();
});

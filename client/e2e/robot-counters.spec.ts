import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { DEVELOPER_PASS, DEVELOPER_USER, loginAs, rowByName } from './helpers';
import { developerToken } from './software';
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
  await expect(dialog.getByRole('region', { name: '브레이크' }).getByTestId('counter-engagements')).toContainText('120회');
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

const REPLACE = /\/robot-instances\/[^/]+\/counters\/part-replacements$/;
const BASELINE = /\/robot-instances\/[^/]+\/counters\/baseline$/;
const AFTER = { ...REPORTED, parts: [{ name: 'brake', serial: 'BRK-2', values: [value('engagements', 'count', 0, 'brake_telemetry')] }] };

/**
 * A part replacement is recorded from the counters: the robot's answer replaces what is shown, and a
 * refused try is sent again under the same request id, so the robot records it once.
 */
test('robot counters - a part replacement is recorded, and a retry carries the same request id', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) }));
  const sent: Array<Record<string, unknown>> = [];
  await page.route(REPLACE, (route) => {
    sent.push(route.request().postDataJSON() as Record<string, unknown>);
    return sent.length === 1
      ? route.fulfill({
          status: 409,
          contentType: 'application/json',
          body: JSON.stringify({ error: 'not connected', reason_code: 'robot_counters_not_connected', retry_after_secs: 5 }),
        })
      : route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(AFTER) });
  });
  const dialog = await openCounters(page);
  // The administrator of the e2e login records replacements but does not set the factory baseline.
  await expect(dialog.getByTestId('counters-baseline')).toHaveCount(0);
  await dialog.getByTestId('counters-replace').click();

  const write = page.getByTestId('counters-replace-dialog');
  // The robot reports one part, so it is already picked.
  await expect(write.getByRole('combobox', { name: '교체한 부품' })).toHaveValue('브레이크');
  await write.getByLabel('새 부품 시리얼(있으면)').fill('BRK-2');
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-failed')).toHaveText('로봇과 연결되어 있지 않습니다. 5초 뒤 다시 시도하세요.');
  await expect(write.getByTestId('counters-write-submit')).toHaveText('다시 시도');
  await write.getByTestId('counters-write-submit').click();

  await expect(write).toBeHidden();
  await expect(dialog.getByTestId('counters-write-done')).toHaveText('브레이크 교체를 기록했습니다.');
  await expect(dialog.getByRole('region', { name: '브레이크 · BRK-2' }).getByTestId('counter-engagements')).toContainText('0회');
  expect(sent).toHaveLength(2);
  expect(sent[0]).toMatchObject({ part: 'brake', serial: 'BRK-2' });
  expect(sent[0].request_id).toMatch(/^[0-9a-f-]{36}$/);
  expect(sent[1].request_id).toBe(sent[0].request_id);
});

test.describe('robot counters - factory baseline', () => {
  test.use({ storageState: { cookies: [], origins: [] } });

  test('only the top rung sets it, from the same window', async ({ page, request }) => {
    test.skip((await developerToken(request)) === null, 'DB without the bootstrap developer account');
    await loginAs(page, DEVELOPER_USER, DEVELOPER_PASS);
    await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) }));
    const sent: unknown[] = [];
    await page.route(BASELINE, (route) => {
      sent.push(route.request().postDataJSON());
      return route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) });
    });
    const dialog = await openCounters(page);
    await dialog.getByTestId('counters-baseline').click();
    const write = page.getByTestId('counters-baseline-dialog');
    await expect(write).toContainText('되돌릴 수 없습니다');
    await write.getByTestId('counters-write-submit').click();
    await expect(dialog.getByTestId('counters-write-done')).toHaveText('출고 기준점을 기록했습니다.');
    expect(sent).toEqual([{ request_id: expect.stringMatching(/^[0-9a-f-]{36}$/) }]);
  });
});

import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { DEVELOPER_PASS, DEVELOPER_USER, loginAs, rowByName } from './helpers';
import { developerToken } from './software';
import { SEED, SIM_SERIALS } from './seed-data';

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
  restorable: false,
  restore_blocked: null,
  previous_restore_unknown: false,
  unknown_restores: 0,
  overlapped_restores: [],
};

async function openCounters(page: Page, serial: string = SEED.robotSerial) {
  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(SEED.robotModel);
  await rowByName(page, SEED.robotModel).getByRole('gridcell', { name: SEED.robotModel }).click();
  await page.getByRole('tab', { name: /^개체/ }).click();
  await rowByName(page, serial).getByRole('button', { name: '누적 기록' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('heading', { name: `누적 기록 · ${serial}` })).toBeVisible();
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

/**
 * A robot whose first row was refused has no counters yet, but the refusal is still said: a robot
 * on software too old to sign its rows reads as one to update, not as one that never reported.
 */
test('robot counters - a robot refused from its first row says why, not only that none came', async ({ page }) => {
  const refused = { ...REPORTED, reported: false, chain: 'mismatch', mismatch_reason: 'identity_missing', robot: [], parts: [] };
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(refused) }));
  const dialog = await openCounters(page);
  await expect(dialog.getByTestId('counters-mismatch')).toContainText('먼저 로봇 소프트웨어를 업데이트하세요');
  await expect(dialog.getByText('이 로봇에서 받은 누적 기록이 없습니다.')).toBeVisible();
});

/**
 * A chain that cannot be checked any more says why in plain view: the reports missing were written
 * by a controller other than the one connected now, so they cannot be asked of the robot. A reason
 * this console does not know reads as the server named it, and as nothing more.
 */
test('robot counters - an unchecked chain that cannot be completed says why', async ({ page }) => {
  let reason = 'controller_replaced';
  await page.route(COUNTERS, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ ...REPORTED, chain: 'unverified', unverified_reason: reason }),
    }),
  );
  const dialog = await openCounters(page);
  await expect(dialog.getByTestId('counters-chain')).toContainText('대조하지 못함');
  await expect(dialog.getByTestId('counters-unverified-reason')).toContainText('다시 물을 수 없습니다');
  await page.keyboard.press('Escape');

  reason = 'something_new';
  const again = await openCounters(page);
  await expect(again.getByTestId('counters-unverified-reason')).toHaveText('something_new');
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
  await expect(write.getByTestId('counters-write-failed')).toContainText('로봇과 연결되어 있지 않습니다. 5초 뒤 다시 시도하세요.');
  await expect(write.getByTestId('counters-write-submit')).toHaveText('다시 시도');
  // The robot may have taken it, so the input stays as sent.
  await expect(write.getByTestId('counters-write-unknown')).toBeVisible();
  await expect(write.getByLabel('새 부품 시리얼(있으면)')).toBeDisabled();
  await write.getByTestId('counters-write-submit').click();

  await expect(write).toBeHidden();
  await expect(dialog.getByTestId('counters-write-done')).toHaveText('브레이크 교체를 기록했습니다.');
  await expect(dialog.getByRole('region', { name: '브레이크 · BRK-2' }).getByTestId('counter-engagements')).toContainText('0회');
  expect(sent).toHaveLength(2);
  expect(sent[0]).toMatchObject({ part: 'brake', serial: 'BRK-2' });
  expect(sent[0].request_id).toMatch(/^[0-9a-f-]{36}$/);
  expect(sent[1].request_id).toBe(sent[0].request_id);
});

/**
 * After a failure that may have reached the robot, changing the input is a deliberate step that
 * starts another request; a refusal that surely did not leaves the input open as it was.
 */
test('robot counters - a new request after an unknown outcome is a deliberate step', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) }));
  const sent: Array<Record<string, unknown>> = [];
  const refusals = ['robot_counters_failed', 'robot_counters_unsupported'];
  await page.route(REPLACE, (route) => {
    sent.push(route.request().postDataJSON() as Record<string, unknown>);
    const code = refusals[sent.length - 1];
    return code
      ? route.fulfill({ status: 409, contentType: 'application/json', body: JSON.stringify({ error: code, reason_code: code }) })
      : route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(AFTER) });
  });
  const dialog = await openCounters(page);
  await dialog.getByTestId('counters-replace').click();
  const write = page.getByTestId('counters-replace-dialog');
  const serial = write.getByLabel('새 부품 시리얼(있으면)');
  await serial.fill('BRK-2');
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-failed')).toContainText('로봇이 기록하지 못했습니다.');
  await expect(serial).toBeDisabled();

  await write.getByTestId('counters-write-new-request').click();
  await expect(serial).toBeEnabled();
  await expect(write.getByTestId('counters-write-failed')).toBeHidden();
  await serial.fill('BRK-3');
  await write.getByTestId('counters-write-submit').click();
  // Surely not applied: the input stays open and no new request is offered.
  await expect(write.getByTestId('counters-write-failed')).toHaveText(
    '이 로봇의 소프트웨어는 이 기록을 지원하지 않습니다. 먼저 소프트웨어를 업데이트하세요.',
  );
  await expect(serial).toBeEnabled();
  await expect(write.getByTestId('counters-write-new-request')).toHaveCount(0);
  await write.getByTestId('counters-write-submit').click();
  await expect(dialog.getByTestId('counters-write-done')).toBeVisible();

  expect(sent.map((s) => s.serial)).toEqual(['BRK-2', 'BRK-3', 'BRK-3']);
  expect(sent[1].request_id).not.toBe(sent[0].request_id);
  expect(sent[2].request_id).toBe(sent[1].request_id);
});

/** Closing the window on an unknown outcome does not lose the request: reopening sends it again. */
test('robot counters - a write of unknown outcome is held across closing its window', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) }));
  const sent: Array<Record<string, unknown>> = [];
  await page.route(REPLACE, (route) => {
    sent.push(route.request().postDataJSON() as Record<string, unknown>);
    return sent.length === 1
      ? route.fulfill({ status: 502, contentType: 'application/json', body: JSON.stringify({ error: 'bad gateway' }) })
      : route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(AFTER) });
  });
  let dialog = await openCounters(page);
  await dialog.getByTestId('counters-replace').click();
  let write = page.getByTestId('counters-replace-dialog');
  await write.getByLabel('새 부품 시리얼(있으면)').fill('BRK-2');
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-unknown')).toBeVisible();
  await write.getByRole('button', { name: '취소' }).click();
  await dialog.getByRole('button', { name: '닫기' }).click();

  dialog = await openCounters(page);
  await dialog.getByTestId('counters-replace').click();
  write = page.getByTestId('counters-replace-dialog');
  await expect(write.getByLabel('새 부품 시리얼(있으면)')).toHaveValue('BRK-2');
  await expect(write.getByLabel('새 부품 시리얼(있으면)')).toBeDisabled();
  await expect(write.getByTestId('counters-write-unknown')).toBeVisible();
  await expect(write.getByTestId('counters-write-submit')).toHaveText('다시 시도');
  await write.getByTestId('counters-write-submit').click();
  await expect(dialog.getByTestId('counters-write-done')).toBeVisible();

  expect(sent).toHaveLength(2);
  expect(sent[1]).toEqual(sent[0]);
  // Answered: the next window starts a new request.
  await dialog.getByTestId('counters-replace').click();
  await expect(page.getByTestId('counters-replace-dialog').getByLabel('새 부품 시리얼(있으면)')).toBeEnabled();
});

/** A page reloaded while the answer is awaited comes back to the request, for that robot only. */
test('robot counters - a write sent before a reload is held to its request', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) }));
  const sent: Array<Record<string, unknown>> = [];
  let answer = false;
  await page.route(REPLACE, (route) => {
    sent.push(route.request().postDataJSON() as Record<string, unknown>);
    // The first try reaches the server but its answer never comes back before the reload.
    return answer ? route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(AFTER) }) : undefined;
  });
  let dialog = await openCounters(page);
  await dialog.getByTestId('counters-replace').click();
  let write = page.getByTestId('counters-replace-dialog');
  await write.getByLabel('새 부품 시리얼(있으면)').fill('BRK-2');
  await write.getByTestId('counters-write-submit').click();
  await expect.poll(() => sent.length).toBe(1);
  await page.reload();

  // Another robot holds nothing of it.
  dialog = await openCounters(page, SIM_SERIALS[0]);
  await dialog.getByTestId('counters-replace').click();
  write = page.getByTestId('counters-replace-dialog');
  await expect(write.getByLabel('새 부품 시리얼(있으면)')).toBeEnabled();
  await expect(write.getByLabel('새 부품 시리얼(있으면)')).toHaveValue('');
  await expect(write.getByTestId('counters-write-unknown')).toHaveCount(0);

  dialog = await openCounters(page);
  await dialog.getByTestId('counters-replace').click();
  write = page.getByTestId('counters-replace-dialog');
  await expect(write.getByLabel('새 부품 시리얼(있으면)')).toHaveValue('BRK-2');
  await expect(write.getByLabel('새 부품 시리얼(있으면)')).toBeDisabled();
  await expect(write.getByTestId('counters-write-unknown')).toBeVisible();
  answer = true;
  await write.getByTestId('counters-write-submit').click();
  await expect(dialog.getByTestId('counters-write-done')).toBeVisible();
  expect(sent).toHaveLength(2);
  expect(sent[1]).toEqual(sent[0]);
});

/**
 * A retry surely refused says nothing of the earlier try whose answer was lost: the request stays
 * held and locked until its own outcome is known.
 */
test('robot counters - a refused retry keeps a lost answer on its request', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) }));
  const sent: Array<Record<string, unknown>> = [];
  await page.route(REPLACE, (route) => {
    sent.push(route.request().postDataJSON() as Record<string, unknown>);
    if (sent.length === 1) return route.fulfill({ status: 502, contentType: 'application/json', body: JSON.stringify({ error: 'bad gateway' }) });
    if (sent.length === 2) {
      return route.fulfill({
        status: 409,
        contentType: 'application/json',
        body: JSON.stringify({ error: 'no fleet', reason_code: 'robot_counters_no_fleet', retry_after_secs: 0 }),
      });
    }
    return route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(AFTER) });
  });
  let dialog = await openCounters(page);
  await dialog.getByTestId('counters-replace').click();
  let write = page.getByTestId('counters-replace-dialog');
  await write.getByLabel('새 부품 시리얼(있으면)').fill('BRK-2');
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-unknown')).toBeVisible();
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-failed')).toContainText('이 로봇을 가진 실행 중인 솔루션이 없습니다.');
  await expect(write.getByTestId('counters-write-unknown')).toBeVisible();
  await expect(write.getByLabel('새 부품 시리얼(있으면)')).toBeDisabled();
  await write.getByRole('button', { name: '취소' }).click();

  dialog = await openCounters(page);
  await dialog.getByTestId('counters-replace').click();
  write = page.getByTestId('counters-replace-dialog');
  await expect(write.getByLabel('새 부품 시리얼(있으면)')).toBeDisabled();
  await write.getByTestId('counters-write-submit').click();
  await expect(dialog.getByTestId('counters-write-done')).toBeVisible();

  expect(sent).toHaveLength(3);
  expect(new Set(sent.map((s) => s.request_id)).size).toBe(1);
  // Answered: the hold is gone.
  await dialog.getByTestId('counters-replace').click();
  await expect(page.getByTestId('counters-replace-dialog').getByLabel('새 부품 시리얼(있으면)')).toBeEnabled();
});

const RESTORE = /\/robot-instances\/[^/]+\/counters\/restore$/;
/** A new controller's own fresh record, after the one the server holds. */
const WAITING = { ...REPORTED, chain: 'mismatch', mismatch_reason: 'chain_restarted', restorable: true };

/**
 * A robot whose controller was replaced is restored from the counters window, and recording
 * anything else first, which would end the wait, says so.
 */
test('robot counters - a replaced controller is restored, once it waits for it', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(WAITING) }));
  const sent: unknown[] = [];
  await page.route(RESTORE, (route) => {
    sent.push(route.request().postDataJSON());
    return route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(REPORTED) });
  });
  const dialog = await openCounters(page);
  await expect(dialog.getByTestId('counters-mismatch')).toHaveText(
    '새 제어기가 기록을 처음부터 시작했습니다. 제어기를 바꿨다면 이전 누적값을 복구하세요.',
  );

  await dialog.getByTestId('counters-replace').click();
  const replace = page.getByTestId('counters-replace-dialog');
  await expect(replace.getByTestId('counters-write-warning')).toContainText('더 이상 복구할 수 없습니다');
  await replace.getByRole('button', { name: '취소' }).click();
  await expect(replace).toBeHidden();

  await dialog.getByTestId('counters-restore').click();
  const write = page.getByTestId('counters-restore-dialog');
  await expect(write).toContainText('한 번만 할 수 있고');
  await write.getByTestId('counters-write-submit').click();
  await expect(write).toBeHidden();
  await expect(dialog.getByTestId('counters-write-done')).toHaveText('이전 누적값을 복구했습니다.');
  await expect(dialog.getByTestId('counters-mismatch')).toHaveCount(0);
  // Restored once: the button stays, closed with its reason.
  await expect(dialog.getByTestId('counters-restore')).toBeDisabled();
  expect(sent).toEqual([{ request_id: expect.stringMatching(/^[0-9a-f-]{36}$/) }]);
});

test('robot counters - a robot with no copy held says so', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(WAITING) }));
  await page.route(RESTORE, (route) =>
    route.fulfill({
      status: 409,
      contentType: 'application/json',
      body: JSON.stringify({ error: 'no copy', reason_code: 'robot_counters_no_copy', retry_after_secs: 0 }),
    }),
  );
  const dialog = await openCounters(page);
  await dialog.getByTestId('counters-restore').click();
  const write = page.getByTestId('counters-restore-dialog');
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-failed')).toHaveText('복구할 이전 누적값이 서버에 없습니다.');
  await expect(write.getByTestId('counters-write-unknown')).toHaveCount(0);
});

/**
 * A restore the robot took while late rows from the old controller made the server's copy stale is
 * done, not pending: nothing is offered to send again, and closing reads the counters that say so.
 */
test('robot counters - a restore over a stale copy is left for a person to check', async ({ page }) => {
  let restored = false;
  await page.route(COUNTERS, (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(restored ? { ...REPORTED, chain: 'mismatch', mismatch_reason: 'copy_stale', restorable: false } : WAITING),
    }),
  );
  await page.route(RESTORE, (route) => {
    restored = true;
    return route.fulfill({
      status: 409,
      contentType: 'application/json',
      body: JSON.stringify({ error: 'copy stale', reason_code: 'robot_counters_copy_stale', retry_after_secs: 0 }),
    });
  });
  const dialog = await openCounters(page);
  await dialog.getByTestId('counters-restore').click();
  const write = page.getByTestId('counters-restore-dialog');
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-to-check')).toContainText('누적 기록을 확인하세요');
  await expect(write.getByTestId('counters-write-unknown')).toHaveCount(0);
  await expect(write.getByTestId('counters-write-submit')).toHaveCount(0);

  await write.getByTestId('counters-write-close').click();
  await expect(write).toBeHidden();
  await expect(dialog.getByTestId('counters-mismatch')).toContainText('서버의 사본이 낡았습니다');
});

/** A robot that waits for a restore which cannot go now still shows the wait, with the reason. */
test('robot counters - a waiting restore that cannot go now says why', async ({ page }) => {
  const blocked = { ...WAITING, restorable: false, restore_blocked: 'not_connected' };
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(blocked) }));
  const dialog = await openCounters(page);
  await expect(dialog.getByTestId('counters-mismatch')).toContainText('이전 누적값을 복구하세요');
  await expect(dialog.getByTestId('counters-restore-blocked')).toHaveText(
    '로봇이 연결되어 있지 않아 지금은 복구할 수 없습니다.',
  );
  await expect(dialog.getByTestId('counters-restore')).toBeDisabled();
});

/**
 * Restores that went ahead before an earlier one's result was known are shown, not worked out: the
 * reason, how many earlier restores overlapped and how many are still unknown, and the restore
 * window warns before another goes.
 */
test('robot counters - overlapped and unknown earlier restores are shown, and the restore window warns', async ({ page }) => {
  const overlapped = {
    ...WAITING,
    mismatch_reason: 'restores_overlapped',
    restorable: true,
    previous_restore_unknown: true,
    unknown_restores: 1,
    overlapped_restores: ['00000000-0000-0000-0000-00000000000a', '00000000-0000-0000-0000-00000000000b'],
  };
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(overlapped) }));
  const dialog = await openCounters(page);
  await expect(dialog.getByTestId('counters-overlapped-restores')).toHaveText('겹친 앞 복구: 2건');
  await expect(dialog.getByTestId('counters-unknown-restores')).toHaveText('결과를 아직 모르는 복구 요청: 1건');

  await dialog.getByTestId('counters-restore').click();
  const write = page.getByTestId('counters-restore-dialog');
  await expect(write.getByTestId('counters-write-warning')).toContainText('이전 제어기의 복구 결과를 아직 모릅니다');
});

/** A write the robot took whose row the record would not take is done, for a person to check, with the reason. */
test('robot counters - a write whose row is refused is left for a person to check, with the reason', async ({ page }) => {
  // The server marks the record before it refuses, so the counters read after the refusal disagree.
  let refusedYet = false;
  const marked = { ...REPORTED, chain: 'mismatch', mismatch_reason: 'prev_hash' };
  await page.route(COUNTERS, (route) =>
    route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(refusedYet ? marked : REPORTED) }),
  );
  await page.route(REPLACE, (route) => {
    refusedYet = true;
    return route.fulfill({
      status: 409,
      contentType: 'application/json',
      body: JSON.stringify({
        error: 'row refused',
        reason_code: 'robot_counters_row_refused',
        reason_params: { reason: 'prev_hash' },
        retry_after_secs: 0,
      }),
    });
  });
  const dialog = await openCounters(page);
  await expect(dialog.getByTestId('counters-chain')).toContainText('기록 대조됨');
  await dialog.getByTestId('counters-replace').click();
  const write = page.getByTestId('counters-replace-dialog');
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-to-check')).toHaveText(
    '로봇은 기록했지만, 그 기록이 서버의 누적 기록에 이어지지 않았습니다. 다시 보내도 같습니다. 누적 기록을 확인하세요. ' +
      '사유: 앞 기록과 이어지지 않습니다.',
  );
  await expect(write.getByTestId('counters-write-submit')).toHaveCount(0);

  // Closing it reads the counters again, so the record the person is told to check is the one now held.
  await write.getByTestId('counters-write-close').click();
  await expect(dialog.getByTestId('counters-mismatch')).toBeVisible();
  await expect(dialog.getByTestId('counters-chain')).toHaveCount(0);
});

/**
 * A restore refused because the controller connected no longer waits for one was never sent: it is
 * not held to its request, and the words say what happened in the person's language.
 */
test('robot counters - a restore no longer waited for is refused as not sent, not as unknown', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(WAITING) }));
  await page.route(RESTORE, (route) =>
    route.fulfill({
      status: 409,
      contentType: 'application/json',
      body: JSON.stringify({
        error: 'the controller connected is not one waiting for a restore',
        reason_code: 'robot_counters_not_restorable',
        retry_after_secs: 0,
      }),
    }),
  );
  const dialog = await openCounters(page);
  await dialog.getByTestId('counters-restore').click();
  const write = page.getByTestId('counters-restore-dialog');
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-failed')).toContainText('복구를 기다리는 제어기가 아니어서 로봇에 보내지 않았습니다');
  await expect(write.getByTestId('counters-write-unknown')).toHaveCount(0);
  await expect(write.getByTestId('counters-write-new-request')).toHaveCount(0);
});

/**
 * A restore the answering controller refused as not its own is never sent again under its id: the
 * window lets go of it, and the next send is a new request.
 */
test('robot counters - a restore refused by another controller goes again only as a new request', async ({ page }) => {
  await page.route(COUNTERS, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(WAITING) }));
  const sent: string[] = [];
  await page.route(RESTORE, (route) => {
    sent.push((route.request().postDataJSON() as { request_id: string }).request_id);
    return route.fulfill({
      status: 409,
      contentType: 'application/json',
      body: JSON.stringify({ error: 'wrong controller', reason_code: 'robot_counters_wrong_controller', retry_after_secs: 0 }),
    });
  });
  const dialog = await openCounters(page);
  await dialog.getByTestId('counters-restore').click();
  const write = page.getByTestId('counters-restore-dialog');
  await write.getByTestId('counters-write-submit').click();
  await expect(write.getByTestId('counters-write-failed')).toContainText('이 요청의 대상이 아니어서 적용하지 않았습니다');
  await expect(write.getByTestId('counters-write-unknown')).toHaveCount(0);
  await expect(write.getByTestId('counters-write-new-request')).toHaveCount(0);

  await write.getByTestId('counters-write-submit').click();
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]).not.toBe(sent[0]);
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

import { expect, test } from './fixtures';
import { apiToken } from './helpers';
import { SEED } from './seed-data';

/**
 * Solution global settings live-server e2e.
 *
 * An administrator changes the default prefix for batch-adding robot instances → it stays
 * after reopening → the robots screen's batch add dialog is prefilled with it. At the end
 * the seeded value is restored through the API, since the setting is global and other specs
 * see it.
 */

const KEY = 'batch.default_prefix.robot';
const SEEDED = 'RBT-';

test('the prefix default in settings prefills the batch add dialog', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const restore = async () => {
    await request.put(`/api/v1/settings/${KEY}`, { ...auth, data: { value: SEEDED } });
  };
  await restore();

  try {
    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: '시스템 설정', exact: true })).toBeVisible();
    // Exactly "로봇" (with the required mark): the charger ratio's label also starts with it.
    const robotField = page.getByRole('textbox', { name: /^로봇\s*\*?$/ });
    await expect(robotField).toHaveValue(SEEDED);
    // Save stays disabled while nothing has changed.
    await expect(page.getByRole('button', { name: '저장' })).toBeDisabled();
    await robotField.fill('e2e-RBT-');
    // The field previews the first serial the prefix makes.
    await expect(page.getByText('예: e2e-RBT-001')).toBeVisible();
    await page.getByRole('button', { name: '저장' }).click();
    await expect(page.getByText('설정을 저장했습니다.')).toBeVisible();

    await page.reload();
    await expect(robotField).toHaveValue('e2e-RBT-');

    // Robots screen: the seeded model's batch add dialog opens with the new default.
    await page.goto('/master/robots');
    await page.getByPlaceholder('모델명으로 검색…').fill(SEED.robotModel);
    await page.getByRole('gridcell', { name: SEED.robotModel, exact: true }).click();
    await expect(page.getByRole('tab', { name: /^개체/ })).toBeVisible();
    await page.getByRole('button', { name: '추가' }).last().click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByText('개체 추가 · ')).toBeVisible();
    await expect(dialog.getByLabel('시리얼 접두어')).toHaveValue('e2e-RBT-');
    await expect(dialog.getByText('기본값은 시스템 설정에서 바꿉니다', { exact: false })).toBeVisible();
    await dialog.getByRole('button', { name: '취소' }).click();
  } finally {
    await restore();
  }
});

test('time sync sits in its own category: the source, the NTP servers and the tolerances share one save with General', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const restore = async () => {
    await request.put('/api/v1/settings/clock.source', { ...auth, data: { value: 'self' } });
    await request.put('/api/v1/settings/clock.ntp_servers', { ...auth, data: { value: [] } });
    await request.put('/api/v1/settings/clock.warn_ms', { ...auth, data: { value: 1000 } });
    await request.put('/api/v1/settings/clock.error_ms', { ...auth, data: { value: 5000 } });
    await request.put(`/api/v1/settings/${KEY}`, { ...auth, data: { value: SEEDED } });
  };
  await restore();

  try {
    await page.goto('/settings');
    const save = page.getByRole('button', { name: '저장' });
    const note = page.locator('[data-settings-note]');
    await page.locator('[data-settings-category="clock"]').click();
    await expect(page).toHaveURL(/tab=clock/);
    // With this server's clock as the reference, the field says there is none from outside.
    await expect(page.locator('[data-settings-no-reference]')).toHaveText('외부 기준 없음');

    // Following an outside NTP with no address would leave the host with none: save waits.
    await page.getByRole('radio', { name: '외부 NTP' }).click();
    await expect(note).toHaveText('외부 NTP 를 쓰려면 주소를 하나 이상 넣으세요');
    await expect(save).toBeDisabled();
    const ntp = page.getByRole('textbox', { name: 'NTP 주소 추가' });
    await ntp.fill('10.0.0.1');
    await ntp.press('Enter');
    await expect(page.locator('[data-settings-ntp-server="10.0.0.1"]')).toBeVisible();
    await ntp.fill('10.0.0.1');
    await ntp.press('Enter');
    await expect(page.getByText('이미 있는 주소입니다')).toBeVisible();
    // Past two the rest fold into "+n"; opening it lets a folded server be taken out.
    for (const server of ['10.0.0.2', '10.0.0.3']) {
      await ntp.fill(server);
      await ntp.press('Enter');
    }
    const third = page.locator('[data-settings-ntp-server="10.0.0.3"]');
    await expect(third).toHaveCount(0);
    await page.locator('[data-settings-ntp-more]').click();
    await third.locator('.MuiChip-deleteIcon').click();
    await expect(third).toHaveCount(0);
    await expect(page.locator('[data-settings-ntp-server]')).toHaveCount(2);
    await ntp.fill('');

    // The warning threshold must stay under the error one.
    const warn = page.getByRole('textbox', { name: '경고' });
    await warn.fill('6000');
    await expect(note).toHaveText('경고 문턱이 오류 문턱보다 작아야 합니다');
    await warn.fill('500');

    // A field left empty in General holds the save here too, named by its category.
    await page.locator('[data-settings-category="general"]').click();
    const robot = page.getByRole('textbox', { name: /^로봇\s*\*?$/ });
    await robot.fill('');
    await page.locator('[data-settings-category="clock"]').click();
    await expect(note).toHaveText('일반 — 빈 접두어는 저장할 수 없습니다');
    await page.locator('[data-settings-category="general"]').click();
    await robot.fill(SEEDED);

    await expect(save).toBeEnabled();
    await save.click();
    await expect(page.getByText('설정을 저장했습니다.')).toBeVisible();
    const clocks = (await (await request.get('/api/v1/host-clocks', auth)).json()) as {
      source: string;
      ntp_servers: string[];
      warn_ms: number;
    };
    expect(clocks).toMatchObject({ source: 'ntp', ntp_servers: ['10.0.0.1', '10.0.0.2'], warn_ms: 500 });
  } finally {
    await restore();
  }
});

type Clocks = { source: string; ntp_servers: string[]; warn_ms: number; error_ms: number };

/**
 * Settings are written one PUT at a time. With the second clock PUT refused, what the first one
 * left must still be a pair the server can run on: no outside NTP naming no server, and no
 * warning at or past the error.
 */
test('a save cut after its first clock write leaves the clock settings consistent', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const put = (key: string, value: unknown) => request.put(`/api/v1/settings/${key}`, { ...auth, data: { value } });
  const read = async () => (await (await request.get('/api/v1/host-clocks', auth)).json()) as Clocks;
  const restore = async () => {
    await put('clock.source', 'self');
    await put('clock.ntp_servers', []);
    await put('clock.warn_ms', 1000);
    await put('clock.error_ms', 5000);
  };
  let clockPuts = 0;
  await page.route('**/api/v1/settings/clock.*', async (route) => {
    if (route.request().method() === 'PUT' && ++clockPuts === 2) {
      await route.fulfill({ status: 503, contentType: 'application/json', body: '{"error":"e2e refusal"}' });
      return;
    }
    await route.continue();
  });
  await restore();

  try {
    // Outside NTP with one server, turned to this server's clock with the server taken out.
    await put('clock.ntp_servers', ['10.0.0.1']);
    await put('clock.source', 'ntp');
    await page.goto('/settings?tab=clock');
    await page.locator('[data-settings-ntp-server="10.0.0.1"] .MuiChip-deleteIcon').click();
    await page.getByRole('radio', { name: '이 서버 시계' }).click();
    await page.getByRole('button', { name: '저장' }).click();
    await expect(page.getByText(/요청이 실패했습니다/)).toBeVisible();
    const afterSource = await read();
    expect({ source: afterSource.source, none: afterSource.ntp_servers.length === 0 }).not.toEqual({
      source: 'ntp',
      none: true,
    });

    // Both tolerances raised, the new warning past the old error.
    await restore();
    clockPuts = 0;
    await page.goto('/settings?tab=clock');
    await page.getByRole('textbox', { name: '경고' }).fill('6000');
    await page.getByRole('textbox', { name: '오류' }).fill('10000');
    await page.getByRole('button', { name: '저장' }).click();
    await expect(page.getByText(/요청이 실패했습니다/)).toBeVisible();
    const afterTolerance = await read();
    expect(afterTolerance.warn_ms).toBeLessThan(afterTolerance.error_ms);
  } finally {
    await page.unroute('**/api/v1/settings/clock.*');
    await restore();
  }
});

test('the time source moves with the arrow keys, as a radio group does', async ({ page }) => {
  await page.goto('/settings?tab=clock');
  const ntp = page.getByRole('radio', { name: '외부 NTP' });
  const self = page.getByRole('radio', { name: '이 서버 시계' });
  // The group is one tab stop, on the picked choice.
  const picked = (await ntp.getAttribute('aria-checked')) === 'true' ? ntp : self;
  const other = picked === ntp ? self : ntp;
  await expect(picked).toHaveAttribute('tabindex', '0');
  await expect(other).toHaveAttribute('tabindex', '-1');

  await picked.focus();
  await page.keyboard.press(picked === ntp ? 'ArrowRight' : 'ArrowLeft');
  await expect(other).toBeFocused();
  await expect(other).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press(picked === ntp ? 'ArrowLeft' : 'ArrowRight');
  await expect(picked).toBeFocused();
  await expect(picked).toHaveAttribute('aria-checked', 'true');
});

/**
 * A save cut halfway leaves the writes that went through on the server. The next save on the same
 * screen must start from those, so a field turned back to its old value is written back too.
 */
test('the save after a cut one starts from what the cut one wrote', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const put = (key: string, value: unknown) => request.put(`/api/v1/settings/${key}`, { ...auth, data: { value } });
  const read = async () => (await (await request.get('/api/v1/host-clocks', auth)).json()) as Clocks;
  const restore = async () => {
    await put('clock.source', 'self');
    await put('clock.ntp_servers', []);
    await put('clock.warn_ms', 1000);
    await put('clock.error_ms', 5000);
  };
  // The first PUT of the named key is refused once; every later one goes through.
  let refuse: string | null = null;
  await page.route('**/api/v1/settings/clock.*', async (route) => {
    if (route.request().method() === 'PUT' && refuse && route.request().url().endsWith(`/${refuse}`)) {
      refuse = null;
      await route.fulfill({ status: 503, contentType: 'application/json', body: '{"error":"e2e refusal"}' });
      return;
    }
    await route.continue();
  });
  await restore();
  const save = page.getByRole('button', { name: '저장' });

  try {
    // 1000/5000 → 4000/7000 with the error refused leaves 4000/5000; then 1000/2000 on the same screen.
    refuse = 'clock.error_ms';
    await page.goto('/settings?tab=clock');
    const warn = page.getByRole('textbox', { name: '경고' });
    const error = page.getByRole('textbox', { name: '오류' });
    await warn.fill('4000');
    await error.fill('7000');
    await save.click();
    await expect(page.getByText(/요청이 실패했습니다/)).toBeVisible();
    expect(await read()).toMatchObject({ warn_ms: 4000, error_ms: 5000 });
    await warn.fill('1000');
    await error.fill('2000');
    await save.click();
    await expect(page.getByText('설정을 저장했습니다.')).toBeVisible();
    expect(await read()).toMatchObject({ warn_ms: 1000, error_ms: 2000 });

    // Self with none → NTP 10.0.0.1 with the source refused leaves the list written; taking it back
    // out on the same screen writes the empty list too.
    await restore();
    refuse = 'clock.source';
    await page.goto('/settings?tab=clock');
    await page.getByRole('radio', { name: '외부 NTP' }).click();
    const ntp = page.getByRole('textbox', { name: 'NTP 주소 추가' });
    await ntp.fill('10.0.0.1');
    await ntp.press('Enter');
    await save.click();
    await expect(page.getByText(/요청이 실패했습니다/)).toBeVisible();
    expect(await read()).toMatchObject({ source: 'self', ntp_servers: ['10.0.0.1'] });
    await page.locator('[data-settings-ntp-server="10.0.0.1"] .MuiChip-deleteIcon').click();
    await page.getByRole('radio', { name: '이 서버 시계' }).click();
    await expect(save).toBeEnabled();
    await save.click();
    await expect(page.getByText('설정을 저장했습니다.')).toBeVisible();
    expect(await read()).toMatchObject({ source: 'self', ntp_servers: [] });
  } finally {
    await page.unroute('**/api/v1/settings/clock.*');
    await restore();
  }
});

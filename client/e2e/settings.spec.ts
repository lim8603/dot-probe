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
    await expect(page.getByRole('heading', { name: '설정', exact: true })).toBeVisible();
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
    await expect(dialog.getByText('기본값은 설정에서 바꿉니다', { exact: false })).toBeVisible();
    await dialog.getByRole('button', { name: '취소' }).click();
  } finally {
    await restore();
  }
});

/** The values are server-wide, so each goes back to its default; the lock count is never lowered. */
test('sign-in has its own category: each value is kept after reopening, in the unit it is shown in', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const defaults: Record<string, number> = {
    'auth.max_failed_logins': 5,
    'auth.lock_duration_secs': 900,
    'auth.access_ttl_secs': 900,
    'auth.refresh_ttl_secs': 604_800,
  };
  const restore = async () => {
    for (const [key, value] of Object.entries(defaults)) {
      expect((await request.put(`/api/v1/settings/${key}`, { ...auth, data: { value } })).ok()).toBe(true);
    }
  };
  const saved = async () => {
    const rows = (await (await request.get('/api/v1/settings', auth)).json()) as { key: string; value: unknown }[];
    return Object.fromEntries(rows.filter((r) => r.key in defaults).map((r) => [r.key, r.value]));
  };
  await restore();
  try {
    await page.goto('/settings');
    const save = page.getByRole('button', { name: '저장' });
    const note = page.locator('[data-settings-note]');
    const field = (name: string) => page.locator(`[data-settings-login-field="${name}"]`);
    await page.locator('[data-settings-category="login"]').click();
    await expect(field('maxFailedLogins')).toHaveValue('5');
    await expect(field('lockDuration')).toHaveValue('15');
    await expect(field('accessTtl')).toHaveValue('15');
    await expect(field('refreshTtl')).toHaveValue('168');

    // Outside the range the field says which it is, and the other category names where it is held.
    await field('accessTtl').fill('61');
    await expect(page.getByText('5부터 60까지의 정수여야 합니다')).toBeVisible();
    await expect(save).toBeDisabled();
    await page.locator('[data-settings-category="general"]').click();
    await expect(note).toHaveText('로그인 — 로그인 설정이 허용 범위를 벗어났습니다');
    await page.locator('[data-settings-category="login"]').click();

    // One alone leaves the other three as they were.
    await field('accessTtl').fill('20');
    await save.click();
    await expect(save).toBeDisabled();
    await expect.poll(saved).toEqual({ ...defaults, 'auth.access_ttl_secs': 1200 });

    await field('maxFailedLogins').fill('8');
    await field('lockDuration').fill('30');
    await field('refreshTtl').fill('24');
    await save.click();
    // The button is off while the values are on their way too, and a reload then would drop the rest.
    await expect.poll(async () => (await saved())['auth.refresh_ttl_secs']).toBe(86_400);
    await expect(page.getByText('설정을 저장했습니다.').first()).toBeVisible();
    await page.reload();
    await expect(field('maxFailedLogins')).toHaveValue('8');
    await expect(field('lockDuration')).toHaveValue('30');
    await expect(field('accessTtl')).toHaveValue('20');
    await expect(field('refreshTtl')).toHaveValue('24');
    expect(await saved()).toEqual({
      'auth.max_failed_logins': 8,
      'auth.lock_duration_secs': 1800,
      'auth.access_ttl_secs': 1200,
      'auth.refresh_ttl_secs': 86_400,
    });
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

test('the category list holds each category in a list item, as a list a screen reader counts', async ({ page }) => {
  await page.goto('/settings');
  const list = page.locator('ul:has([data-settings-category])');
  const categories = await page.locator('[data-settings-category]').count();
  await expect(list.locator('> li [data-settings-category]')).toHaveCount(categories);
  await expect(list.locator('> :not(li)')).toHaveCount(0);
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
 * A save cut halfway leaves the writes that went through on the server, and the screen reads the
 * settings again so the next save starts from them. When that read fails too, what is saved is not
 * known: the page says so and holds save until a read answers.
 */
test('a cut save whose settings cannot be read again holds save until a read answers', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const put = (key: string, value: unknown) => request.put(`/api/v1/settings/${key}`, { ...auth, data: { value } });
  const read = async () => (await (await request.get('/api/v1/host-clocks', auth)).json()) as Clocks;
  const restore = async () => {
    await put('clock.warn_ms', 1000);
    await put('clock.error_ms', 5000);
  };
  // The error write is refused once, and the settings read fails while `failReads` holds.
  let refuseError = true;
  let failReads = false;
  await page.route('**/api/v1/settings/clock.error_ms', async (route) => {
    if (route.request().method() === 'PUT' && refuseError) {
      refuseError = false;
      await route.fulfill({ status: 503, contentType: 'application/json', body: '{"error":"e2e refusal"}' });
      return;
    }
    await route.continue();
  });
  await page.route('**/api/v1/settings', async (route) => {
    if (route.request().method() === 'GET' && failReads) {
      await route.fulfill({ status: 503, contentType: 'application/json', body: '{"error":"e2e read failure"}' });
      return;
    }
    await route.continue();
  });
  await restore();
  const save = page.getByRole('button', { name: '저장' });

  try {
    // 1000/5000 → 4000/7000 with the error refused leaves 4000/5000, and the read after it fails.
    await page.goto('/settings?tab=clock');
    const warn = page.getByRole('textbox', { name: '경고' });
    const error = page.getByRole('textbox', { name: '오류' });
    await warn.fill('4000');
    await error.fill('7000');
    failReads = true;
    await save.click();
    const unknown = page.locator('[data-settings-save-unknown]');
    await expect(unknown).toContainText('지금 저장된 값을 알 수 없습니다');
    await expect(save).toBeDisabled();
    expect(await read()).toMatchObject({ warn_ms: 4000, error_ms: 5000 });

    // A read that answers clears it, and the next save starts from what the server holds.
    failReads = false;
    await unknown.getByRole('button', { name: '다시 시도' }).click();
    await expect(unknown).toHaveCount(0);
    await warn.fill('1000');
    await error.fill('2000');
    await save.click();
    await expect(page.getByText('설정을 저장했습니다.')).toBeVisible();
    expect(await read()).toMatchObject({ warn_ms: 1000, error_ms: 2000 });
  } finally {
    await page.unroute('**/api/v1/settings/clock.error_ms');
    await page.unroute('**/api/v1/settings');
    await restore();
  }
});

/**
 * The host clock table, on answers set here: the e2e database has no measured host. A stale
 * reading reads "stale", a host never measured reads so with empty reading cells, a time role fault
 * reads by its code, site IT and the time server are left out of syncing, and a sync-all shows its
 * failures first.
 */
test('the host clock table words stale readings and fault codes, and syncs with a result', async ({ page }) => {
  const at = '2026-12-03T09:00:00Z';
  const host = (name: string, over: Record<string, unknown>) => ({
    instance_id: `00000000-0000-4000-8000-${name.padStart(12, '0').slice(-12)}`,
    host_name: name,
    host_kind: 'Robot',
    robot_serial: null,
    solution_host: false,
    clock_management: 'solution',
    time_synced: true,
    time_source: 'sol-01',
    time_role_error: null,
    time_role_error_code: null,
    offset_ms: 3,
    rtt_ms: 2,
    level: 'ok',
    level_since: at,
    measured_at: at,
    stale: false,
    ...over,
  });
  const hosts = [
    host('sol01', {
      host_kind: 'Server',
      solution_host: true,
      time_source: 'ntp.site.local',
      time_role_error: 'only known by 127.0.0.1',
      time_role_error_code: 'server_host_loopback',
    }),
    host('r022', { robot_serial: 'SN-0022', offset_ms: -1500, level: 'warn' }),
    host('r018', { offset_ms: 12, stale: true }),
    // Handed to site IT after a time role fault: the fault is the server's role, no longer current.
    host('hq01', { host_kind: 'Server', clock_management: 'site_it', time_synced: false, time_role_error: 'old', time_role_error_code: 'agent_unreachable' }),
    // Approved but never answered: no reading at all, listed stale so its fault shows.
    host('r031', {
      time_synced: null,
      time_source: null,
      time_role_error: 'dial tcp: i/o timeout',
      time_role_error_code: 'agent_unreachable',
      offset_ms: null,
      rtt_ms: null,
      level: null,
      level_since: null,
      measured_at: null,
      stale: true,
    }),
  ];
  await page.route('**/api/v1/host-clocks', (route) =>
    route.fulfill({
      contentType: 'application/json',
      body: JSON.stringify({ source: 'self', ntp_servers: [], warn_ms: 1000, error_ms: 5000, stale_after_ms: 180_000, hosts }),
    }),
  );
  await page.route('**/api/v1/host-clocks/sync/latest', (route) => route.fulfill({ status: 404, body: '{}' }));
  const syncBodies: unknown[] = [];
  await page.route('**/api/v1/host-clocks/sync', (route) => {
    syncBodies.push(route.request().postDataJSON());
    return route.fulfill({
      contentType: 'application/json',
      body: JSON.stringify({
        id: '00000000-0000-4000-8000-00000000aaaa',
        started_at: at,
        finished_at: at,
        results: [
          { instance_id: hosts[1].instance_id, host_name: 'r022', ok: true, reason: 'ok', source: 'chrony · sol01', offset_ms: -4 },
          { instance_id: hosts[2].instance_id, host_name: 'r018', ok: false, reason: 'dial tcp: i/o timeout', reason_code: 'agent_unreachable' },
        ],
      }),
    });
  });
  const managed: string[] = [];
  await page.route('**/api/v1/host-clocks/*/management', (route) => {
    managed.push(`${new URL(route.request().url()).pathname} ${JSON.stringify(route.request().postDataJSON())}`);
    return route.fulfill({ status: 204 });
  });

  await page.goto('/settings?tab=clock');
  const table = page.locator('[data-settings-host-clocks]');
  const row = (name: string) => table.locator(`[data-host-clock="${name}"]`);

  // A stalled reading says so, and counts toward the badge with the warning.
  await expect(row('r018')).toContainText('낡음');
  await expect(row('r018')).not.toContainText('정상');
  // A host never measured says so in a word of its own, its reading cells empty, not a zero or 1970.
  await expect(row('r031')).toContainText('아직 재지 못함');
  await expect(row('r031')).not.toContainText('낡음');
  await expect(row('r031')).not.toContainText('ms');
  await expect(row('r031').locator('[data-host-measured]')).toHaveText('—');
  await expect(row('r031').locator('[data-host-role-error="agent_unreachable"]')).toBeVisible();
  await expect(page.locator('[data-settings-clock-badge="warn"]')).toHaveText('3');
  // The fault is worded by its code; the server's words stay behind it.
  await expect(row('sol01').locator('[data-host-role-error="server_host_loopback"]')).toContainText('루프백');
  await expect(row('r022')).toContainText('−1,500 ms');
  await expect(row('hq01')).toContainText('미동기');
  await expect(row('hq01').locator('[data-host-role-error]')).toHaveCount(0);

  // The time server and a site IT host are left out of syncing.
  await expect(row('sol01').getByRole('button', { name: '시간 서버 — 맞추는 대상이 아닙니다' })).toBeDisabled();
  await expect(row('hq01').getByRole('button', { name: '현장 IT 가 관리 — 맞추기에서 빠집니다' })).toBeDisabled();

  // Who keeps a clock is written at once.
  await row('r022').getByRole('combobox', { name: '관리 — r022' }).click();
  await page.getByRole('option', { name: '현장 IT' }).click();
  await expect.poll(() => managed).toEqual([`/api/v1/host-clocks/${hosts[1].instance_id}/management {"mode":"site_it"}`]);

  // Sync all: the confirm counts the hosts it sets and names the ones left out; the result puts the failure first.
  await table.getByRole('button', { name: '전체 동기화' }).click();
  const confirm = page.getByRole('dialog');
  // An empty list asks the server for every host it keeps, the time server and hosts not yet measured
  // included, so the confirm does not count the table's rows.
  await expect(confirm).toContainText('이 서버가 관리하는 호스트 모두');
  await expect(confirm).not.toContainText('호스트 2대');
  await expect(confirm).toContainText('현장 IT 관리 1대는 빠집니다 — hq01');
  await confirm.getByRole('button', { name: '동기화', exact: true }).click();
  const result = page.locator('[data-settings-sync-result]');
  await expect(result).toBeVisible();
  await expect(result.locator('[data-sync-result]').first()).toHaveAttribute('data-sync-result', 'r018');
  await expect(result.locator('[data-sync-result="r018"]')).toContainText('에이전트가 답하지 않습니다');
  await expect(result.locator('[data-sync-result="r022"]')).toContainText('−4 ms');
  expect(syncBodies).toEqual([{ instance_ids: [] }]);
  await page.getByRole('button', { name: '닫기' }).click();
  await expect(table.getByRole('button', { name: '마지막 결과 · 실패 1' })).toBeVisible();
});

/** A sync still running, or one that never wrote its end, says so rather than "all succeeded". */
test('a last sync that has not finished reads as not finished', async ({ page }) => {
  await page.route('**/api/v1/host-clocks/sync/latest', (route) =>
    route.fulfill({
      contentType: 'application/json',
      body: JSON.stringify({ id: '00000000-0000-4000-8000-00000000bbbb', started_at: '2026-12-03T09:00:00Z', finished_at: null, results: [] }),
    }),
  );
  await page.goto('/settings?tab=clock');
  const link = page.locator('[data-settings-sync-latest]');
  await expect(link).toContainText('끝나지 않음');
  await expect(link).not.toContainText('모두 성공');
  await link.click();
  await expect(page.getByRole('dialog')).toContainText('끝나지 않음');
});

/**
 * A write the server took whose answer was lost reads as a failure in the browser. The next save
 * must start from what the server holds, read again, not from the base before the cut save.
 */
test('a save whose answer was lost starts the next one from the server values', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const put = (key: string, value: unknown) => request.put(`/api/v1/settings/${key}`, { ...auth, data: { value } });
  const read = async () => (await (await request.get('/api/v1/host-clocks', auth)).json()) as Clocks;
  const restore = async () => {
    await put('clock.warn_ms', 1000);
    await put('clock.error_ms', 5000);
  };
  // The warning write reaches the server, and only its answer is cut.
  let cut = true;
  await page.route('**/api/v1/settings/clock.warn_ms', async (route) => {
    if (route.request().method() === 'PUT' && cut) {
      cut = false;
      await route.fetch();
      await route.abort('connectionreset');
      return;
    }
    await route.continue();
  });
  await restore();
  const save = page.getByRole('button', { name: '저장' });

  try {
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
  } finally {
    await page.unroute('**/api/v1/settings/clock.warn_ms');
    await restore();
  }
});
